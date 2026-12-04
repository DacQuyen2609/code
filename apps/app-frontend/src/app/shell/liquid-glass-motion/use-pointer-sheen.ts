import { onScopeDispose, type Ref, watch } from 'vue'

const INTERACTIVE_GLASS_SELECTOR = [
	'[data-button]',
	'.btn',
	'.nav-button',
	'nav.rounded-full.bg-bg-raised > a.button-animation',
	'nav.rounded-full.bg-bg-raised > div.button-animation',
	'.filter-pills__chips > button',
	'.preview-radio',
	'[data-library-instance-card]',
	'.skin-button',
	'.project-card-container > div.border-surface-4.bg-surface-3.rounded-2xl',
	'.app-viewport .clickable-card.rounded-\\[20px\\]',
	'.app-sidebar button.rounded-xl.border-button-border.bg-button-bg',
	'.app-sidebar a.group',
	".app-viewport a[href='https://modrinth.com/hosting'].flex.items-center.gap-1",
].join(', ')

function resolveGlassCandidate(target: Element): HTMLElement | null {
	const direct = target.closest(INTERACTIVE_GLASS_SELECTOR)
	if (direct instanceof HTMLElement) {
		if (
			!direct.matches('.app-sidebar a.group') ||
			direct.querySelector(':scope > article > img.aspect-video') !== null
		) {
			return direct
		}
	}

	const smartCard = target.closest('.smart-clickable')
	if (!(smartCard instanceof HTMLElement)) {
		return null
	}

	return smartCard.querySelector<HTMLElement>(
		':scope > .project-card-container > div.border-surface-4.bg-surface-3.rounded-2xl, :scope > .smart-clickable__contents > .clickable-card.rounded-\\[20px\\], :scope > .clickable-card.rounded-\\[20px\\]',
	)
}

const DISABLED_GLASS_SELECTOR =
	':disabled, [aria-disabled="true"], .disabled, .skin-button--disabled'

function clampPercent(value: number): string {
	return `${Math.min(100, Math.max(0, value)).toFixed(1)}%`
}

/**
 * Tracks pointer position on interactive glass surfaces with delegated
 * enter/leave tracking and rAF-throttled coordinates to drive `--mx` / `--my`
 * radial specular sheen without per-frame layout reads.
 */
export function useLiquidGlassPointerSheen(enabled: Ref<boolean>): void {
	if (typeof window === 'undefined' || typeof document === 'undefined') {
		return
	}

	const reducedMotionQuery = window.matchMedia('(prefers-reduced-motion: reduce)')
	let activeElement: HTMLElement | null = null
	let activeRect: DOMRect | null = null
	let lastMx = ''
	let lastMy = ''
	let lastPointerTarget: Element | null = null
	let rafId = 0
	let pendingX = 0
	let pendingY = 0
	let listenersAttached = false

	function clearActiveElement() {
		if (rafId) {
			window.cancelAnimationFrame(rafId)
			rafId = 0
		}
		activeRect = null
		lastMx = ''
		lastMy = ''
		lastPointerTarget = null
		if (!activeElement) return
		delete activeElement.dataset.lgHover
		activeElement.style.removeProperty('--mx')
		activeElement.style.removeProperty('--my')
		activeElement = null
	}

	function flushPointerFrame() {
		rafId = 0
		if (
			!enabled.value ||
			reducedMotionQuery.matches ||
			!activeElement ||
			!activeElement.isConnected
		) {
			clearActiveElement()
			return
		}

		const rect = activeRect ?? activeElement.getBoundingClientRect()
		if (rect.width <= 0 || rect.height <= 0) {
			clearActiveElement()
			return
		}

		activeRect = rect
		const mx = clampPercent(((pendingX - rect.left) / rect.width) * 100)
		const my = clampPercent(((pendingY - rect.top) / rect.height) * 100)

		if (mx !== lastMx) {
			lastMx = mx
			activeElement.style.setProperty('--mx', mx)
		}
		if (my !== lastMy) {
			lastMy = my
			activeElement.style.setProperty('--my', my)
		}
	}

	function onPointerOver(event: PointerEvent) {
		if (!enabled.value || reducedMotionQuery.matches || !(event.target instanceof Element)) {
			return
		}
		if (event.target === lastPointerTarget) {
			return
		}

		const candidate = resolveGlassCandidate(event.target)
		if (!candidate || candidate.matches(DISABLED_GLASS_SELECTOR)) {
			clearActiveElement()
			lastPointerTarget = event.target
			return
		}

		if (candidate !== activeElement) {
			clearActiveElement()
			const rect = candidate.getBoundingClientRect()
			if (rect.width <= 0 || rect.height <= 0) {
				lastPointerTarget = event.target
				return
			}
			activeRect = rect
			activeElement = candidate
			candidate.dataset.lgHover = 'true'
		}

		lastPointerTarget = event.target
		pendingX = event.clientX
		pendingY = event.clientY
		if (!rafId) {
			rafId = window.requestAnimationFrame(flushPointerFrame)
		}
	}

	function onPointerOut(event: PointerEvent) {
		if (!activeElement) return
		if (event.relatedTarget instanceof Node && activeElement.contains(event.relatedTarget)) {
			return
		}
		clearActiveElement()
	}

	function onPointerMove(event: PointerEvent) {
		if (!activeElement) return
		pendingX = event.clientX
		pendingY = event.clientY
		if (!rafId) {
			rafId = window.requestAnimationFrame(flushPointerFrame)
		}
	}

	function onScrollOrResize() {
		if (!activeElement) return
		activeRect = null
	}

	function onPointerReset() {
		clearActiveElement()
	}

	function detachListeners() {
		if (!listenersAttached) return
		document.removeEventListener('pointerover', onPointerOver)
		document.removeEventListener('pointerout', onPointerOut)
		document.removeEventListener('pointermove', onPointerMove)
		document.removeEventListener('pointerleave', onPointerReset)
		document.removeEventListener('scroll', onScrollOrResize, { capture: true })
		window.removeEventListener('resize', onScrollOrResize)
		window.removeEventListener('blur', onPointerReset)
		listenersAttached = false
	}

	function syncListeners() {
		const shouldAttach = enabled.value && !reducedMotionQuery.matches
		if (shouldAttach === listenersAttached) return

		if (shouldAttach) {
			document.addEventListener('pointerover', onPointerOver, { passive: true })
			document.addEventListener('pointerout', onPointerOut, { passive: true })
			document.addEventListener('pointermove', onPointerMove, { passive: true })
			document.addEventListener('pointerleave', onPointerReset, { passive: true })
			document.addEventListener('scroll', onScrollOrResize, { capture: true, passive: true })
			window.addEventListener('resize', onScrollOrResize, { passive: true })
			window.addEventListener('blur', onPointerReset)
			listenersAttached = true
		} else {
			detachListeners()
			onPointerReset()
		}
	}

	const stopWatch = watch(enabled, syncListeners, { immediate: true })
	reducedMotionQuery.addEventListener('change', syncListeners)

	onScopeDispose(() => {
		stopWatch()
		reducedMotionQuery.removeEventListener('change', syncListeners)
		detachListeners()
		onPointerReset()
	})
}
