use crate::api::Result;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use tauri::http::{Request, Response, StatusCode, header};
use tauri::{AppHandle, Manager, Runtime, UriSchemeContext, UriSchemeResponder};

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

fn contains_hevc_fourcc(bytes: &[u8]) -> bool {
    bytes
        .windows(4)
        .any(|w| matches!(w, b"hvc1" | b"hev1" | b"hvcC" | b"dvh1" | b"dvhe"))
}

fn detect_needs_transcode(path: &Path, ext: &str) -> bool {
    if ext == "mkv" {
        return true;
    }
    if ext != "mp4" && ext != "mov" {
        return false;
    }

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

fn build_wallpaper_protocol_url(managed_path: &Path) -> Result<String> {
    let file_name = managed_path
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .ok_or_else(|| io_invalid("Invalid managed wallpaper file name"))?;

    let encoded = urlencoding::encode(file_name);

    #[cfg(any(windows, target_os = "android"))]
    let url = format!("http://wallpaper.localhost/{encoded}");
    #[cfg(not(any(windows, target_os = "android")))]
    let url = format!("wallpaper://localhost/{encoded}");

    Ok(url)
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

/// Ensures the managed `$APPDATA/wallpapers` directory exists and is registered
/// in Tauri's asset protocol scope before the window starts requesting media.
pub fn ensure_wallpapers_scope<R: Runtime>(
    app_handle: &AppHandle<R>,
) -> Result<PathBuf> {
    let data_dir = app_handle.path().app_data_dir().map_err(io_other)?;
    let dir = data_dir.join("wallpapers");
    std::fs::create_dir_all(&dir)?;
    let canonical = theseus::prelude::canonicalize(&dir).ok();
    allow_wallpaper_directory(app_handle, &dir, canonical.as_deref());
    Ok(dir)
}

fn build_asset_payload<R: Runtime>(
    app_handle: &AppHandle<R>,
    managed_path: &Path,
    file_name: String,
    kind: LivelyWallpaperKind,
    needs_transcode: bool,
) -> Result<LivelyWallpaperAsset> {
    if let Err(err) = app_handle.asset_protocol_scope().allow_file(managed_path)
    {
        tracing::warn!(
            "Failed to register wallpaper file {} in asset protocol scope: {}",
            managed_path.display(),
            err
        );
    }

    let asset_url = build_wallpaper_protocol_url(managed_path)?;

    Ok(LivelyWallpaperAsset {
        file_path: managed_path.to_string_lossy().into_owned(),
        asset_url,
        file_name,
        kind,
        needs_transcode,
    })
}

async fn detect_needs_transcode_async(path: PathBuf, ext: String) -> bool {
    tokio::task::spawn_blocking(move || detect_needs_transcode(&path, &ext))
        .await
        .unwrap_or(false)
}

#[cfg(windows)]
fn find_ffmpeg_in_package(
    dir: &Path,
    depth: usize,
    remaining_dirs: &mut usize,
) -> Option<PathBuf> {
    if *remaining_dirs == 0 || depth > 3 {
        return None;
    }
    *remaining_dirs -= 1;

    for candidate in [dir.join("bin").join("ffmpeg.exe"), dir.join("ffmpeg.exe")] {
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
            && let Some(found) =
                find_ffmpeg_in_package(&path, depth + 1, remaining_dirs)
        {
            return Some(found);
        }
    }
    None
}

fn find_ffmpeg() -> Option<PathBuf> {
    let exe_name = if cfg!(windows) {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    };

    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join(exe_name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    #[cfg(windows)]
    {
        if let Some(local_app_data) = std::env::var_os("LOCALAPPDATA") {
            let local = PathBuf::from(local_app_data);
            let winget_link =
                local.join("Microsoft").join("WinGet").join("Links").join(exe_name);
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
                        && let Some(found) = find_ffmpeg_in_package(
                            &pkg_path,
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
                .join(exe_name);
            if scoop.is_file() {
                return Some(scoop);
            }
        }

        for candidate in [
            PathBuf::from(r"C:\ProgramData\chocolatey\bin\ffmpeg.exe"),
            PathBuf::from(r"C:\ffmpeg\bin\ffmpeg.exe"),
            PathBuf::from(r"C:\Program Files\ffmpeg\bin\ffmpeg.exe"),
        ] {
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    #[cfg(not(windows))]
    {
        for candidate in [
            PathBuf::from("/opt/homebrew/bin/ffmpeg"),
            PathBuf::from("/usr/local/bin/ffmpeg"),
            PathBuf::from("/usr/bin/ffmpeg"),
        ] {
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    None
}

async fn run_ffmpeg_transcode(
    ffmpeg: &Path,
    input: &Path,
    output: &Path,
    video_args: &[&str],
    include_audio: bool,
) -> std::result::Result<(), String> {
    let mut cmd = tokio::process::Command::new(ffmpeg);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    cmd.stdin(std::process::Stdio::null());

    cmd.args(["-y", "-hide_banner", "-loglevel", "error"])
        .arg("-i")
        .arg(input)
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
    ])
    .args(video_args);

    if include_audio {
        cmd.args(["-c:a", "aac", "-b:a", "160k"]);
    }

    cmd.args(["-movflags", "+faststart", "-f", "mp4"]).arg(output);

    let result = cmd.output().await;
    match result {
        Ok(out) if out.status.success() => {
            let valid = tokio::fs::metadata(output)
                .await
                .is_ok_and(|meta| meta.is_file() && meta.len() > 0);
            if valid {
                Ok(())
            } else {
                let _ = tokio::fs::remove_file(output).await;
                Err("ffmpeg produced an empty output file".to_string())
            }
        }
        Ok(out) => {
            let _ = tokio::fs::remove_file(output).await;
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
            Err(if stderr.is_empty() {
                format!("ffmpeg exited with status {}", out.status)
            } else {
                stderr
            })
        }
        Err(err) => {
            let _ = tokio::fs::remove_file(output).await;
            Err(err.to_string())
        }
    }
}

/// Copies a user-selected image or video into the managed `$APPDATA/wallpapers`
/// directory under a unique filename so preview/save never depend on the
/// original path or suffer stale browser cache collisions.
#[tauri::command]
pub async fn import_lively_wallpaper<R: Runtime>(
    app_handle: AppHandle<R>,
    source_path: String,
) -> Result<LivelyWallpaperAsset> {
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

    let dest = dir.join(format!("wallpaper-{}.{ext}", uuid::Uuid::new_v4()));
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
/// `$APPDATA/wallpapers` directory, re-registers its asset scope, and returns
/// its current `wallpaper://` URL (or `None` if removed).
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
    let Ok(canonical_file) = canonicalize_async(PathBuf::from(&file_path)).await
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

    let ffmpeg = tokio::task::spawn_blocking(find_ffmpeg)
        .await
        .map_err(io_other)?
        .ok_or_else(|| {
            io_other("WALLPAPER_FFMPEG_NOT_FOUND: ffmpeg executable not found")
        })?;

    let tmp_dest = canonical_dir
        .join(format!(".transcode-{}.mp4.tmp", uuid::Uuid::new_v4()));

    let profiles: &[&[&str]] = &[
        #[cfg(windows)]
        &[
            "-c:v",
            "h264_nvenc",
            "-preset",
            "p4",
            "-cq",
            "20",
            "-pix_fmt",
            "yuv420p",
        ],
        #[cfg(windows)]
        &[
            "-c:v",
            "h264_amf",
            "-quality",
            "speed",
            "-rc",
            "cqp",
            "-qp_i",
            "20",
            "-qp_p",
            "20",
            "-pix_fmt",
            "yuv420p",
        ],
        #[cfg(windows)]
        &[
            "-c:v",
            "h264_qsv",
            "-preset",
            "veryfast",
            "-global_quality",
            "20",
            "-pix_fmt",
            "yuv420p",
        ],
        &[
            "-c:v",
            "libx264",
            "-preset",
            "veryfast",
            "-crf",
            "20",
            "-pix_fmt",
            "yuv420p",
        ],
    ];

    let mut last_error = String::new();
    let mut succeeded = false;
    for video_args in profiles {
        match run_ffmpeg_transcode(
            &ffmpeg,
            &canonical_file,
            &tmp_dest,
            video_args,
            true,
        )
        .await
        {
            Ok(()) => {
                succeeded = true;
                break;
            }
            Err(err) => {
                last_error = err;
            }
        }
    }

    if !succeeded {
        let software_profile = profiles[profiles.len() - 1];
        match run_ffmpeg_transcode(
            &ffmpeg,
            &canonical_file,
            &tmp_dest,
            software_profile,
            false,
        )
        .await
        {
            Ok(()) => {
                succeeded = true;
            }
            Err(err) => {
                last_error = err;
            }
        }
    }

    if !succeeded {
        let _ = tokio::fs::remove_file(&tmp_dest).await;
        return Err(io_other(format!(
            "Failed to transcode wallpaper video: {last_error}"
        ))
        .into());
    }

    let final_dest = canonical_dir
        .join(format!("wallpaper-{}.mp4", uuid::Uuid::new_v4()));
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
        .or_else(|| {
            canonical_file
                .file_name()
                .and_then(|name| name.to_str())
                .map(str::to_string)
        })
        .unwrap_or_else(|| "wallpaper.mp4".to_string());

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
            cleanup_lively_wallpapers,
        ])
        .build()
}

const WALLPAPER_OPEN_RANGE_CHUNK: u64 = 2 * 1024 * 1024;
const WALLPAPER_BOUNDED_RANGE_CHUNK: u64 = 4 * 1024 * 1024;

fn wallpaper_response_builder(
    status: StatusCode,
) -> tauri::http::response::Builder {
    Response::builder()
        .status(status)
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .header(header::ACCESS_CONTROL_ALLOW_METHODS, "GET, HEAD, OPTIONS")
        .header(header::ACCESS_CONTROL_ALLOW_HEADERS, "Range")
        .header(
            header::ACCESS_CONTROL_EXPOSE_HEADERS,
            "Content-Range, Content-Length, Accept-Ranges",
        )
}

fn empty_wallpaper_response(status: StatusCode) -> Response<Cow<'static, [u8]>> {
    wallpaper_response_builder(status)
        .header(header::CONTENT_LENGTH, "0")
        .body(Cow::Borrowed(&[][..]))
        .unwrap_or_else(|_| Response::new(Cow::Borrowed(&[][..])))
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
        let max_end =
            start.saturating_add(WALLPAPER_BOUNDED_RANGE_CHUNK.saturating_sub(1));
        let end = (total_len - 1).min(max_end);
        return ParsedRange::Single { start, end };
    }

    let Ok(start) = start_str.parse::<u64>() else {
        return ParsedRange::Unsatisfiable;
    };
    if start >= total_len {
        return ParsedRange::Unsatisfiable;
    }

    if end_str.is_empty() {
        let max_end =
            start.saturating_add(WALLPAPER_OPEN_RANGE_CHUNK.saturating_sub(1));
        let end = (total_len - 1).min(max_end);
        return ParsedRange::Single { start, end };
    }

    let Ok(requested_end) = end_str.parse::<u64>() else {
        return ParsedRange::Unsatisfiable;
    };
    if requested_end < start {
        return ParsedRange::Unsatisfiable;
    }

    let max_end =
        start.saturating_add(WALLPAPER_BOUNDED_RANGE_CHUNK.saturating_sub(1));
    let end = requested_end.min(total_len - 1).min(max_end);
    ParsedRange::Single { start, end }
}

fn serve_wallpaper_file_sync<R: Runtime>(
    app_handle: &AppHandle<R>,
    method: &tauri::http::Method,
    raw_path: &str,
    range_header: Option<&str>,
) -> Response<Cow<'static, [u8]>> {
    let trimmed = raw_path.trim_start_matches('/');
    let Ok(decoded) = urlencoding::decode(trimmed) else {
        return empty_wallpaper_response(StatusCode::BAD_REQUEST);
    };
    let file_name = decoded.into_owned();

    let valid_segment = !file_name.is_empty()
        && file_name.starts_with("wallpaper-")
        && !file_name.contains('/')
        && !file_name.contains('\\')
        && !file_name.contains("..")
        && !file_name.contains('\0');
    if !valid_segment {
        return empty_wallpaper_response(StatusCode::FORBIDDEN);
    }

    let Ok((ext, _)) = classify_wallpaper_extension(Path::new(&file_name)) else {
        return empty_wallpaper_response(StatusCode::FORBIDDEN);
    };
    let mime = wallpaper_mime_type(&ext);

    let Ok(data_dir) = app_handle.path().app_data_dir() else {
        return empty_wallpaper_response(StatusCode::INTERNAL_SERVER_ERROR);
    };
    let dir = data_dir.join("wallpapers");
    let Ok(canonical_dir) = theseus::prelude::canonicalize(&dir) else {
        return empty_wallpaper_response(StatusCode::NOT_FOUND);
    };

    let candidate = canonical_dir.join(&file_name);
    let Ok(canonical_file) = theseus::prelude::canonicalize(&candidate) else {
        return empty_wallpaper_response(StatusCode::NOT_FOUND);
    };
    if !canonical_file.starts_with(&canonical_dir) {
        return empty_wallpaper_response(StatusCode::FORBIDDEN);
    }

    let mut file = match std::fs::File::open(&canonical_file) {
        Ok(file) => file,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return empty_wallpaper_response(StatusCode::NOT_FOUND);
        }
        Err(_) => {
            return empty_wallpaper_response(StatusCode::INTERNAL_SERVER_ERROR);
        }
    };

    let Ok(metadata) = file.metadata() else {
        return empty_wallpaper_response(StatusCode::INTERNAL_SERVER_ERROR);
    };
    if !metadata.is_file() {
        return empty_wallpaper_response(StatusCode::NOT_FOUND);
    }
    let total_len = metadata.len();

    if *method == tauri::http::Method::HEAD {
        return wallpaper_response_builder(StatusCode::OK)
            .header(header::CONTENT_TYPE, mime)
            .header(header::ACCEPT_RANGES, "bytes")
            .header(header::CONTENT_LENGTH, total_len.to_string())
            .header(
                header::CACHE_CONTROL,
                "public, max-age=31536000, immutable",
            )
            .body(Cow::Borrowed(&[][..]))
            .unwrap_or_else(|_| {
                empty_wallpaper_response(StatusCode::INTERNAL_SERVER_ERROR)
            });
    }

    if let Some(range_value) = range_header {
        match parse_byte_range(range_value, total_len) {
            ParsedRange::Unsatisfiable => {
                return wallpaper_response_builder(
                    StatusCode::RANGE_NOT_SATISFIABLE,
                )
                .header(header::CONTENT_RANGE, format!("bytes */{total_len}"))
                .header(header::ACCEPT_RANGES, "bytes")
                .header(header::CONTENT_LENGTH, "0")
                .body(Cow::Borrowed(&[][..]))
                .unwrap_or_else(|_| {
                    empty_wallpaper_response(StatusCode::RANGE_NOT_SATISFIABLE)
                });
            }
            ParsedRange::Single { start, end } => {
                let nbytes = end + 1 - start;
                let mut buf = Vec::with_capacity(nbytes as usize);
                if file.seek(SeekFrom::Start(start)).is_err()
                    || (&mut file).take(nbytes).read_to_end(&mut buf).is_err()
                {
                    return empty_wallpaper_response(
                        StatusCode::INTERNAL_SERVER_ERROR,
                    );
                }

                let actual_len = buf.len();
                return wallpaper_response_builder(StatusCode::PARTIAL_CONTENT)
                    .header(header::CONTENT_TYPE, mime)
                    .header(header::ACCEPT_RANGES, "bytes")
                    .header(
                        header::CONTENT_RANGE,
                        format!("bytes {start}-{end}/{total_len}"),
                    )
                    .header(header::CONTENT_LENGTH, actual_len.to_string())
                    .header(
                        header::CACHE_CONTROL,
                        "public, max-age=31536000, immutable",
                    )
                    .body(Cow::Owned(buf))
                    .unwrap_or_else(|_| {
                        empty_wallpaper_response(
                            StatusCode::INTERNAL_SERVER_ERROR,
                        )
                    });
            }
        }
    }

    let mut buf = Vec::with_capacity(total_len as usize);
    if file.read_to_end(&mut buf).is_err() {
        return empty_wallpaper_response(StatusCode::INTERNAL_SERVER_ERROR);
    }

    let actual_len = buf.len();
    wallpaper_response_builder(StatusCode::OK)
        .header(header::CONTENT_TYPE, mime)
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CONTENT_LENGTH, actual_len.to_string())
        .header(header::CACHE_CONTROL, "public, max-age=31536000, immutable")
        .body(Cow::Owned(buf))
        .unwrap_or_else(|_| {
            empty_wallpaper_response(StatusCode::INTERNAL_SERVER_ERROR)
        })
}

/// Custom asynchronous `wallpaper://` URI scheme protocol streaming managed
/// wallpaper images and videos with explicit MIME types and HTTP `206 Partial
/// Content` byte-range support for Windows WebView2 `<video>` playback.
pub fn handle_wallpaper_protocol<R: Runtime>(
    ctx: UriSchemeContext<'_, R>,
    request: Request<Vec<u8>>,
    responder: UriSchemeResponder,
) {
    let method = request.method().clone();

    if method == tauri::http::Method::OPTIONS {
        responder.respond(empty_wallpaper_response(StatusCode::NO_CONTENT));
        return;
    }

    if method != tauri::http::Method::GET && method != tauri::http::Method::HEAD
    {
        responder.respond(empty_wallpaper_response(
            StatusCode::METHOD_NOT_ALLOWED,
        ));
        return;
    }

    let app_handle = ctx.app_handle().clone();
    let raw_path = request.uri().path().to_string();
    let range_header = request
        .headers()
        .get(header::RANGE)
        .and_then(|val| val.to_str().ok())
        .map(str::to_string);

    tauri::async_runtime::spawn(async move {
        let response = tokio::task::spawn_blocking(move || {
            serve_wallpaper_file_sync(
                &app_handle,
                &method,
                &raw_path,
                range_header.as_deref(),
            )
        })
        .await
        .unwrap_or_else(|_| {
            empty_wallpaper_response(StatusCode::INTERNAL_SERVER_ERROR)
        });

        responder.respond(response);
    });
}
