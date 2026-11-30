use crate::api::Result;
use serde::{Deserialize, Serialize};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager, Runtime};
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use tokio::sync::watch;

#[cfg(windows)]
pub const WINDOWS_WEBVIEW_BROWSER_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --enable-features=PlatformHEVCDecoderSupport";

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum LivelyWallpaperKind {
    Image,
    Video,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LivelyWallpaperAsset {
    pub file_path: String,
    pub asset_url: String,
    pub file_name: String,
    pub kind: LivelyWallpaperKind,
    pub needs_transcode: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PersistedLivelyWallpaperConfig {
    pub file_path: String,
    pub file_name: Option<String>,
    pub kind: LivelyWallpaperKind,
    pub brightness: u32,
    pub blur: u32,
    pub volume: u32,
    pub muted: bool,
}

#[derive(Clone)]
struct WallpaperServerInfo {
    base_url: String,
}

static WALLPAPER_SERVER: OnceLock<WallpaperServerInfo> = OnceLock::new();
static WALLPAPER_SERVER_INIT_LOCK: Mutex<()> = Mutex::new(());
static WALLPAPER_FS_LOCK: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();
static ACTIVE_TRANSCODE_CANCEL: Mutex<Option<(u64, watch::Sender<bool>)>> =
    Mutex::new(None);
static NEXT_TRANSCODE_JOB_ID: AtomicU64 = AtomicU64::new(1);

const TRANSCODE_TIMEOUT: Duration = Duration::from_secs(90);
const FFPROBE_TIMEOUT: Duration = Duration::from_secs(5);
const HTTP_HEADER_TIMEOUT: Duration = Duration::from_secs(10);
const HTTP_IDLE_TIMEOUT: Duration = Duration::from_secs(15);
const MAX_HTTP_HEADER_BYTES: usize = 16 * 1024;
const MAX_REQUESTS_PER_CONN: usize = 64;
const LIVELY_WALLPAPER_CONFIG_FILE: &str = "lively-wallpaper.json";

fn wallpaper_fs_lock() -> &'static tokio::sync::Mutex<()> {
    WALLPAPER_FS_LOCK.get_or_init(|| tokio::sync::Mutex::new(()))
}

fn io_other(err: impl std::fmt::Display) -> std::io::Error {
    std::io::Error::other(err.to_string())
}

fn io_invalid(msg: impl Into<String>) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidInput, msg.into())
}

fn classify_wallpaper_extension(
    path: &Path,
) -> Result<(String, LivelyWallpaperKind)> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .ok_or_else(|| {
            io_invalid("Selected wallpaper file does not have a valid extension")
        })?;

    let kind = match ext.as_str() {
        "png" | "jpg" | "jpeg" | "webp" | "gif" => LivelyWallpaperKind::Image,
        "mp4" | "webm" | "mov" | "mkv" => LivelyWallpaperKind::Video,
        _ => {
            return Err(io_invalid(format!(
                "Unsupported wallpaper format '.{ext}'"
            ))
            .into());
        }
    };

    Ok((ext, kind))
}

fn wallpaper_mime_type(ext: &str) -> &'static str {
    match ext {
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "mkv" => "video/x-matroska",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        _ => "application/octet-stream",
    }
}

fn generate_ascii_wallpaper_filename(ext: &str) -> String {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let simple = uuid::Uuid::new_v4().simple().to_string();
    format!("wallpaper-{millis}-{}.{ext}", &simple[..8])
}

fn is_safe_ascii_wallpaper_filename(file_name: &str) -> bool {
    !file_name.is_empty()
        && file_name.len() <= 128
        && file_name.starts_with("wallpaper-")
        && !file_name.contains("..")
        && file_name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

fn constant_time_eq(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    if ab.len() != bb.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in ab.iter().zip(bb.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn same_managed_path(a: &Path, b: &Path) -> bool {
    if a == b {
        return true;
    }
    #[cfg(windows)]
    {
        a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

fn allow_wallpaper_directory<R: Runtime>(
    app_handle: &AppHandle<R>,
    dir: &Path,
    canonical: Option<&Path>,
) {
    if let Err(err) = app_handle.asset_protocol_scope().allow_directory(dir, true)
    {
        tracing::warn!(
            "Failed to register wallpaper directory {} in asset protocol scope: {}",
            dir.display(),
            err
        );
    }
    if let Some(canonical) = canonical
        && canonical != dir
        && let Err(err) = app_handle
            .asset_protocol_scope()
            .allow_directory(canonical, true)
    {
        tracing::warn!(
            "Failed to register canonical wallpaper directory {} in asset protocol scope: {}",
            canonical.display(),
            err
        );
    }
}

fn wallpapers_dir_sync<R: Runtime>(app_handle: &AppHandle<R>) -> Result<PathBuf> {
    let data_dir = app_handle.path().app_data_dir().map_err(io_other)?;
    let dir = data_dir.join("wallpapers");
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

async fn wallpapers_dir<R: Runtime>(app_handle: &AppHandle<R>) -> Result<PathBuf> {
    let data_dir = app_handle.path().app_data_dir().map_err(io_other)?;
    let dir = data_dir.join("wallpapers");
    tokio::fs::create_dir_all(&dir).await?;
    Ok(dir)
}

fn wallpaper_config_path<R: Runtime>(
    app_handle: &AppHandle<R>,
) -> Result<PathBuf> {
    let data_dir = app_handle.path().app_data_dir().map_err(io_other)?;
    Ok(data_dir.join(LIVELY_WALLPAPER_CONFIG_FILE))
}

async fn read_persisted_config_from_path(
    path: &Path,
) -> std::io::Result<Option<PersistedLivelyWallpaperConfig>> {
    let bytes = match tokio::fs::read(path).await {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return Ok(None);
        }
        Err(err) => return Err(err),
    };

    match serde_json::from_slice::<PersistedLivelyWallpaperConfig>(&bytes) {
        Ok(config) => {
            if config.file_path.trim().is_empty() {
                Ok(None)
            } else {
                Ok(Some(config))
            }
        }
        Err(err) => {
            tracing::warn!(
                "Failed to parse persisted lively wallpaper config {}: {}",
                path.display(),
                err
            );
            Ok(None)
        }
    }
}

async fn write_persisted_config_to_path(
    path: &Path,
    config: Option<&PersistedLivelyWallpaperConfig>,
) -> std::io::Result<()> {
    let Some(config) = config.filter(|c| !c.file_path.trim().is_empty()) else {
        match tokio::fs::remove_file(path).await {
            Ok(()) => return Ok(()),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                return Ok(());
            }
            Err(err) => return Err(err),
        }
    };

    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }

    let bytes = serde_json::to_vec_pretty(config).map_err(io_other)?;
    let tmp_name = format!(
        ".{LIVELY_WALLPAPER_CONFIG_FILE}.{}.tmp",
        &uuid::Uuid::new_v4().simple().to_string()[..8]
    );
    let tmp_path = path
        .parent()
        .map(|p| p.join(&tmp_name))
        .unwrap_or_else(|| PathBuf::from(&tmp_name));

    tokio::fs::write(&tmp_path, &bytes).await?;
    if let Err(err) = tokio::fs::rename(&tmp_path, path).await {
        let _ = tokio::fs::remove_file(&tmp_path).await;
        return Err(err);
    }

    Ok(())
}

async fn canonicalize_async(path: PathBuf) -> std::io::Result<PathBuf> {
    tokio::task::spawn_blocking(move || {
        theseus::prelude::canonicalize(&path).map_err(io_other)
    })
    .await
    .map_err(io_other)?
}

fn create_wallpaper_listener_and_info(
    canonical_dir: &Path,
) -> std::io::Result<(std::net::TcpListener, String, WallpaperServerInfo)> {
    let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
    listener.set_nonblocking(true)?;
    let port = listener.local_addr()?.port();
    let token = format!(
        "{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    );
    let info = WallpaperServerInfo {
        base_url: format!("http://127.0.0.1:{port}/{token}"),
    };
    tracing::info!(
        "Lively wallpaper loopback server listening on http://127.0.0.1:{port} serving {}",
        canonical_dir.display()
    );
    Ok((listener, token, info))
}

/// Ensures `$APPDATA/wallpapers` exists, starts the loopback `127.0.0.1`
/// token-gated media server on an ephemeral port once, and returns its info.
pub fn init_wallpaper_server<R: Runtime>(
    app_handle: &AppHandle<R>,
) -> Result<()> {
    let _ = ensure_wallpaper_server_info(app_handle)?;
    Ok(())
}

fn ensure_wallpaper_server_info<R: Runtime>(
    app_handle: &AppHandle<R>,
) -> Result<WallpaperServerInfo> {
    if let Some(info) = WALLPAPER_SERVER.get() {
        return Ok(info.clone());
    }

    let _guard = WALLPAPER_SERVER_INIT_LOCK
        .lock()
        .map_err(|_| io_other("Wallpaper server initialization lock poisoned"))?;
    if let Some(info) = WALLPAPER_SERVER.get() {
        return Ok(info.clone());
    }

    let dir = wallpapers_dir_sync(app_handle)?;
    let canonical_dir =
        theseus::prelude::canonicalize(&dir).unwrap_or_else(|_| dir.clone());
    allow_wallpaper_directory(app_handle, &dir, Some(&canonical_dir));

    let (listener, token, info) =
        create_wallpaper_listener_and_info(&canonical_dir)?;

    let _ = WALLPAPER_SERVER.set(info.clone());
    let stored = WALLPAPER_SERVER.get().cloned().unwrap_or(info);

    tauri::async_runtime::spawn(async move {
        run_wallpaper_http_server(listener, canonical_dir, token).await;
    });

    Ok(stored)
}

async fn run_wallpaper_http_server(
    std_listener: std::net::TcpListener,
    canonical_dir: PathBuf,
    token: String,
) {
    let listener = match tokio::net::TcpListener::from_std(std_listener) {
        Ok(listener) => listener,
        Err(err) => {
            tracing::error!("Failed to bind async wallpaper server socket: {err}");
            return;
        }
    };

    loop {
        match listener.accept().await {
            Ok((stream, _addr)) => {
                let dir = canonical_dir.clone();
                let tok = token.clone();
                tauri::async_runtime::spawn(async move {
                    handle_http_connection(stream, dir, tok).await;
                });
            }
            Err(err) => {
                tracing::warn!("Wallpaper HTTP server accept error: {err}");
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        }
    }
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map(|pos| pos + 4)
}

fn format_http_response_head(
    status_line: &str,
    extra_headers: &str,
    keep_alive: bool,
) -> String {
    let connection = if keep_alive { "keep-alive" } else { "close" };
    format!(
        "HTTP/1.1 {status_line}\r\n\
Access-Control-Allow-Origin: *\r\n\
Access-Control-Allow-Methods: GET, HEAD, OPTIONS\r\n\
Access-Control-Allow-Headers: Range, Origin, Accept\r\n\
Access-Control-Expose-Headers: Content-Range, Content-Length, Accept-Ranges, Content-Type\r\n\
Access-Control-Allow-Private-Network: true\r\n\
Cross-Origin-Resource-Policy: cross-origin\r\n\
Cache-Control: no-store\r\n\
Connection: {connection}\r\n\
{extra_headers}\r\n"
    )
}

async fn write_http_status_response(
    stream: &mut tokio::net::TcpStream,
    status_line: &str,
    extra_headers: &str,
    keep_alive: bool,
) -> bool {
    let response =
        format_http_response_head(status_line, extra_headers, keep_alive);
    stream.write_all(response.as_bytes()).await.is_ok()
        && stream.flush().await.is_ok()
}

fn strip_request_target_authority(target: &str) -> &str {
    let lower = target.as_bytes();
    if lower.len() >= 7 && lower[..7].eq_ignore_ascii_case(b"http://") {
        let rest = &target[7..];
        return rest.find('/').map(|idx| &rest[idx..]).unwrap_or("/");
    }
    if lower.len() >= 8 && lower[..8].eq_ignore_ascii_case(b"https://") {
        let rest = &target[8..];
        return rest.find('/').map(|idx| &rest[idx..]).unwrap_or("/");
    }
    target
}

enum ParsedRange {
    Single { start: u64, end: u64 },
    Unsatisfiable,
}

fn parse_byte_range(range_header: &str, total_len: u64) -> ParsedRange {
    if total_len == 0 {
        return ParsedRange::Unsatisfiable;
    }

    let Some(spec) = range_header
        .trim()
        .strip_prefix("bytes=")
        .map(str::trim)
    else {
        return ParsedRange::Unsatisfiable;
    };

    if spec.is_empty() || spec.contains(',') {
        return ParsedRange::Unsatisfiable;
    }

    let Some((start_raw, end_raw)) = spec.split_once('-') else {
        return ParsedRange::Unsatisfiable;
    };

    let start_str = start_raw.trim();
    let end_str = end_raw.trim();

    if start_str.is_empty() {
        let Ok(suffix) = end_str.parse::<u64>() else {
            return ParsedRange::Unsatisfiable;
        };
        if suffix == 0 {
            return ParsedRange::Unsatisfiable;
        }
        let start = total_len.saturating_sub(suffix);
        return ParsedRange::Single {
            start,
            end: total_len - 1,
        };
    }

    let Ok(start) = start_str.parse::<u64>() else {
        return ParsedRange::Unsatisfiable;
    };
    if start >= total_len {
        return ParsedRange::Unsatisfiable;
    }

    if end_str.is_empty() {
        return ParsedRange::Single {
            start,
            end: total_len - 1,
        };
    }

    let Ok(requested_end) = end_str.parse::<u64>() else {
        return ParsedRange::Unsatisfiable;
    };
    if requested_end < start {
        return ParsedRange::Unsatisfiable;
    }

    let end = requested_end.min(total_len - 1);
    ParsedRange::Single { start, end }
}

async fn handle_http_connection(
    mut stream: tokio::net::TcpStream,
    canonical_dir: PathBuf,
    token: String,
) {
    let _ = stream.set_nodelay(true);
    let mut header_buf = Vec::with_capacity(2048);
    let mut chunk = [0u8; 2048];

    for _ in 0..MAX_REQUESTS_PER_CONN {
        let mut eof_clean = false;
        let header_end = loop {
            if let Some(end) = find_header_end(&header_buf) {
                break Some(end);
            }
            if header_buf.len() > MAX_HTTP_HEADER_BYTES {
                tracing::warn!("Wallpaper loopback HTTP request header too large");
                let _ = write_http_status_response(
                    &mut stream,
                    "400 Bad Request",
                    "Content-Length: 0\r\n",
                    false,
                )
                .await;
                break None;
            }
            let wait_timeout = if header_buf.is_empty() {
                HTTP_IDLE_TIMEOUT
            } else {
                HTTP_HEADER_TIMEOUT
            };
            match tokio::time::timeout(wait_timeout, stream.read(&mut chunk)).await
            {
                Ok(Ok(0)) => {
                    if header_buf.is_empty() {
                        eof_clean = true;
                    } else {
                        tracing::warn!("Wallpaper loopback HTTP partial header EOF");
                        let _ = write_http_status_response(
                            &mut stream,
                            "400 Bad Request",
                            "Content-Length: 0\r\n",
                            false,
                        )
                        .await;
                    }
                    break None;
                }
                Ok(Ok(n)) => header_buf.extend_from_slice(&chunk[..n]),
                Ok(Err(_)) | Err(_) => {
                    eof_clean = header_buf.is_empty();
                    break None;
                }
            }
        };

        let Some(header_end) = header_end else {
            let _ = eof_clean;
            break;
        };

        let Ok(header_text) = std::str::from_utf8(&header_buf[..header_end]) else {
            tracing::warn!("Wallpaper loopback HTTP non-UTF8 request headers");
            let _ = write_http_status_response(
                &mut stream,
                "400 Bad Request",
                "Content-Length: 0\r\n",
                false,
            )
            .await;
            break;
        };

        let mut lines = header_text.split("\r\n");
        let Some(request_line) = lines.next() else {
            let _ = write_http_status_response(
                &mut stream,
                "400 Bad Request",
                "Content-Length: 0\r\n",
                false,
            )
            .await;
            break;
        };

        let mut parts = request_line.split_whitespace();
        let (Some(method), Some(target)) = (parts.next(), parts.next()) else {
            tracing::warn!(request_line, "Wallpaper loopback HTTP malformed request line");
            let _ = write_http_status_response(
                &mut stream,
                "400 Bad Request",
                "Content-Length: 0\r\n",
                false,
            )
            .await;
            break;
        };
        let version = parts.next().unwrap_or("HTTP/1.1");

        let method = method.to_string();
        let target = target.to_string();
        let is_http_10 = version.eq_ignore_ascii_case("HTTP/1.0");

        let mut range_header: Option<String> = None;
        let mut wants_close = false;
        let mut wants_keep_alive = false;
        for line in lines {
            if line.is_empty() {
                break;
            }
            if let Some((name, val)) = line.split_once(':') {
                let name = name.trim();
                let val = val.trim();
                if name.eq_ignore_ascii_case("range") {
                    range_header = Some(val.to_string());
                } else if name.eq_ignore_ascii_case("connection") {
                    for item in val.split(',') {
                        let tok = item.trim();
                        if tok.eq_ignore_ascii_case("close") {
                            wants_close = true;
                        } else if tok.eq_ignore_ascii_case("keep-alive") {
                            wants_keep_alive = true;
                        }
                    }
                }
            }
        }
        let keep_alive = if is_http_10 {
            wants_keep_alive && !wants_close
        } else {
            !wants_close
        };

        // Drain the processed header frame while keeping any pipelined bytes intact.
        header_buf.drain(..header_end);

        if method == "OPTIONS" {
            tracing::debug!(
                method = %method,
                status = 204u16,
                keep_alive,
                "Wallpaper loopback HTTP request"
            );
            if !write_http_status_response(
                &mut stream,
                "204 No Content",
                "Content-Length: 0\r\n",
                keep_alive,
            )
            .await
                || !keep_alive
            {
                break;
            }
            continue;
        }

        if method != "GET" && method != "HEAD" {
            tracing::warn!(
                method = %method,
                status = 405u16,
                "Wallpaper loopback HTTP unsupported method"
            );
            let _ = write_http_status_response(
                &mut stream,
                "405 Method Not Allowed",
                "Content-Length: 0\r\n",
                keep_alive,
            )
            .await;
            if !keep_alive {
                break;
            }
            continue;
        }

        let origin_target = strip_request_target_authority(&target);
        let raw_path = origin_target.split(['?', '#']).next().unwrap_or("");
        let trimmed = raw_path.trim_start_matches('/');
        let Some((req_token, encoded_file_name)) = trimmed.split_once('/') else {
            tracing::warn!(
                method = %method,
                target = %origin_target,
                status = 403u16,
                "Wallpaper loopback HTTP request missing token/file segments"
            );
            let _ = write_http_status_response(
                &mut stream,
                "403 Forbidden",
                "Content-Length: 0\r\n",
                keep_alive,
            )
            .await;
            if !keep_alive {
                break;
            }
            continue;
        };

        if encoded_file_name.contains('/') || !constant_time_eq(req_token, &token)
        {
            tracing::warn!(
                method = %method,
                status = 403u16,
                "Wallpaper loopback HTTP request token/path mismatch"
            );
            let _ = write_http_status_response(
                &mut stream,
                "403 Forbidden",
                "Content-Length: 0\r\n",
                keep_alive,
            )
            .await;
            if !keep_alive {
                break;
            }
            continue;
        }

        let Ok(decoded_file_name) = urlencoding::decode(encoded_file_name) else {
            tracing::warn!(
                method = %method,
                status = 400u16,
                "Wallpaper loopback HTTP invalid URL encoding in filename"
            );
            let _ = write_http_status_response(
                &mut stream,
                "400 Bad Request",
                "Content-Length: 0\r\n",
                keep_alive,
            )
            .await;
            if !keep_alive {
                break;
            }
            continue;
        };
        let file_name = decoded_file_name.into_owned();

        if !is_safe_ascii_wallpaper_filename(&file_name) {
            tracing::warn!(
                method = %method,
                file_name = %file_name,
                status = 403u16,
                "Wallpaper loopback HTTP rejected unsafe filename"
            );
            let _ = write_http_status_response(
                &mut stream,
                "403 Forbidden",
                "Content-Length: 0\r\n",
                keep_alive,
            )
            .await;
            if !keep_alive {
                break;
            }
            continue;
        }

        let Ok((ext, _)) = classify_wallpaper_extension(Path::new(&file_name)) else {
            tracing::warn!(
                method = %method,
                file_name = %file_name,
                status = 403u16,
                "Wallpaper loopback HTTP rejected unsupported extension"
            );
            let _ = write_http_status_response(
                &mut stream,
                "403 Forbidden",
                "Content-Length: 0\r\n",
                keep_alive,
            )
            .await;
            if !keep_alive {
                break;
            }
            continue;
        };
        let mime = wallpaper_mime_type(&ext);

        let candidate = canonical_dir.join(&file_name);
        let Ok(canonical_file) = canonicalize_async(candidate.clone()).await else {
            tracing::warn!(
                method = %method,
                file_name = %file_name,
                expected_path = %candidate.display(),
                status = 404u16,
                "Wallpaper loopback HTTP file not found"
            );
            let _ = write_http_status_response(
                &mut stream,
                "404 Not Found",
                "Content-Length: 0\r\n",
                keep_alive,
            )
            .await;
            if !keep_alive {
                break;
            }
            continue;
        };

        if !canonical_file.starts_with(&canonical_dir) {
            tracing::warn!(
                method = %method,
                file_name = %file_name,
                status = 403u16,
                "Wallpaper loopback HTTP path escaped managed directory"
            );
            let _ = write_http_status_response(
                &mut stream,
                "403 Forbidden",
                "Content-Length: 0\r\n",
                keep_alive,
            )
            .await;
            if !keep_alive {
                break;
            }
            continue;
        }

        let mut file = match tokio::fs::File::open(&canonical_file).await {
            Ok(file) => file,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                tracing::warn!(
                    method = %method,
                    file_name = %file_name,
                    status = 404u16,
                    "Wallpaper loopback HTTP open NotFound"
                );
                let _ = write_http_status_response(
                    &mut stream,
                    "404 Not Found",
                    "Content-Length: 0\r\n",
                    keep_alive,
                )
                .await;
                if !keep_alive {
                    break;
                }
                continue;
            }
            Err(err) => {
                tracing::warn!(
                    method = %method,
                    file_name = %file_name,
                    status = 500u16,
                    "Wallpaper loopback HTTP open failed: {}",
                    err
                );
                let _ = write_http_status_response(
                    &mut stream,
                    "500 Internal Server Error",
                    "Content-Length: 0\r\n",
                    false,
                )
                .await;
                break;
            }
        };

        let Ok(metadata) = file.metadata().await else {
            tracing::warn!(
                method = %method,
                file_name = %file_name,
                status = 500u16,
                "Wallpaper loopback HTTP metadata read failed"
            );
            let _ = write_http_status_response(
                &mut stream,
                "500 Internal Server Error",
                "Content-Length: 0\r\n",
                false,
            )
            .await;
            break;
        };
        if !metadata.is_file() {
            tracing::warn!(
                method = %method,
                file_name = %file_name,
                status = 404u16,
                "Wallpaper loopback HTTP target is not a regular file"
            );
            let _ = write_http_status_response(
                &mut stream,
                "404 Not Found",
                "Content-Length: 0\r\n",
                keep_alive,
            )
            .await;
            if !keep_alive {
                break;
            }
            continue;
        }

        let total_len = metadata.len();
        if method == "HEAD" {
            if let Some(ref range_value) = range_header {
                match parse_byte_range(range_value, total_len) {
                    ParsedRange::Unsatisfiable => {
                        let headers = format!(
                            "Content-Range: bytes */{total_len}\r\n\
Accept-Ranges: bytes\r\n\
Content-Length: 0\r\n"
                        );
                        tracing::warn!(
                            method = %method,
                            file_name = %file_name,
                            range = ?range_header,
                            status = 416u16,
                            "Wallpaper loopback HTTP HEAD unsatisfiable range"
                        );
                        let ok = write_http_status_response(
                            &mut stream,
                            "416 Range Not Satisfiable",
                            &headers,
                            keep_alive,
                        )
                        .await;
                        if !ok || !keep_alive {
                            break;
                        }
                    }
                    ParsedRange::Single { start, end } => {
                        let nbytes = end + 1 - start;
                        let headers = format!(
                            "Content-Type: {mime}\r\n\
Accept-Ranges: bytes\r\n\
Content-Range: bytes {start}-{end}/{total_len}\r\n\
Content-Length: {nbytes}\r\n"
                        );
                        tracing::debug!(
                            method = %method,
                            file_name = %file_name,
                            range = ?range_header,
                            status = 206u16,
                            content_type = mime,
                            bytes = 0u64,
                            keep_alive,
                            "Wallpaper loopback HTTP request"
                        );
                        let ok = write_http_status_response(
                            &mut stream,
                            "206 Partial Content",
                            &headers,
                            keep_alive,
                        )
                        .await;
                        if !ok || !keep_alive {
                            break;
                        }
                    }
                }
            } else {
                let headers = format!(
                    "Content-Type: {mime}\r\n\
Accept-Ranges: bytes\r\n\
Content-Length: {total_len}\r\n"
                );
                tracing::debug!(
                    method = %method,
                    file_name = %file_name,
                    range = ?range_header,
                    status = 200u16,
                    content_type = mime,
                    bytes = 0u64,
                    keep_alive,
                    "Wallpaper loopback HTTP request"
                );
                let ok = write_http_status_response(
                    &mut stream,
                    "200 OK",
                    &headers,
                    keep_alive,
                )
                .await;
                if !ok || !keep_alive {
                    break;
                }
            }
            continue;
        }

        if let Some(ref range_value) = range_header {
            match parse_byte_range(range_value, total_len) {
                ParsedRange::Unsatisfiable => {
                    let headers = format!(
                        "Content-Range: bytes */{total_len}\r\n\
Accept-Ranges: bytes\r\n\
Content-Length: 0\r\n"
                    );
                    tracing::warn!(
                        method = %method,
                        file_name = %file_name,
                        range = ?range_header,
                        status = 416u16,
                        "Wallpaper loopback HTTP unsatisfiable range"
                    );
                    let ok = write_http_status_response(
                        &mut stream,
                        "416 Range Not Satisfiable",
                        &headers,
                        keep_alive,
                    )
                    .await;
                    if !ok || !keep_alive {
                        break;
                    }
                    continue;
                }
                ParsedRange::Single { start, end } => {
                    let nbytes = end + 1 - start;
                    if file.seek(SeekFrom::Start(start)).await.is_err() {
                        tracing::warn!(
                            method = %method,
                            file_name = %file_name,
                            status = 500u16,
                            "Wallpaper loopback HTTP seek failed"
                        );
                        let _ = write_http_status_response(
                            &mut stream,
                            "500 Internal Server Error",
                            "Content-Length: 0\r\n",
                            false,
                        )
                        .await;
                        break;
                    }

                    let headers = format!(
                        "Content-Type: {mime}\r\n\
Accept-Ranges: bytes\r\n\
Content-Range: bytes {start}-{end}/{total_len}\r\n\
Content-Length: {nbytes}\r\n"
                    );
                    let head = format_http_response_head(
                        "206 Partial Content",
                        &headers,
                        keep_alive,
                    );
                    let mut stream_ok =
                        stream.write_all(head.as_bytes()).await.is_ok();
                    let mut sent_bytes = 0u64;
                    if stream_ok {
                        let mut limited = file.take(nbytes);
                        match tokio::io::copy(&mut limited, &mut stream).await {
                            Ok(copied) => {
                                sent_bytes = copied;
                                stream_ok =
                                    copied == nbytes && stream.flush().await.is_ok();
                            }
                            Err(_) => {
                                stream_ok = false;
                            }
                        }
                    }
                    tracing::debug!(
                        method = %method,
                        file_name = %file_name,
                        range = ?range_header,
                        status = 206u16,
                        content_type = mime,
                        bytes = sent_bytes,
                        keep_alive,
                        "Wallpaper loopback HTTP request"
                    );
                    if !stream_ok || !keep_alive {
                        break;
                    }
                    continue;
                }
            }
        }

        let headers = format!(
            "Content-Type: {mime}\r\n\
Accept-Ranges: bytes\r\n\
Content-Length: {total_len}\r\n"
        );
        let head = format_http_response_head("200 OK", &headers, keep_alive);
        let mut stream_ok = stream.write_all(head.as_bytes()).await.is_ok();
        let mut sent_bytes = 0u64;
        if stream_ok {
            match tokio::io::copy(&mut file, &mut stream).await {
                Ok(copied) => {
                    sent_bytes = copied;
                    stream_ok =
                        copied == total_len && stream.flush().await.is_ok();
                }
                Err(_) => {
                    stream_ok = false;
                }
            }
        }
        tracing::debug!(
            method = %method,
            file_name = %file_name,
            range = ?range_header,
            status = 200u16,
            content_type = mime,
            bytes = sent_bytes,
            keep_alive,
            "Wallpaper loopback HTTP request"
        );
        if !stream_ok || !keep_alive {
            break;
        }
    }

    let _ = stream.flush().await;
    let _ = stream.shutdown().await;
    let _ = tokio::time::timeout(Duration::from_millis(250), async {
        let mut drain = [0u8; 256];
        loop {
            match stream.read(&mut drain).await {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
        }
    })
    .await;
}

fn build_wallpaper_server_url(
    server: &WallpaperServerInfo,
    managed_path: &Path,
) -> Result<String> {
    let file_name = managed_path
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| is_safe_ascii_wallpaper_filename(name))
        .ok_or_else(|| io_invalid("Invalid managed wallpaper file name"))?;

    Ok(format!("{}/{file_name}", server.base_url))
}

fn build_asset_payload<R: Runtime>(
    app_handle: &AppHandle<R>,
    managed_path: &Path,
    file_name: String,
    kind: LivelyWallpaperKind,
    needs_transcode: bool,
) -> Result<LivelyWallpaperAsset> {
    let server = ensure_wallpaper_server_info(app_handle)?;
    if let Err(err) = app_handle.asset_protocol_scope().allow_file(managed_path)
    {
        tracing::warn!(
            "Failed to register wallpaper file {} in asset protocol scope: {}",
            managed_path.display(),
            err
        );
    }

    let asset_url = build_wallpaper_server_url(&server, managed_path)?;

    Ok(LivelyWallpaperAsset {
        file_path: managed_path.to_string_lossy().into_owned(),
        asset_url,
        file_name,
        kind,
        needs_transcode,
    })
}

fn contains_hevc_fourcc(bytes: &[u8]) -> bool {
    bytes
        .windows(4)
        .any(|w| matches!(w, b"hvc1" | b"hev1" | b"hvcC" | b"dvh1" | b"dvhe"))
}

fn scan_iso_hevc_boxes(path: &Path) -> bool {
    const SCAN_WINDOW: usize = 512 * 1024;
    let Ok(mut file) = std::fs::File::open(path) else {
        return false;
    };
    let len = file.metadata().map(|m| m.len()).unwrap_or(0);
    if len == 0 {
        return false;
    }

    let head_len = (len as usize).min(SCAN_WINDOW);
    let mut buf = vec![0u8; head_len];
    if file.read_exact(&mut buf).is_ok() && contains_hevc_fourcc(&buf) {
        return true;
    }

    if len > SCAN_WINDOW as u64 {
        let tail_start = len.saturating_sub(SCAN_WINDOW as u64);
        let tail_len = (len - tail_start) as usize;
        buf.resize(tail_len, 0);
        if file.seek(SeekFrom::Start(tail_start)).is_ok()
            && file.read_exact(&mut buf).is_ok()
            && contains_hevc_fourcc(&buf)
        {
            return true;
        }
    }

    false
}

#[cfg(windows)]
fn find_executable_in_package(
    dir: &Path,
    exe_name: &str,
    depth: usize,
    remaining_dirs: &mut usize,
) -> Option<PathBuf> {
    if *remaining_dirs == 0 || depth > 3 {
        return None;
    }
    *remaining_dirs -= 1;

    for candidate in [dir.join("bin").join(exe_name), dir.join(exe_name)] {
        if candidate.is_file() {
            return Some(candidate);
        }
    }

    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        if *remaining_dirs == 0 {
            break;
        }
        let path = entry.path();
        if path.is_dir()
            && let Some(found) = find_executable_in_package(
                &path,
                exe_name,
                depth + 1,
                remaining_dirs,
            )
        {
            return Some(found);
        }
    }
    None
}

fn find_media_tool(base_name: &str) -> Option<PathBuf> {
    let exe_name = if cfg!(windows) {
        format!("{base_name}.exe")
    } else {
        base_name.to_string()
    };

    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join(&exe_name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    #[cfg(windows)]
    {
        if let Some(local_app_data) = std::env::var_os("LOCALAPPDATA") {
            let local = PathBuf::from(local_app_data);
            let winget_link = local
                .join("Microsoft")
                .join("WinGet")
                .join("Links")
                .join(&exe_name);
            if winget_link.is_file() {
                return Some(winget_link);
            }

            let packages_dir =
                local.join("Microsoft").join("WinGet").join("Packages");
            if let Ok(entries) = std::fs::read_dir(&packages_dir) {
                let mut remaining_dirs = 64usize;
                for entry in entries.flatten().take(64) {
                    let pkg_path = entry.path();
                    if !pkg_path.is_dir() {
                        continue;
                    }
                    let is_ffmpeg_pkg = pkg_path
                        .file_name()
                        .and_then(|name| name.to_str())
                        .is_some_and(|name| {
                            name.starts_with("Gyan.FFmpeg")
                                || name.starts_with("BtbN.FFmpeg")
                        });
                    if is_ffmpeg_pkg
                        && let Some(found) = find_executable_in_package(
                            &pkg_path,
                            &exe_name,
                            0,
                            &mut remaining_dirs,
                        )
                    {
                        return Some(found);
                    }
                }
            }
        }

        if let Some(user_profile) = std::env::var_os("USERPROFILE") {
            let scoop = PathBuf::from(user_profile)
                .join("scoop")
                .join("shims")
                .join(&exe_name);
            if scoop.is_file() {
                return Some(scoop);
            }
        }

        for dir in [
            r"C:\ProgramData\chocolatey\bin",
            r"C:\ffmpeg\bin",
            r"C:\Program Files\ffmpeg\bin",
        ] {
            let candidate = Path::new(dir).join(&exe_name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    #[cfg(not(windows))]
    {
        for dir in ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"] {
            let candidate = Path::new(dir).join(&exe_name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    None
}

fn find_ffmpeg() -> Option<PathBuf> {
    find_media_tool("ffmpeg")
}

fn find_ffprobe() -> Option<PathBuf> {
    if let Some(ffmpeg) = find_ffmpeg()
        && let Some(parent) = ffmpeg.parent()
    {
        let sibling_name = if cfg!(windows) {
            "ffprobe.exe"
        } else {
            "ffprobe"
        };
        let sibling = parent.join(sibling_name);
        if sibling.is_file() {
            return Some(sibling);
        }
    }
    find_media_tool("ffprobe")
}

async fn detect_needs_transcode_async(path: PathBuf, ext: String) -> bool {
    let file_label = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("wallpaper")
        .to_string();

    if ext == "mkv" {
        tracing::info!(
            file = %file_label,
            codec_name = "mkv",
            pix_fmt = "",
            needs_transcode = true,
            "Wallpaper codec detection completed"
        );
        return true;
    }
    if !matches!(ext.as_str(), "mp4" | "mov" | "webm") {
        return false;
    }

    let ffprobe = tokio::task::spawn_blocking(find_ffprobe)
        .await
        .ok()
        .flatten();
    if let Some(ref ffprobe_path) = ffprobe {
        tracing::info!(
            file = %file_label,
            ffprobe = %ffprobe_path.display(),
            "Probing wallpaper video codec via ffprobe"
        );
        if let Some(parent) = path.parent()
            && let Some(basename) = path.file_name().and_then(|n| n.to_str())
        {
            let mut cmd = tokio::process::Command::new(ffprobe_path);
            #[cfg(windows)]
            cmd.creation_flags(0x0800_0000);
            cmd.stdin(std::process::Stdio::null());
            cmd.current_dir(parent);
            cmd.kill_on_drop(true);
            cmd.args([
                "-v",
                "error",
                "-select_streams",
                "v:0",
                "-show_entries",
                "stream=codec_name,pix_fmt",
                "-of",
                "default=noprint_wrappers=1",
                basename,
            ]);

            if let Ok(Ok(output)) =
                tokio::time::timeout(FFPROBE_TIMEOUT, cmd.output()).await
                && output.status.success()
            {
                let stdout = String::from_utf8_lossy(&output.stdout);
                let mut codec_name = String::new();
                let mut pix_fmt = String::new();
                for line in stdout.lines() {
                    if let Some(val) = line.strip_prefix("codec_name=") {
                        codec_name = val.trim().to_ascii_lowercase();
                    } else if let Some(val) = line.strip_prefix("pix_fmt=") {
                        pix_fmt = val.trim().to_ascii_lowercase();
                    }
                }
                if !codec_name.is_empty() {
                    let unsupported_codec = !matches!(
                        codec_name.as_str(),
                        "h264" | "vp8" | "vp9" | "av1"
                    );
                    let unsupported_pix_fmt = codec_name == "h264"
                        && !pix_fmt.is_empty()
                        && !matches!(
                            pix_fmt.as_str(),
                            "yuv420p" | "yuvj420p" | "nv12"
                        );
                    let needs = unsupported_codec || unsupported_pix_fmt;
                    tracing::info!(
                        file = %file_label,
                        codec_name = %codec_name,
                        pix_fmt = %pix_fmt,
                        needs_transcode = needs,
                        "Wallpaper codec detection completed"
                    );
                    return needs;
                }
            }
        }
    } else {
        tracing::info!(
            file = %file_label,
            "ffprobe not found; falling back to ISO BMFF HEVC box inspection"
        );
    }

    if matches!(ext.as_str(), "mp4" | "mov") {
        let hevc = tokio::task::spawn_blocking(move || scan_iso_hevc_boxes(&path))
            .await
            .unwrap_or(false);
        tracing::info!(
            file = %file_label,
            iso_hevc_detected = hevc,
            needs_transcode = hevc,
            "Wallpaper ISO BMFF box scan completed"
        );
        return hevc;
    }

    false
}

fn cancel_active_transcode_internal() {
    if let Ok(mut guard) = ACTIVE_TRANSCODE_CANCEL.lock()
        && let Some((_, tx)) = guard.take()
    {
        let _ = tx.send(true);
    }
}

fn register_transcode_job() -> (u64, watch::Receiver<bool>) {
    cancel_active_transcode_internal();
    let job_id = NEXT_TRANSCODE_JOB_ID.fetch_add(1, Ordering::Relaxed);
    let (tx, rx) = watch::channel(false);
    if let Ok(mut guard) = ACTIVE_TRANSCODE_CANCEL.lock() {
        *guard = Some((job_id, tx));
    }
    (job_id, rx)
}

fn clear_transcode_job(job_id: u64) {
    if let Ok(mut guard) = ACTIVE_TRANSCODE_CANCEL.lock()
        && guard.as_ref().is_some_and(|(id, _)| *id == job_id)
    {
        *guard = None;
    }
}

async fn run_ffmpeg_transcode(
    ffmpeg: &Path,
    working_dir: &Path,
    input_name: &str,
    tmp_name: &str,
    tmp_path: &Path,
    include_audio: bool,
    cancel_rx: &mut watch::Receiver<bool>,
) -> std::result::Result<(), String> {
    if *cancel_rx.borrow() {
        return Err("WALLPAPER_TRANSCODE_CANCELLED: Transcode cancelled".to_string());
    }

    let mut cmd = tokio::process::Command::new(ffmpeg);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    cmd.stdin(std::process::Stdio::null());
    cmd.stdout(std::process::Stdio::null());
    cmd.stderr(std::process::Stdio::piped());
    cmd.current_dir(working_dir);
    cmd.kill_on_drop(true);

    cmd.args(["-y", "-hide_banner", "-loglevel", "error"])
        .arg("-i")
        .arg(input_name)
        .args(["-map", "0:v:0"]);

    if include_audio {
        cmd.args(["-map", "0:a?"]);
    } else {
        cmd.arg("-an");
    }

    cmd.args([
        "-dn",
        "-sn",
        "-vf",
        "scale=trunc(iw/2)*2:trunc(ih/2)*2",
        "-c:v",
        "libx264",
        "-preset",
        "ultrafast",
        "-crf",
        "22",
        "-pix_fmt",
        "yuv420p",
    ]);

    if include_audio {
        cmd.args(["-c:a", "aac", "-b:a", "160k"]);
    }

    cmd.args(["-movflags", "+faststart", "-f", "mp4", tmp_name]);

    let mut child = cmd.spawn().map_err(|err| err.to_string())?;
    let mut stderr_pipe = child.stderr.take();
    let timeout = tokio::time::sleep(TRANSCODE_TIMEOUT);
    tokio::pin!(timeout);

    let outcome: std::result::Result<std::process::ExitStatus, String> = tokio::select! {
        status_res = child.wait() => {
            status_res.map_err(|err| err.to_string())
        }
        changed = cancel_rx.changed() => {
            let _ = changed;
            let _ = child.kill().await;
            let _ = child.wait().await;
            let _ = tokio::fs::remove_file(tmp_path).await;
            return Err("WALLPAPER_TRANSCODE_CANCELLED: Transcode cancelled".to_string());
        }
        () = &mut timeout => {
            let _ = child.kill().await;
            let _ = child.wait().await;
            let _ = tokio::fs::remove_file(tmp_path).await;
            return Err("WALLPAPER_TRANSCODE_TIMEOUT: Transcode timed out".to_string());
        }
    };

    let mut stderr_bytes = Vec::new();
    if let Some(ref mut pipe) = stderr_pipe {
        let _ = pipe.read_to_end(&mut stderr_bytes).await;
    }

    match outcome {
        Ok(status) if status.success() => {
            let valid = tokio::fs::metadata(tmp_path)
                .await
                .is_ok_and(|meta| meta.is_file() && meta.len() > 0);
            if valid {
                Ok(())
            } else {
                let _ = tokio::fs::remove_file(tmp_path).await;
                Err("ffmpeg produced an empty output file".to_string())
            }
        }
        Ok(status) => {
            let _ = tokio::fs::remove_file(tmp_path).await;
            let stderr = String::from_utf8_lossy(&stderr_bytes).trim().to_string();
            Err(if stderr.is_empty() {
                format!("ffmpeg exited with status {status}")
            } else {
                stderr
            })
        }
        Err(err) => {
            let _ = tokio::fs::remove_file(tmp_path).await;
            Err(err)
        }
    }
}

/// Returns the base URL (`http://127.0.0.1:<port>/<token>`) of the per-session
/// loopback wallpaper HTTP server.
#[tauri::command]
pub async fn get_wallpaper_server_url<R: Runtime>(
    app_handle: AppHandle<R>,
) -> Result<String> {
    let info = ensure_wallpaper_server_info(&app_handle)?;
    Ok(info.base_url)
}

/// Reads the durable Lively Wallpaper configuration from `$APPDATA/lively-wallpaper.json`.
#[tauri::command]
pub async fn get_lively_wallpaper_config<R: Runtime>(
    app_handle: AppHandle<R>,
) -> Result<Option<PersistedLivelyWallpaperConfig>> {
    let _fs_guard = wallpaper_fs_lock().lock().await;
    let config_path = wallpaper_config_path(&app_handle)?;
    Ok(read_persisted_config_from_path(&config_path).await?)
}

/// Persists (or clears when `None`) the Lively Wallpaper configuration to
/// `$APPDATA/lively-wallpaper.json` atomically.
#[tauri::command]
pub async fn save_lively_wallpaper_config<R: Runtime>(
    app_handle: AppHandle<R>,
    config: Option<PersistedLivelyWallpaperConfig>,
) -> Result<()> {
    let _fs_guard = wallpaper_fs_lock().lock().await;
    let config_path = wallpaper_config_path(&app_handle)?;
    write_persisted_config_to_path(&config_path, config.as_ref()).await?;
    if let Some(ref saved) = config {
        tracing::info!(
            file_path = %saved.file_path,
            kind = ?saved.kind,
            "Saved lively wallpaper config to disk"
        );
    } else {
        tracing::info!("Cleared persisted lively wallpaper config on disk");
    }
    Ok(())
}

/// Cancels any currently running background wallpaper video transcode job.
#[tauri::command]
pub async fn cancel_wallpaper_transcode() -> Result<()> {
    cancel_active_transcode_internal();
    Ok(())
}

/// Copies a user-selected image or video into the managed `$APPDATA/wallpapers`
/// directory under a safe ASCII filename (`wallpaper-<timestamp>-<hex>.<ext>`).
#[tauri::command]
pub async fn import_lively_wallpaper<R: Runtime>(
    app_handle: AppHandle<R>,
    source_path: String,
) -> Result<LivelyWallpaperAsset> {
    cancel_active_transcode_internal();

    let source = PathBuf::from(&source_path);
    let metadata = tokio::fs::metadata(&source).await?;
    if !metadata.is_file() {
        return Err(
            io_invalid("Selected wallpaper path is not a regular file").into(),
        );
    }

    let (ext, kind) = classify_wallpaper_extension(&source)?;
    let display_name = source
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .unwrap_or("wallpaper")
        .to_string();

    let dir = wallpapers_dir(&app_handle).await?;
    let canonical_dir = canonicalize_async(dir.clone()).await.ok();
    allow_wallpaper_directory(&app_handle, &dir, canonical_dir.as_deref());

    let dest = dir.join(generate_ascii_wallpaper_filename(&ext));
    tokio::fs::copy(&source, &dest).await?;

    let canonical_dest = canonicalize_async(dest).await?;
    let needs_transcode = if kind == LivelyWallpaperKind::Video {
        detect_needs_transcode_async(canonical_dest.clone(), ext).await
    } else {
        false
    };
    let asset = build_asset_payload(
        &app_handle,
        &canonical_dest,
        display_name,
        kind,
        needs_transcode,
    )?;
    let port_host = asset
        .asset_url
        .strip_prefix("http://")
        .and_then(|rest| rest.split('/').next())
        .unwrap_or("127.0.0.1");
    let managed_name = canonical_dest
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("wallpaper");
    tracing::info!(
        managed_path = %asset.file_path,
        kind = ?asset.kind,
        needs_transcode = asset.needs_transcode,
        redacted_url = %format!("http://{port_host}/<token>/{managed_name}"),
        "Imported lively wallpaper media"
    );
    Ok(asset)
}

/// Validates that a previously saved wallpaper still resides inside the managed
/// `$APPDATA/wallpapers` directory, migrates any legacy non-ASCII filename to a
/// safe ASCII name if needed, and returns its loopback HTTP URL (or `None`).
#[tauri::command]
pub async fn resolve_lively_wallpaper<R: Runtime>(
    app_handle: AppHandle<R>,
    file_path: String,
) -> Result<Option<LivelyWallpaperAsset>> {
    if file_path.trim().is_empty() {
        return Ok(None);
    }

    let dir = wallpapers_dir(&app_handle).await?;
    let Ok(canonical_dir) = canonicalize_async(dir.clone()).await else {
        return Ok(None);
    };
    let Ok(mut canonical_file) =
        canonicalize_async(PathBuf::from(&file_path)).await
    else {
        tracing::warn!(
            file_path = %file_path,
            "Saved lively wallpaper file not found on disk during resolve"
        );
        return Ok(None);
    };

    if !canonical_file.starts_with(&canonical_dir) {
        tracing::warn!(
            file_path = %canonical_file.display(),
            managed_dir = %canonical_dir.display(),
            "Saved lively wallpaper resides outside managed directory"
        );
        return Ok(None);
    }

    let Ok(metadata) = tokio::fs::metadata(&canonical_file).await else {
        return Ok(None);
    };
    if !metadata.is_file() {
        return Ok(None);
    }

    let Ok((ext, kind)) = classify_wallpaper_extension(&canonical_file) else {
        return Ok(None);
    };

    let current_name = canonical_file
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("");
    if !is_safe_ascii_wallpaper_filename(current_name) {
        let safe_dest = canonical_dir.join(generate_ascii_wallpaper_filename(&ext));
        if tokio::fs::rename(&canonical_file, &safe_dest).await.is_ok()
            && let Ok(canon) = canonicalize_async(safe_dest).await
        {
            canonical_file = canon;
        }
    }

    allow_wallpaper_directory(&app_handle, &dir, Some(&canonical_dir));
    let file_name = canonical_file
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("wallpaper")
        .to_string();
    let needs_transcode = if kind == LivelyWallpaperKind::Video {
        detect_needs_transcode_async(canonical_file.clone(), ext).await
    } else {
        false
    };

    let payload = build_asset_payload(
        &app_handle,
        &canonical_file,
        file_name,
        kind,
        needs_transcode,
    )?;
    tracing::debug!(
        managed_path = %payload.file_path,
        kind = ?payload.kind,
        needs_transcode = payload.needs_transcode,
        "Resolved lively wallpaper media"
    );
    Ok(Some(payload))
}

/// Transcodes an HEVC/H.265, non-8-bit H.264, incompatible AAC, or MKV managed
/// wallpaper video into a WebView2-compatible H.264/AAC MP4 inside `$APPDATA/wallpapers`.
#[tauri::command]
pub async fn transcode_wallpaper_video<R: Runtime>(
    app_handle: AppHandle<R>,
    file_path: String,
    file_name: Option<String>,
) -> Result<LivelyWallpaperAsset> {
    if file_path.trim().is_empty() {
        return Err(io_invalid("Empty wallpaper file path").into());
    }

    let dir = wallpapers_dir(&app_handle).await?;
    let canonical_dir = canonicalize_async(dir.clone()).await?;
    let canonical_file = canonicalize_async(PathBuf::from(&file_path)).await?;
    if !canonical_file.starts_with(&canonical_dir) {
        return Err(io_invalid(
            "Wallpaper file must reside inside managed wallpapers directory",
        )
        .into());
    }

    let metadata = tokio::fs::metadata(&canonical_file).await?;
    if !metadata.is_file() {
        return Err(io_invalid("Wallpaper path is not a regular file").into());
    }

    let (_, kind) = classify_wallpaper_extension(&canonical_file)?;
    if kind != LivelyWallpaperKind::Video {
        return Err(io_invalid("Only video wallpapers can be transcoded").into());
    }

    let input_name = canonical_file
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| is_safe_ascii_wallpaper_filename(name))
        .ok_or_else(|| io_invalid("Invalid managed wallpaper source filename"))?
        .to_string();

    let Some(ffmpeg) = tokio::task::spawn_blocking(find_ffmpeg)
        .await
        .map_err(io_other)?
    else {
        tracing::warn!(
            input = %input_name,
            "Skipping wallpaper video transcode: WALLPAPER_FFMPEG_NOT_FOUND"
        );
        return Err(
            io_other("WALLPAPER_FFMPEG_NOT_FOUND: ffmpeg executable not found").into(),
        );
    };

    tracing::info!(
        input = %input_name,
        ffmpeg = %ffmpeg.display(),
        "Starting wallpaper video transcode to H.264/AAC MP4"
    );
    let started_at = Instant::now();

    let (job_id, mut cancel_rx) = register_transcode_job();
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let simple = uuid::Uuid::new_v4().simple().to_string();
    let tmp_name = format!(".transcode-{millis}-{}.mp4.tmp", &simple[..8]);
    let tmp_dest = canonical_dir.join(&tmp_name);

    let mut result = run_ffmpeg_transcode(
        &ffmpeg,
        &canonical_dir,
        &input_name,
        &tmp_name,
        &tmp_dest,
        true,
        &mut cancel_rx,
    )
    .await;

    if let Err(ref err) = result
        && !err.contains("WALLPAPER_TRANSCODE_CANCELLED")
        && !err.contains("WALLPAPER_TRANSCODE_TIMEOUT")
    {
        tracing::warn!(
            input = %input_name,
            error = %err,
            "Wallpaper transcode with audio failed; retrying video-only"
        );
        result = run_ffmpeg_transcode(
            &ffmpeg,
            &canonical_dir,
            &input_name,
            &tmp_name,
            &tmp_dest,
            false,
            &mut cancel_rx,
        )
        .await;
    }

    clear_transcode_job(job_id);

    if let Err(err) = result {
        let _ = tokio::fs::remove_file(&tmp_dest).await;
        tracing::warn!(
            input = %input_name,
            elapsed_ms = started_at.elapsed().as_millis() as u64,
            error = %err,
            "Wallpaper video transcode did not complete"
        );
        if err.contains("WALLPAPER_TRANSCODE_CANCELLED")
            || err.contains("WALLPAPER_TRANSCODE_TIMEOUT")
        {
            return Err(io_other(err).into());
        }
        return Err(io_other(format!("Failed to transcode wallpaper video: {err}")).into());
    }

    let final_name = generate_ascii_wallpaper_filename("mp4");
    let final_dest = canonical_dir.join(&final_name);
    if let Err(err) = tokio::fs::rename(&tmp_dest, &final_dest).await {
        let _ = tokio::fs::remove_file(&tmp_dest).await;
        return Err(err.into());
    }

    let canonical_dest = canonicalize_async(final_dest).await?;
    allow_wallpaper_directory(&app_handle, &dir, Some(&canonical_dir));

    let display_name = file_name
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| input_name.clone());

    tracing::info!(
        input = %input_name,
        output = %final_name,
        elapsed_ms = started_at.elapsed().as_millis() as u64,
        "Completed wallpaper video transcode"
    );

    build_asset_payload(
        &app_handle,
        &canonical_dest,
        display_name,
        LivelyWallpaperKind::Video,
        false,
    )
}

async fn cleanup_wallpapers_in_dir(
    canonical_dir: &Path,
    keep_file_path: Option<&str>,
    persisted_file_path: Option<&str>,
) -> std::io::Result<usize> {
    let keep_trimmed = keep_file_path.map(str::trim).filter(|p| !p.is_empty());
    let persisted_trimmed = persisted_file_path
        .map(str::trim)
        .filter(|p| !p.is_empty());

    let mut keep_paths: Vec<PathBuf> = Vec::new();
    if let Some(path) = keep_trimmed {
        match canonicalize_async(PathBuf::from(path)).await {
            Ok(canon) => keep_paths.push(canon),
            Err(err) => {
                tracing::warn!(
                    keep_file_path = %path,
                    "Aborting wallpaper cleanup because keep_file_path failed to canonicalize: {}",
                    err
                );
                return Ok(0);
            }
        }
    }

    if let Some(path) = persisted_trimmed {
        match canonicalize_async(PathBuf::from(path)).await {
            Ok(canon) => {
                if !keep_paths.iter().any(|k| same_managed_path(k, &canon)) {
                    keep_paths.push(canon);
                }
            }
            Err(err) => {
                if keep_trimmed.is_none() {
                    tracing::warn!(
                        persisted_file_path = %path,
                        "Aborting wallpaper cleanup because persisted wallpaper failed to canonicalize: {}",
                        err
                    );
                    return Ok(0);
                }
            }
        }
    }

    let mut removed = 0usize;
    let mut entries = tokio::fs::read_dir(canonical_dir).await?;
    while let Some(entry) = entries.next_entry().await? {
        let entry_path = entry.path();
        let is_managed_wallpaper = entry_path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with("wallpaper-"));
        if !is_managed_wallpaper {
            continue;
        }

        let Ok(file_type) = entry.file_type().await else {
            continue;
        };
        if !file_type.is_file() {
            continue;
        }

        let canonical_entry = canonicalize_async(entry_path.clone())
            .await
            .unwrap_or(entry_path);
        if keep_paths
            .iter()
            .any(|keep| same_managed_path(keep, &canonical_entry))
        {
            tracing::debug!(
                path = %canonical_entry.display(),
                "Keeping managed wallpaper during cleanup"
            );
            continue;
        }

        match tokio::fs::remove_file(&canonical_entry).await {
            Ok(()) => {
                removed += 1;
                tracing::info!(
                    path = %canonical_entry.display(),
                    "Removed orphaned managed wallpaper"
                );
            }
            Err(err) => {
                tracing::warn!(
                    "Failed to remove orphaned wallpaper {}: {}",
                    canonical_entry.display(),
                    err
                );
            }
        }
    }

    Ok(removed)
}

/// Removes unreferenced managed wallpaper files from `$APPDATA/wallpapers` after
/// Save, Reset, or Clear so live previewing doesn't leak orphaned media files.
#[tauri::command]
pub async fn cleanup_lively_wallpapers<R: Runtime>(
    app_handle: AppHandle<R>,
    keep_file_path: Option<String>,
) -> Result<()> {
    let _fs_guard = wallpaper_fs_lock().lock().await;
    let dir = wallpapers_dir(&app_handle).await?;
    let Ok(canonical_dir) = canonicalize_async(dir).await else {
        return Ok(());
    };
    let config_path = wallpaper_config_path(&app_handle)?;
    let persisted_file_path = read_persisted_config_from_path(&config_path)
        .await?
        .map(|c| c.file_path);

    let _ = cleanup_wallpapers_in_dir(
        &canonical_dir,
        keep_file_path.as_deref(),
        persisted_file_path.as_deref(),
    )
    .await?;

    Ok(())
}

pub fn init<R: Runtime>() -> tauri::plugin::TauriPlugin<R> {
    tauri::plugin::Builder::new("wallpaper")
        .invoke_handler(tauri::generate_handler![
            import_lively_wallpaper,
            resolve_lively_wallpaper,
            transcode_wallpaper_video,
            cancel_wallpaper_transcode,
            get_wallpaper_server_url,
            get_lively_wallpaper_config,
            save_lively_wallpaper_config,
            cleanup_lively_wallpapers,
        ])
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    struct RawHttpResponse {
        status_line: String,
        headers: HashMap<String, String>,
        body: Vec<u8>,
    }

    async fn read_http_response(
        stream: &mut tokio::net::TcpStream,
        is_head: bool,
    ) -> RawHttpResponse {
        let mut buf = Vec::new();
        let mut tmp = [0u8; 4096];
        let header_end = loop {
            if let Some(pos) = find_header_end(&buf) {
                break pos;
            }
            let n = stream
                .read(&mut tmp)
                .await
                .expect("failed reading HTTP response headers");
            assert!(n > 0, "unexpected EOF before HTTP response headers finished");
            buf.extend_from_slice(&tmp[..n]);
        };

        let header_str = std::str::from_utf8(&buf[..header_end])
            .expect("HTTP response headers must be valid UTF-8");
        assert!(
            header_str.contains("\r\n\r\n"),
            "HTTP response must terminate headers with CRLF"
        );

        let mut lines = header_str[..header_end - 4].split("\r\n");
        let status_line = lines.next().expect("missing HTTP status line").to_string();
        let mut headers = HashMap::new();
        for line in lines {
            assert!(
                !line.starts_with(' ') && !line.starts_with('\t'),
                "HTTP header line unexpectedly indented: {line:?}"
            );
            let (name, value) = line
                .split_once(':')
                .unwrap_or_else(|| panic!("invalid header line: {line:?}"));
            headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_string());
        }

        let content_length: usize = headers
            .get("content-length")
            .expect("missing Content-Length header")
            .parse()
            .expect("invalid Content-Length");

        let mut body = buf[header_end..].to_vec();
        if is_head {
            assert!(
                body.is_empty(),
                "HEAD response unexpectedly contained body bytes"
            );
            return RawHttpResponse {
                status_line,
                headers,
                body,
            };
        }

        while body.len() < content_length {
            let n = stream
                .read(&mut tmp)
                .await
                .expect("failed reading HTTP response body");
            assert!(n > 0, "unexpected EOF reading HTTP response body");
            body.extend_from_slice(&tmp[..n]);
        }
        assert_eq!(body.len(), content_length);

        RawHttpResponse {
            status_line,
            headers,
            body,
        }
    }

    #[tokio::test]
    async fn loopback_server_serves_jpeg_and_mp4_range() {
        let temp_dir = tempfile::tempdir().expect("tempdir");
        let canonical_dir = theseus::prelude::canonicalize(temp_dir.path())
            .expect("canonicalize tempdir");

        let jpeg_name = "wallpaper-1700000000000-aabbccdd.jpeg";
        let mut jpeg_bytes = vec![0xFFu8, 0xD8, 0xFF, 0xE0];
        jpeg_bytes.extend((0..2042).map(|i| (i % 251) as u8));
        jpeg_bytes.extend_from_slice(&[0xFF, 0xD9]);
        std::fs::write(canonical_dir.join(jpeg_name), &jpeg_bytes)
            .expect("write dummy jpeg");

        let mp4_name = "wallpaper-1700000000001-11223344.mp4";
        let mp4_bytes: Vec<u8> = (0..4096).map(|i| ((i * 31) % 255) as u8).collect();
        std::fs::write(canonical_dir.join(mp4_name), &mp4_bytes)
            .expect("write dummy mp4");

        let (listener, token, info) =
            create_wallpaper_listener_and_info(&canonical_dir)
                .expect("bind wallpaper listener");
        let port: u16 = info
            .base_url
            .strip_prefix("http://127.0.0.1:")
            .and_then(|s| s.split('/').next())
            .and_then(|p| p.parse().ok())
            .expect("parse loopback port");

        let server_task = tokio::spawn(run_wallpaper_http_server(
            listener,
            canonical_dir,
            token.clone(),
        ));

        let addr = format!("127.0.0.1:{port}");
        let mut conn = tokio::net::TcpStream::connect(&addr)
            .await
            .expect("connect to wallpaper loopback server");

        // 1. GET full JPEG on keep-alive connection.
        let req = format!(
            "GET /{token}/{jpeg_name} HTTP/1.1\r\nHost: {addr}\r\nConnection: keep-alive\r\n\r\n"
        );
        conn.write_all(req.as_bytes()).await.expect("send JPEG GET");
        let resp = read_http_response(&mut conn, false).await;
        assert_eq!(resp.status_line, "HTTP/1.1 200 OK");
        assert_eq!(resp.headers.get("content-type").map(String::as_str), Some("image/jpeg"));
        assert_eq!(resp.headers.get("accept-ranges").map(String::as_str), Some("bytes"));
        assert_eq!(
            resp.headers.get("access-control-allow-origin").map(String::as_str),
            Some("*")
        );
        assert_eq!(
            resp.headers
                .get("access-control-allow-private-network")
                .map(String::as_str),
            Some("true")
        );
        assert_eq!(
            resp.headers
                .get("cross-origin-resource-policy")
                .map(String::as_str),
            Some("cross-origin")
        );
        assert_eq!(resp.body, jpeg_bytes);

        // 2. Reuse the same keep-alive connection for HEAD on the MP4.
        let head_req = format!(
            "HEAD /{token}/{mp4_name} HTTP/1.1\r\nHost: {addr}\r\nConnection: keep-alive\r\n\r\n"
        );
        conn.write_all(head_req.as_bytes())
            .await
            .expect("send MP4 HEAD");
        let head_resp = read_http_response(&mut conn, true).await;
        assert_eq!(head_resp.status_line, "HTTP/1.1 200 OK");
        assert_eq!(
            head_resp.headers.get("content-type").map(String::as_str),
            Some("video/mp4")
        );
        assert_eq!(
            head_resp.headers.get("content-length").map(String::as_str),
            Some("4096")
        );
        assert_eq!(
            head_resp.headers.get("accept-ranges").map(String::as_str),
            Some("bytes")
        );

        // 3. Reuse the same keep-alive connection for MP4 Range: bytes=0-1023.
        let range1_req = format!(
            "GET /{token}/{mp4_name} HTTP/1.1\r\nHost: {addr}\r\nRange: bytes=0-1023\r\nConnection: keep-alive\r\n\r\n"
        );
        conn.write_all(range1_req.as_bytes())
            .await
            .expect("send MP4 range 0-1023");
        let range1_resp = read_http_response(&mut conn, false).await;
        assert_eq!(range1_resp.status_line, "HTTP/1.1 206 Partial Content");
        assert_eq!(
            range1_resp.headers.get("content-type").map(String::as_str),
            Some("video/mp4")
        );
        assert_eq!(
            range1_resp.headers.get("content-range").map(String::as_str),
            Some("bytes 0-1023/4096")
        );
        assert_eq!(
            range1_resp.headers.get("content-length").map(String::as_str),
            Some("1024")
        );
        assert_eq!(range1_resp.body, mp4_bytes[..1024]);

        // 4. Subsequent byte range on same connection.
        let range2_req = format!(
            "GET /{token}/{mp4_name} HTTP/1.1\r\nHost: {addr}\r\nRange: bytes=1024-2047\r\nConnection: close\r\n\r\n"
        );
        conn.write_all(range2_req.as_bytes())
            .await
            .expect("send MP4 range 1024-2047");
        let range2_resp = read_http_response(&mut conn, false).await;
        assert_eq!(range2_resp.status_line, "HTTP/1.1 206 Partial Content");
        assert_eq!(
            range2_resp.headers.get("content-range").map(String::as_str),
            Some("bytes 1024-2047/4096")
        );
        assert_eq!(range2_resp.body, mp4_bytes[1024..2048]);
        drop(conn);

        // 5. Unsatisfiable range returns 416.
        let mut conn2 = tokio::net::TcpStream::connect(&addr)
            .await
            .expect("reconnect for error checks");
        let bad_range = format!(
            "GET /{token}/{mp4_name} HTTP/1.1\r\nHost: {addr}\r\nRange: bytes=50000-60000\r\nConnection: close\r\n\r\n"
        );
        conn2.write_all(bad_range.as_bytes()).await.unwrap();
        let bad_range_resp = read_http_response(&mut conn2, false).await;
        assert_eq!(bad_range_resp.status_line, "HTTP/1.1 416 Range Not Satisfiable");
        drop(conn2);

        // 6. Wrong token returns 403 Forbidden.
        let mut conn3 = tokio::net::TcpStream::connect(&addr).await.unwrap();
        let bad_tok = format!(
            "GET /wrongtoken/{jpeg_name} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n"
        );
        conn3.write_all(bad_tok.as_bytes()).await.unwrap();
        let bad_tok_resp = read_http_response(&mut conn3, false).await;
        assert_eq!(bad_tok_resp.status_line, "HTTP/1.1 403 Forbidden");
        drop(conn3);

        // 7. Missing managed file returns 404 Not Found.
        let mut conn4 = tokio::net::TcpStream::connect(&addr).await.unwrap();
        let missing_req = format!(
            "GET /{token}/wallpaper-1700000000999-deadbeef.mp4 HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n"
        );
        conn4.write_all(missing_req.as_bytes()).await.unwrap();
        let missing_resp = read_http_response(&mut conn4, false).await;
        assert_eq!(missing_resp.status_line, "HTTP/1.1 404 Not Found");
        drop(conn4);

        // 8. OPTIONS preflight returns 204 with CORS + Private Network headers.
        let mut conn5 = tokio::net::TcpStream::connect(&addr).await.unwrap();
        let opt_req = format!(
            "OPTIONS /{token}/{mp4_name} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n"
        );
        conn5.write_all(opt_req.as_bytes()).await.unwrap();
        let opt_resp = read_http_response(&mut conn5, true).await;
        assert_eq!(opt_resp.status_line, "HTTP/1.1 204 No Content");
        assert_eq!(
            opt_resp
                .headers
                .get("access-control-allow-private-network")
                .map(String::as_str),
            Some("true")
        );

        server_task.abort();
    }

    #[tokio::test]
    async fn cleanup_preserves_kept_and_persisted_files_and_aborts_on_missing_keep() {
        let temp_dir = tempfile::tempdir().expect("tempdir");
        let canonical_dir = theseus::prelude::canonicalize(temp_dir.path())
            .expect("canonicalize tempdir");

        let keep_file = canonical_dir.join("wallpaper-1700000000000-aaaaaaaa.jpeg");
        let persisted_file =
            canonical_dir.join("wallpaper-1700000000001-bbbbbbbb.jpeg");
        let orphan_file = canonical_dir.join("wallpaper-1700000000002-cccccccc.mp4");
        let non_wallpaper = canonical_dir.join("notes.txt");

        std::fs::write(&keep_file, b"keep").unwrap();
        std::fs::write(&persisted_file, b"persisted").unwrap();
        std::fs::write(&orphan_file, b"orphan").unwrap();
        std::fs::write(&non_wallpaper, b"notes").unwrap();

        let missing_keep = canonical_dir.join("wallpaper-1700000000999-missing.jpeg");
        let removed_on_missing = cleanup_wallpapers_in_dir(
            &canonical_dir,
            Some(&missing_keep.to_string_lossy()),
            Some(&persisted_file.to_string_lossy()),
        )
        .await
        .expect("cleanup with missing keep");
        assert_eq!(removed_on_missing, 0);
        assert!(orphan_file.is_file());

        let removed = cleanup_wallpapers_in_dir(
            &canonical_dir,
            Some(&keep_file.to_string_lossy()),
            Some(&persisted_file.to_string_lossy()),
        )
        .await
        .expect("cleanup orphaned files");
        assert_eq!(removed, 1);
        assert!(keep_file.is_file());
        assert!(persisted_file.is_file());
        assert!(!orphan_file.exists());
        assert!(non_wallpaper.is_file());
    }

    #[tokio::test]
    async fn persisted_config_json_roundtrip() {
        let temp_dir = tempfile::tempdir().expect("tempdir");
        let config_path = temp_dir.path().join("lively-wallpaper.json");
        let cfg = PersistedLivelyWallpaperConfig {
            file_path: "C:\\wallpapers\\wallpaper-1700000000000-aaaaaaaa.jpeg"
                .to_string(),
            file_name: Some("anastasya.jpeg".to_string()),
            kind: LivelyWallpaperKind::Image,
            brightness: 90,
            blur: 6,
            volume: 0,
            muted: true,
        };

        write_persisted_config_to_path(&config_path, Some(&cfg))
            .await
            .expect("write config");
        let loaded = read_persisted_config_from_path(&config_path)
            .await
            .expect("read config");
        assert_eq!(loaded, Some(cfg));

        write_persisted_config_to_path(&config_path, None)
            .await
            .expect("clear config");
        let cleared = read_persisted_config_from_path(&config_path)
            .await
            .expect("read cleared config");
        assert_eq!(cleared, None);
    }

    #[test]
    fn tauri_conf_csp_allows_loopback_wallpaper_urls() {
        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../../tauri.conf.json"))
                .expect("parse apps/app/tauri.conf.json");
        let security = &conf["app"]["security"];
        assert!(
            security.get("devCsp").is_none(),
            "tauri.conf.json must not define a restrictive devCsp override"
        );

        let csp_map = security["csp"]
            .as_object()
            .expect("app.security.csp must be a directive map");

        let flatten = |key: &str| -> String {
            match &csp_map[key] {
                serde_json::Value::String(s) => s.clone(),
                serde_json::Value::Array(arr) => arr
                    .iter()
                    .filter_map(|v| v.as_str())
                    .collect::<Vec<_>>()
                    .join(" "),
                other => panic!("unexpected CSP value for {key}: {other}"),
            }
        };

        for directive in ["connect-src", "img-src", "media-src"] {
            let value = flatten(directive);
            assert!(
                value.contains("http://127.0.0.1:*"),
                "{directive} must include http://127.0.0.1:* (got: {value})"
            );
            assert!(
                value.contains("http://localhost:*"),
                "{directive} must include http://localhost:* (got: {value})"
            );
        }

        for (directive, value) in csp_map {
            let text = match value {
                serde_json::Value::String(s) => s.clone(),
                serde_json::Value::Array(arr) => arr
                    .iter()
                    .filter_map(|v| v.as_str())
                    .collect::<Vec<_>>()
                    .join(" "),
                _ => String::new(),
            };
            assert!(
                !text.contains("upgrade-insecure-requests")
                    && directive != "upgrade-insecure-requests",
                "CSP must not include upgrade-insecure-requests"
            );
        }
    }
}
