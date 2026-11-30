<script setup lang="ts">
import { nextTick, onMounted, onScopeDispose, ref, watch } from 'vue'
import { useRoute } from 'vue-router'

import { computeViscousStretch, LIQUID_LENS_SPRING, type SpringState, stepSpring } from './spring'

interface LensMeasurement {
	left: number
	top: number
	width: number
	height: number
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
let lastFrameTime = 0
let initialized = false
let isDisposed = false

let currentX = 0
let currentWidth = 48
let currentHeight = 48
let targetY = 0
let spring: SpringState = { position: 0, velocity: 0 }
let lensState: 'active' | 'subpage' = 'active'
let scaleX = 1
let scaleY = 1
let visible = false

function measureActiveNavButton(): LensMeasurement | null {
	if (!hostEl) return null
	const activeBtn = hostEl.querySelector('.nav-button.router-link-active')
	const subpageBtn = activeBtn ? null : hostEl.querySelector('.nav-button.subpage-active')
	const target = activeBtn ?? subpageBtn
	if (!(target instanceof HTMLElement)) {
		return null
	}

	const hostRect = hostEl.getBoundingClientRect()
	const targetRect = target.getBoundingClientRect()
	const width = target.offsetWidth || targetRect.width
	const height = target.offsetHeight || targetRect.height
	if (width <= 0 || height <= 0) {
		return null
	}

	// Center on unscaled geometry so button `:active` press scale never shifts lens size/target.
	const left =
		targetRect.left + targetRect.width / 2 - width / 2 - hostRect.left + hostEl.scrollLeft
	const top = targetRect.top + targetRect.height / 2 - height / 2 - hostRect.top + hostEl.scrollTop

	return {
		left,
		top,
		width,
		height,
		state: activeBtn ? 'active' : 'subpage',
	}
}

function applyLensStyles() {
	const el = lensEl.value
	if (!el || !hostEl) return

	if (!visible) {
		el.style.opacity = '0'
		delete hostEl.dataset.lgNavLens
		return
	}

	hostEl.dataset.lgNavLens = 'active'
	el.dataset.state = lensState
	el.style.opacity = '1'
	el.style.width = `${currentWidth}px`
	el.style.height = `${currentHeight}px`
	el.style.transform = `translate3d(${currentX}px, ${spring.position}px, 0) scale(${scaleX.toFixed(4)}, ${scaleY.toFixed(4)})`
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
		applyLensStyles()
		return
	}

	const dt = lastFrameTime ? (timestamp - lastFrameTime) / 1000 : 1 / 60
	lastFrameTime = timestamp
	spring = stepSpring(spring, targetY, dt, LIQUID_LENS_SPRING)

	const settled = Math.abs(spring.position - targetY) < 0.15 && Math.abs(spring.velocity) < 0.5
	if (settled) {
		spring = { position: targetY, velocity: 0 }
		scaleX = 1
		scaleY = 1
		lastFrameTime = 0
		applyLensStyles()
		return
	}

	const stretch = computeViscousStretch(spring.velocity)
	scaleX = stretch.scaleX
	scaleY = stretch.scaleY
	applyLensStyles()
	rafId = window.requestAnimationFrame(tickFrame)
}

function syncTarget(animate: boolean) {
	if (isDisposed || reducedMotionQuery?.matches) {
		visible = false
		initialized = false
		stopAnimation()
		applyLensStyles()
		return
	}

	const measurement = measureActiveNavButton()
	if (!measurement) {
		visible = false
		stopAnimation()
		applyLensStyles()
		return
	}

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
		applyLensStyles()
		return
	}

	if (!rafId && Math.abs(spring.position - targetY) >= 0.15) {
		lastFrameTime = 0
		rafId = window.requestAnimationFrame(tickFrame)
	} else {
		applyLensStyles()
	}
}

function onReducedMotionChange() {
	syncTarget(false)
}

onMounted(async () => {
	await nextTick()
	if (isDisposed) return
	hostEl = lensEl.value?.parentElement ?? null
	if (!hostEl) return

	syncTarget(false)
	reducedMotionQuery?.addEventListener('change', onReducedMotionChange)

	mutationObserver = new MutationObserver(() => syncTarget(true))
	mutationObserver.observe(hostEl, {
		subtree: true,
		childList: true,
		attributes: true,
		attributeFilter: ['class'],
	})

	resizeObserver = new ResizeObserver(() => syncTarget(false))
	resizeObserver.observe(hostEl)
})

watch(
	() => route.fullPath,
	async () => {
		await nextTick()
		if (isDisposed) return
		syncTarget(true)
	},
)

onScopeDispose(() => {
	isDisposed = true
	stopAnimation()
	reducedMotionQuery?.removeEventListener('change', onReducedMotionChange)
	mutationObserver?.disconnect()
	resizeObserver?.disconnect()
	if (hostEl) {
		delete hostEl.dataset.lgNavLens
		hostEl = null
	}
})
</script>

<template>
	<div ref="lensEl" class="lg-nav-lens" aria-hidden="true" />
</template>
