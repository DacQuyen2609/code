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
let isDisposed = false
let playbackSyncGeneration = 0

watchEffect(() => {
	if (typeof document !== 'undefined') {
		document.documentElement.dataset.hasWallpaper = wallpaper.hasWallpaper ? 'true' : 'false'
	}
})

const effectiveMuted = computed(() => wallpaper.active.muted || wallpaper.active.volume <= 0)

const mediaStyle = computed(() => {
	const brightness = Math.max(0.1, Math.min(1.5, wallpaper.active.brightness / 100))
	const blur = Math.max(0, Math.min(30, wallpaper.active.blur))
	const scale = blur > 0 ? (1 + blur * 0.0045).toFixed(4) : '1'

	return {
		filter: `brightness(${brightness}) blur(${blur}px)`,
		transform: `scale(${scale})`,
	}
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

async function syncVideoPlayback(): Promise<void> {
	const generation = ++playbackSyncGeneration
	const video = videoEl.value
	if (!video || wallpaper.active.kind !== 'video' || isDisposed) {
		clearGestureUnlock()
		return
	}

	video.volume = Math.max(0, Math.min(1, wallpaper.active.volume / 100))
	video.muted = effectiveMuted.value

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
	document.removeEventListener('visibilitychange', handleVisibilityChange)
	unlistenResized?.()
	unlistenResized = null
	unlistenFocus?.()
	unlistenFocus = null
	clearGestureUnlock()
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
		/>
		<video
			v-else-if="wallpaper.active.kind === 'video'"
			ref="videoEl"
			:key="wallpaper.activeAssetUrl"
			:src="wallpaper.activeAssetUrl"
			autoplay
			loop
			playsinline
			preload="auto"
			class="lively-wallpaper-media"
			:style="mediaStyle"
			@loadeddata="syncVideoPlayback"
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
	contain: strict;
}

.lively-wallpaper-media {
	display: block;
	width: 100%;
	height: 100%;
	object-fit: cover;
	object-position: center;
	transform-origin: center;
	will-change: transform, filter;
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
