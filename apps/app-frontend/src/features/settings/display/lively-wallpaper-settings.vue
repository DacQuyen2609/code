<script setup lang="ts">
import {
	ImageIcon,
	TrashIcon,
	UploadIcon,
	VideoIcon,
	Volume2Icon,
	VolumeXIcon,
} from '@modrinth/assets'
import { Button, defineMessages, Slider, useVIntl } from '@modrinth/ui'
import { computed, ref } from 'vue'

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
const previousUnmutedVolume = ref(50)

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
	choosingMedia: {
		id: 'app.appearance-settings.lively-wallpaper.choosing',
		defaultMessage: 'Importing...',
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
		defaultMessage: 'Supports PNG, JPG, WEBP, GIF, MP4, WEBM, and MOV files.',
	},
	kindImage: {
		id: 'app.appearance-settings.lively-wallpaper.kind-image',
		defaultMessage: 'Image wallpaper',
	},
	kindVideo: {
		id: 'app.appearance-settings.lively-wallpaper.kind-video',
		defaultMessage: 'Video wallpaper',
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
})

const hasMedia = computed(() => Boolean(props.modelValue.filePath && props.modelValue.kind))
const isVideo = computed(() => props.modelValue.kind === 'video')
const isMuted = computed(() => props.modelValue.muted || props.modelValue.volume <= 0)
const previewAssetUrl = computed(() => livelyWallpaper.getAssetUrl(props.modelValue.filePath))

function updateConfig(patch: Partial<LivelyWallpaperConfig>): void {
	emit('update:modelValue', {
		...props.modelValue,
		...patch,
	})
}

async function selectWallpaperMedia(): Promise<void> {
	if (importing.value) return
	importError.value = null
	importing.value = true

	try {
		const picked = await pickWallpaperFile(formatMessage(messages.dialogTitle))
		if (!picked) return

		const imported = await livelyWallpaper.importWallpaper(picked)
		updateConfig({
			filePath: imported.filePath,
			fileName: imported.fileName,
			kind: imported.kind,
			volume: imported.kind === 'video' ? props.modelValue.volume : 0,
			muted: imported.kind === 'video' ? props.modelValue.muted : true,
		})
	} catch (err) {
		console.error('Failed to import lively wallpaper:', err)
		importError.value = formatMessage(messages.importFailed)
	} finally {
		importing.value = false
	}
}

function clearWallpaper(): void {
	importError.value = null
	updateConfig({
		...DEFAULT_LIVELY_WALLPAPER_CONFIG,
		brightness: props.modelValue.brightness,
		blur: props.modelValue.blur,
	})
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
			class="mt-4 flex flex-col gap-4 rounded-xl border border-solid border-surface-4 bg-bg-raised p-4"
		>
			<div class="flex flex-wrap items-center justify-between gap-3">
				<div class="flex min-w-0 items-center gap-3">
					<div
						class="flex h-12 w-16 shrink-0 items-center justify-center overflow-hidden rounded-lg border border-solid border-surface-4 bg-surface-3 text-secondary"
					>
						<img
							v-if="hasMedia && modelValue.kind === 'image' && previewAssetUrl"
							:src="previewAssetUrl"
							alt=""
							class="h-full w-full object-cover"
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
					<Button
						type="outlined"
						size="sm"
						:loading="importing"
						:disabled="importing"
						@click="selectWallpaperMedia"
					>
						<UploadIcon class="h-4 w-4" aria-hidden="true" />
						{{ importing ? formatMessage(messages.choosingMedia) : formatMessage(messages.chooseMedia) }}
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

			<p v-if="importError" class="m-0 text-sm text-red" role="alert">
				{{ importError }}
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
							size="md"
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
							size="md"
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
						<Button
							type="outlined"
							size="sm"
							:aria-label="formatMessage(messages.muteToggle)"
							:aria-pressed="isMuted"
							@click="toggleMute"
						>
							<VolumeXIcon v-if="isMuted" class="h-4 w-4" aria-hidden="true" />
							<Volume2Icon v-else class="h-4 w-4" aria-hidden="true" />
						</Button>
						<div class="min-w-0 flex-1">
							<Slider
								size="md"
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
