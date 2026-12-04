<script setup lang="ts">
import { computed, onMounted, onScopeDispose, ref } from 'vue'

import {
	getLiquidGlassDisplacementMaps,
	isChromiumWebView,
	type LiquidGlassDisplacementMaps,
	REDUCED_REFRACTION_MEDIA_QUERIES,
	supportsBackdropUrlDisplacement,
} from './displacement'

const maps = ref<LiquidGlassDisplacementMaps | null>(null)
let cleanupMediaListeners: (() => void) | undefined

interface FilterSpec {
	id: string
	href: string
	scale: number
}

const filterSpecs = computed<FilterSpec[]>(() => {
	if (!maps.value) return []
	return [
		{ id: 'lg-refract-pill', href: maps.value.pill, scale: 14 },
		{ id: 'lg-refract-panel', href: maps.value.panel, scale: 16 },
	]
})

function syncRefractionAttribute() {
	if (typeof document === 'undefined') return
	if (!supportsBackdropUrlDisplacement()) {
		document.documentElement.dataset.lgRefraction = 'off'
		return
	}

	if (!maps.value) {
		maps.value = getLiquidGlassDisplacementMaps()
	}
	document.documentElement.dataset.lgRefraction = maps.value ? 'on' : 'off'
}

onMounted(() => {
	syncRefractionAttribute()
	if (!isChromiumWebView()) {
		return
	}

	const queries = REDUCED_REFRACTION_MEDIA_QUERIES.map((query) => window.matchMedia(query))
	for (const query of queries) {
		query.addEventListener('change', syncRefractionAttribute)
	}
	cleanupMediaListeners = () => {
		for (const query of queries) {
			query.removeEventListener('change', syncRefractionAttribute)
		}
	}
})

onScopeDispose(() => {
	cleanupMediaListeners?.()
	if (typeof document !== 'undefined') {
		delete document.documentElement.dataset.lgRefraction
	}
})
</script>

<template>
	<svg
		v-if="filterSpecs.length > 0"
		class="lg-svg-defs"
		width="0"
		height="0"
		aria-hidden="true"
		focusable="false"
	>
		<defs>
			<filter
				v-for="spec in filterSpecs"
				:id="spec.id"
				:key="spec.id"
				x="0%"
				y="0%"
				width="100%"
				height="100%"
				color-interpolation-filters="sRGB"
			>
				<feImage
					:href="spec.href"
					x="0%"
					y="0%"
					width="100%"
					height="100%"
					preserveAspectRatio="none"
					result="dispMap"
				/>
				<feDisplacementMap
					in="SourceGraphic"
					in2="dispMap"
					:scale="spec.scale"
					xChannelSelector="R"
					yChannelSelector="G"
				/>
			</filter>
		</defs>
	</svg>
</template>

<style scoped>
.lg-svg-defs {
	position: fixed;
	pointer-events: none;
	opacity: 0;
	overflow: hidden;
}
</style>
