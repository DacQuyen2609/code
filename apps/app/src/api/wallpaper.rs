use crate::api::Result;
use serde::{Deserialize, Serialize};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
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

#[derive(Clone)]
struct WallpaperServerInfo {
    base_url: String,
}

static WALLPAPER_SERVER: OnceLock<WallpaperServerInfo> = OnceLock::new();
static WALLPAPER_SERVER_INIT_LOCK: Mutex<()> = Mutex::new(());
static ACTIVE_TRANSCODE_CANCEL: Mutex<Option<(u64, watch::Sender<bool>)>> =
    Mutex::new(None);
static NEXT_TRANSCODE_JOB_ID: AtomicU64 = AtomicU64::new(1);

const TRANSCODE_TIMEOUT: Duration = Duration::from_secs(90);
const FFPROBE_TIMEOUT: Duration = Duration::from_secs(5);
const HTTP_HEADER_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_HTTP_HEADER_BYTES: usize = 16 * 1024;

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

async fn wallpapers_dir<R: Runtime>(app_handle: &AppHandle<R>) -> Result<PathBuf> {
    let data_dir = app_handle.path().app_data_dir().map_err(io_other)?;
    let dir = data_dir.join("wallpapers");
    tokio::fs::create_dir_all(&dir).await?;
    Ok(dir)
}

async fn canonicalize_async(path: PathBuf) -> std::io::Result<PathBuf> {
    tokio::task::spawn_blocking(move || {
        theseus::prelude::canonicalize(&path).map_err(io_other)
    })
    .await
    .map_err(io_other)?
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

    let data_dir = app_handle.path().app_data_dir().map_err(io_other)?;
    let dir = data_dir.join("wallpapers");
    std::fs::create_dir_all(&dir)?;
    let canonical_dir =
        theseus::prelude::canonicalize(&dir).unwrap_or_else(|_| dir.clone());
    allow_wallpaper_directory(app_handle, &dir, Some(&canonical_dir));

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

    let _ = WALLPAPER_SERVER.set(info.clone());
    let stored = WALLPAPER_SERVER
        .get()
        .cloned()
        .unwrap_or(info);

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

async fn write_http_status_response(
    stream: &mut tokio::net::TcpStream,
    status_line: &str,
    extra_headers: &str,
) {
    let response = format!(
        "HTTP/1.1 {status_line}\r\n\
         Access-Control-Allow-Origin: *\r\n\
         Access-Control-Allow-Methods: GET, HEAD, OPTIONS\r\n\
         Access-Control-Allow-Headers: Range\r\n\
         Access-Control-Expose-Headers: Content-Range, Content-Length, Accept-Ranges\r\n\
         Cross-Origin-Resource-Policy: cross-origin\r\n\
         Connection: close\r\n\
         {extra_headers}\r\n"
    );
    let _ = stream.write_all(response.as_bytes()).await;
    let _ = stream.flush().await;
    let _ = stream.shutdown().await;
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
    let mut header_buf = Vec::with_capacity(2048);
    let mut chunk = [0u8; 1024];

    let read_result = tokio::time::timeout(HTTP_HEADER_TIMEOUT, async {
        loop {
            let n = stream.read(&mut chunk).await?;
            if n == 0 {
                break;
            }
            header_buf.extend_from_slice(&chunk[..n]);
            if find_header_end(&header_buf).is_some() {
                break;
            }
            if header_buf.len() > MAX_HTTP_HEADER_BYTES {
                return Err(io_invalid("HTTP header too large"));
            }
        }
        Ok::<(), std::io::Error>(())
    })
    .await;

    let Ok(Ok(())) = read_result else {
        write_http_status_response(
            &mut stream,
            "400 Bad Request",
            "Content-Length: 0\r\n",
        )
        .await;
        return;
    };

    let Some(header_end) = find_header_end(&header_buf) else {
        write_http_status_response(
            &mut stream,
            "400 Bad Request",
            "Content-Length: 0\r\n",
        )
        .await;
        return;
    };

    let Ok(header_text) = std::str::from_utf8(&header_buf[..header_end]) else {
        write_http_status_response(
            &mut stream,
            "400 Bad Request",
            "Content-Length: 0\r\n",
        )
        .await;
        return;
    };

    let mut lines = header_text.split("\r\n");
    let Some(request_line) = lines.next() else {
        write_http_status_response(
            &mut stream,
            "400 Bad Request",
            "Content-Length: 0\r\n",
        )
        .await;
        return;
    };

    let mut parts = request_line.split_whitespace();
    let (Some(method), Some(target)) = (parts.next(), parts.next()) else {
        write_http_status_response(
            &mut stream,
            "400 Bad Request",
            "Content-Length: 0\r\n",
        )
        .await;
        return;
    };

    if method == "OPTIONS" {
        write_http_status_response(
            &mut stream,
            "204 No Content",
            "Content-Length: 0\r\n",
        )
        .await;
        return;
    }

    if method != "GET" && method != "HEAD" {
        write_http_status_response(
            &mut stream,
            "405 Method Not Allowed",
            "Content-Length: 0\r\n",
        )
        .await;
        return;
    }

    let mut range_header: Option<String> = None;
    for line in lines {
        if line.is_empty() {
            break;
        }
        if let Some((name, val)) = line.split_once(':')
            && name.trim().eq_ignore_ascii_case("range")
        {
            range_header = Some(val.trim().to_string());
        }
    }

    let raw_path = target.split(['?', '#']).next().unwrap_or("");
    let trimmed = raw_path.trim_start_matches('/');
    let Some((req_token, file_name)) = trimmed.split_once('/') else {
        write_http_status_response(
            &mut stream,
            "403 Forbidden",
            "Content-Length: 0\r\n",
        )
        .await;
        return;
    };

    if file_name.contains('/') || !constant_time_eq(req_token, &token) {
        write_http_status_response(
            &mut stream,
            "403 Forbidden",
            "Content-Length: 0\r\n",
        )
        .await;
        return;
    }

    if !is_safe_ascii_wallpaper_filename(file_name) {
        write_http_status_response(
            &mut stream,
            "403 Forbidden",
            "Content-Length: 0\r\n",
        )
        .await;
        return;
    }

    let Ok((ext, _)) = classify_wallpaper_extension(Path::new(file_name)) else {
        write_http_status_response(
            &mut stream,
            "403 Forbidden",
            "Content-Length: 0\r\n",
        )
        .await;
        return;
    };
    let mime = wallpaper_mime_type(&ext);

    let candidate = canonical_dir.join(file_name);
    let Ok(canonical_file) = canonicalize_async(candidate).await else {
        write_http_status_response(
            &mut stream,
            "404 Not Found",
            "Content-Length: 0\r\n",
        )
        .await;
        return;
    };

    if !canonical_file.starts_with(&canonical_dir) {
        write_http_status_response(
            &mut stream,
            "403 Forbidden",
            "Content-Length: 0\r\n",
        )
        .await;
        return;
    }

    let mut file = match tokio::fs::File::open(&canonical_file).await {
        Ok(file) => file,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            write_http_status_response(
                &mut stream,
                "404 Not Found",
                "Content-Length: 0\r\n",
            )
            .await;
            return;
        }
        Err(_) => {
            write_http_status_response(
                &mut stream,
                "500 Internal Server Error",
                "Content-Length: 0\r\n",
            )
            .await;
            return;
        }
    };

    let Ok(metadata) = file.metadata().await else {
        write_http_status_response(
            &mut stream,
            "500 Internal Server Error",
            "Content-Length: 0\r\n",
        )
        .await;
        return;
    };
    if !metadata.is_file() {
        write_http_status_response(
            &mut stream,
            "404 Not Found",
            "Content-Length: 0\r\n",
        )
        .await;
        return;
    }

    let total_len = metadata.len();
    if method == "HEAD" {
        let headers = format!(
            "Content-Type: {mime}\r\n\
             Accept-Ranges: bytes\r\n\
             Content-Length: {total_len}\r\n\
             Cache-Control: public, max-age=31536000, immutable\r\n"
        );
        write_http_status_response(&mut stream, "200 OK", &headers).await;
        return;
    }

    if let Some(range_value) = range_header {
        match parse_byte_range(&range_value, total_len) {
            ParsedRange::Unsatisfiable => {
                let headers = format!(
                    "Content-Range: bytes */{total_len}\r\n\
                     Accept-Ranges: bytes\r\n\
                     Content-Length: 0\r\n"
                );
                write_http_status_response(
                    &mut stream,
                    "416 Range Not Satisfiable",
                    &headers,
                )
                .await;
                return;
            }
            ParsedRange::Single { start, end } => {
                let nbytes = end + 1 - start;
                if file.seek(SeekFrom::Start(start)).await.is_err() {
                    write_http_status_response(
                        &mut stream,
                        "500 Internal Server Error",
                        "Content-Length: 0\r\n",
                    )
                    .await;
                    return;
                }

                let head = format!(
                    "HTTP/1.1 206 Partial Content\r\n\
                     Content-Type: {mime}\r\n\
                     Accept-Ranges: bytes\r\n\
                     Content-Range: bytes {start}-{end}/{total_len}\r\n\
                     Content-Length: {nbytes}\r\n\
                     Cache-Control: public, max-age=31536000, immutable\r\n\
                     Access-Control-Allow-Origin: *\r\n\
                     Access-Control-Allow-Methods: GET, HEAD, OPTIONS\r\n\
                     Access-Control-Allow-Headers: Range\r\n\
                     Access-Control-Expose-Headers: Content-Range, Content-Length, Accept-Ranges\r\n\
                     Cross-Origin-Resource-Policy: cross-origin\r\n\
                     Connection: close\r\n\r\n"
                );
                if stream.write_all(head.as_bytes()).await.is_ok() {
                    let mut limited = file.take(nbytes);
                    let _ = tokio::io::copy(&mut limited, &mut stream).await;
                }
                let _ = stream.flush().await;
                let _ = stream.shutdown().await;
                return;
            }
        }
    }

    let head = format!(
        "HTTP/1.1 200 OK\r\n\
         Content-Type: {mime}\r\n\
         Accept-Ranges: bytes\r\n\
         Content-Length: {total_len}\r\n\
         Cache-Control: public, max-age=31536000, immutable\r\n\
         Access-Control-Allow-Origin: *\r\n\
         Access-Control-Allow-Methods: GET, HEAD, OPTIONS\r\n\
         Access-Control-Allow-Headers: Range\r\n\
         Access-Control-Expose-Headers: Content-Range, Content-Length, Accept-Ranges\r\n\
         Cross-Origin-Resource-Policy: cross-origin\r\n\
         Connection: close\r\n\r\n"
    );
    if stream.write_all(head.as_bytes()).await.is_ok() {
        let _ = tokio::io::copy(&mut file, &mut stream).await;
    }
    let _ = stream.flush().await;
    let _ = stream.shutdown().await;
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
    if ext == "mkv" {
        return true;
    }
    if !matches!(ext.as_str(), "mp4" | "mov" | "webm") {
        return false;
    }

    let ffprobe = tokio::task::spawn_blocking(find_ffprobe)
        .await
        .ok()
        .flatten();
    if let Some(ffprobe_path) = ffprobe
        && let Some(parent) = path.parent()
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
            "stream=codec_name",
            "-of",
            "default=noprint_wrappers=1:nokey=1",
            basename,
        ]);

        if let Ok(Ok(output)) = tokio::time::timeout(FFPROBE_TIMEOUT, cmd.output()).await
            && output.status.success()
        {
            let codec = String::from_utf8_lossy(&output.stdout)
                .trim()
                .to_ascii_lowercase();
            if !codec.is_empty() {
                return !matches!(codec.as_str(), "h264" | "vp8" | "vp9" | "av1");
            }
        }
    }

    if matches!(ext.as_str(), "mp4" | "mov") {
        return tokio::task::spawn_blocking(move || scan_iso_hevc_boxes(&path))
            .await
            .unwrap_or(false);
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
    build_asset_payload(
        &app_handle,
        &canonical_dest,
        display_name,
        kind,
        needs_transcode,
    )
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
        return Ok(None);
    };

    if !canonical_file.starts_with(&canonical_dir) {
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
    Ok(Some(payload))
}

/// Transcodes an HEVC/H.265 or MKV managed wallpaper video into a
/// WebView2-compatible H.264/AAC MP4 inside `$APPDATA/wallpapers`.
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

    let ffmpeg = tokio::task::spawn_blocking(find_ffmpeg)
        .await
        .map_err(io_other)?
        .ok_or_else(|| {
            io_other("WALLPAPER_FFMPEG_NOT_FOUND: ffmpeg executable not found")
        })?;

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
        if err.contains("WALLPAPER_TRANSCODE_CANCELLED")
            || err.contains("WALLPAPER_TRANSCODE_TIMEOUT")
        {
            return Err(io_other(err).into());
        }
        return Err(io_other(format!("Failed to transcode wallpaper video: {err}")).into());
    }

    let final_dest = canonical_dir.join(generate_ascii_wallpaper_filename("mp4"));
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
        .unwrap_or_else(|| input_name);

    build_asset_payload(
        &app_handle,
        &canonical_dest,
        display_name,
        LivelyWallpaperKind::Video,
        false,
    )
}

/// Removes unreferenced managed wallpaper files from `$APPDATA/wallpapers` after
/// Save, Reset, or Clear so live previewing doesn't leak orphaned media files.
#[tauri::command]
pub async fn cleanup_lively_wallpapers<R: Runtime>(
    app_handle: AppHandle<R>,
    keep_file_path: Option<String>,
) -> Result<()> {
    let dir = wallpapers_dir(&app_handle).await?;
    let Ok(canonical_dir) = canonicalize_async(dir).await else {
        return Ok(());
    };

    let keep_canonical = match keep_file_path
        .as_deref()
        .map(str::trim)
        .filter(|path| !path.is_empty())
    {
        Some(path) => canonicalize_async(PathBuf::from(path)).await.ok(),
        None => None,
    };

    let mut entries = tokio::fs::read_dir(&canonical_dir).await?;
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
        if keep_canonical.as_ref() == Some(&canonical_entry) {
            continue;
        }

        if let Err(err) = tokio::fs::remove_file(&canonical_entry).await {
            tracing::warn!(
                "Failed to remove orphaned wallpaper {}: {}",
                canonical_entry.display(),
                err
            );
        }
    }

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
            cleanup_lively_wallpapers,
        ])
        .build()
}
