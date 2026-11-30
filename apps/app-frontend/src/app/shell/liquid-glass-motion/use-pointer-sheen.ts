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
	'.app-sidebar a.group:has(> article > img.aspect-video)',
	".app-viewport a[href='https://modrinth.com/hosting'].flex.items-center.gap-1",
].join(', ')

function resolveGlassCandidate(target: Element): HTMLElement | null {
	const direct = target.closest(INTERACTIVE_GLASS_SELECTOR)
	if (direct instanceof HTMLElement) {
		return direct
	}

	const smartCard = target.closest('.smart-clickable')
	if (!(smartCard instanceof HTMLElement)) {
		return null
	}

	return smartCard.querySelector<HTMLElement>(
		':scope > .project-card-container > div.border-surface-4.bg-surface-3.rounded-2xl, :scope > .clickable-card.rounded-\\[20px\\]',
	)
}

const DISABLED_GLASS_SELECTOR =
	':disabled, [aria-disabled="true"], .disabled, .skin-button--disabled'

function clampPercent(value: number): string {
	return `${Math.min(100, Math.max(0, value)).toFixed(1)}%`
}

/**
 * Tracks pointer position on interactive glass surfaces with a single passive
 * rAF-throttled delegated listener to drive `--mx` / `--my` radial specular sheen.
 */
export function useLiquidGlassPointerSheen(enabled: Ref<boolean>): void {
	if (typeof window === 'undefined' || typeof document === 'undefined') {
		return
	}

	const reducedMotionQuery = window.matchMedia('(prefers-reduced-motion: reduce)')
	let activeElement: HTMLElement | null = null
	let activeRect: DOMRect | null = null
	let rafId = 0
	let pendingTarget: EventTarget | null = null
	let pendingX = 0
	let pendingY = 0
	let listenersAttached = false

	function clearActiveElement() {
		activeRect = null
		if (!activeElement) return
		delete activeElement.dataset.lgHover
		activeElement.style.removeProperty('--mx')
		activeElement.style.removeProperty('--my')
		activeElement = null
	}

	function flushPointerFrame() {
		rafId = 0
		if (!enabled.value || reducedMotionQuery.matches || !(pendingTarget instanceof Element)) {
			clearActiveElement()
			return
		}

		const candidate = resolveGlassCandidate(pendingTarget)
		if (!candidate || candidate.matches(DISABLED_GLASS_SELECTOR)) {
			clearActiveElement()
			return
		}

		if (activeElement && activeElement !== candidate) {
			clearActiveElement()
		}

		const rect =
			candidate === activeElement && activeRect ? activeRect : candidate.getBoundingClientRect()
		if (rect.width <= 0 || rect.height <= 0) {
			clearActiveElement()
			return
		}

		activeRect = rect
		const mx = clampPercent(((pendingX - rect.left) / rect.width) * 100)
		const my = clampPercent(((pendingY - rect.top) / rect.height) * 100)

		activeElement = candidate
		candidate.dataset.lgHover = 'true'
		candidate.style.setProperty('--mx', mx)
		candidate.style.setProperty('--my', my)
	}

	function onPointerMove(event: PointerEvent) {
		pendingTarget = event.target
		pendingX = event.clientX
		pendingY = event.clientY
		if (!rafId) {
			rafId = window.requestAnimationFrame(flushPointerFrame)
		}
	}

	function onScrollOrResize() {
		if (!activeElement && !rafId && !activeRect) return
		onPointerReset()
	}

	function onPointerReset() {
		if (rafId) {
			window.cancelAnimationFrame(rafId)
			rafId = 0
		}
		pendingTarget = null
		clearActiveElement()
	}

	function syncListeners() {
		const shouldAttach = enabled.value && !reducedMotionQuery.matches
		if (shouldAttach === listenersAttached) return

		if (shouldAttach) {
			document.addEventListener('pointermove', onPointerMove, { passive: true })
			document.addEventListener('pointerleave', onPointerReset, { passive: true })
			document.addEventListener('scroll', onScrollOrResize, { capture: true, passive: true })
			window.addEventListener('resize', onScrollOrResize, { passive: true })
			window.addEventListener('blur', onPointerReset)
			listenersAttached = true
		} else {
			document.removeEventListener('pointermove', onPointerMove)
			document.removeEventListener('pointerleave', onPointerReset)
			document.removeEventListener('scroll', onScrollOrResize, { capture: true })
			window.removeEventListener('resize', onScrollOrResize)
			window.removeEventListener('blur', onPointerReset)
			listenersAttached = false
			onPointerReset()
		}
	}

	const stopWatch = watch(enabled, syncListeners, { immediate: true })
	reducedMotionQuery.addEventListener('change', syncListeners)

	onScopeDispose(() => {
		stopWatch()
		reducedMotionQuery.removeEventListener('change', syncListeners)
		if (listenersAttached) {
			document.removeEventListener('pointermove', onPointerMove)
			document.removeEventListener('pointerleave', onPointerReset)
			document.removeEventListener('scroll', onScrollOrResize, { capture: true })
			window.removeEventListener('resize', onScrollOrResize)
			window.removeEventListener('blur', onPointerReset)
			listenersAttached = false
		}
		onPointerReset()
	})
}
