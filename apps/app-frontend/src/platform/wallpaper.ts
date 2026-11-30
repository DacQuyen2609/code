import { invoke } from '@tauri-apps/api/core'

export type LivelyWallpaperKind = 'image' | 'video'

export interface LivelyWallpaperAsset {
	filePath: string
	assetUrl: string
	fileName: string
	kind: LivelyWallpaperKind
	needsTranscode?: boolean
}

export interface PersistedLivelyWallpaperConfig {
	filePath: string
	fileName: string | null
	kind: LivelyWallpaperKind
	brightness: number
	blur: number
	volume: number
	muted: boolean
}

export function getWallpaperServerUrl(): Promise<string> {
	return invoke<string>('plugin:wallpaper|get_wallpaper_server_url')
}

export function getLivelyWallpaperConfig(): Promise<PersistedLivelyWallpaperConfig | null> {
	return invoke<PersistedLivelyWallpaperConfig | null>(
		'plugin:wallpaper|get_lively_wallpaper_config',
	)
}

export function saveLivelyWallpaperConfig(
	config: PersistedLivelyWallpaperConfig | null,
): Promise<void> {
	return invoke<void>('plugin:wallpaper|save_lively_wallpaper_config', { config })
}

export function importLivelyWallpaper(sourcePath: string): Promise<LivelyWallpaperAsset> {
	return invoke<LivelyWallpaperAsset>('plugin:wallpaper|import_lively_wallpaper', {
		sourcePath,
	})
}

export function resolveLivelyWallpaper(filePath: string): Promise<LivelyWallpaperAsset | null> {
	return invoke<LivelyWallpaperAsset | null>('plugin:wallpaper|resolve_lively_wallpaper', {
		filePath,
	})
}

export function transcodeWallpaperVideo(
	filePath: string,
	fileName?: string | null,
): Promise<LivelyWallpaperAsset> {
	return invoke<LivelyWallpaperAsset>('plugin:wallpaper|transcode_wallpaper_video', {
		filePath,
		fileName: fileName ?? null,
	})
}

export function cancelWallpaperTranscode(): Promise<void> {
	return invoke<void>('plugin:wallpaper|cancel_wallpaper_transcode')
}

export function cleanupLivelyWallpapers(keepFilePath: string | null): Promise<void> {
	return invoke<void>('plugin:wallpaper|cleanup_lively_wallpapers', {
		keepFilePath,
	})
}
