<script setup lang="ts">
import type { Labrinth } from '@modrinth/api-client'
import { ServerStackIcon } from '@modrinth/assets'
import { injectModrinthClient, ServersManagePageIndex } from '@modrinth/ui'
import { useQuery } from '@tanstack/vue-query'
import { computed, onActivated } from 'vue'

import { config } from '@/config'
import { useRootBreadcrumb } from '@/shared/breadcrumbs'

defineOptions({
	name: 'HostingServersPage',
})

const stripePublishableKey = (config.stripePublishableKey as string) || ''

const client = injectModrinthClient()

const breadcrumb = useRootBreadcrumb({
	slot: 'root',
	id: 'servers',
	label: 'Hosting',
	to: '/hosting/manage/',
	visual: { type: 'icon', component: ServerStackIcon },
})

onActivated(breadcrumb.reset)

const { data: products } = useQuery({
	queryKey: ['billing', 'products'],
	queryFn: () => client.labrinth.billing_internal.getProducts(),
})

const resolvedProducts = computed<Labrinth.Billing.Internal.Product[]>(() => products.value ?? [])
</script>

<template>
	<div class="hosting-servers-shell flex min-h-full w-full flex-col">
		<ServersManagePageIndex
			:stripe-publishable-key="stripePublishableKey"
			:products="resolvedProducts"
		/>
	</div>
</template>

<style scoped>
.hosting-servers-shell :deep([data-pyro-server-list-root].h-full) {
	flex: 1 0 auto;
	height: auto;
	min-height: 100%;
}

.hosting-servers-shell :deep([data-pyro-server-list-root].h-full > .grow) {
	height: auto;
	width: 100%;
}
</style>
