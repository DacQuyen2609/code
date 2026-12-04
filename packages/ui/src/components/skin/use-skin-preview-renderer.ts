import * as THREE from 'three'
import {
	type ComputedRef,
	onActivated,
	onDeactivated,
	onMounted,
	onUnmounted,
	type Ref,
	watch,
} from 'vue'

import type { SkinPreviewTuple } from '#ui/composables/skin-rendering'

import { createRadialSpotlightShader } from './skin-preview-shader'

const MIN_PIXEL_RATIO = 1
const MAX_PIXEL_RATIO = 1.5
// Slightly below 33.33ms so 60Hz/120Hz vsync jitter stays at ~30fps without skipping to 20fps
const PASSIVE_IDLE_INTERVAL_MS = 30

type MaybeReadonlyRef<T> = Ref<T> | ComputedRef<T>

function getOwnerWindow(element: HTMLElement) {
	return element.ownerDocument.defaultView ?? window
}

export function useSkinPreviewRenderer({
	canvasElement,
	scene,
	cameraConfig,
	modelGroupRotation,
	modelGroupPosition,
	modelGroupScale,
	modelOffset,
	spotlightPosition,
	spotlightScale,
	onBeforeRender,
	isInteractive,
	hasActiveAnimation,
	isPassiveIdleOnly,
	onPause,
	onResume,
	invalidate,
}: {
	canvasElement: MaybeReadonlyRef<HTMLCanvasElement | null>
	scene: MaybeReadonlyRef<THREE.Object3D | null>
	cameraConfig: MaybeReadonlyRef<{
		fov: number
		position: SkinPreviewTuple
		target: SkinPreviewTuple
	}>
	modelGroupRotation: MaybeReadonlyRef<SkinPreviewTuple>
	modelGroupPosition: MaybeReadonlyRef<SkinPreviewTuple>
	modelGroupScale: MaybeReadonlyRef<SkinPreviewTuple>
	modelOffset: MaybeReadonlyRef<SkinPreviewTuple>
	spotlightPosition: MaybeReadonlyRef<SkinPreviewTuple>
	spotlightScale: MaybeReadonlyRef<SkinPreviewTuple>
	onBeforeRender: () => void
	isInteractive?: MaybeReadonlyRef<boolean>
	hasActiveAnimation?: () => boolean
	isPassiveIdleOnly?: () => boolean
	onPause?: () => void
	onResume?: () => void
	invalidate?: MaybeReadonlyRef<unknown>
}) {
	const root = new THREE.Scene()
	const camera = new THREE.PerspectiveCamera()
	const modelGroup = new THREE.Group()
	const modelOffsetGroup = new THREE.Group()
	const spotlight = new THREE.Mesh(
		new THREE.CircleGeometry(1, 128),
		new THREE.ShaderMaterial(createRadialSpotlightShader()),
	)
	const directionalLight = new THREE.DirectionalLight(0xffffff, 1.2)
	const drawingBufferSize = new THREE.Vector2()

	spotlight.rotation.x = -Math.PI / 2
	directionalLight.position.set(-3, 4, -2)
	modelGroup.add(modelOffsetGroup)
	root.add(modelGroup, spotlight, camera, new THREE.AmbientLight(0xffffff, 2), directionalLight)

	let renderer: THREE.WebGLRenderer | null = null
	let resizeObserver: ResizeObserver | undefined
	let intersectionObserver: IntersectionObserver | undefined
	let mountedModel: THREE.Object3D | null = null
	let canvasSize = { width: 0, height: 0 }
	let ownerDocument: Document | null = typeof document === 'undefined' ? null : document
	let frameWindow: Window | null = null
	let frameHandle: number | null = null
	let reducedMotionQuery: MediaQueryList | null =
		typeof window !== 'undefined' && typeof window.matchMedia === 'function'
			? window.matchMedia('(prefers-reduced-motion: reduce)')
			: null

	let isActivated = true
	let isDocumentVisible = ownerDocument ? ownerDocument.visibilityState !== 'hidden' : true
	let isCanvasVisible = true
	let wasPaused = false
	let dirty = true
	let lastRenderedAt = -Infinity
	let lastCameraFov: number | undefined
	let lastCameraAspect: number | undefined

	function isPausedState() {
		return !isActivated || !isDocumentVisible || !isCanvasVisible
	}

	function cancelScheduledFrame() {
		if (frameHandle !== null) {
			frameWindow?.cancelAnimationFrame(frameHandle)
			frameHandle = null
		}
	}

	function syncDrawingBuffer(activeRenderer: THREE.WebGLRenderer, canvas: HTMLCanvasElement) {
		const pixelRatio = THREE.MathUtils.clamp(
			getOwnerWindow(canvas).devicePixelRatio,
			MIN_PIXEL_RATIO,
			MAX_PIXEL_RATIO,
		)
		if (pixelRatio !== activeRenderer.getPixelRatio()) {
			activeRenderer.setPixelRatio(pixelRatio)
		}

		const { x: width, y: height } = activeRenderer.getSize(drawingBufferSize)
		if (width !== canvasSize.width || height !== canvasSize.height) {
			activeRenderer.setSize(canvasSize.width, canvasSize.height, false)
			camera.aspect = canvasSize.width / canvasSize.height
		}
	}

	function syncSceneGraph() {
		const model = scene.value
		if (model !== mountedModel) {
			if (mountedModel) modelOffsetGroup.remove(mountedModel)
			if (model) modelOffsetGroup.add(model)
			mountedModel = model
		}

		modelGroup.rotation.set(...modelGroupRotation.value)
		modelGroup.position.set(...modelGroupPosition.value)
		modelGroup.scale.set(...modelGroupScale.value)
		modelOffsetGroup.position.set(...modelOffset.value)
		spotlight.position.set(...spotlightPosition.value)
		spotlight.scale.set(...spotlightScale.value)

		const { fov, position, target } = cameraConfig.value
		camera.fov = fov
		camera.position.set(...position)
		camera.lookAt(...target)

		if (fov !== lastCameraFov || camera.aspect !== lastCameraAspect) {
			camera.updateProjectionMatrix()
			lastCameraFov = fov
			lastCameraAspect = camera.aspect
		}
	}

	function renderFrame() {
		const canvas = canvasElement.value
		if (!renderer || !canvas || canvasSize.width === 0 || canvasSize.height === 0) return false

		syncDrawingBuffer(renderer, canvas)
		syncSceneGraph()
		renderer.render(root, camera)
		return true
	}

	function scheduleFrame() {
		if (frameHandle !== null || isPausedState() || !renderer) return

		const canvas = canvasElement.value
		if (!canvas) return

		frameWindow = getOwnerWindow(canvas)
		frameHandle = frameWindow.requestAnimationFrame((timestamp) => {
			frameHandle = null
			if (isPausedState() || !renderer || !canvasElement.value) return

			const activeAnim = hasActiveAnimation ? hasActiveAnimation() : true
			const passiveIdleOnly =
				activeAnim && !isInteractive?.value && (isPassiveIdleOnly ? isPassiveIdleOnly() : false)
			const shouldFreezeForReducedMotion = Boolean(reducedMotionQuery?.matches && passiveIdleOnly)

			if (!dirty && (!activeAnim || shouldFreezeForReducedMotion)) {
				return
			}

			if (!dirty && passiveIdleOnly && timestamp - lastRenderedAt < PASSIVE_IDLE_INTERVAL_MS) {
				scheduleFrame()
				return
			}

			onBeforeRender()
			if (renderFrame()) {
				dirty = false
				lastRenderedAt = timestamp
			}

			if (dirty || isInteractive?.value || (activeAnim && !shouldFreezeForReducedMotion)) {
				scheduleFrame()
			}
		})
	}

	function requestRender() {
		dirty = true
		if (frameHandle === null && !isPausedState() && renderer && canvasElement.value) {
			scheduleFrame()
		}
	}

	function syncPauseState() {
		const paused = isPausedState()

		if (paused) {
			cancelScheduledFrame()
			if (!wasPaused) {
				wasPaused = true
				onPause?.()
			}
			return
		}

		if (wasPaused) {
			wasPaused = false
			onResume?.()
			requestRender()
		}
	}

	function handleVisibilityChange() {
		if (!ownerDocument) return
		isDocumentVisible = ownerDocument.visibilityState !== 'hidden'
		syncPauseState()
	}

	function handleReducedMotionChange() {
		requestRender()
	}

	watch(
		[
			scene,
			cameraConfig,
			modelGroupRotation,
			modelGroupPosition,
			modelGroupScale,
			modelOffset,
			spotlightPosition,
			spotlightScale,
			() => isInteractive?.value,
			() => invalidate?.value,
		],
		() => {
			requestRender()
		},
		{ deep: false },
	)

	onActivated(() => {
		isActivated = true
		syncPauseState()
	})

	onDeactivated(() => {
		isActivated = false
		syncPauseState()
	})

	onMounted(() => {
		const canvas = canvasElement.value
		if (!canvas) return

		const win = getOwnerWindow(canvas)
		ownerDocument = canvas.ownerDocument
		isDocumentVisible = ownerDocument.visibilityState !== 'hidden'
		ownerDocument.addEventListener('visibilitychange', handleVisibilityChange)

		reducedMotionQuery =
			typeof win.matchMedia === 'function'
				? win.matchMedia('(prefers-reduced-motion: reduce)')
				: null
		reducedMotionQuery?.addEventListener?.('change', handleReducedMotionChange)

		renderer = new THREE.WebGLRenderer({ canvas, alpha: true, antialias: true })
		renderer.outputColorSpace = THREE.SRGBColorSpace
		renderer.toneMapping = THREE.NoToneMapping
		renderer.toneMappingExposure = 10

		resizeObserver = new ResizeObserver(([entry]) => {
			if (!entry) return
			canvasSize = { width: entry.contentRect.width, height: entry.contentRect.height }
			if (!isPausedState()) {
				renderFrame()
				requestRender()
			} else {
				dirty = true
			}
		})
		resizeObserver.observe(canvas)

		if ('IntersectionObserver' in win) {
			intersectionObserver = new win.IntersectionObserver((entries) => {
				const entry = entries[entries.length - 1]
				if (!entry) return
				isCanvasVisible = entry.isIntersecting || entry.intersectionRatio > 0
				syncPauseState()
			})
			intersectionObserver.observe(canvas)
		}

		syncPauseState()
		requestRender()
	})

	onUnmounted(() => {
		cancelScheduledFrame()
		resizeObserver?.disconnect()
		intersectionObserver?.disconnect()
		ownerDocument?.removeEventListener('visibilitychange', handleVisibilityChange)
		reducedMotionQuery?.removeEventListener?.('change', handleReducedMotionChange)

		if (mountedModel) modelOffsetGroup.remove(mountedModel)
		mountedModel = null
		spotlight.geometry.dispose()
		spotlight.material.dispose()

		renderer?.dispose()
		renderer?.forceContextLoss()
		renderer = null
	})
}
