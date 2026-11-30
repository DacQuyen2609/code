import { computed, reactive } from 'vue'

import {
	cleanupLivelyWallpapers,
	convertWallpaperFileSrc,
	importLivelyWallpaper,
	type LivelyWallpaperAsset,
	type LivelyWallpaperKind,
	resolveLivelyWallpaper,
} from '@/platform/wallpaper.ts'

export type { LivelyWallpaperAsset, LivelyWallpaperKind }

export interface LivelyWallpaperConfig {
	filePath: string | null
	fileName: string | null
	kind: LivelyWallpaperKind | null
	brightness: number
	blur: number
	volume: number
	muted: boolean
}

export const LIVELY_WALLPAPER_STORAGE_KEY = 'modrinth-lively-wallpaper'

export const DEFAULT_LIVELY_WALLPAPER_CONFIG: LivelyWallpaperConfig = {
	filePath: null,
	fileName: null,
	kind: null,
	brightness: 100,
	blur: 0,
	volume: 0,
	muted: true,
}

function clampInteger(value: unknown, min: number, max: number, fallback: number): number {
	if (typeof value !== 'number' || !Number.isFinite(value)) {
		return fallback
	}
	return Math.min(max, Math.max(min, Math.round(value)))
}

export function normalizeLivelyWallpaperConfig(
	input: Partial<LivelyWallpaperConfig> | null | undefined,
): LivelyWallpaperConfig {
	const filePath =
		typeof input?.filePath === 'string' && input.filePath.trim().length > 0
			? input.filePath.trim()
			: null
	const kind: LivelyWallpaperKind | null =
		input?.kind === 'image' || input?.kind === 'video' ? input.kind : null
	const hasMedia = Boolean(filePath && kind)

	const fileName =
		hasMedia && typeof input?.fileName === 'string' && input.fileName.trim().length > 0
			? input.fileName.trim()
			: null

	const volume = clampInteger(input?.volume, 0, 100, DEFAULT_LIVELY_WALLPAPER_CONFIG.volume)
	const muted = typeof input?.muted === 'boolean' ? input.muted : volume <= 0

	return {
		filePath: hasMedia ? filePath : null,
		fileName,
		kind: hasMedia ? kind : null,
		brightness: clampInteger(
			input?.brightness,
			10,
			150,
			DEFAULT_LIVELY_WALLPAPER_CONFIG.brightness,
		),
		blur: clampInteger(input?.blur, 0, 30, DEFAULT_LIVELY_WALLPAPER_CONFIG.blur),
		volume,
		muted,
	}
}

function readStoredWallpaperConfig(): LivelyWallpaperConfig {
	if (typeof window === 'undefined') {
		return { ...DEFAULT_LIVELY_WALLPAPER_CONFIG }
	}
	try {
		const raw = window.localStorage.getItem(LIVELY_WALLPAPER_STORAGE_KEY)
		if (!raw) {
			return { ...DEFAULT_LIVELY_WALLPAPER_CONFIG }
		}
		return normalizeLivelyWallpaperConfig(JSON.parse(raw) as Partial<LivelyWallpaperConfig>)
	} catch {
		return { ...DEFAULT_LIVELY_WALLPAPER_CONFIG }
	}
}

function persistWallpaperConfig(config: LivelyWallpaperConfig): void {
	if (typeof window === 'undefined') return
	try {
		if (!config.filePath || !config.kind) {
			window.localStorage.removeItem(LIVELY_WALLPAPER_STORAGE_KEY)
			return
		}
		window.localStorage.setItem(LIVELY_WALLPAPER_STORAGE_KEY, JSON.stringify(config))
	} catch {
		// Ignore localStorage quota/private-mode errors
	}
}

const initialPreferred = readStoredWallpaperConfig()
const initialAssetUrls: Record<string, string> = {}
if (initialPreferred.filePath) {
	try {
		initialAssetUrls[initialPreferred.filePath] = convertWallpaperFileSrc(initialPreferred.filePath)
	} catch {
		// Ignore early convertFileSrc errors; hydrateWallpaper resolves cleanly via IPC
	}
}

const state = reactive<{
	preferred: LivelyWallpaperConfig
	preview: LivelyWallpaperConfig | null
	assetUrls: Record<string, string>
	mediaError: 'codec' | 'network' | 'unknown' | null
}>({
	preferred: initialPreferred,
	preview: null,
	assetUrls: initialAssetUrls,
	mediaError: null,
})

const active = computed<LivelyWallpaperConfig>(() => state.preview ?? state.preferred)
const activeAssetUrl = computed<string | null>(() => {
	const path = active.value.filePath
	if (!path) return null
	return state.assetUrls[path] ?? null
})
const hasWallpaper = computed<boolean>(() =>
	Boolean(active.value.filePath && active.value.kind && activeAssetUrl.value),
)

let activeHydrationPromise: Promise<void> | null = null

async function hydrateWallpaper(): Promise<void> {
	if (activeHydrationPromise) {
		return activeHydrationPromise
	}

	const targetPath = state.preferred.filePath
	if (!targetPath) {
		return
	}

	activeHydrationPromise = (async () => {
		try {
			const resolved = await resolveLivelyWallpaper(targetPath)
			if (resolved) {
				state.assetUrls[targetPath] = resolved.assetUrl
				state.assetUrls[resolved.filePath] = resolved.assetUrl
			} else if (state.preferred.filePath === targetPath) {
				setPreferred({ ...DEFAULT_LIVELY_WALLPAPER_CONFIG })
			}
		} catch (err) {
			console.warn('Failed to resolve lively wallpaper on startup:', err)
		} finally {
			activeHydrationPromise = null
		}
	})()

	return activeHydrationPromise
}

async function importWallpaper(sourcePath: string): Promise<LivelyWallpaperAsset> {
	const imported = await importLivelyWallpaper(sourcePath)
	state.mediaError = null
	state.assetUrls[imported.filePath] = imported.assetUrl
	return imported
}

function setPreferred(next: LivelyWallpaperConfig): void {
	const normalized = normalizeLivelyWallpaperConfig(next)
	if (normalized.filePath !== state.preferred.filePath || !normalized.filePath) {
		state.mediaError = null
	}
	state.preferred = normalized
	persistWallpaperConfig(normalized)
}

function setPreview(next: LivelyWallpaperConfig | null): void {
	const prevPath = (state.preview ?? state.preferred).filePath
	state.preview = next ? normalizeLivelyWallpaperConfig(next) : null
	const nextPath = (state.preview ?? state.preferred).filePath
	if (nextPath !== prevPath || !nextPath) {
		state.mediaError = null
	}
}

function setMediaError(code: 'codec' | 'network' | 'unknown' | null): void {
	state.mediaError = code
}

function getAssetUrl(filePath: string | null | undefined): string | null {
	if (!filePath) return null
	return state.assetUrls[filePath] ?? null
}

async function cleanupUnusedWallpapers(keepFilePath: string | null): Promise<void> {
	try {
		await cleanupLivelyWallpapers(keepFilePath)
	} catch (err) {
		console.warn('Failed to cleanup orphaned lively wallpapers:', err)
	}
}

const store = reactive({
	preferred: computed(() => state.preferred),
	preview: computed(() => state.preview),
	active,
	activeAssetUrl,
	hasWallpaper,
	mediaError: computed(() => state.mediaError),
	hydrateWallpaper,
	importWallpaper,
	setPreferred,
	setPreview,
	setMediaError,
	getAssetUrl,
	cleanupUnusedWallpapers,
})

export function useLivelyWallpaper() {
	return store
}
