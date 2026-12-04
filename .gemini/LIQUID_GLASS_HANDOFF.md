# Liquid Glass UI Theme — Session Handoff

## Current State
- **Git Branch:** `ui-liquid-glass`
- **Base Commit:** `d4fa5a9df9ea46c2c7b624d95c1b702f20a30372`
- **Phase:** Phase 6 + Bugfix Pass + HEVC Auto-Transcode / Discover Perf + Loopback HTTP Hardening, Persistence & Dev CSP Cache Fix — **Complete** (verified tests, builds, and checks).
- **Plan / Spec Artifact:** [`.gemini/LIQUID_GLASS_PLAN.md`](.gemini/LIQUID_GLASS_PLAN.md)

## Completed Tasks
- [x] **Step 0 — Plan & Spec Persisted:** Committed in `9a77d7910`.
- [x] **Phase 2 — Optical Prototype:** Verified build & committed in `56394454f`.
- [x] **Phase 3 Wave 1 — Agent 1 & Agent 2:** Settings, boot hydration, SVG filters, and scoped `liquid-glass.scss` committed in `f0dbb5d58`.
- [x] **Phase 3 Wave 2 — Agent 3 (Visual & Animation Guard):** Audited modals, stacking contexts, avatars/ads, animations, and 4-mode contrast (`01de81c68`).
- [x] **Phase 4 — Code Review, `ponytail-audit`, Review Fixes & Verification:** Committed in `7ae6c2ae1`.
- [x] **Dev Startup Window Visibility Hardening (`show_window`):** Committed in `d1ed793c3` (`apps/app/src/main.rs`, `apps/app-frontend/src/App.vue`, `apps/app/tauri.conf.json`).
- [x] **Phase 5 Audit & Gate 1 Approved:** Appended Section 5 (Apple HIG Liquid Glass audit + Optical Redesign Plan) to `.gemini/LIQUID_GLASS_PLAN.md`.
- [x] **Step 5.1 — Fix Right Sidebar Overlap Bug:** Committed in `794d931a9` (`promotion.vue`, `sidebar/index.vue`).
- [x] **Step 5.2 — Physics-Based SVG `<feDisplacementMap>` Bezel Refraction Pipeline:** Committed in `b56de232a` (`liquid-glass-displacement.ts`, `liquid-glass-filters.vue`, `Skins.vue`).
- [x] **Step 5.3 — Redesign Optical Liquid Glass Stylesheet (`liquid-glass.scss`):** Committed in `093fe3818` (`liquid-glass.scss` across all 4 color modes + WebView2 `data-lg-refraction="on"` + all flat content/table/skin/nav surfaces + fallbacks).
- [x] **Step 5.4 — Review Fixes, Final Verification & Handoff:**
  - Refactored `liquid-glass-filters` into component folder `apps/app-frontend/src/app/shell/liquid-glass-filters/{index.vue,displacement.ts}` (`standards/frontend/COMPONENT_STRUCTURE.md`), updated `App.vue:74` import path, switched cleanup to `onScopeDispose`, shared `isChromiumWebView()` / `REDUCED_REFRACTION_MEDIA_QUERIES`, and made displacement map generation lazy after `supportsBackdropUrlDisplacement()`.
  - Fixed review findings in `liquid-glass.scss` & `sidebar/index.vue`: removed nested/stretched SVG backdrop maps on `.app-title-bar .border-surface-5.rounded-xl`, nested `.button-frame--base` chips (removed `#lg-refract-chip`), sticky headers, wide `.skin-demo-floating-bar`, tooltips, and `MultiSelect` `.sticky.z-10`; dropped `.app-viewport` restriction for `ManagedContentModal` filter buttons & `ContentCardTable flat`; fixed `DropdownFilterBar` `.button-frame--outlined` `!important` trigger styles, scrollable `[role='menu'].fixed.overflow-y-auto`, and Light/Retro selected contrast selectors; added CSS `border` rules on borderless buttons/cards/listboxes so borders survive `advancedRendering: false`; preserved `WorldItem` blue lock badge; fixed `sidebar/index.vue` `h-[calc(100%-1px)]` alignment with native ad overlay; fixed disabled "Add skin" hover and popover arrow seam; extracted `@mixin lg-sticky-table-rows`, streamlined `@mixin lg-opaque-fallback-surfaces` with exact mode specificity, and removed unused tokens (`--lg-rim-shadow`, `--lg-backdrop-subtle`, `--lg-backdrop-chip`).

## Completed Tasks (Phase 6 — Steps 6.1–6.5)
- **Step 6.1 (`58f2ba66d`) — Optical Liquid Glass & Motion Overhaul:** Rebuilt Liquid Glass SVG bezel displacement (`bezelDepth: 0.08`, `bezelWidth: 0.14–0.16`, chromatic aberration with neutral center), added non-nested `NavTabs` sliding backdrop (`::before` on `nav.rounded-full.bg-bg-raised`) and spring-physics `nav-lens.vue` navbar droplet, added rAF-throttled `--mx`/`--my` pointer sheen (`use-pointer-sheen.ts`) and `scale(0.96)` tactile press physics, and overhauled `liquid-glass.scss` for low-blur optical transmission (`3px–12px`) + wallpaper-active transparency.
- **Step 6.2 (`da213cee5`) — Lively Wallpaper Rust Storage & Tauri Scope:** Updated `apps/app/tauri.conf.json` (`assetProtocol.scope` for `$APPDATA/wallpapers/*`, `$APPCONFIG/wallpapers/*`, `$CONFIG/wallpapers/*`, plus `csp.img-src` / `csp.media-src` for `asset:` / `http://asset.localhost` / `https://asset.localhost` / `blob:`), created `apps/app/src/api/wallpaper.rs` (`import_lively_wallpaper`, `resolve_lively_wallpaper`, `cleanup_lively_wallpapers`, `ensure_wallpapers_scope`), and wired `wallpaper` into `api/mod.rs`, `main.rs`, `build.rs`, and `capabilities/plugins.json`.
- **Step 6.3 (`29cc504d9`) — Lively Wallpaper Frontend Layer & Appearance UI:** Added `pickWallpaperFile()`, `platform/wallpaper.ts`, `use-lively-wallpaper.ts` store + `theme-boot.js` pre-paint `data-has-wallpaper` hydration, top-level `<LivelyWallpaper />` layer (`z-index: 0`, muted-default video + gesture audio unlock + minimize/hidden auto-pause + `Default`-when-wallpaper-active Q1 rule), `LivelyWallpaperSettings` live preview/Save/Reset UI directly below `UiThemeSelector`, and moved `[data-has-wallpaper='true']` cascade override after `.retro-mode` in `liquid-glass.scss`.
- **Step 6.4 (`f5c83c211`) — `Block ADS` Toggle:** Added `$APPDATA/block-ads.json` persistence, `AdsState.blocked` hard gate across refresh/init/consent, `get_ads_blocked` / `set_ads_blocked` in `apps/app/src/api/ads.rs` + `apps/app/build.rs`, `use-ad-blocker.ts` + `App.vue` sidebar/consent gating, optional `<slot name="after-toggles" />` in `packages/ui/src/layouts/shared/appearance-settings/layout.vue`, bottom `Block ADS` toggle row in `appearance-settings.vue`, and `intl:extract` localization keys.
- **Step 6.5 — Review Fixes & Final Verification:**
  - `Phase 6 Spec Reviewer` + `Phase 6 Ponytail Reviewer` + `Phase 6 Standards Reviewer` fixes applied:
    - Fixed `<Slider size="md">` → `<Slider size="medium">` across Brightness, Blur, and Volume sliders in `lively-wallpaper-settings.vue` (`InputSize` compatibility), switched mute button to `<IconButton :circular="false" ...>`, stabilized loading button label, used `bg-surface-2`, fixed `clearWallpaper()` to reset cleanly to `DEFAULT_LIVELY_WALLPAPER_CONFIG`, and added epoch/unmount cancellation on in-flight `selectWallpaperMedia()`.
    - Fixed `nav-lens.vue` + `liquid-glass.scss` under `prefers-reduced-motion: reduce`, `prefers-reduced-transparency: reduce`, and `prefers-contrast: more` so active/subpage navbar indicators remain visible, and added `isDisposed` post-`nextTick` cancellation.
    - Guarded `syncVideoPlayback()` post-`await` transitions with a monotonic generation token to prevent listener leaks or minimized resume races; moved `lively-wallpaper/index.vue` → `lively-wallpaper.vue`, replaced legacy surface variables with `--surface-1` / `--surface-3`, moved `dataset.hasWallpaper` `watchEffect` inside component scope, and moved `convertFileSrc` wrapper into `platform/wallpaper.ts`.
    - Serialized Rust `set_ads_blocked` / `init_ads_window` / `hide_ads_window` with `AdsControlMutex` (`apps/app/src/api/ads.rs`), frontend `setBlocked`/`hydrateAdBlocker` epochs (`use-ad-blocker.ts`), and `App.vue` ad window watcher queue; replaced async `std::fs::canonicalize` and `tokio::fs::canonicalize` verbatim `\\?\` paths in `apps/app/src/api/wallpaper.rs` with async `theseus::prelude::canonicalize` (`dunce::canonicalize`).
    - Re-extracted localization messages (`intl:extract`) to remove the unused `choosingMedia` key cleanly.

## Completed Bugfix Pass (Real-App Testing Fixes After `6b364c8c5`)
- **Bug 1 (P0 — Video Wallpapers Solid Black):**
  - Added asynchronous custom `wallpaper://` URI scheme protocol (`handle_wallpaper_protocol` in `apps/app/src/api/wallpaper.rs`, registered via `register_asynchronous_uri_scheme_protocol("wallpaper", ...)` in `apps/app/src/main.rs`) streaming managed `$APPDATA/wallpapers/` files with explicit video/image MIME types, full HTTP `Range` / `206 Partial Content` chunking, `HEAD`/`OPTIONS`, and CORS headers (`Accept-Ranges`, `Content-Range`, `Content-Length`).
  - Updated `apps/app/tauri.conf.json` (`assetProtocol.scope` with `**` globs plus `wallpaper:`/`http://wallpaper.localhost`/`https://wallpaper.localhost` on `default-src`, `img-src`, and `media-src`), updated `convertWallpaperFileSrc` (`apps/app-frontend/src/platform/wallpaper.ts`), added `mediaError` state (`use-lively-wallpaper.ts`), removed `contain: strict` / `will-change` and forced `video.load()` + `@error` diagnostics in `apps/app-frontend/src/app/shell/lively-wallpaper.vue`, and added live muted `<video>` thumbnail preview + codec/load `@error` alerts in `lively-wallpaper-settings.vue` (`apps/app-frontend/src/locales/en-US/index.json`).
- **Bug 2 (P1 — Left Nav Rail Transition Dark/Black Flash):**
  - Updated `apps/app-frontend/src/assets/stylesheets/liquid-glass.scss`: removed `url(#lg-refract-pill)` from sliding `--lg-backdrop-lens`, removed `isolation: isolate` from `.app-grid-navbar`, removed nested `backdrop-filter` and `will-change: transform` from `.lg-nav-lens` (adding a clean inner glass sheen via `::after`), suppressed all `.nav-button::before` transition fills while `[data-lg-nav-lens='active']` is enabled (preserving `@mixin lg-opaque-fallback-surfaces` fallback indicators), and softened the black active/subpage icon drop-shadow.
- **Bug 3 (P1 — `Hosting` & `Screenshots` Pushed Down Near Bottom Edge):**
  - Locked `.app-contents` (`grid-template-rows: minmax(0, 1fr)`) and `.app-viewport` (`min-height: 0`) in `apps/app-frontend/src/App.vue` + added `min-h-0` on `.app-sidebar` (`apps/app-frontend/src/app/shell/sidebar/index.vue`) so sidebar content cannot stretch `.app-viewport` past window bounds.
  - Updated `apps/app-frontend/src/pages/Screenshots.vue`, `apps/app-frontend/src/components/ui/screenshots-page/index.vue`, and `apps/app-frontend/src/platform/adapters/hosting/servers-page.vue` to use responsive `min-height: 100%; height: auto;` centering across compact and maximized window sizes without modifying `packages/ui` or `apps/frontend`.

## Completed Polish & HEVC Support Pass (After `26cff4cc8`)
- **Upgrade 1 — Automatic HEVC / H.265 & MKV Video Wallpaper Support:**
  - **Layer 1 (Native WebView2 HEVC Flag):** Added `"additionalBrowserArgs": "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --enable-features=PlatformHEVCDecoderSupport"` to `apps/app/tauri.conf.json` `main` window and synchronized `crate::api::wallpaper::WINDOWS_WEBVIEW_BROWSER_ARGS` on Windows for `ads-window` (`apps/app/src/api/ads.rs`) and `signin` (`apps/app/src/api/auth.rs`) so all WebViews sharing the default data directory match cleanly.
  - **Layer 2 (Rust Backend `ffmpeg` Transcode Fallback):** Extended `apps/app/src/api/wallpaper.rs` + `apps/app/build.rs`: accepted `.mkv` (`video/x-matroska`), added ISO BMFF HEVC box inspection (`detect_needs_transcode` scanning head/tail 512 KiB windows for `hvc1`/`hev1`/`hvcC`/`dvh1`/`dvhe`), added `find_ffmpeg()` (checking `PATH` plus WinGet `Links`/`Packages`, Chocolatey, Scoop, `C:\ffmpeg\bin`, `Program Files\ffmpeg\bin`), and implemented `transcode_wallpaper_video` (`CREATE_NO_WINDOW`, hardware-encoder trial chain `h264_nvenc` / `h264_amf` / `h264_qsv` with `libx264 -preset veryfast -crf 20 -pix_fmt yuv420p -movflags +faststart` fallback and video-only audio retry, atomic rename inside `$APPDATA/wallpapers/`).
  - **Frontend Auto-Transcode Flow:** Added `mkv` to `pickWallpaperFile` (`apps/app-frontend/src/platform/dialogs.ts`), exposed `transcodeWallpaperVideo` (`apps/app-frontend/src/platform/wallpaper.ts`), added deduplicated `ensurePlayableVideo` + `needsTranscode` state in `use-lively-wallpaper.ts`, added silent-black-frame (`videoWidth === 0`) + `@error` + 1.5s watchdog auto-transcoding in `lively-wallpaper.vue`, added inline `"Optimizing HEVC video for playback..."` status + actionable `ffmpeg` / Windows HEVC Video Extensions error messages in `lively-wallpaper-settings.vue` (`apps/app-frontend/src/locales/en-US/index.json`), and kept `appearance-settings.vue` `current.wallpaperFilePath` synced on background auto-transcode.
- **Upgrade 2 — Eliminate `Discover content` Tab-Switch Animation Stutter:**
  - Refactored `apps/app-frontend/src/app/shell/liquid-glass-motion/nav-lens.vue` to trigger GPU-only `translate3d`/`scale` sliding immediately on capture-phase click intent (`a.nav-button[href]:not(.disabled)`), cache relative `offsetLeft`/`offsetTop`/`offsetWidth`/`offsetHeight` per button (eliminating synchronous `getBoundingClientRect()` reflow during `<Suspense>` route mounting), narrow `MutationObserver` to `childList` only, and coalesce syncs via `requestAnimationFrame`.
  - Updated `apps/app-frontend/src/app/shell/liquid-glass-motion/use-pointer-sheen.ts` to cache `activeRect` between frames inside the same surface, clear/invalidate immediately on capture-phase scroll/resize, and cover onboarding buttons, news cards, and the Hosting `Learn more` pill.
  - Added `contain: layout style; content-visibility: auto; contain-intrinsic-block-size: auto 140px;` on `.project-card-container` and stripped `transition-all` / `hover:brightness-125` on Discover sidebar filter options & radio controls in `apps/app-frontend/src/assets/stylesheets/liquid-glass.scss`.
- **Upgrade 3 — Complete Unified Liquid Glass UI Sweep:**
  - Upgraded `--lg-outlined-bg` and added `--lg-red-pill-bg` / `--lg-red-pill-shadow` tokens across Dark, Light, OLED, and Retro modes (plus `--lg-outlined-bg` opaque fallback).
  - Normalized `[data-button]` active press scaling (`--tw-scale-x: 1; --tw-scale-y: 1; scale: 0.96;`), removed muddy hover brightness filters, upgraded `.button-frame--outlined` into luminous neutral / brand-emerald (`+ Install`, overriding Tailwind `!shadow-[inset_0_0_0_1px_var(--color-brand)]`) / ruby-destructive (`Clear`) Liquid Glass pills with 4-mode Light/Retro contrast overrides.
  - Styled Topbar Back/Forward `< >` buttons (`!border-surface-4`), `No instances running` capsule action buttons, bottom-left rail `[data-button].button-frame--quiet`, Right Sidebar `Playing as` (`AccountsCard` `[data-button].!bg-button-bg`), `Getting started` (`OnboardingChecklist` accordion + step pills), `News` cards (`NewsArticleCard`), Lively Wallpaper Settings card & `@modrinth/ui` `Slider` track/fill/thumb, Discover Pagination pills & ellipsis button, `DropdownFilterBar` `.group/filter-menu-button.bg-surface-4` rows, and Hosting `Learn more ->` pill.

## Completed Loopback Server & Discover Freeze Fix Pass (After `c0349eef6`)
- **Bug 1 (P0 — `MEDIA_BLOCKED` on Image & Video Wallpapers via `wallpaper://` + False/Unicode-Fragile `ffmpeg` Loop):**
  - Replaced the WebView2-blocked `wallpaper://` custom URI scheme (`handle_wallpaper_protocol` / `register_asynchronous_uri_scheme_protocol`) with an authenticated Rust loopback HTTP/1.1 media server bound strictly to `127.0.0.1:0` (`init_wallpaper_server`, `ensure_wallpaper_server_info`, `run_wallpaper_http_server`, `handle_http_connection` in `apps/app/src/api/wallpaper.rs` + `apps/app/src/main.rs`), gated by a 64-hex per-session random URL path token (`http://127.0.0.1:<port>/<token>/<safe-ascii-filename>`), serving `$APPDATA/wallpapers/` with canonical confinement, exact MIME types, `Accept-Ranges: bytes`, HTTP `206 Partial Content` streaming via `tokio::io::copy`, `HEAD`/`OPTIONS`/`416`, `Access-Control-Allow-Origin: *`, and `Cross-Origin-Resource-Policy: cross-origin`.
  - Updated `apps/app/Cargo.toml` (`tokio` features `["fs", "io-util", "net", "process", "sync", "time"]`), `apps/app/tauri.conf.json` (`http://127.0.0.1:*` in `csp.img-src` and `csp.media-src`, removed `wallpaper:` / `wallpaper.localhost`, preserved `--enable-features=PlatformHEVCDecoderSupport`), `apps/app/build.rs`, and `apps/app-frontend/src/platform/wallpaper.ts` (added `getWallpaperServerUrl` and `cancelWallpaperTranscode`; removed `convertFileSrc` / `convertWallpaperFileSrc`).
  - Enforced safe pure-ASCII filenames (`wallpaper-<millis>-<8hex>.<ext>`) for imports and transcoded outputs plus automatic one-time migration of legacy non-ASCII filenames in `resolve_lively_wallpaper`, and ran `ffprobe` (5s timeout) / `ffmpeg` (`-preset ultrafast -crf 22`, 90s timeout, `.current_dir(&canonical_dir)` + ASCII basenames, cancellable via `ACTIVE_TRANSCODE_CANCEL` watch channel).
  - Updated `apps/app-frontend/src/composables/use-lively-wallpaper.ts`, `apps/app-frontend/src/app/shell/lively-wallpaper.vue`, and `apps/app-frontend/src/features/settings/display/lively-wallpaper-settings.vue` to remove early `http://wallpaper.localhost` URL seeding, sync migrated filenames in `hydrateWallpaper()`, cancel stale transcodes via `cancelTranscode()`, and trigger auto-transcode only when serving over `http://127.0.0.1:` AND (`needsTranscode` or `MEDIA_ERR_DECODE` `code === 3`) so image/H.264/URL errors never loop into `ffmpeg`.
- **Bug 2 (P1 — ~500ms Stutter Switching to `Discover content`):**
  - Created `apps/app-frontend/src/platform/adapters/browse/tags-cache.ts` (`getCachedBrowseTags`, `hasCachedBrowseTags`, `preloadBrowseTags`) deduplicating `get_categories`, `get_loaders`, and `get_game_versions` IPC calls.
  - Refactored `apps/app-frontend/src/platform/adapters/browse/browse-page.vue`: added `defineOptions({ name: 'BrowsePage' })`, eliminated both top-level `<Suspense>` `await`s (`initInstanceContext()` runs non-blocking with `staleTime: 30_000` on `listInstances` and `watch`-driven `instance.game_version` filter updates), added `onMounted`/`onActivated`/`onDeactivated` + `syncInstanceQueryContext`, deferred `<BrowseSidebar />` `<Teleport>` mount by 2 `rAF` frames (`sidebarReady`), and gated `<CreationFlowModal>` on `browseRouteActive`.
  - Updated `apps/app-frontend/src/App.vue` to wrap `<component :is="Component"></component>` in `<KeepAlive include="BrowsePage">` inside `<Suspense>` and idle-prewarm `preloadBrowseTags()` + the `/browse/:projectType` route chunk 600ms after `stateInitialized`.
  - Added `contain: layout style;` to `.app-sidebar #sidebar-teleport-target` in `apps/app-frontend/src/assets/stylesheets/liquid-glass.scss` and confirmed zero `backdrop-filter`, SVG `url(#lg-refract-*)`, or `transition: all` rules apply to `ProjectCard` rows or filter checkboxes.

## Completed Loopback Hardening, Persistence & Video Fallback Pass (After `d4fa5a9df`)
- **Bug 1 (P0 — Loopback Wallpaper HTTP Server & CSP):**
  - Updated `apps/app/tauri.conf.json` to permit `http://127.0.0.1:*` and `http://localhost:*` across `csp.connect-src`, `csp.img-src`, and `csp.media-src`, and added `"macros"` + `"rt-multi-thread"` to `tokio` in `apps/app/Cargo.toml`.
  - Hardened `apps/app/src/api/wallpaper.rs` (`handle_http_connection`, `format_http_response_head`, `create_wallpaper_listener_and_info`): enabled `TCP_NODELAY`, HTTP/1.1 persistent keep-alive (up to 64 requests/connection, 15s idle timeout, pipelined `header_buf.drain`, clean empty EOF return without `400 Bad Request`), `Access-Control-Allow-Private-Network: true`, `Cross-Origin-Resource-Policy: cross-origin`, `Cache-Control: no-store`, CRLF headers, origin/absolute request-target handling, `HEAD` `Range` support, request/status `tracing::debug!` + `tracing::warn!` logging, and graceful socket drain before teardown.
  - Added automated Rust HTTP tests in `apps/app/src/api/wallpaper.rs` (`api::wallpaper::tests::loopback_server_serves_jpeg_and_mp4_range`) covering keep-alive JPEG `200`, `HEAD` `200`, MP4 `206 Partial Content` (`bytes=0-1023`, `bytes=1024-2047`), `416`, `403`, `404`, and `204 OPTIONS` CORS/PNA headers.
- **Bug 2 (P0 — Saved Image Wallpaper Resetting on Settings Reopen):**
  - Added durable `$APPDATA/lively-wallpaper.json` storage (`PersistedLivelyWallpaperConfig`, `get_lively_wallpaper_config`, `save_lively_wallpaper_config`) in `apps/app/src/api/wallpaper.rs`, `apps/app/build.rs`, `apps/app-frontend/src/platform/wallpaper.ts`, and `apps/app-frontend/src/composables/use-lively-wallpaper.ts` (`savePreferred`, startup fallback load in `hydrateWallpaper`), serialized with `WALLPAPER_FS_LOCK`.
  - Hardened `cleanup_lively_wallpapers` (`cleanup_wallpapers_in_dir`, `same_managed_path`) to preserve both `keep_file_path` and `$APPDATA/lively-wallpaper.json` and abort (`Ok(0)`) if a non-empty `keep_file_path` fails canonicalization (verified in `cleanup_preserves_kept_and_persisted_files_and_aborts_on_missing_keep` and `persisted_config_json_roundtrip`).
  - Prevented `hydrateWallpaper()` from silently wiping `state.preferred` / `localStorage` on resolve failure, updated `apps/app-frontend/src/features/settings/display/appearance-settings.vue` (`await savePreferred`, `hydrateWallpaper()` in `onMounted`, conditional unmount cleanup only when discarding an unsaved preview), and added `@error` handlers + `<ImageIcon />` preview fallback in `lively-wallpaper.vue` and `lively-wallpaper-settings.vue` (`apps/app-frontend/src/locales/en-US/index.json`).
- **Bug 3 (P1 — Format/Codec Video Auto-Transcode & Diagnostics):**
  - Updated `detect_needs_transcode_async` in `apps/app/src/api/wallpaper.rs` to inspect both `codec_name` and `pix_fmt` (`yuv420p` / `yuvj420p` / `nv12` for H.264) and added explicit `ffprobe`, `ffmpeg`, import, and transcode timing/error `tracing` logs.
  - Added `probeMediaUrl` (`HEAD` with `Range: bytes=0-0` fallback) and `hasAttemptedTranscode` in `use-lively-wallpaper.ts`; updated `handleVideoError` (`lively-wallpaper.vue`) and `handlePreviewVideoError` (`lively-wallpaper-settings.vue`) to verify loopback HTTP reachability (`200`/`206`) on `code === 3 || code === 4` and trigger the one-time FFmpeg H.264/AAC transcode fallback when reachable.

## Completed Vite Dev 304 CSP Cache Fix & Violation Logger Pass (After `d3e5fb7d3`)
- **Exact Root Cause Confirmed:**
  - Full audit across `apps/app` and `apps/app-frontend` confirmed the only CSP configs are `apps/app/tauri.conf.json` (`app.security.csp`, with no `devCsp` and no `upgrade-insecure-requests`) and `apps/app-frontend/vite.config.ts` (`server.headers['content-security-policy']`). Release builds (`crates/tauri/src/protocol/tauri.rs` + `crates/tauri-utils/src/config.rs`) serve the updated CSP on every HTML response.
  - Forensic inspection of `%LOCALAPPDATA%\ModrinthApp\EBWebView\Default\Cache\Cache_Data\data_2` and Vite 8 `send()` (`apps/app-frontend/node_modules/vite/dist/node/chunks/node.js`) proved that Vite dev mode served `index.html` with `Cache-Control: no-cache` and a content-only `Etag` (`W/"26a-fdusHgOGYCbW4NU+Jk01Y1zqzsg"`). On subsequent `pnpm app:dev` launches, WebView2 revalidated `http://localhost:1420/` with `If-None-Match`, Vite returned a headerless `304 Not Modified` (before `server.headers`), and WebView2 continued enforcing the stale pre-Phase-6 cached CSP (`media-src 'self' https://*.githubusercontent.com` without `http://127.0.0.1:*` / `http://localhost:*` in `connect-src`, `img-src`, or `media-src`), rejecting loopback URLs before any TCP packet reached Rust.
  - Headless Edge `158.0.4370.45` verification with a fresh non-cached `tauri.conf.json` CSP header confirmed `FETCH:200:video/mp4`, `META:922x576 dur=60.01` on `furina-bg.mp4`, and zero `securitypolicyviolation` events.
- **Fixes Applied:**
  - Updated `apps/app-frontend/vite.config.ts`: added `tauriDevCspPlugin()` (`configureServer`) + `isHtmlDocumentRequest()` + immutable `devCspHeader` clone so every Vite dev response (including `304` JS/CSS responses) carries `content-security-policy`, while HTML document requests strip conditional `If-None-Match` / `If-Modified-Since`, suppress `ETag`, and enforce `Cache-Control: no-store`.
  - Updated `apps/app-frontend/src/main.js`: registered a global `window.addEventListener('securitypolicyviolation', ...)` console error logger reporting `violatedDirective`, `effectiveDirective`, `blockedURI`, and `originalPolicy`.
  - Updated `apps/app/src/api/wallpaper.rs`: added unit test `api::wallpaper::tests::tauri_conf_csp_allows_loopback_wallpaper_urls` verifying no `devCsp`, no `upgrade-insecure-requests`, and presence of both `http://127.0.0.1:*` and `http://localhost:*` across `connect-src`, `img-src`, and `media-src`.

## Remaining Tasks
- None (ready for user interactive verification in `pnpm app:dev`).

## Modified / Created Files
- `apps/app/Cargo.toml`
- `apps/app/build.rs`
- `apps/app/capabilities/plugins.json`
- `apps/app/src/api/ads.rs`
- `apps/app/src/api/auth.rs`
- `apps/app/src/api/mod.rs`
- `apps/app/src/api/wallpaper.rs`
- `apps/app/src/main.rs`
- `apps/app/tauri.conf.json`
- `apps/app-frontend/index.html`
- `apps/app-frontend/public/theme-boot.js`
- `apps/app-frontend/src/App.vue`
- `apps/app-frontend/src/main.js`
- `apps/app-frontend/vite.config.ts`
- `apps/app-frontend/src/app/shell/liquid-glass-filters/displacement.ts`
- `apps/app-frontend/src/app/shell/liquid-glass-filters/index.vue`
- `apps/app-frontend/src/app/shell/liquid-glass-motion/nav-lens.vue`
- `apps/app-frontend/src/app/shell/liquid-glass-motion/spring.ts`
- `apps/app-frontend/src/app/shell/liquid-glass-motion/use-pointer-sheen.ts`
- `apps/app-frontend/src/app/shell/lively-wallpaper.vue`
- `apps/app-frontend/src/app/shell/sidebar/index.vue`
- `apps/app-frontend/src/app/shell/sidebar/promotion.vue`
- `apps/app-frontend/src/assets/stylesheets/global.scss`
- `apps/app-frontend/src/assets/stylesheets/liquid-glass.scss`
- `apps/app-frontend/src/components/ui/screenshots-page/index.vue`
- `apps/app-frontend/src/composables/use-ad-blocker.ts`
- `apps/app-frontend/src/composables/use-lively-wallpaper.ts`
- `apps/app-frontend/src/composables/use-theme.ts`
- `apps/app-frontend/src/features/settings/display/appearance-settings.vue`
- `apps/app-frontend/src/features/settings/display/lively-wallpaper-settings.vue`
- `apps/app-frontend/src/features/settings/display/ui-theme-selector.vue`
- `apps/app-frontend/src/helpers/ads.js`
- `apps/app-frontend/src/locales/en-US/index.json`
- `apps/app-frontend/src/pages/Screenshots.vue`
- `apps/app-frontend/src/pages/Skins.vue`
- `apps/app-frontend/src/platform/adapters/browse/browse-page.vue`
- `apps/app-frontend/src/platform/adapters/browse/tags-cache.ts`
- `apps/app-frontend/src/platform/adapters/hosting/servers-page.vue`
- `apps/app-frontend/src/platform/dialogs.ts`
- `apps/app-frontend/src/platform/wallpaper.ts`
- `packages/ui/src/layouts/shared/appearance-settings/layout.vue`
- `.gemini/LIQUID_GLASS_PLAN.md`
- `.gemini/LIQUID_GLASS_HANDOFF.md`

## Verification Results (Post-Final-Edit)
- Direct Vite 8 `createServer` check → **PASS**:
  - `GET /` with stale `If-None-Match: W/"26a-fdusHgOGYCbW4NU+Jk01Y1zqzsg"` → `200 OK`, `cache-control: no-store`, `etag: null`, live `content-security-policy` permitting `http://127.0.0.1:*` and `http://localhost:*` across `connect-src`, `img-src`, and `media-src`.
  - `GET /settings` with stale `If-None-Match` + `Accept: text/html` → `200 OK`, `cache-control: no-store`, `etag: null`, live `content-security-policy`.
  - `GET /src/main.js` revalidation (`If-None-Match`) → `304 Not Modified` while still carrying `content-security-policy` with `http://127.0.0.1:*`.
- `cargo test -p theseus_gui --features export-app-events` → **PASS** (`0` exit code; `5 passed; 0 failed; 0 ignored; finished in 0.02s`, including `tauri_conf_csp_allows_loopback_wallpaper_urls`, `loopback_server_serves_jpeg_and_mp4_range`, `cleanup_preserves_kept_and_persisted_files_and_aborts_on_missing_keep`, and `persisted_config_json_roundtrip`).
- `cargo check -p theseus_gui --features export-app-events` → **PASS** (`0` exit code, finished `dev` profile in `16.21s`, `0` errors/warnings).
- `npx --yes pnpm@12.11.2 prepr:frontend:app` → **PASS** (`0` exit code, `11 successful, 11 total`, `Time: 30.369s`, `0` ESLint errors).
- `npx --yes pnpm@12.11.2 exec turbo run build --filter=@modrinth/app-frontend` → **PASS** (`0` exit code, `3 successful, 3 total`, `Time: 11.312s`; `vite v8.0.3` built in `9.58s`).
- Scope & preservation guard (`git diff --name-only d3e5fb7d3`) → `0` changes in `apps/frontend`, `packages/ui`, `browse-page.vue`, `tags-cache.ts`, `App.vue`, `nav-lens.vue`, or `liquid-glass.scss`; `show_window` / `ensure_window_visible_windows` in `apps/app/src/main.rs` + `App.vue` and `<KeepAlive include="BrowsePage">` remain intact.

## Next Step (Interactive Verification)
1. Run `pnpm app:dev` (with `.env` in `packages/app-lib/` and `JAVA_HOME` set) on Windows to verify interactively:
   - Select `anastasia.jpeg`, verify Settings preview & background render crisp JPEG over `http://127.0.0.1:<port>/...` (`200 OK`), click **Save**, close and reopen Settings (and restart app) to confirm the saved image wallpaper stays persisted cleanly.
   - Select `furina-bg.mp4` (or an HEVC `.mp4`/`.mkv`), verify `ffprobe`/probe logs and confirm either direct playback or automatic one-time `ffmpeg` optimization (`"Optimizing video for playback..."`) updating to a working H.264/AAC MP4.
   - Confirm switching into **Discover content** remains fast and smooth with zero regression.


---

## Visual-Craft Pass (`fix(liquid-glass)` after `70c3838bf`)

### Root Causes Addressed & Implemented
1. **Eliminated Square Corner Bleed & Dark Rectangular Viewport Scrollbars:**
   - Removed `content-visibility: auto`, `contain: layout style`, and `contain-intrinsic-block-size` from `.project-card-container` in `apps/app-frontend/src/assets/stylesheets/liquid-glass.scss` (paint containment clipped child curved elevation shadows into 4 dark outer corner triangles).
   - Aligned `.smart-clickable > :first-child` (`<a>`) border-radius (`1rem` for `ProjectCard`, `20px` for `.clickable-card.rounded-[20px]`), cleared hover `will-change: filter` / `brightness(...)`, and routed hover/focus/active states cleanly through `.smart-clickable` wrappers.
   - Separated outer viewport hairline junctions (`.app-title-bar` `border-bottom: none`, `.app-grid-navbar` `border-right: none`), removed `inset 0 0 18px rgba(0, 0, 0, 0.08)` vignette from `.app-contents::before`, and added `border-top-left-radius: var(--radius-xl)` on `.app-viewport`.
   - Overrode inherited `defaults.scss` `scrollbar-width: thin` / `scrollbar-color` inside `html.liquid-glass` with transparent tracks (`margin-block: 8px`) and floating translucent glass thumbs on `.app-viewport`, modal/dropdown scrollbars, and `.os-theme-dark` / `.os-theme-light`.
2. **Unified Inner Viewport Luminance With Outer Chrome Over Lively Wallpapers:**
   - Set `--lg-wallpaper-scrim: transparent` and `--lg-wallpaper-content-cushion: transparent` across Dark, Light, OLED, and Retro Liquid Glass modes, and matched `--lg-wallpaper-chrome-bg`, `--lg-wallpaper-sidebar-bg`, and `--lg-wallpaper-backdrop` (`[data-has-wallpaper='true']`) so topbar/left rail match the center canvas brightness.
   - Made Discover's `.app-viewport .sticky.top-0.z-20.bg-surface-1` header bar transparent over active Lively Wallpapers (restored in opaque fallback mode).
3. **Curved Optical Liquid Glass Cards & Pointer Sheen:**
   - Added `@mixin lg-optical-card-surface` separating `::before` backdrop optical glass (`blur(5px) saturate(...)`, upgrading on hover/focus under `[data-lg-refraction='on']` to `url(#lg-refract-panel)` inside strict `clip-path: inset(0 round <radius>)`) from masked `1px` chromatic bezel `::after` (`--lg-card-edge-rim`), tight negative-spread curved shadows (`--lg-rim-shadow-card*`), subtle `-1.5px` hover lift, and crisp `--lg-card-text-shadow` / `--lg-card-meta-text-shadow` across all 4 color modes.
   - Upgraded `ProjectCard`, `[data-library-instance-card]` (supporting both `rounded-xl` and `rounded-[20px]` radii), `.app-viewport .clickable-card.rounded-[20px]`, `.skin-button` (preserving skin gradient `::after`), `.lively-wallpaper-card`, and `.app-viewport .card-shadow.bg-bg-raised.rounded-xl`, plus `clip-path` safeguards on `nav.rounded-full.bg-bg-raised::before` and `[role='menu'].fixed:not(.overflow-y-auto)::before` and reduced-motion `transform: none !important` card guards.
   - Extended `apps/app-frontend/src/app/shell/liquid-glass-motion/use-pointer-sheen.ts` with `resolveGlassCandidate()` and `.app-viewport .clickable-card.rounded-[20px]` so pointer-tracking `--mx`/`--my` sheen activates over `SmartClickable` cards while prioritizing nested `[data-button]` controls.

### Verification
- `npx --yes pnpm@12.11.2 prepr:frontend:app`: **PASS** (`Tasks: 11 successful, 11 total`, `31.625s`, exit `0`).
- `npx --yes pnpm@12.11.2 exec turbo run build --filter=@modrinth/app-frontend`: **PASS** (`Tasks: 3 successful, 3 total`, `vue-tsc --noEmit && vite build`, `4336 modules transformed`, built in `12.28s`, total `15.008s`, exit `0`).
- Interactive runtime verification in `pnpm app:dev` on Windows WebView2 remains for visual inspection across Dark/Light/OLED/Retro + Lively image/video wallpapers.

#### Review Follow-Up (`fix(liquid-glass)` after `b6e0f4f46`)
- Removed unused `$hover-lift` parameter from `@mixin lg-optical-card-surface` and updated `.skin-button` (`1rem, false`) and `.lively-wallpaper-card` (`0.75rem`, matching `rounded-xl`) call sites in `apps/app-frontend/src/assets/stylesheets/liquid-glass.scss`.
- Added `!important` on `--os-handle-bg`, `--os-handle-bg-hover`, and `--os-handle-bg-active` in `.os-theme-dark` / `.os-theme-light` to override `App.vue` OverlayScrollbars rules.
- Added scoped `*` scrollbar overrides inside `html[data-ui-theme='liquid-glass']` (`scrollbar-width: auto !important; scrollbar-color: auto !important;`, transparent tracks and subtle translucent thumbs across all scrollable areas, while retaining `8px` margin-block on `.app-viewport` and `7px` on modal/dropdown scrollbars).
- Replaced `.sticky.top-0.z-20.bg-surface-1` wallpaper/fallback specificity overrides with `--lg-sticky-bar-bg` and added `[data-has-wallpaper='true']` variants plus `--lg-wallpaper-scrim: var(--lg-fallback-content-bg); --lg-wallpaper-content-cushion: var(--lg-fallback-content-bg);` under `@media (prefers-reduced-transparency: reduce)` and `@media (prefers-contrast: more)`.
- Re-verified `npx --yes pnpm@12.11.2 prepr:frontend:app` (**PASS**, `Tasks: 11 successful, 11 total`, `28.365s`, exit `0`) and `npx --yes pnpm@12.11.2 exec turbo run build --filter=@modrinth/app-frontend` (**PASS**, `Tasks: 3 successful, 3 total`, built in `12.02s`, total `13.519s`, exit `0`).

---

## Final Visual-Precision Polish Pass (`polish(liquid-glass)` after `eafff31e2`)

### Polish Adjustments Applied (`apps/app-frontend/src/assets/stylesheets/liquid-glass.scss` Only)
1. **POLISH 1 — Square 90° Main Content Viewport Corners:**
   - Removed curved `border-radius` / `border-top-left-radius` on `.app-contents`, `.app-contents::before` (`border-radius: 0; border: none; box-shadow: none;`), `.app-viewport`, `.loading-indicator-container`, and `#background-teleport-target` inside `html[data-ui-theme='liquid-glass']` so top corners sit 100% square and flush against the top bar, left navigation rail, and right sidebar.
   - Removed `section[data-tauri-drag-region-exclude]`'s `rounded-bl-2xl` curve and overlapping backdrop blur over `.app-title-bar`, and set `.app-sidebar` `margin-top: 0; height: 100%;` with `&::before { box-shadow: none; }` for seamless square alignment.
2. **POLISH 2 — True Crystal-Clear Card Hover (`ProjectCard`, Library & Content Cards):**
   - Neutralized `SmartClickable`'s `.smart-clickable:highlight-on-hover` (`filter: brightness(...)` -> `filter: none !important` plus `filter: none !important` inside `@mixin lg-optical-card-surface`) and `.project-card__icon.ease-brightness` opacity dimming so Chromium never tears down child `::before` backdrop compositing on hover.
   - Removed `--lg-backdrop-card-hover` and `--lg-card-optical-hover-bg` across all 4 modes and every card `:hover` / `:focus-visible` / `:focus-within` rule so `::before` retains its exact low-blur optical glass at rest and on hover; hover now elevates strictly via bright specular edge rims, `--lg-card-hover-glint` / `--lg-card-pointer-sheen-layer` (`--mx`, `--my`), and a `-2px` `cubic-bezier(0.22, 1, 0.36, 1)` lift at 60fps.
3. **POLISH 3 — Unified Crystal-Clear Chrome Material & Wallpaper Readability:**
   - Lowered `--lg-backdrop` and `--lg-wallpaper-backdrop` to `blur(5px)` (`saturate(205%)` in Dark/OLED/Retro, `saturate(195%)` in Light) with clearer translucent `--lg-chrome-bg`, `--lg-sidebar-bg`, and `--lg-sidebar-card-bg` fills matching the center cards, removed `.app-sidebar::after`'s milky top radial haze, made `--lg-wallpaper-sidebar-fade-bg: transparent` over wallpapers, restored `1px` specular divider seams along `.app-title-bar` and `.app-grid-navbar`, and added `--lg-chrome-text-shadow` + `--lg-chrome-icon-shadow` across topbar, left rail, and right sidebar (excluding `.ad-parent`).
   - Preserved cycle-free `--lg-wallpaper-sidebar-fade-bg` fallback definition inside `@mixin lg-opaque-fallback-surfaces` and verified reduced-motion `transform: none !important` guards on all lifted card selectors.

### Verification
- `npx --yes pnpm@12.11.2 prepr:frontend:app`: **PASS** (`Tasks: 11 successful, 11 total`, `Time: 26.271s`, exit `0`).
- `npx --yes pnpm@12.11.2 exec turbo run build --filter=@modrinth/app-frontend`: **PASS** (`Tasks: 3 successful, 3 total`, built in `10.41s`, `Time: 12.167s`, exit `0`).
- `git diff --name-only eafff31e2`: confirmed only `apps/app-frontend/src/assets/stylesheets/liquid-glass.scss` was modified (zero changes in `Default` theme, `apps/frontend`, `packages/ui`, `apps/app`, `App.vue`, `nav-lens.vue`, `browse-page.vue`, or `lively-wallpaper.vue`).
- Interactive visual verification inside `pnpm app:dev` on Windows Edge WebView2 remains for user inspection.

---

## Surface-Glare & Diagonal Seam Fix Pass (`polish(liquid-glass)` after `26ca260a5`)

### Fixes Applied (`apps/app-frontend/src/assets/stylesheets/liquid-glass.scss` Only)
1. **FIX 1 — Eliminated Center White Glare / Cloudy Blotches When Lively Wallpaper Is OFF:**
   - Replaced all 3-stop angled surface gradients (which injected a bright white `0%` highlight across card and button interiors) across Dark, Light, OLED, and Retro Liquid Glass modes with seamless uniform translucent fills (`rgba(...)`) and set `@mixin lg-optical-card-surface` `::after` rim opacity to `0.68`, lowering `--lg-backdrop-card` slightly to `blur(5px) saturate(195%) brightness(1.02)` (`saturate(190%)` in Light).
   - Toned down the no-wallpaper ambient mesh (`--lg-canvas-bg`) across all 4 color modes into subtle edge-hugging corner washes over deep bases (`#090d14` Dark, `#010204` OLED, `#11140f` Retro, `#e9eff7` Light) so dark glass surfaces stay clean and uniform.
   - Removed `--lg-card-hover-glint`, `--lg-card-pointer-sheen`, and `--lg-card-pointer-sheen-layer` interior glare blobs, confining optical card pointer spotlight (`--mx`, `--my`) strictly to the masked `1px` `::after` edge rim (`--lg-card-rim-pointer-layer` + `--lg-rim-pointer-glow`, active only when hovered), and softened `--lg-hover-sheen` / `--lg-pointer-sheen` (`0.08` Dark/Retro, `0.07` OLED, `0.28` Light) for small controls.
2. **FIX 2 — Eliminated the Sharp `\` Diagonal Line Across Cards Over Bright/White Wallpapers:**
   - Removed every multi-stop `135deg–160deg` diagonal linear gradient across all interior card, chrome, sidebar, modal, popover, table, pill, tag, input, and skin surface tokens (keeping 100% uniform interior fills and confining multi-stop specular accents strictly to `1px` masked outer rims `--lg-card-edge-rim` / `--lg-edge-lens-rim`).
   - Replaced angled `155deg`/`135deg` gloss gradients on `.button-frame--colored`, `.button-frame--outlined[style*='color-brand']`, `.button-frame--outlined[style*='color-red']`, `.btn:is(.btn-primary, .btn-danger)`, and `.app-sidebar [data-button].!bg-button-bg.hover:!bg-red` with vertical `180deg` highlights or clean `color-mix(...)` fills.
   - Updated `@mixin lg-opaque-fallback-surfaces` with matching glare-free fallback tokens (`--lg-rim-pointer-glow: transparent; --lg-hover-sheen: none; --lg-pointer-sheen: transparent;`).

### Verification
- `Select-String` gradient & sheen audit on `apps/app-frontend/src/assets/stylesheets/liquid-glass.scss`: **PASS** (`0` matches for `lg-card-hover-glint|lg-card-pointer-sheen`; `0` angled gradients remaining on card/chrome/button interiors).
- `npx --yes pnpm@12.11.2 prepr:frontend:app`: **PASS** (`Tasks: 11 successful, 11 total`, `Time: 35.651s`, exit `0`).
- `npx --yes pnpm@12.11.2 exec turbo run build --filter=@modrinth/app-frontend`: **PASS** (`Tasks: 3 successful, 3 total`, built in `11.08s`, `Time: 12.729s`, exit `0`).
- `git diff --name-only 26ca260a5`: confirmed only `apps/app-frontend/src/assets/stylesheets/liquid-glass.scss` was modified (zero changes in `Default` theme or `apps/frontend`).
- Interactive visual verification inside `pnpm app:dev` on Windows Edge WebView2 (both with Lively Wallpaper OFF and over bright/white wallpapers) remains for user inspection.

---

## Final UI Sweep (`polish(liquid-glass)` after `7a8046317`)

### Fixes Applied (`apps/app-frontend/src/assets/stylesheets/liquid-glass.scss` Only)
1. **Primary Colored CTA Buttons & Adjacent Overflow Icon Triggers:**
   - Replaced flat opaque `background-color: var(--button-color)` on `[data-button].button-frame--colored` and `.btn:is(.btn-primary, .btn-danger)` (covering `↓ Install`, Skin `Edit`/`Delete`, `+ New instance`, `Play`/`Stop`, `+ New server`, `ConfirmModal` CTAs) with translucent jewel-tinted `color-mix(...)` Liquid Glass fills + `--lg-backdrop-pill`, masked `1px` specular top-to-accent rim (`::before`), crisp white contrast with `--lg-colored-btn-text-shadow`, `filter: none !important` hover elevation, and rAF `--mx`/`--my` pointer sheen.
   - Styled quiet overflow triggers adjacent to header CTA groups (`⋮` next to `↓ Install` or instance actions) as circular crystal-clear glass capsules at rest (`[data-button].button-frame--colored + [data-button].button-frame--quiet`, `[data-button].button-frame--base + [data-button].button-frame--quiet[aria-haspopup='menu']`, and `[aria-expanded='true']`).
2. **Dropdowns, Popovers & Inset Floating Highlight Pills (`Combobox`, `MultiSelect`, `DropdownFilterBar`, `ButtonMenuPanel`):**
   - Calibrated `--lg-popover-bg` (`rgba(15, 21, 32, 0.36)` Dark / `rgba(250, 252, 255, 0.62)` Light / `rgba(10, 13, 20, 0.44)` OLED / `rgba(24, 28, 21, 0.44)` Retro) and `--lg-backdrop-popover` (`blur(6px)`) to match trigger pill clarity, and aligned `[role='menu'].fixed.rounded-[14px]::before` clip geometry.
   - Converted full-bleed menu rows inside `Combobox`, `MultiSelect` (both flex and virtualized lists), and `DropdownFilterBar` into inset `10px`-rounded floating Liquid Glass pills (`padding: 0.375rem; gap: 2px` on option containers, inset `0.375rem` horizontal dividers) with emerald-tinted selected pills and bright legible selected text across all 4 color modes.
3. **Tooltips & Harmonized Arrows (`Tooltip.vue`, `FloatingMenu.vue`, legacy `floating-vue`):**
   - Added `--lg-tooltip-bg`, lightened `--lg-popover-arrow-bg` (`rgba(15, 21, 32, 0.38)` Dark / `rgba(252, 253, 255, 0.68)` Light / `rgba(10, 13, 20, 0.46)` OLED / `rgba(24, 28, 21, 0.46)` Retro), fixed `.v-popper__inner.v-popper--theme-tooltip` / `.v-popper__inner.v-popper--theme-dismissable-prompt` / `.v-popper--theme-tooltip .v-popper__inner` selector matching, and harmonized `.tooltip-arrow` + `--_popper-arrow-*` tokens so tooltips and their arrows render as unified crystal-clear `blur(6px)` glass capsules with zero opaque black triangle.
4. **Skins Page — Transparent Skin Cards, `+ Add skin` Dropzone & Active Badges:**
   - Upgraded `.skin-button` to `@include lg-optical-card-surface(20px, true)` with `background: transparent !important` and `filter: none !important` (overriding scoped `SkinButton.vue` opaque `var(--surface-3)` / `var(--surface-4)` hover/selected rules) so Lively Wallpapers shine clearly behind every 3D Minecraft skin model across resting, hover (`--lg-card-rim-pointer-layer`), and selected (`--lg-skin-card-selected-bg`) states.
   - Upgraded the `.skin-layout div.rounded-[20px].border-dashed` (`+ Add skin / Drag and drop`) tile to clipped `clip-path: inset(0 round 20px)` crystal-clear optical glass with luminous dashed borders, hover lift, press compression, `bg-brand-highlight` drag-active styling, and `@media (prefers-reduced-motion: reduce)` guards.
   - Refined the active checkmark (`✓`) badge into a translucent emerald Liquid Glass circle with luminous white check and soft glow on the equipped dot.
5. **Fallback Parity:** Updated `@mixin lg-opaque-fallback-surfaces` with solid high-contrast button fallbacks, `--lg-skin-card-selected-bg` / `--lg-tooltip-bg` / `--lg-popover-arrow-bg`, and `.skin-button::after { display: none; }`.

### Verification
- `npx --yes pnpm@12.11.2 prepr:frontend:app`: **PASS** (`Tasks: 11 successful, 11 total`, `Time: 38.013s`, exit `0`; `0` ESLint errors).
- `npx --yes pnpm@12.11.2 exec turbo run build --filter=@modrinth/app-frontend`: **PASS** (`Tasks: 3 successful, 3 total`, `vue-tsc --noEmit && vite build`, `4336 modules transformed`, built in `18.47s`, `Time: 21.127s`, exit `0`).
- `git diff --name-only 7a8046317` (prior to updating this handoff): confirmed only `apps/app-frontend/src/assets/stylesheets/liquid-glass.scss` was modified (zero changes to `Default` theme, `apps/frontend`, `packages/ui`, or `apps/app`).
- Live interactive visual verification in `pnpm app:dev` on Windows Edge WebView2 (Project Detail CTAs/overflow menu, Browse `Sort by` / `View` dropdowns, Skins cards / `+ Add skin` / `"Steve"` tooltip, Library / Modals / Confirm dialogs, over both bright wallpapers and no-wallpaper dark/OLED backgrounds) remains for user inspection.

---

## Screenshots & Hosting Centered Glass Cards (`polish(liquid-glass)` after `8a62fd1ee`)

### Changes Applied (`apps/app-frontend/src/components/ui/screenshots-page/index.vue` & `apps/app-frontend/src/assets/stylesheets/liquid-glass.scss` Only)
1. **Screenshots Empty State Card:**
   - Added inert `data-screenshots-empty-state` markers to the 3 `<EmptyState>` states in `apps/app-frontend/src/components/ui/screenshots-page/index.vue` (`Default` theme untouched; zero image/SVG assets deleted).
   - Under `html[data-ui-theme='liquid-glass']`, hid `> .h-[200px]` (the dark illustration SVG) and wrapped `EmptyState` (`No screenshots yet` + `Screenshots you take in-game will appear here.`) inside a compact, horizontally & vertically centered `@include lg-optical-card-surface(20px, true)` card with luminous hairline border, `--lg-card-text-shadow` / `--lg-card-meta-text-shadow`, and zero square corner bleed.
2. **Hosting Promo Card & Feature Icon Pills:**
   - Scoped under `html[data-ui-theme='liquid-glass'] .hosting-servers-shell [data-pyro-server-list-root]:has(.feature-icon)`: hid the right-side dark promo mockup container (`[inert][aria-hidden='true'] { display: none !important; }`) and collapsed the 2-column layout into a responsive single-column `@include lg-optical-card-surface(24px, true)` card (`max-width: 34rem`, `margin-block: auto`) with `Already have a server?` + `Sign in to Modrinth` separated by a subtle top glass hairline inside the card.
   - Replaced the dark promo textures inside `.feature-icon` (`One-click mod installs`, `Simple setup`, `Play with friends`) with translucent emerald Liquid Glass pills (`--lg-brand-pill-bg`, `--lg-brand-pill-shadow`, plus `.light-mode` and `.retro-mode` contrast overrides), and tightened contrast/text shadows across headings, body, and subtitles.
   - Added `[data-screenshots-empty-state]::after` and `.hosting-servers-shell [data-pyro-server-list-root] > .grow > .max-w-[56rem]::after` to `@mixin lg-opaque-fallback-surfaces` and added both cards to `@media (prefers-reduced-motion: reduce)`.

### Verification
- `npx --yes pnpm@12.11.2 prepr:frontend:app`: **PASS** (`Tasks: 11 successful, 11 total`, `Time: 38.279s`, exit `0`; `0` ESLint errors).
- `npx --yes pnpm@12.11.2 exec turbo run build --filter=@modrinth/app-frontend`: **PASS** (`Tasks: 3 successful, 3 total`, `vue-tsc --noEmit && vite build`, `4336 modules transformed`, built in `15.34s`, `Time: 31.574s`, exit `0`).
- `git diff --name-only 8a62fd1ee` (prior to updating this handoff): confirmed only `apps/app-frontend/src/components/ui/screenshots-page/index.vue` and `apps/app-frontend/src/assets/stylesheets/liquid-glass.scss` were modified (zero changes in `Default` theme, `packages/ui`, `apps/frontend`, or `apps/app`, and zero deleted image assets).
- Live interactive visual verification in `pnpm app:dev` on Windows Edge WebView2 (across both small windowed and maximized fullscreen dimensions, over bright/white wallpapers and dark no-wallpaper backgrounds) remains for user inspection.

---

## Performance Optimization Pass (`perf(liquid-glass)` after `de9a2ae72`)

### Changes Applied (`apps/app-frontend` + Backwards-Compatible `packages/ui` Only)
1. **Step 1 — GPU / CSS / Layout-Thrash Optimization:**
   - **Pointer Sheen (`apps/app-frontend/src/app/shell/liquid-glass-motion/use-pointer-sheen.ts`):** Replaced continuous `pointermove` selector traversal and `getBoundingClientRect()` layout reads with delegated `pointerover`/`pointerout` tracking caching `activeRect` on entry (invalidating only on capture-phase scroll/resize), skipping `pointermove` rAF work outside glass surfaces, deduplicating unchanged `--mx`/`--my` style writes, and replacing `.app-sidebar a.group:has(...)` in `INTERACTIVE_GLASS_SELECTOR` with an entry check.
   - **Scoped `NavLens` Observer (`apps/app-frontend/src/app/shell/liquid-glass-motion/nav-lens.vue`):** Filtered `MutationObserver` callbacks via `hasNavButtonMutation()` so unrelated subtree DOM mutations no longer flush `geometryCache`.
   - **Eliminated Dynamic `:has()` Hover/Sibling Rules (`apps/app-frontend/src/assets/stylesheets/liquid-glass.scss`):** Refactored version table `:has()` hover/sibling chains, `ProjectCard` `.smart-clickable:has(> .project-card-container)` / `:has(> :first-child:active)` rules, `.clickable-card.rounded-[20px]` `:has()` rules (matched directly via `.smart-clickable__contents`), and reduced-motion table/pagination selectors into direct descendant/sibling selectors with identical styling.
   - **Simplified SVG Backdrop Filters & Live Video Bypass (`liquid-glass-filters/index.vue`, `lively-wallpaper.vue`, `liquid-glass.scss`):** Reduced `#lg-refract-pill` / `#lg-refract-panel` from 9 primitives to 2 (`feImage` + `feDisplacementMap`), synced `data-wallpaper-kind` on `document.documentElement`, and added `[data-lg-refraction='on'][data-wallpaper-kind='video']` CSS glass overrides dropping SVG `url(#lg-refract-*)` readbacks during live video playback while preserving opaque fallback specificity.
2. **Step 2 — `<KeepAlive>` Expansion, Waterfall Collapse & Auth Polling Removal:**
   - **Expanded `<KeepAlive>` (`App.vue`, `Index.vue`, `Skins.vue`, `screenshots-page/index.vue`, `servers-page.vue`):** Cached `BrowsePage`, `LibraryPage`, `SkinsPage`, `ScreenshotsPage`, and `HostingServersPage` with proper `onActivated` / `onDeactivated` breadcrumb resets, scroll restoration (`libraryScrollTop`), `FloatingActionBar` selection clearing (`isPageActive`), and Skins window/native-drag-drop listener gating.
   - **Collapsed IPC Waterfalls (`pages/project/Index.vue`, `pages/Skins.vue`):** Collapsed Project Detail's sequential mounts into 2 parallel `Promise.all` stages backed by `preloadBrowseTags()`, and parallelized `loadCurrentUser()`, `loadCapes()`, and `loadSkins()` on Skins.
   - **Eliminated 4 Hz SQLite Polling (`helpers/auth.js`, `pages/Skins.vue`):** Removed `window.setInterval(checkUserChanges, 250)` calling `get_default_user()` continuously; added `onMinecraftAuthChanged` event notifications on `login()`, `set_default_user()`, and `remove_user()` plus activation/focus checks.
3. **Step 3 — Localized Reactivity, Idle WebGL & Lazy Modal Queries:**
   - **Gated Debug Deep Clone & Stack Trace (`components/ui/library/use-library.ts`):** Guarded initial `libraryDebug` and the `{ deep: true }` filter debug watcher behind `isLibraryDebugEnabled` (`DEV` + `localStorage['modrinth:debug:library'] === 'true'`).
   - **Removed `dayjs()` Comparator Allocations (`pages/Index.vue`, `pages/project/Index.vue`):** Pre-parsed numeric epoch timestamps (`O(N)`) before sorting instead of allocating `dayjs()` inside `.sort()` comparators.
   - **On-Demand / Idle-Aware Three.js Skin Preview (`packages/ui/src/components/skin/{use-skin-preview-renderer.ts,SkinPreviewRendererImpl.vue}`, `packages/ui/src/composables/skin-rendering/{use-skin-preview-animation.ts,use-skin-preview-controls.ts}`):** Added backwards-compatible optional pause/idle controls (`onActivated`/`onDeactivated`, `visibilitychange`, `IntersectionObserver`, `prefers-reduced-motion`, camera projection matrix caching, ~30fps passive idle cadence, 0fps stationary/paused idle, full refresh rate on drag/click impulse/interact animation).
   - **Deferred Idle Settings Info IPC (`features/settings/app-settings-modal/index.vue`, `App.vue`):** Gated `['app-info']` query in `AppSettingsModal` on `hasOpened` and gated `<I18nDebugPanel v-if="appSettings.featureFlags.i18n_debug" />` while keeping all imperative modal refs intact.

### Verification
- `npx --yes pnpm@12.11.2 prepr:frontend:app`: **PASS** (`Tasks: 11 successful, 11 total`, `Time: 48.098s`, exit `0`; `0` ESLint errors).
- `npx --yes pnpm@12.11.2 exec turbo run prepr build --filter=@modrinth/ui`: **PASS** (`Tasks: 10 successful, 10 total`, `Time: 833ms`, exit `0`). *(Note: root `prepr:frontend:lib` fails in pre-existing `@modrinth/moderation:intl:extract` because `formatjs` is not installed in that package; `@modrinth/ui` itself + its deps passed all `prepr` & `build` tasks.)*
- `npx --yes pnpm@12.11.2 exec turbo run build --filter=@modrinth/app-frontend`: **PASS** (`Tasks: 3 successful, 3 total`, `vue-tsc --noEmit && vite build`, `4336 modules transformed`, built in `12.60s`, `Time: 24.202s`, exit `0`).
- `git diff --name-only de9a2ae72`: confirmed `0` edits in `apps/frontend`, `apps/app`, `packages/app-lib`, or `Default` theme behavior.
- Interactive runtime verification in `pnpm app:dev` on Windows WebView2 remains for user inspection.
