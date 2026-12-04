<script setup lang="ts">
import { nextTick, onMounted, onScopeDispose, ref, watch } from 'vue'
import { useRoute } from 'vue-router'

import { computeViscousStretch, LIQUID_LENS_SPRING, type SpringState, stepSpring } from './spring'

interface CachedButtonRect {
	left: number
	top: number
	width: number
	height: number
}

interface LensMeasurement extends CachedButtonRect {
	element: HTMLElement
	state: 'active' | 'subpage'
}

const route = useRoute()
const lensEl = ref<HTMLElement | null>(null)
const reducedMotionQuery =
	typeof window !== 'undefined' ? window.matchMedia('(prefers-reduced-motion: reduce)') : null

let hostEl: HTMLElement | null = null
let mutationObserver: MutationObserver | null = null
let resizeObserver: ResizeObserver | null = null
let rafId = 0
let syncRafId = 0
let pendingSyncAnimate = false
let lastFrameTime = 0
let initialized = false
let isDisposed = false

let geometryCache = new WeakMap<HTMLElement, CachedButtonRect>()
let optimisticTarget: HTMLElement | null = null
let optimisticIntentAt = 0

let currentX = 0
let currentWidth = 48
let currentHeight = 48
let targetY = 0
let spring: SpringState = { position: 0, velocity: 0 }
let lensState: 'active' | 'subpage' = 'active'
let scaleX = 1
let scaleY = 1
let visible = false

let appliedWidth = -1
let appliedHeight = -1
let appliedOpacity = ''
let appliedState = ''
let appliedWillChange = ''

function measureButtonRelativeToHost(target: HTMLElement): CachedButtonRect | null {
	if (!hostEl) return null
	const cached = geometryCache.get(target)
	if (cached) {
		return cached
	}

	const width = target.offsetWidth
	const height = target.offsetHeight
	if (width <= 0 || height <= 0) {
		return null
	}

	let left = 0
	let top = 0
	let cur: HTMLElement | null = target
	while (cur && cur !== hostEl) {
		left += cur.offsetLeft
		top += cur.offsetTop
		const parent = cur.offsetParent
		if (!(parent instanceof HTMLElement) || !hostEl.contains(parent)) {
			break
		}
		cur = parent
	}

	if (cur !== hostEl) {
		const hostRect = hostEl.getBoundingClientRect()
		const targetRect = target.getBoundingClientRect()
		left = targetRect.left + targetRect.width / 2 - width / 2 - hostRect.left + hostEl.scrollLeft
		top = targetRect.top + targetRect.height / 2 - height / 2 - hostRect.top + hostEl.scrollTop
	}

	const rect: CachedButtonRect = { left, top, width, height }
	geometryCache.set(target, rect)
	return rect
}

function findActiveNavTarget(): { element: HTMLElement; state: 'active' | 'subpage' } | null {
	if (!hostEl) return null
	const activeBtn = hostEl.querySelector('.nav-button.router-link-active')
	if (activeBtn instanceof HTMLElement) {
		return { element: activeBtn, state: 'active' }
	}
	const subpageBtn = hostEl.querySelector('.nav-button.subpage-active')
	if (subpageBtn instanceof HTMLElement) {
		return { element: subpageBtn, state: 'subpage' }
	}
	return null
}

function measureActiveNavButton(): LensMeasurement | null {
	const found = findActiveNavTarget()
	if (!found) return null
	const rect = measureButtonRelativeToHost(found.element)
	if (!rect) return null
	return {
		...rect,
		element: found.element,
		state: found.state,
	}
}

function applyLensStyles(isAnimating: boolean) {
	const el = lensEl.value
	if (!el || !hostEl) return

	if (!visible) {
		if (appliedOpacity !== '0') {
			el.style.opacity = '0'
			appliedOpacity = '0'
		}
		if (appliedWillChange !== 'auto') {
			el.style.willChange = 'auto'
			appliedWillChange = 'auto'
		}
		delete hostEl.dataset.lgNavLens
		return
	}

	if (hostEl.dataset.lgNavLens !== 'active') {
		hostEl.dataset.lgNavLens = 'active'
	}
	if (appliedState !== lensState) {
		el.dataset.state = lensState
		appliedState = lensState
	}
	if (appliedOpacity !== '1') {
		el.style.opacity = '1'
		appliedOpacity = '1'
	}
	if (appliedWidth !== currentWidth) {
		el.style.width = `${currentWidth}px`
		appliedWidth = currentWidth
	}
	if (appliedHeight !== currentHeight) {
		el.style.height = `${currentHeight}px`
		appliedHeight = currentHeight
	}
	const desiredWillChange = isAnimating ? 'transform' : 'auto'
	if (appliedWillChange !== desiredWillChange) {
		el.style.willChange = desiredWillChange
		appliedWillChange = desiredWillChange
	}

	el.style.transform = `translate3d(${currentX.toFixed(2)}px, ${spring.position.toFixed(2)}px, 0) scale(${scaleX.toFixed(4)}, ${scaleY.toFixed(4)})`
}

function stopAnimation() {
	if (rafId) {
		window.cancelAnimationFrame(rafId)
		rafId = 0
	}
	lastFrameTime = 0
}

function tickFrame(timestamp: number) {
	rafId = 0
	if (!visible || reducedMotionQuery?.matches) {
		spring = { position: targetY, velocity: 0 }
		scaleX = 1
		scaleY = 1
		applyLensStyles(false)
		return
	}

	const rawDt = lastFrameTime ? (timestamp - lastFrameTime) / 1000 : 1 / 60
	const dt = Math.min(Math.max(rawDt, 1 / 240), 1 / 30)
	lastFrameTime = timestamp
	spring = stepSpring(spring, targetY, dt, LIQUID_LENS_SPRING)

	const settled = Math.abs(spring.position - targetY) < 0.15 && Math.abs(spring.velocity) < 0.5
	if (settled) {
		spring = { position: targetY, velocity: 0 }
		scaleX = 1
		scaleY = 1
		lastFrameTime = 0
		applyLensStyles(false)
		return
	}

	const stretch = computeViscousStretch(spring.velocity)
	scaleX = stretch.scaleX
	scaleY = stretch.scaleY
	applyLensStyles(true)
	rafId = window.requestAnimationFrame(tickFrame)
}

function applyMeasurement(measurement: LensMeasurement, animate: boolean) {
	visible = true
	currentX = measurement.left
	currentWidth = measurement.width
	currentHeight = measurement.height
	targetY = measurement.top
	lensState = measurement.state

	if (!initialized || !animate) {
		initialized = true
		spring = { position: targetY, velocity: 0 }
		scaleX = 1
		scaleY = 1
		stopAnimation()
		applyLensStyles(false)
		return
	}

	if (Math.abs(spring.position - targetY) >= 0.15 || Math.abs(spring.velocity) >= 0.5) {
		if (!rafId) {
			lastFrameTime = 0
			applyLensStyles(true)
			rafId = window.requestAnimationFrame(tickFrame)
		}
	} else {
		applyLensStyles(false)
	}
}

function syncTarget(animate: boolean) {
	if (isDisposed || reducedMotionQuery?.matches) {
		visible = false
		initialized = false
		stopAnimation()
		applyLensStyles(false)
		return
	}

	const measurement = measureActiveNavButton()
	if (!measurement) {
		visible = false
		stopAnimation()
		applyLensStyles(false)
		return
	}

	applyMeasurement(measurement, animate)
}

function scheduleSync(animate: boolean) {
	if (isDisposed) return
	pendingSyncAnimate = pendingSyncAnimate || animate
	if (syncRafId) return
	syncRafId = window.requestAnimationFrame(() => {
		syncRafId = 0
		const shouldAnimate = pendingSyncAnimate
		pendingSyncAnimate = false
		syncTarget(shouldAnimate)
	})
}

function onHostClickCapture(event: MouseEvent) {
	if (isDisposed || !hostEl || reducedMotionQuery?.matches) return
	const target = event.target
	if (!(target instanceof Element)) return

	const linkBtn = target.closest('a.nav-button[href]:not(.disabled)')
	if (!(linkBtn instanceof HTMLElement) || !hostEl.contains(linkBtn)) {
		return
	}

	const rect = measureButtonRelativeToHost(linkBtn)
	if (!rect) return

	optimisticTarget = linkBtn
	optimisticIntentAt = performance.now()
	applyMeasurement({ ...rect, element: linkBtn, state: 'active' }, true)
}

function onReducedMotionChange() {
	optimisticTarget = null
	syncTarget(false)
}

function hasNavButtonMutation(records: MutationRecord[]): boolean {
	for (const record of records) {
		for (const nodes of [record.addedNodes, record.removedNodes]) {
			for (const node of nodes) {
				if (
					node instanceof HTMLElement &&
					node !== lensEl.value &&
					(node.matches('.nav-button') || node.querySelector('.nav-button') !== null)
				) {
					return true
				}
			}
		}
	}
	return false
}

onMounted(async () => {
	await nextTick()
	if (isDisposed) return
	hostEl = lensEl.value?.parentElement ?? null
	if (!hostEl) return

	syncTarget(false)
	hostEl.addEventListener('click', onHostClickCapture, { capture: true, passive: true })
	reducedMotionQuery?.addEventListener('change', onReducedMotionChange)

	mutationObserver = new MutationObserver((records) => {
		if (!hasNavButtonMutation(records)) return
		geometryCache = new WeakMap()
		scheduleSync(false)
	})
	mutationObserver.observe(hostEl, {
		subtree: true,
		childList: true,
	})

	resizeObserver = new ResizeObserver(() => {
		geometryCache = new WeakMap()
		scheduleSync(false)
	})
	resizeObserver.observe(hostEl)
})

watch(
	() => route.fullPath,
	async () => {
		await nextTick()
		if (isDisposed) return

		const found = findActiveNavTarget()
		const recentOptimistic =
			optimisticTarget !== null && performance.now() - optimisticIntentAt < 400
		if (
			recentOptimistic &&
			found &&
			found.element === optimisticTarget &&
			found.state === 'active'
		) {
			return
		}

		optimisticTarget = null
		scheduleSync(true)
	},
)

onScopeDispose(() => {
	isDisposed = true
	stopAnimation()
	if (syncRafId) {
		window.cancelAnimationFrame(syncRafId)
		syncRafId = 0
	}
	reducedMotionQuery?.removeEventListener('change', onReducedMotionChange)
	mutationObserver?.disconnect()
	resizeObserver?.disconnect()
	if (hostEl) {
		hostEl.removeEventListener('click', onHostClickCapture, { capture: true })
		delete hostEl.dataset.lgNavLens
		hostEl = null
	}
})
</script>

<template>
	<div ref="lensEl" class="lg-nav-lens" aria-hidden="true" />
</template>
