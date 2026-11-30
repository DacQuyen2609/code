import vue from '@vitejs/plugin-vue'
import { existsSync, readFileSync } from 'fs'
import type { IncomingHttpHeaders } from 'http'
import { resolve } from 'path'
import { defineConfig, type Plugin } from 'vite'
import svgLoader from 'vite-svg-loader'

import tauriConf from '../app/tauri.conf.json'

const projectRootDir = resolve(__dirname)
const appLibEnvDir = resolve(projectRootDir, '../../packages/app-lib')
const apiClientSource = resolve(projectRootDir, '../../packages/api-client/src/index.ts')

// Load .env from app-lib manually instead of using Vite's envDir, which would auto-load .env.local and override values
const envFilePath = resolve(appLibEnvDir, '.env')
if (existsSync(envFilePath)) {
	for (const line of readFileSync(envFilePath, 'utf-8').split('\n')) {
		const trimmed = line.trim()
		if (!trimmed || trimmed.startsWith('#')) continue
		const eqIndex = trimmed.indexOf('=')
		if (eqIndex === -1) continue
		const key = trimmed.slice(0, eqIndex)
		const value = trimmed.slice(eqIndex + 1)
		if (!(key in process.env)) {
			process.env[key] = value
		}
	}
}

const devCspHeader = Object.entries(tauriConf.app.security.csp)
	.map(([directive, sources]) => {
		if (directive === 'connect-src') {
			const list = Array.isArray(sources) ? [...sources] : [sources]
			list.push('ws://localhost:1420')
			return `${directive} ${list.join(' ')}`
		}

		return Array.isArray(sources) ? `${directive} ${sources.join(' ')}` : `${directive} ${sources}`
	})
	.join('; ')

function isHtmlDocumentRequest(url: string | undefined, headers: IncomingHttpHeaders): boolean {
	const pathname = (url ?? '/').split('?')[0]
	if (pathname === '/' || pathname.endsWith('.html') || headers['sec-fetch-dest'] === 'document') {
		return true
	}

	return (
		typeof headers.accept === 'string' &&
		headers.accept.includes('text/html') &&
		!/\.[a-z0-9]+$/i.test(pathname)
	)
}

function tauriDevCspPlugin(): Plugin {
	return {
		name: 'tauri-dev-csp-no-stale-304',
		configureServer(server) {
			server.middlewares.use((req, res, next) => {
				res.setHeader('content-security-policy', devCspHeader)

				if (isHtmlDocumentRequest(req.url, req.headers)) {
					delete req.headers['if-none-match']
					delete req.headers['if-modified-since']

					const originalSetHeader = res.setHeader.bind(res)
					res.setHeader = ((name: string, value: number | string | readonly string[]) => {
						const lower = name.toLowerCase()
						if (lower === 'etag') {
							return res
						}
						if (lower === 'cache-control') {
							return originalSetHeader(name, 'no-store')
						}
						return originalSetHeader(name, value)
					}) as typeof res.setHeader

					res.setHeader('cache-control', 'no-store')
				}

				next()
			})
		},
	}
}

// https://vitejs.dev/config/
export default defineConfig({
	css: {
		preprocessorOptions: {
			scss: {
				// TODO: dont forget about this
				silenceDeprecations: ['import'],
			},
		},
	},
	resolve: {
		alias: [
			{
				find: '@modrinth/api-client',
				replacement: apiClientSource,
			},
			{
				find: '@',
				replacement: resolve(projectRootDir, 'src'),
			},
		],
	},
	plugins: [
		tauriDevCspPlugin(),
		vue(),
		svgLoader({
			svgoConfig: {
				plugins: [
					{
						name: 'preset-default',
						params: {
							overrides: {
								removeViewBox: false,
								cleanupIds: {
									minify: false,
								},
							},
						},
					},
				],
			},
		}),
	],

	// Vite options tailored for Tauri development and only applied in `tauri dev` or `tauri build`
	// prevent vite from obscuring rust errors
	clearScreen: false,
	// tauri expects a fixed port, fail if that port is not available
	server: {
		port: 1420,
		strictPort: true,
		headers: {
			'content-security-policy': devCspHeader,
		},
	},
	// to make use of `TAURI_ENV_DEBUG` and other env variables
	// https://v2.tauri.app/reference/environment-variables/#tauri-cli-hook-commands
	envPrefix: ['VITE_', 'TAURI_', 'MODRINTH_', 'SHARED_INSTANCES_'],
	build: {
		rolldownOptions: {
			onwarn(warning, defaultHandler) {
				if (warning.code === 'INEFFECTIVE_DYNAMIC_IMPORT') return
				defaultHandler(warning)
			},
		},
		// Tauri supports es2021
		target: process.env.TAURI_ENV_PLATFORM == 'windows' ? 'chrome105' : 'safari13', // eslint-disable-line turbo/no-undeclared-env-vars
		// don't minify for debug builds
		minify: !process.env.TAURI_ENV_DEBUG, // eslint-disable-line turbo/no-undeclared-env-vars
		// produce sourcemaps for debug builds
		sourcemap: !!process.env.TAURI_ENV_DEBUG, // eslint-disable-line turbo/no-undeclared-env-vars
	},
})
