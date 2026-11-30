import { computed, reactive } from 'vue'

import {
	cancelWallpaperTranscode,
	cleanupLivelyWallpapers,
	getLivelyWallpaperConfig,
	importLivelyWallpaper,
	type LivelyWallpaperAsset,
	type LivelyWallpaperKind,
	type PersistedLivelyWallpaperConfig,
	resolveLivelyWallpaper,
	saveLivelyWallpaperConfig,
	transcodeWallpaperVideo,
} from '@/platform/wallpaper.ts'

export type { LivelyWallpaperAsset, LivelyWallpaperKind, PersistedLivelyWallpaperConfig }

export type LivelyWallpaperMediaError =
	| 'codec'
	| 'ffmpeg-missing'
	| 'transcode-failed'
	| 'network'
	| 'unknown'

export interface MediaProbeResult {
	ok: boolean
	status: number | null
	contentType: string | null
	error?: string
}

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

const inFlightTranscodes = new Map<string, Promise<LivelyWallpaperAsset | null>>()
const transcodedPaths = new Set<string>()
const failedTranscodePaths = new Set<string>()
const needsTranscodeByPath = new Map<string, boolean>()

function isLoopbackMediaUrl(url: string | null | undefined): boolean {
	return Boolean(url && url.startsWith('http://127.0.0.1:'))
}

const state = reactive<{
	preferred: LivelyWallpaperConfig
	preview: LivelyWallpaperConfig | null
	assetUrls: Record<string, string>
	mediaError: LivelyWallpaperMediaError | null
	transcoding: boolean
	transcodingFilePath: string | null
	lastTranscoded: { fromPath: string; asset: LivelyWallpaperAsset } | null
}>({
	preferred: initialPreferred,
	preview: null,
	assetUrls: {},
	mediaError: null,
	transcoding: false,
	transcodingFilePath: null,
	lastTranscoded: null,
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

function toPersistedWallpaperConfig(
	config: LivelyWallpaperConfig,
): PersistedLivelyWallpaperConfig | null {
	if (!config.filePath || !config.kind) {
		return null
	}
	return {
		filePath: config.filePath,
		fileName: config.fileName,
		kind: config.kind,
		brightness: config.brightness,
		blur: config.blur,
		volume: config.volume,
		muted: config.muted,
	}
}

async function hydrateWallpaper(): Promise<void> {
	if (activeHydrationPromise) {
		return activeHydrationPromise
	}

	activeHydrationPromise = (async () => {
		try {
			if (!state.preferred.filePath) {
				try {
					const persisted = await getLivelyWallpaperConfig()
					if (persisted?.filePath) {
						const restored = normalizeLivelyWallpaperConfig(persisted)
						state.preferred = restored
						persistWallpaperConfig(restored)
					}
				} catch (err) {
					console.warn('Failed to load persisted lively wallpaper config from disk:', err)
				}
			}

			const targetPath = state.preferred.filePath
			if (!targetPath) {
				return
			}
			if (isLoopbackMediaUrl(state.assetUrls[targetPath])) {
				return
			}

			const resolved = await resolveLivelyWallpaper(targetPath)
			if (resolved) {
				state.assetUrls[targetPath] = resolved.assetUrl
				state.assetUrls[resolved.filePath] = resolved.assetUrl
				needsTranscodeByPath.set(resolved.filePath, Boolean(resolved.needsTranscode))
				if (resolved.filePath !== targetPath && state.preferred.filePath === targetPath) {
					await savePreferred({
						...state.preferred,
						filePath: resolved.filePath,
						kind: resolved.kind,
					})
				}
			} else if (state.preferred.filePath === targetPath) {
				console.warn('Saved lively wallpaper could not be resolved on disk:', targetPath)
				state.mediaError = 'network'
			}
		} catch (err) {
			console.warn('Failed to resolve lively wallpaper on startup:', err)
			state.mediaError = 'network'
		} finally {
			activeHydrationPromise = null
		}
	})()

	return activeHydrationPromise
}

async function importWallpaper(sourcePath: string): Promise<LivelyWallpaperAsset> {
	state.transcoding = false
	state.transcodingFilePath = null
	const imported = await importLivelyWallpaper(sourcePath)
	state.mediaError = null
	failedTranscodePaths.delete(imported.filePath)
	state.assetUrls[imported.filePath] = imported.assetUrl
	needsTranscodeByPath.set(imported.filePath, Boolean(imported.needsTranscode))
	return imported
}

function needsTranscode(filePath: string | null | undefined): boolean {
	if (!filePath) return false
	if (transcodedPaths.has(filePath)) return false
	if (filePath.toLowerCase().endsWith('.mkv')) return true
	return Boolean(needsTranscodeByPath.get(filePath))
}

function hasAttemptedTranscode(filePath: string | null | undefined): boolean {
	if (!filePath) return false
	return (
		transcodedPaths.has(filePath) ||
		failedTranscodePaths.has(filePath) ||
		inFlightTranscodes.has(filePath)
	)
}

async function probeMediaUrl(url: string | null | undefined): Promise<MediaProbeResult> {
	if (!isLoopbackMediaUrl(url) || !url) {
		return { ok: false, status: null, contentType: null, error: 'not-loopback' }
	}

	const controller = new AbortController()
	const timer = setTimeout(() => controller.abort(), 4000)

	try {
		let response = await fetch(url, {
			method: 'HEAD',
			cache: 'no-store',
			signal: controller.signal,
		})
		if (response.status === 405) {
			response = await fetch(url, {
				method: 'GET',
				headers: { Range: 'bytes=0-0' },
				cache: 'no-store',
				signal: controller.signal,
			})
		}
		const result: MediaProbeResult = {
			ok: response.status === 200 || response.status === 206,
			status: response.status,
			contentType: response.headers.get('content-type'),
		}
		console.info('[lively-wallpaper] probeMediaUrl result:', { url, ...result })
		return result
	} catch (err) {
		const message = err instanceof Error ? err.message : String(err)
		console.error('[lively-wallpaper] probeMediaUrl failed:', { url, error: message })
		return { ok: false, status: null, contentType: null, error: message }
	} finally {
		clearTimeout(timer)
	}
}

async function cancelTranscode(): Promise<void> {
	state.transcoding = false
	state.transcodingFilePath = null
	try {
		await cancelWallpaperTranscode()
	} catch {
		// Safe no-op outside Tauri runtime
	}
}

async function ensurePlayableVideo(
	filePath: string | null | undefined,
	preferredFileName?: string | null,
	options?: { force?: boolean },
): Promise<LivelyWallpaperAsset | null> {
	if (!filePath) return null
	if (transcodedPaths.has(filePath) || failedTranscodePaths.has(filePath)) {
		return null
	}
	const assetUrl = getAssetUrl(filePath)
	if (!isLoopbackMediaUrl(assetUrl)) {
		return null
	}
	if (!needsTranscode(filePath) && !options?.force) {
		return null
	}

	const existing = inFlightTranscodes.get(filePath)
	if (existing) {
		return existing
	}

	const job = (async () => {
		state.transcoding = true
		state.transcodingFilePath = filePath
		state.mediaError = null

		try {
			const displayName =
				preferredFileName ??
				(state.preview?.filePath === filePath ? state.preview.fileName : null) ??
				(state.preferred.filePath === filePath ? state.preferred.fileName : null)
			const asset = await transcodeWallpaperVideo(filePath, displayName)
			state.assetUrls[asset.filePath] = asset.assetUrl
			transcodedPaths.add(filePath)
			transcodedPaths.add(asset.filePath)
			needsTranscodeByPath.set(filePath, false)
			needsTranscodeByPath.set(asset.filePath, false)
			state.mediaError = null

			if (state.preview?.filePath === filePath) {
				state.preview = {
					...state.preview,
					filePath: asset.filePath,
					kind: 'video',
				}
			}

			if (state.preferred.filePath === filePath) {
				await savePreferred({
					...state.preferred,
					filePath: asset.filePath,
					kind: 'video',
				})
				void cleanupUnusedWallpapers(asset.filePath)
			}

			state.lastTranscoded = { fromPath: filePath, asset }
			return asset
		} catch (err) {
			const msg = err instanceof Error ? err.message : String(err)
			if (msg.includes('WALLPAPER_TRANSCODE_CANCELLED')) {
				return null
			}
			failedTranscodePaths.add(filePath)
			state.mediaError = msg.includes('WALLPAPER_FFMPEG_NOT_FOUND')
				? 'ffmpeg-missing'
				: 'transcode-failed'
			console.error('Failed to transcode lively wallpaper video:', err)
			return null
		} finally {
			inFlightTranscodes.delete(filePath)
			if (state.transcodingFilePath === filePath) {
				state.transcoding = false
				state.transcodingFilePath = null
			}
		}
	})()

	inFlightTranscodes.set(filePath, job)
	return job
}

function applyPreferredConfig(next: LivelyWallpaperConfig): PersistedLivelyWallpaperConfig | null {
	const normalized = normalizeLivelyWallpaperConfig(next)
	if (normalized.filePath !== state.preferred.filePath || !normalized.filePath) {
		state.mediaError = null
	}
	state.preferred = normalized
	persistWallpaperConfig(normalized)
	return toPersistedWallpaperConfig(normalized)
}

function setPreferred(next: LivelyWallpaperConfig): void {
	const persisted = applyPreferredConfig(next)
	void saveLivelyWallpaperConfig(persisted).catch((err) => {
		console.warn('Failed to persist lively wallpaper config to disk:', err)
	})
}

async function savePreferred(next: LivelyWallpaperConfig): Promise<void> {
	const persisted = applyPreferredConfig(next)
	try {
		await saveLivelyWallpaperConfig(persisted)
	} catch (err) {
		console.warn('Failed to persist lively wallpaper config to disk:', err)
	}
}

function setPreview(next: LivelyWallpaperConfig | null): void {
	const prevPath = (state.preview ?? state.preferred).filePath
	state.preview = next ? normalizeLivelyWallpaperConfig(next) : null
	const nextPath = (state.preview ?? state.preferred).filePath
	if (nextPath !== prevPath || !nextPath) {
		state.mediaError = null
	}
}

function setMediaError(code: LivelyWallpaperMediaError | null): void {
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
	transcoding: computed(() => state.transcoding),
	transcodingFilePath: computed(() => state.transcodingFilePath),
	lastTranscoded: computed(() => state.lastTranscoded),
	hydrateWallpaper,
	importWallpaper,
	needsTranscode,
	hasAttemptedTranscode,
	probeMediaUrl,
	ensurePlayableVideo,
	cancelTranscode,
	setPreferred,
	savePreferred,
	setPreview,
	setMediaError,
	getAssetUrl,
	cleanupUnusedWallpapers,
})

export function useLivelyWallpaper() {
	return store
}
