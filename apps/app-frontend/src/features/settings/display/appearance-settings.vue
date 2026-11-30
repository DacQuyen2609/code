<script setup lang="ts">
import {
	AppearanceSettingsLayout,
	defineMessages,
	injectAuth,
	injectUserPreferences,
	provideAppearanceSettings,
	Toggle,
	useSavable,
	useVIntl,
} from '@modrinth/ui'
import { platform } from '@tauri-apps/plugin-os'
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'

import { useAdBlocker } from '@/composables/use-ad-blocker.ts'
import { useAppSettings } from '@/composables/use-app-settings.ts'
import {
	type LivelyWallpaperConfig,
	type LivelyWallpaperKind,
	useLivelyWallpaper,
} from '@/composables/use-lively-wallpaper.ts'
import { type ColorTheme, isDarkTheme, type UiTheme, useTheme } from '@/composables/use-theme.ts'
import { injectAppSettingsModal } from '@/features/settings/app-settings-modal/context'
import { type AppSettings, get, set } from '@/helpers/settings.ts'

import LivelyWallpaperSettings from './lively-wallpaper-settings.vue'
import UiThemeSelector from './ui-theme-selector.vue'

const { formatMessage } = useVIntl()
const theme = useTheme()
const appSettings = useAppSettings()
const livelyWallpaper = useLivelyWallpaper()
const adBlocker = useAdBlocker()
const auth = injectAuth()
const { updatePreferences } = injectUserPreferences()
const settingsModal = injectAppSettingsModal()
const os = platform()
const wallpaperSettingsRef = ref<InstanceType<typeof LivelyWallpaperSettings> | null>(null)

const messages = defineMessages({
	blockAdsTitle: {
		id: 'app.appearance-settings.block-ads.title',
		defaultMessage: 'Block ADS',
	},
	blockAdsDescription: {
		id: 'app.appearance-settings.block-ads.description',
		defaultMessage:
			'Hide the sidebar advertisement container and disable background ad loading in the desktop app.',
	},
})

type AppearanceSettingsState = {
	theme: ColorTheme
	uiTheme: UiTheme
	syncAcrossDevices: boolean
	advancedRendering: boolean
	nativeDecorations: boolean
	blockAds: boolean
	wallpaperFilePath: string | null
	wallpaperFileName: string | null
	wallpaperKind: LivelyWallpaperKind | null
	wallpaperBrightness: number
	wallpaperBlur: number
	wallpaperVolume: number
	wallpaperMuted: boolean
}

function getAppearanceSettingsState(): AppearanceSettingsState {
	return {
		theme: theme.preferred,
		uiTheme: theme.uiThemePreferred,
		syncAcrossDevices: theme.syncAcrossDevices,
		advancedRendering: theme.advancedRendering,
		nativeDecorations: appSettings.nativeDecorations,
		blockAds: adBlocker.blocked,
		wallpaperFilePath: livelyWallpaper.preferred.filePath,
		wallpaperFileName: livelyWallpaper.preferred.fileName,
		wallpaperKind: livelyWallpaper.preferred.kind,
		wallpaperBrightness: livelyWallpaper.preferred.brightness,
		wallpaperBlur: livelyWallpaper.preferred.blur,
		wallpaperVolume: livelyWallpaper.preferred.volume,
		wallpaperMuted: livelyWallpaper.preferred.muted,
	}
}

function toWallpaperConfig(state: AppearanceSettingsState): LivelyWallpaperConfig {
	return {
		filePath: state.wallpaperFilePath,
		fileName: state.wallpaperFileName,
		kind: state.wallpaperKind,
		brightness: state.wallpaperBrightness,
		blur: state.wallpaperBlur,
		volume: state.wallpaperVolume,
		muted: state.wallpaperMuted,
	}
}

function wallpaperConfigsEqual(a: LivelyWallpaperConfig, b: LivelyWallpaperConfig): boolean {
	return (
		a.filePath === b.filePath &&
		a.fileName === b.fileName &&
		a.kind === b.kind &&
		a.brightness === b.brightness &&
		a.blur === b.blur &&
		a.volume === b.volume &&
		a.muted === b.muted
	)
}

const { saved, current, changes, saving, hasChanges, reset, save } = useSavable(
	getAppearanceSettingsState,
	async (appearanceChanges) => {
		const value = current.value
		if (
			value.syncAcrossDevices &&
			auth.user.value &&
			(appearanceChanges.theme !== undefined || appearanceChanges.syncAcrossDevices !== undefined)
		) {
			await updatePreferences({
				appearance: value.theme === 'system' ? { auto: true } : { auto: false, theme: value.theme },
			})
		}

		const rustSettingsChanged =
			appearanceChanges.theme !== undefined ||
			appearanceChanges.syncAcrossDevices !== undefined ||
			appearanceChanges.advancedRendering !== undefined ||
			appearanceChanges.nativeDecorations !== undefined

		if (rustSettingsChanged) {
			const nextSettings: AppSettings = {
				...(await get()),
				theme: value.theme,
				sync_theme_across_devices: value.syncAcrossDevices,
				advanced_rendering: value.advancedRendering,
				native_decorations: value.nativeDecorations,
			}

			await set(nextSettings)
			if (isDarkTheme(value.theme)) {
				theme.preferredDark = value.theme
			}
			theme.preferred = value.theme
			theme.syncAcrossDevices = value.syncAcrossDevices
			theme.advancedRendering = value.advancedRendering
			appSettings.nativeDecorations = value.nativeDecorations
		}

		theme.uiThemePreferred = value.uiTheme

		const wallpaperChanged =
			appearanceChanges.wallpaperFilePath !== undefined ||
			appearanceChanges.wallpaperFileName !== undefined ||
			appearanceChanges.wallpaperKind !== undefined ||
			appearanceChanges.wallpaperBrightness !== undefined ||
			appearanceChanges.wallpaperBlur !== undefined ||
			appearanceChanges.wallpaperVolume !== undefined ||
			appearanceChanges.wallpaperMuted !== undefined

		if (wallpaperChanged) {
			const nextWallpaper = toWallpaperConfig(value)
			await livelyWallpaper.savePreferred(nextWallpaper)
			livelyWallpaper.setPreview(null)
			await livelyWallpaper.cleanupUnusedWallpapers(nextWallpaper.filePath)
		}

		if (appearanceChanges.blockAds !== undefined) {
			await adBlocker.setBlocked(value.blockAds)
		}
	},
)

const themeOptions = computed(() =>
	theme.options.filter(
		(option) => option !== 'retro' || appSettings.devMode || current.value.theme === 'retro',
	),
)

const preferredDarkTheme = computed(() =>
	isDarkTheme(current.value.theme) ? current.value.theme : theme.preferredDark,
)

function setTheme(value: ColorTheme): void {
	current.value.theme = value
}

function setUiTheme(value: UiTheme): void {
	current.value.uiTheme = value
}

function setSyncAcrossDevices(enabled: boolean): void {
	current.value.syncAcrossDevices = enabled
}

function setAdvancedRendering(enabled: boolean): void {
	current.value.advancedRendering = enabled
}

function setNativeDecorations(enabled: boolean): void {
	current.value.nativeDecorations = enabled
}

function setBlockAds(enabled: boolean): void {
	current.value.blockAds = enabled
}

watch(
	[() => current.value.theme, () => saved.value.theme],
	([selectedTheme, savedTheme]) => {
		theme.preview = selectedTheme === savedTheme ? null : selectedTheme
	},
	{ immediate: true },
)

watch(
	[() => current.value.uiTheme, () => saved.value.uiTheme],
	([selectedUiTheme, savedUiTheme]) => {
		theme.uiThemePreview = selectedUiTheme === savedUiTheme ? null : selectedUiTheme
	},
	{ immediate: true },
)

const currentWallpaperConfig = computed(() => toWallpaperConfig(current.value))
const savedWallpaperConfig = computed(() => toWallpaperConfig(saved.value))

watch(
	() => livelyWallpaper.lastTranscoded,
	(last) => {
		if (!last) return
		if (current.value.wallpaperFilePath === last.fromPath) {
			current.value.wallpaperFilePath = last.asset.filePath
			current.value.wallpaperKind = last.asset.kind
		}
	},
)

function updateWallpaperConfig(next: LivelyWallpaperConfig): void {
	current.value.wallpaperFilePath = next.filePath
	current.value.wallpaperFileName = next.fileName
	current.value.wallpaperKind = next.kind
	current.value.wallpaperBrightness = next.brightness
	current.value.wallpaperBlur = next.blur
	current.value.wallpaperVolume = next.volume
	current.value.wallpaperMuted = next.muted
}

watch(
	[currentWallpaperConfig, savedWallpaperConfig],
	([cur, orig]) => {
		livelyWallpaper.setPreview(wallpaperConfigsEqual(cur, orig) ? null : cur)
	},
	{ immediate: true },
)

async function saveAppearanceSettings(): Promise<void> {
	try {
		await save()
	} catch (err) {
		console.error('Failed to save appearance settings:', err)
		return
	}
}

async function resetAppearanceSettings(): Promise<void> {
	wallpaperSettingsRef.value?.cancelPendingSelection()
	reset()
	livelyWallpaper.setPreview(null)
	await livelyWallpaper.cleanupUnusedWallpapers(livelyWallpaper.preferred.filePath)
}

onMounted(() => {
	void livelyWallpaper.hydrateWallpaper()
	settingsModal.registerUnsavedChangesController({
		hasChanges: () => hasChanges.value,
		getOriginal: () => saved.value,
		getModified: () => changes.value,
		isSaving: () => saving.value,
		reset: resetAppearanceSettings,
		save: saveAppearanceSettings,
	})
})

onBeforeUnmount(() => {
	theme.preview = null
	theme.uiThemePreview = null
	const discardedPreviewPath = livelyWallpaper.preview?.filePath ?? null
	livelyWallpaper.setPreview(null)
	if (discardedPreviewPath && discardedPreviewPath !== livelyWallpaper.preferred.filePath) {
		void livelyWallpaper.cleanupUnusedWallpapers(livelyWallpaper.preferred.filePath)
	}
	settingsModal.registerUnsavedChangesController(null)
})

provideAppearanceSettings({
	deferPersistence: true,
	theme: {
		current: computed(() => current.value.theme),
		options: themeOptions,
		system: computed(() => (theme.native === 'light' ? 'light' : preferredDarkTheme.value)),
		preferredDark: preferredDarkTheme,
		set: setTheme,
		syncAcrossDevices: {
			value: computed(() => current.value.syncAcrossDevices),
			set: setSyncAcrossDevices,
		},
		syncDisabled: computed(() => !auth.user.value),
	},
	advancedRendering: {
		value: computed(() => current.value.advancedRendering),
		set: setAdvancedRendering,
	},
	nativeDecorations:
		os !== 'macos'
			? {
					value: computed(() => current.value.nativeDecorations),
					set: setNativeDecorations,
				}
			: undefined,
	updatePreferences,
})
</script>

<template>
	<AppearanceSettingsLayout>
		<template #after-color-theme>
			<UiThemeSelector
				:model-value="current.uiTheme"
				:options="theme.uiThemeOptions"
				:active-color-mode="theme.active"
				@update:model-value="setUiTheme"
			/>
			<LivelyWallpaperSettings
				ref="wallpaperSettingsRef"
				:model-value="currentWallpaperConfig"
				@update:model-value="updateWallpaperConfig"
			/>
		</template>
		<template #after-toggles>
			<div class="flex items-center justify-between gap-4">
				<div class="min-w-0">
					<h2 id="block-ads-label" class="m-0 text-lg font-semibold text-contrast">
						{{ formatMessage(messages.blockAdsTitle) }}
					</h2>
					<p class="m-0 mt-1 text-secondary">
						{{ formatMessage(messages.blockAdsDescription) }}
					</p>
				</div>
				<div class="shrink-0">
					<Toggle
						id="block-ads"
						:model-value="current.blockAds"
						aria-labelledby="block-ads-label"
						@update:model-value="setBlockAds"
					/>
				</div>
			</div>
		</template>
	</AppearanceSettingsLayout>
</template>
