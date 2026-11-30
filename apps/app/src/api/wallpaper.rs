use crate::api::Result;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager, Runtime};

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
        "mp4" | "webm" | "mov" => LivelyWallpaperKind::Video,
        _ => {
            return Err(io_invalid(format!(
                "Unsupported wallpaper format '.{ext}'"
            ))
            .into());
        }
    };

    Ok((ext, kind))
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
) -> Result<LivelyWallpaperAsset> {
    if let Err(err) = app_handle.asset_protocol_scope().allow_file(managed_path)
    {
        tracing::warn!(
            "Failed to register wallpaper file {} in asset protocol scope: {}",
            managed_path.display(),
            err
        );
    }

    let url = super::utils::tauri_convert_file_src(managed_path)?;

    Ok(LivelyWallpaperAsset {
        file_path: managed_path.to_string_lossy().into_owned(),
        asset_url: url.to_string(),
        file_name,
        kind,
    })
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
    build_asset_payload(&app_handle, &canonical_dest, display_name, kind)
}

/// Validates that a previously saved wallpaper still resides inside the managed
/// `$APPDATA/wallpapers` directory, re-registers its asset scope, and returns
/// its current `asset://` / `http://asset.localhost` URL (or `None` if removed).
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

    let Ok((_, kind)) = classify_wallpaper_extension(&canonical_file) else {
        return Ok(None);
    };

    allow_wallpaper_directory(&app_handle, &dir, Some(&canonical_dir));
    let file_name = canonical_file
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("wallpaper")
        .to_string();

    let payload =
        build_asset_payload(&app_handle, &canonical_file, file_name, kind)?;
    Ok(Some(payload))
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
            cleanup_lively_wallpapers,
        ])
        .build()
}
