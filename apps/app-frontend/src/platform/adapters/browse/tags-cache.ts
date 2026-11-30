import type { Labrinth } from '@modrinth/api-client'

import { get_categories, get_game_versions, get_loaders } from '@/helpers/tags'

export interface CachedBrowseTags {
	categories: Labrinth.Tags.v2.Category[]
	loaders: Labrinth.Tags.v2.Loader[]
	gameVersions: Labrinth.Tags.v2.GameVersion[]
}

let cachedTags: CachedBrowseTags | null = null
let inFlightPromise: Promise<CachedBrowseTags> | null = null

export function getCachedBrowseTags(): CachedBrowseTags {
	return (
		cachedTags ?? {
			categories: [],
			loaders: [],
			gameVersions: [],
		}
	)
}

export function hasCachedBrowseTags(): boolean {
	return cachedTags !== null
}

export async function preloadBrowseTags(
	onError?: (err: unknown) => void,
): Promise<CachedBrowseTags> {
	if (cachedTags) {
		return cachedTags
	}
	if (inFlightPromise) {
		return inFlightPromise
	}

	inFlightPromise = Promise.all([
		get_categories().catch((err) => {
			onError?.(err)
			return [] as Labrinth.Tags.v2.Category[]
		}),
		get_loaders().catch((err) => {
			onError?.(err)
			return [] as Labrinth.Tags.v2.Loader[]
		}),
		get_game_versions().catch((err) => {
			onError?.(err)
			return [] as Labrinth.Tags.v2.GameVersion[]
		}),
	])
		.then(([categories, loaders, gameVersions]) => {
			const result: CachedBrowseTags = {
				categories: Array.isArray(categories) ? categories : [],
				loaders: Array.isArray(loaders) ? loaders : [],
				gameVersions: Array.isArray(gameVersions) ? gameVersions : [],
			}
			if (
				result.categories.length > 0 ||
				result.loaders.length > 0 ||
				result.gameVersions.length > 0
			) {
				cachedTags = result
			}
			return result
		})
		.finally(() => {
			inFlightPromise = null
		})

	return inFlightPromise
}
