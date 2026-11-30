import { computed, reactive } from 'vue'

import { get_ads_blocked, set_ads_blocked } from '@/helpers/ads.js'

export const BLOCK_ADS_STORAGE_KEY = 'modrinth-block-ads'

function readStoredBlocked(): boolean {
	if (typeof window === 'undefined') return false
	try {
		return window.localStorage.getItem(BLOCK_ADS_STORAGE_KEY) === 'true'
	} catch {
		return false
	}
}

function persistBlocked(blocked: boolean): void {
	if (typeof window === 'undefined') return
	try {
		if (blocked) {
			window.localStorage.setItem(BLOCK_ADS_STORAGE_KEY, 'true')
		} else {
			window.localStorage.removeItem(BLOCK_ADS_STORAGE_KEY)
		}
	} catch {
		// Ignore localStorage quota/private-mode errors
	}
}

const state = reactive<{
	blocked: boolean
}>({
	blocked: readStoredBlocked(),
})

let activeHydration: Promise<void> | null = null
let mutationQueue: Promise<void> = Promise.resolve()
let mutationEpoch = 0

async function hydrateAdBlocker(): Promise<void> {
	if (activeHydration) {
		return activeHydration
	}

	const startEpoch = mutationEpoch
	activeHydration = (async () => {
		try {
			const backendBlocked = await get_ads_blocked()
			if (typeof backendBlocked === 'boolean' && mutationEpoch === startEpoch) {
				state.blocked = backendBlocked
				persistBlocked(backendBlocked)
			}
		} catch (err) {
			console.warn('Failed to hydrate ad blocker state:', err)
		} finally {
			activeHydration = null
		}
	})()

	return activeHydration
}

function setBlocked(blocked: boolean): Promise<void> {
	const targetEpoch = ++mutationEpoch
	const nextTask = mutationQueue
		.catch(() => undefined)
		.then(async () => {
			await set_ads_blocked(blocked)
			if (mutationEpoch === targetEpoch) {
				state.blocked = blocked
				persistBlocked(blocked)
			}
		})

	mutationQueue = nextTask.catch(() => undefined)
	return nextTask
}

const store = reactive({
	blocked: computed(() => state.blocked),
	hydrateAdBlocker,
	setBlocked,
})

export function useAdBlocker() {
	return store
}
