<script setup lang="ts">
import { getCurrentWindow } from '@tauri-apps/api/window'
import { computed, onBeforeUnmount, onMounted, ref, watch, watchEffect } from 'vue'

import { useLivelyWallpaper } from '@/composables/use-lively-wallpaper.ts'

const wallpaper = useLivelyWallpaper()
const videoEl = ref<HTMLVideoElement | null>(null)
const isWindowPaused = ref(false)

let unlistenResized: (() => void) | null = null
let unlistenFocus: (() => void) | null = null
let removeGestureListeners: (() => void) | null = null
let transcodeWatchdogTimer: ReturnType<typeof setTimeout> | null = null
let isDisposed = false
let playbackSyncGeneration = 0
let loadedVideoUrl: string | null = null

watchEffect(() => {
	if (typeof document !== 'undefined') {
		document.documentElement.dataset.hasWallpaper = wallpaper.hasWallpaper ? 'true' : 'false'
		document.documentElement.dataset.wallpaperKind =
			wallpaper.hasWallpaper && wallpaper.active.kind ? wallpaper.active.kind : 'none'
	}
})

const effectiveMuted = computed(() => wallpaper.active.muted || wallpaper.active.volume <= 0)

const mediaStyle = computed(() => {
	const brightnessPct = Math.max(10, Math.min(150, wallpaper.active.brightness))
	const blur = Math.max(0, Math.min(30, wallpaper.active.blur))
	const style: Record<string, string> = {}

	if (brightnessPct !== 100 || blur > 0) {
		style.filter = `brightness(${brightnessPct / 100}) blur(${blur}px)`
	}
	if (blur > 0) {
		style.transform = `scale(${(1 + blur * 0.0045).toFixed(4)})`
	}

	return style
})

function clearGestureUnlock(): void {
	if (removeGestureListeners) {
		removeGestureListeners()
		removeGestureListeners = null
	}
}

function isPlaybackStale(generation: number, video: HTMLVideoElement): boolean {
	return (
		isDisposed ||
		generation !== playbackSyncGeneration ||
		videoEl.value !== video ||
		wallpaper.active.kind !== 'video' ||
		isWindowPaused.value
	)
}

function registerGestureAudioUnlock(video: HTMLVideoElement): void {
	clearGestureUnlock()

	const unlock = () => {
		clearGestureUnlock()
		if (isDisposed || videoEl.value !== video || wallpaper.active.kind !== 'video') return
		video.volume = Math.max(0, Math.min(1, wallpaper.active.volume / 100))
		video.muted = effectiveMuted.value
		if (!isWindowPaused.value && video.paused) {
			void video.play().catch(() => undefined)
		}
	}

	window.addEventListener('pointerdown', unlock, { once: true, passive: true })
	window.addEventListener('keydown', unlock, { once: true, passive: true })

	removeGestureListeners = () => {
		window.removeEventListener('pointerdown', unlock)
		window.removeEventListener('keydown', unlock)
	}
}

function clearTranscodeWatchdog(): void {
	if (transcodeWatchdogTimer !== null) {
		clearTimeout(transcodeWatchdogTimer)
		transcodeWatchdogTimer = null
	}
}

function triggerAutoTranscode(filePath: string | null, force = false): boolean {
	if (isDisposed || !filePath || wallpaper.active.kind !== 'video') {
		return false
	}
	if (!wallpaper.activeAssetUrl?.startsWith('http://127.0.0.1:')) {
		return false
	}
	if (!force && !wallpaper.needsTranscode(filePath)) {
		return false
	}
	const fileName = wallpaper.active.fileName
	void wallpaper.ensurePlayableVideo(filePath, fileName, { force }).then((asset) => {
		if (!asset && !isDisposed && wallpaper.active.filePath === filePath && !wallpaper.mediaError) {
			wallpaper.setMediaError('codec')
		}
	})
	return true
}

function scheduleTranscodeWatchdog(filePath: string | null, assetUrl: string | null): void {
	clearTranscodeWatchdog()
	if (
		isDisposed ||
		!filePath ||
		!assetUrl ||
		!assetUrl.startsWith('http://127.0.0.1:') ||
		wallpaper.active.kind !== 'video' ||
		!wallpaper.needsTranscode(filePath)
	) {
		return
	}

	transcodeWatchdogTimer = setTimeout(() => {
		transcodeWatchdogTimer = null
		if (
			isDisposed ||
			wallpaper.active.kind !== 'video' ||
			wallpaper.active.filePath !== filePath ||
			wallpaper.activeAssetUrl !== assetUrl
		) {
			return
		}
		const video = videoEl.value
		if (
			!video ||
			video.videoWidth === 0 ||
			video.videoHeight === 0 ||
			(video.error && (video.error.code === 3 || video.error.code === 4))
		) {
			triggerAutoTranscode(filePath, false)
		}
	}, 1500)
}

function handleVideoMetadata(event: Event): void {
	const target = event.target as HTMLVideoElement | null
	if (!target) return
	if (target.videoWidth > 0 && target.videoHeight > 0) {
		clearTranscodeWatchdog()
		return
	}
	if (
		target.readyState >= 2 &&
		wallpaper.activeAssetUrl?.startsWith('http://127.0.0.1:') &&
		wallpaper.needsTranscode(wallpaper.active.filePath)
	) {
		clearTranscodeWatchdog()
		triggerAutoTranscode(wallpaper.active.filePath, false)
	}
}

function handleImageLoaded(): void {
	wallpaper.setMediaError(null)
}

function handleImageError(event: Event): void {
	const url = wallpaper.activeAssetUrl
	const target = event.target as HTMLImageElement | null
	console.error('Failed to load background lively image:', {
		src: url,
		filePath: wallpaper.active.filePath,
		complete: target?.complete,
		naturalWidth: target?.naturalWidth,
		naturalHeight: target?.naturalHeight,
	})
	if (url) {
		void wallpaper.probeMediaUrl(url)
	}
	wallpaper.setMediaError('network')
}

function handleVideoLoaded(event: Event): void {
	const target = event.target as HTMLVideoElement | null
	if (
		target &&
		(target.videoWidth === 0 || target.videoHeight === 0) &&
		wallpaper.activeAssetUrl?.startsWith('http://127.0.0.1:') &&
		wallpaper.needsTranscode(wallpaper.active.filePath)
	) {
		clearTranscodeWatchdog()
		triggerAutoTranscode(wallpaper.active.filePath, false)
		return
	}
	clearTranscodeWatchdog()
	wallpaper.setMediaError(null)
	void syncVideoPlayback()
}

async function handleVideoError(event: Event): Promise<void> {
	clearTranscodeWatchdog()
	const target = event.target as HTMLVideoElement | null
	const code = target?.error?.code
	const url = wallpaper.activeAssetUrl
	const currentFilePath = wallpaper.active.filePath
	console.error('Failed to play background lively video:', {
		code,
		message: target?.error?.message,
		networkState: target?.networkState,
		readyState: target?.readyState,
		src: url,
		filePath: currentFilePath,
		needsTranscode: wallpaper.needsTranscode(currentFilePath),
	})
	const isLoopback = Boolean(url?.startsWith('http://127.0.0.1:'))
	if (code === 3 || code === 4) {
		if (!isLoopback || !currentFilePath) {
			if (!wallpaper.mediaError) {
				wallpaper.setMediaError('network')
			}
			return
		}
		if (wallpaper.needsTranscode(currentFilePath)) {
			triggerAutoTranscode(currentFilePath, true)
			return
		}
		if (!wallpaper.hasAttemptedTranscode(currentFilePath)) {
			const probe = await wallpaper.probeMediaUrl(url)
			if (
				isDisposed ||
				wallpaper.active.filePath !== currentFilePath ||
				wallpaper.activeAssetUrl !== url
			) {
				return
			}
			if (probe.ok) {
				console.info(
					'[lively-wallpaper] Loopback video URL reachable; triggering one-time H.264/AAC transcode fallback:',
					{ status: probe.status, contentType: probe.contentType, filePath: currentFilePath },
				)
				triggerAutoTranscode(currentFilePath, true)
			} else {
				console.error(
					'[lively-wallpaper] Loopback video URL probe failed; skipping ffmpeg transcode:',
					probe,
				)
				wallpaper.setMediaError('network')
			}
			return
		}
		if (!wallpaper.mediaError) {
			wallpaper.setMediaError('codec')
		}
	} else if (code === 2) {
		wallpaper.setMediaError('network')
	} else {
		wallpaper.setMediaError('unknown')
	}
}

async function syncVideoPlayback(): Promise<void> {
	const generation = ++playbackSyncGeneration
	const video = videoEl.value
	const assetUrl = wallpaper.activeAssetUrl
	const filePath = wallpaper.active.filePath
	if (!video || wallpaper.active.kind !== 'video' || !assetUrl || isDisposed) {
		loadedVideoUrl = null
		clearTranscodeWatchdog()
		clearGestureUnlock()
		return
	}

	video.volume = Math.max(0, Math.min(1, wallpaper.active.volume / 100))
	video.muted = effectiveMuted.value

	if (loadedVideoUrl !== assetUrl) {
		loadedVideoUrl = assetUrl
		wallpaper.setMediaError(null)
		if (filePath?.toLowerCase().endsWith('.mkv')) {
			clearTranscodeWatchdog()
			triggerAutoTranscode(filePath)
			return
		}
		video.load()
		scheduleTranscodeWatchdog(filePath, assetUrl)
	}

	if (isWindowPaused.value) {
		if (!video.paused) {
			video.pause()
		}
		return
	}

	try {
		await video.play()
	} catch (err) {
		if (isPlaybackStale(generation, video)) {
			return
		}
		const errorName = err instanceof DOMException ? err.name : ''
		if (errorName === 'NotAllowedError' && !video.muted) {
			video.muted = true
			try {
				await video.play()
			} catch {
				// Ignore secondary autoplay rejection
			}
			if (!isPlaybackStale(generation, video) && !effectiveMuted.value) {
				registerGestureAudioUnlock(video)
			}
		}
	}
}

async function refreshWindowPauseState(): Promise<void> {
	if (typeof document === 'undefined') return
	if (document.hidden) {
		isWindowPaused.value = true
		return
	}

	try {
		const currentWindow = getCurrentWindow()
		const [minimized, visible] = await Promise.all([
			currentWindow.isMinimized(),
			currentWindow.isVisible(),
		])
		if (!isDisposed) {
			isWindowPaused.value = minimized || !visible
		}
	} catch {
		if (!isDisposed) {
			isWindowPaused.value = document.hidden
		}
	}
}

function handleVisibilityChange(): void {
	void refreshWindowPauseState()
}

watch(
	[
		videoEl,
		() => wallpaper.activeAssetUrl,
		() => wallpaper.active.kind,
		() => wallpaper.active.volume,
		() => wallpaper.active.muted,
		isWindowPaused,
	],
	() => {
		void syncVideoPlayback()
	},
	{ immediate: true },
)

onMounted(() => {
	void wallpaper.hydrateWallpaper()
	document.addEventListener('visibilitychange', handleVisibilityChange, { passive: true })
	void refreshWindowPauseState()

	try {
		const currentWindow = getCurrentWindow()
		void currentWindow
			.onResized(() => {
				void refreshWindowPauseState()
			})
			.then((unlisten) => {
				if (isDisposed) {
					unlisten()
				} else {
					unlistenResized = unlisten
				}
			})
		void currentWindow
			.onFocusChanged(() => {
				void refreshWindowPauseState()
			})
			.then((unlisten) => {
				if (isDisposed) {
					unlisten()
				} else {
					unlistenFocus = unlisten
				}
			})
	} catch {
		// Safe no-op outside Tauri webview
	}
})

onBeforeUnmount(() => {
	isDisposed = true
	playbackSyncGeneration += 1
	clearTranscodeWatchdog()
	document.removeEventListener('visibilitychange', handleVisibilityChange)
	unlistenResized?.()
	unlistenResized = null
	unlistenFocus?.()
	unlistenFocus = null
	clearGestureUnlock()
	if (typeof document !== 'undefined') {
		delete document.documentElement.dataset.wallpaperKind
	}
})
</script>

<template>
	<div
		v-if="wallpaper.hasWallpaper && wallpaper.activeAssetUrl"
		class="lively-wallpaper-layer"
		aria-hidden="true"
	>
		<img
			v-if="wallpaper.active.kind === 'image'"
			:key="wallpaper.activeAssetUrl"
			:src="wallpaper.activeAssetUrl"
			alt=""
			decoding="async"
			class="lively-wallpaper-media"
			:style="mediaStyle"
			@load="handleImageLoaded"
			@error="handleImageError"
		/>
		<video
			v-else-if="wallpaper.active.kind === 'video'"
			ref="videoEl"
			:key="wallpaper.activeAssetUrl"
			:src="wallpaper.activeAssetUrl"
			:muted="effectiveMuted"
			autoplay
			loop
			playsinline
			preload="auto"
			class="lively-wallpaper-media"
			:style="mediaStyle"
			@loadedmetadata="handleVideoMetadata"
			@loadeddata="handleVideoLoaded"
			@canplay="handleVideoLoaded"
			@error="handleVideoError"
		/>
	</div>
</template>

<style lang="scss" scoped>
.lively-wallpaper-layer {
	position: fixed;
	inset: 0;
	z-index: 0;
	pointer-events: none;
	overflow: hidden;
}

.lively-wallpaper-media {
	display: block;
	width: 100%;
	height: 100%;
	object-fit: cover;
	object-position: center;
	transform-origin: center;
	background: transparent;
}
</style>

<style lang="scss">
html[data-ui-theme='default'][data-has-wallpaper='true'] {
	.app-grid-layout {
		background-color: transparent;
	}

	.app-contents {
		background: color-mix(in srgb, var(--surface-1) 82%, transparent);
	}

	.app-grid-navbar,
	.app-title-bar,
	section[data-tauri-drag-region-exclude],
	.app-sidebar {
		background: color-mix(in srgb, var(--surface-3) 80%, transparent);
	}
}
</style>
