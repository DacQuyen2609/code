<script setup lang="ts">
import {
	ImageIcon,
	SpinnerIcon,
	TrashIcon,
	UploadIcon,
	VideoIcon,
	Volume2Icon,
	VolumeXIcon,
} from '@modrinth/assets'
import { Button, defineMessages, IconButton, Slider, useVIntl } from '@modrinth/ui'
import { computed, onBeforeUnmount, ref, watch } from 'vue'

import {
	DEFAULT_LIVELY_WALLPAPER_CONFIG,
	type LivelyWallpaperConfig,
	useLivelyWallpaper,
} from '@/composables/use-lively-wallpaper.ts'
import { pickWallpaperFile } from '@/platform/dialogs.ts'

const { formatMessage } = useVIntl()
const livelyWallpaper = useLivelyWallpaper()

const props = defineProps<{
	modelValue: LivelyWallpaperConfig
}>()

const emit = defineEmits<{
	'update:modelValue': [value: LivelyWallpaperConfig]
}>()

const importing = ref(false)
const importError = ref<string | null>(null)
const previewImageError = ref(false)
const previewVideoEl = ref<HTMLVideoElement | null>(null)
const previewVideoErrorCode = ref<number | null>(null)
const previousUnmutedVolume = ref(50)
let isUnmounted = false
let pickEpoch = 0

function cancelPendingSelection(): void {
	pickEpoch += 1
}

defineExpose({ cancelPendingSelection })

onBeforeUnmount(() => {
	isUnmounted = true
	pickEpoch += 1
})

const messages = defineMessages({
	title: {
		id: 'app.appearance-settings.lively-wallpaper.title',
		defaultMessage: 'Lively Wallpaper',
	},
	description: {
		id: 'app.appearance-settings.lively-wallpaper.description',
		defaultMessage:
			'Display a local image or looping video behind the interface with live brightness, blur, and audio controls.',
	},
	dialogTitle: {
		id: 'app.appearance-settings.lively-wallpaper.dialog-title',
		defaultMessage: 'Select Wallpaper Media',
	},
	chooseMedia: {
		id: 'app.appearance-settings.lively-wallpaper.choose',
		defaultMessage: 'Choose media',
	},
	clearMedia: {
		id: 'app.appearance-settings.lively-wallpaper.clear',
		defaultMessage: 'Clear',
	},
	emptyTitle: {
		id: 'app.appearance-settings.lively-wallpaper.empty-title',
		defaultMessage: 'No wallpaper selected',
	},
	emptyHint: {
		id: 'app.appearance-settings.lively-wallpaper.empty-hint',
		defaultMessage: 'Supports PNG, JPG, WEBP, GIF, MP4, WEBM, MOV, and MKV files.',
	},
	kindImage: {
		id: 'app.appearance-settings.lively-wallpaper.kind-image',
		defaultMessage: 'Image wallpaper',
	},
	kindVideo: {
		id: 'app.appearance-settings.lively-wallpaper.kind-video',
		defaultMessage: 'Video wallpaper',
	},
	optimizingVideo: {
		id: 'app.appearance-settings.lively-wallpaper.optimizing-video',
		defaultMessage: 'Optimizing video for playback...',
	},
	imageLoadFailed: {
		id: 'app.appearance-settings.lively-wallpaper.image-load-failed',
		defaultMessage:
			'Failed to load the image wallpaper preview. Please try selecting the file again.',
	},
	brightnessLabel: {
		id: 'app.appearance-settings.lively-wallpaper.brightness',
		defaultMessage: 'Brightness',
	},
	blurLabel: {
		id: 'app.appearance-settings.lively-wallpaper.blur',
		defaultMessage: 'Blur',
	},
	volumeLabel: {
		id: 'app.appearance-settings.lively-wallpaper.volume',
		defaultMessage: 'Video audio',
	},
	muteToggle: {
		id: 'app.appearance-settings.lively-wallpaper.mute-toggle',
		defaultMessage: 'Toggle wallpaper audio mute',
	},
	importFailed: {
		id: 'app.appearance-settings.lively-wallpaper.import-failed',
		defaultMessage: 'Could not import the selected file. Please choose a valid image or video.',
	},
	videoFfmpegMissing: {
		id: 'app.appearance-settings.lively-wallpaper.video-ffmpeg-missing',
		defaultMessage:
			'This video uses HEVC/H.265 and needs optimization to play. Install FFmpeg (winget install Gyan.FFmpeg) or install Windows HEVC Video Extensions, then select the file again.',
	},
	videoTranscodeFailed: {
		id: 'app.appearance-settings.lively-wallpaper.video-transcode-failed',
		defaultMessage:
			'Could not optimize this video automatically. Try installing Windows HEVC Video Extensions or converting it to H.264 MP4.',
	},
	videoCodecUnsupported: {
		id: 'app.appearance-settings.lively-wallpaper.video-codec-unsupported',
		defaultMessage:
			'This video codec cannot be decoded inside the app (for example, HEVC/H.265). Try converting it to H.264, VP9, or AV1 MP4/WebM.',
	},
	videoLoadFailed: {
		id: 'app.appearance-settings.lively-wallpaper.video-load-failed',
		defaultMessage:
			'Failed to load the video wallpaper stream. Please try selecting the file again.',
	},
})

const hasMedia = computed(() => Boolean(props.modelValue.filePath && props.modelValue.kind))
const isVideo = computed(() => props.modelValue.kind === 'video')
const isMuted = computed(() => props.modelValue.muted || props.modelValue.volume <= 0)
const isTranscodingCurrent = computed(
	() =>
		Boolean(props.modelValue.filePath) &&
		livelyWallpaper.transcoding &&
		livelyWallpaper.transcodingFilePath === props.modelValue.filePath,
)
const previewAssetUrl = computed(() => livelyWallpaper.getAssetUrl(props.modelValue.filePath))

const playbackErrorMessage = computed(() => {
	if (importError.value) return importError.value
	if (!hasMedia.value) return null
	if (!isVideo.value) {
		if (previewImageError.value || livelyWallpaper.mediaError === 'network') {
			return formatMessage(messages.imageLoadFailed)
		}
		return null
	}
	if (isTranscodingCurrent.value) return null

	const previewCode = previewVideoErrorCode.value
	const backgroundCode = livelyWallpaper.mediaError
	if (backgroundCode === 'ffmpeg-missing') {
		return formatMessage(messages.videoFfmpegMissing)
	}
	if (backgroundCode === 'transcode-failed') {
		return formatMessage(messages.videoTranscodeFailed)
	}
	if (previewCode === 3 || previewCode === 4 || backgroundCode === 'codec') {
		return formatMessage(messages.videoCodecUnsupported)
	}
	if (previewCode !== null || backgroundCode !== null) {
		return formatMessage(messages.videoLoadFailed)
	}
	return null
})

watch(previewAssetUrl, () => {
	previewImageError.value = false
	previewVideoErrorCode.value = null
})

watch(
	() => livelyWallpaper.lastTranscoded,
	(last) => {
		if (!last || isUnmounted) return
		if (props.modelValue.filePath === last.fromPath) {
			previewVideoErrorCode.value = null
			updateConfig({
				filePath: last.asset.filePath,
				fileName: props.modelValue.fileName || last.asset.fileName,
				kind: 'video',
			})
		}
	},
)

watch(
	[previewVideoEl, previewAssetUrl, isVideo, isTranscodingCurrent],
	([video, url, videoMode, transcodingNow]) => {
		if (!video || !url || !videoMode || transcodingNow) return
		video.muted = true
		video.volume = 0
		video.load()
		void video.play().catch(() => undefined)
	},
	{ immediate: true },
)

function handlePreviewImageLoaded(): void {
	previewImageError.value = false
}

function handlePreviewImageError(event: Event): void {
	const url = previewAssetUrl.value
	const target = event.target as HTMLImageElement | null
	console.error('Failed to load preview lively image:', {
		src: url,
		filePath: props.modelValue.filePath,
		complete: target?.complete,
		naturalWidth: target?.naturalWidth,
		naturalHeight: target?.naturalHeight,
	})
	previewImageError.value = true
	if (url) {
		void livelyWallpaper.probeMediaUrl(url)
	}
}

function handlePreviewVideoReady(event: Event): void {
	const target = event.target as HTMLVideoElement | null
	const filePath = props.modelValue.filePath
	const isLoopback = Boolean(previewAssetUrl.value?.startsWith('http://127.0.0.1:'))
	if (
		target &&
		(target.videoWidth === 0 || target.videoHeight === 0) &&
		isLoopback &&
		livelyWallpaper.needsTranscode(filePath)
	) {
		void livelyWallpaper.ensurePlayableVideo(filePath, props.modelValue.fileName)
		return
	}
	previewVideoErrorCode.value = null
}

async function handlePreviewVideoError(event: Event): Promise<void> {
	const target = event.target as HTMLVideoElement | null
	const code = target?.error?.code ?? 4
	const url = previewAssetUrl.value
	const filePath = props.modelValue.filePath
	console.error('Failed to play preview lively video:', {
		code,
		message: target?.error?.message,
		networkState: target?.networkState,
		readyState: target?.readyState,
		src: url,
		filePath,
	})
	previewVideoErrorCode.value = code
	const isLoopback = Boolean(url?.startsWith('http://127.0.0.1:'))
	if ((code !== 3 && code !== 4) || !isLoopback || !filePath) {
		return
	}
	if (livelyWallpaper.needsTranscode(filePath)) {
		void livelyWallpaper.ensurePlayableVideo(filePath, props.modelValue.fileName, {
			force: true,
		})
		return
	}
	if (!livelyWallpaper.hasAttemptedTranscode(filePath)) {
		const probe = await livelyWallpaper.probeMediaUrl(url)
		if (isUnmounted || props.modelValue.filePath !== filePath || previewAssetUrl.value !== url) {
			return
		}
		if (probe.ok) {
			console.info(
				'[lively-wallpaper] Preview loopback URL reachable; triggering one-time H.264/AAC transcode fallback:',
				{ status: probe.status, contentType: probe.contentType, filePath },
			)
			void livelyWallpaper.ensurePlayableVideo(filePath, props.modelValue.fileName, {
				force: true,
			})
		} else {
			console.error('[lively-wallpaper] Preview loopback URL probe failed:', probe)
		}
	}
}

function updateConfig(patch: Partial<LivelyWallpaperConfig>): void {
	emit('update:modelValue', {
		...props.modelValue,
		...patch,
	})
}

async function selectWallpaperMedia(): Promise<void> {
	if (importing.value) return
	const epoch = ++pickEpoch
	importError.value = null
	importing.value = true
	void livelyWallpaper.cancelTranscode()

	try {
		const picked = await pickWallpaperFile(formatMessage(messages.dialogTitle))
		if (!picked || isUnmounted || epoch !== pickEpoch) return

		const imported = await livelyWallpaper.importWallpaper(picked)
		if (isUnmounted || epoch !== pickEpoch) {
			void livelyWallpaper.cleanupUnusedWallpapers(livelyWallpaper.preferred.filePath)
			return
		}
		updateConfig({
			filePath: imported.filePath,
			fileName: imported.fileName,
			kind: imported.kind,
			volume: imported.kind === 'video' ? props.modelValue.volume : 0,
			muted: imported.kind === 'video' ? props.modelValue.muted : true,
		})
		if (imported.kind === 'video' && imported.filePath.toLowerCase().endsWith('.mkv')) {
			void livelyWallpaper.ensurePlayableVideo(imported.filePath, imported.fileName)
		}
	} catch (err) {
		if (!isUnmounted && epoch === pickEpoch) {
			console.error('Failed to import lively wallpaper:', err)
			importError.value = formatMessage(messages.importFailed)
		}
	} finally {
		if (!isUnmounted) {
			importing.value = false
		}
	}
}

function clearWallpaper(): void {
	pickEpoch += 1
	importError.value = null
	previewImageError.value = false
	previewVideoErrorCode.value = null
	void livelyWallpaper.cancelTranscode()
	updateConfig({ ...DEFAULT_LIVELY_WALLPAPER_CONFIG })
}

function updateBrightness(value: number): void {
	updateConfig({ brightness: value })
}

function updateBlur(value: number): void {
	updateConfig({ blur: value })
}

function updateVolume(value: number): void {
	if (value > 0) {
		previousUnmutedVolume.value = value
	}
	updateConfig({
		volume: value,
		muted: value <= 0,
	})
}

function toggleMute(): void {
	if (isMuted.value) {
		const restoredVolume =
			props.modelValue.volume > 0 ? props.modelValue.volume : previousUnmutedVolume.value
		updateConfig({
			muted: false,
			volume: restoredVolume,
		})
	} else {
		if (props.modelValue.volume > 0) {
			previousUnmutedVolume.value = props.modelValue.volume
		}
		updateConfig({
			muted: true,
		})
	}
}
</script>

<template>
	<section class="mt-8 border-0 border-t border-solid border-divider pt-6">
		<div class="flex flex-col gap-1">
			<h2 class="m-0 text-xl font-semibold text-contrast">
				{{ formatMessage(messages.title) }}
			</h2>
			<p class="m-0 text-secondary">
				{{ formatMessage(messages.description) }}
			</p>
		</div>

		<div
			class="lively-wallpaper-card mt-4 flex flex-col gap-4 rounded-xl border border-solid border-surface-4 bg-surface-2 p-4"
		>
			<div class="flex flex-wrap items-center justify-between gap-3">
				<div class="flex min-w-0 items-center gap-3">
					<div
						class="lively-wallpaper-thumb flex h-12 w-16 shrink-0 items-center justify-center overflow-hidden rounded-lg border border-solid border-surface-4 bg-surface-3 text-secondary"
					>
						<SpinnerIcon
							v-if="isTranscodingCurrent"
							class="h-5 w-5 animate-spin text-brand"
							aria-hidden="true"
						/>
						<img
							v-else-if="
								hasMedia && modelValue.kind === 'image' && previewAssetUrl && !previewImageError
							"
							:src="previewAssetUrl"
							alt=""
							class="h-full w-full object-cover"
							@load="handlePreviewImageLoaded"
							@error="handlePreviewImageError"
						/>
						<video
							v-else-if="hasMedia && isVideo && previewAssetUrl && previewVideoErrorCode === null"
							ref="previewVideoEl"
							:key="previewAssetUrl"
							:src="previewAssetUrl"
							autoplay
							loop
							muted
							playsinline
							preload="auto"
							class="h-full w-full bg-transparent object-cover"
							@loadeddata="handlePreviewVideoReady"
							@error="handlePreviewVideoError"
						/>
						<VideoIcon v-else-if="isVideo" class="h-5 w-5" aria-hidden="true" />
						<ImageIcon v-else class="h-5 w-5" aria-hidden="true" />
					</div>

					<div class="flex min-w-0 flex-col gap-0.5">
						<span class="truncate font-semibold text-contrast">
							{{
								hasMedia
									? modelValue.fileName || modelValue.filePath
									: formatMessage(messages.emptyTitle)
							}}
						</span>
						<span class="text-sm text-secondary">
							<template v-if="hasMedia">
								{{
									isVideo ? formatMessage(messages.kindVideo) : formatMessage(messages.kindImage)
								}}
							</template>
							<template v-else>
								{{ formatMessage(messages.emptyHint) }}
							</template>
						</span>
					</div>
				</div>

				<div class="flex shrink-0 items-center gap-2">
					<Button type="outlined" size="sm" :loading="importing" @click="selectWallpaperMedia">
						<UploadIcon class="h-4 w-4" aria-hidden="true" />
						{{ formatMessage(messages.chooseMedia) }}
					</Button>
					<Button
						v-if="hasMedia"
						type="outlined"
						color="red"
						size="sm"
						:disabled="importing"
						@click="clearWallpaper"
					>
						<TrashIcon class="h-4 w-4" aria-hidden="true" />
						{{ formatMessage(messages.clearMedia) }}
					</Button>
				</div>
			</div>

			<div
				v-if="isTranscodingCurrent"
				class="flex items-center gap-2 text-sm text-secondary"
				role="status"
				aria-live="polite"
			>
				<SpinnerIcon class="h-4 w-4 shrink-0 animate-spin text-brand" aria-hidden="true" />
				<span>{{ formatMessage(messages.optimizingVideo) }}</span>
			</div>

			<p v-else-if="playbackErrorMessage" class="m-0 text-sm text-red" role="alert">
				{{ playbackErrorMessage }}
			</p>

			<div
				v-if="hasMedia"
				class="flex flex-col gap-4 border-0 border-t border-solid border-surface-4 pt-4"
			>
				<div class="flex flex-col gap-1.5 sm:flex-row sm:items-center sm:justify-between sm:gap-6">
					<span class="shrink-0 text-sm font-medium text-contrast">
						{{ formatMessage(messages.brightnessLabel) }}
					</span>
					<div class="w-full max-w-sm">
						<Slider
							size="medium"
							:model-value="modelValue.brightness"
							:min="10"
							:max="150"
							:step="5"
							unit="%"
							:aria-label="formatMessage(messages.brightnessLabel)"
							@update:model-value="updateBrightness"
						/>
					</div>
				</div>

				<div class="flex flex-col gap-1.5 sm:flex-row sm:items-center sm:justify-between sm:gap-6">
					<span class="shrink-0 text-sm font-medium text-contrast">
						{{ formatMessage(messages.blurLabel) }}
					</span>
					<div class="w-full max-w-sm">
						<Slider
							size="medium"
							:model-value="modelValue.blur"
							:min="0"
							:max="30"
							:step="1"
							unit="px"
							:aria-label="formatMessage(messages.blurLabel)"
							@update:model-value="updateBlur"
						/>
					</div>
				</div>

				<div
					v-if="isVideo"
					class="flex flex-col gap-1.5 sm:flex-row sm:items-center sm:justify-between sm:gap-6"
				>
					<span class="shrink-0 text-sm font-medium text-contrast">
						{{ formatMessage(messages.volumeLabel) }}
					</span>
					<div class="flex w-full max-w-sm items-center gap-2.5">
						<IconButton
							type="outlined"
							size="sm"
							:circular="false"
							:label="formatMessage(messages.muteToggle)"
							:aria-pressed="isMuted"
							@click="toggleMute"
						>
							<VolumeXIcon v-if="isMuted" class="h-4 w-4" aria-hidden="true" />
							<Volume2Icon v-else class="h-4 w-4" aria-hidden="true" />
						</IconButton>
						<div class="min-w-0 flex-1">
							<Slider
								size="medium"
								:model-value="isMuted ? 0 : modelValue.volume"
								:min="0"
								:max="100"
								:step="5"
								unit="%"
								:aria-label="formatMessage(messages.volumeLabel)"
								@update:model-value="updateVolume"
							/>
						</div>
					</div>
				</div>
			</div>
		</div>
	</section>
</template>
