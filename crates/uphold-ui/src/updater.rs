use serde::Deserialize;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
const GITHUB_LATEST_API: &str = "https://api.github.com/repos/4blocksdown/uphold/releases/latest";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdatePhase {
    Idle,
    Checking,
    UpToDate,
    Available,
    Downloading,
    ReadyToInstall,
    Installing,
    Error(String),
}

#[derive(Debug, Clone)]
pub struct UpdateState {
    pub phase: UpdatePhase,
    pub latest_version: Option<String>,
    pub release_notes: String,
    pub release_url: String,
    pub asset_url: Option<String>,
    pub asset_name: Option<String>,
    pub downloaded_path: Option<PathBuf>,
    pub progress: f32,
}

impl Default for UpdateState {
    fn default() -> Self {
        Self {
            phase: UpdatePhase::Idle,
            latest_version: None,
            release_notes: String::new(),
            release_url: "https://github.com/4blocksdown/uphold/releases/latest".to_string(),
            asset_url: None,
            asset_name: None,
            downloaded_path: None,
            progress: 0.0,
        }
    }
}

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    html_url: Option<String>,
    body: Option<String>,
    assets: Option<Vec<GhAsset>>,
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
}

pub fn is_newer_version(latest: &str, current: &str) -> bool {
    let parse = |s: &str| -> (u64, u64, u64) {
        let clean = s.trim().trim_start_matches('v').trim_start_matches('V');
        let core = clean.split('-').next().unwrap_or(clean);
        let mut parts = core.split('.');
        let major = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
        let minor = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
        let patch = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
        (major, minor, patch)
    };
    parse(latest) > parse(current)
}

fn select_platform_asset(assets: &[GhAsset]) -> Option<(&str, &str)> {
    #[cfg(target_os = "windows")]
    {
        if let Some(a) = assets.iter().find(|a| a.name.eq_ignore_ascii_case("uphold-setup.exe")) {
            return Some((&a.name, &a.browser_download_url));
        }
        if let Some(a) = assets.iter().find(|a| a.name.to_ascii_lowercase().ends_with(".exe")) {
            return Some((&a.name, &a.browser_download_url));
        }
    }
    #[cfg(target_os = "linux")]
    {
        if let Some(a) = assets.iter().find(|a| a.name.to_ascii_lowercase().ends_with(".appimage")) {
            return Some((&a.name, &a.browser_download_url));
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(a) = assets.iter().find(|a| a.name.to_ascii_lowercase().ends_with(".dmg")) {
            return Some((&a.name, &a.browser_download_url));
        }
    }
    #[cfg(target_os = "android")]
    {
        if let Some(a) = assets.iter().find(|a| a.name.to_ascii_lowercase().ends_with(".apk")) {
            return Some((&a.name, &a.browser_download_url));
        }
    }
    None
}

pub fn check_for_updates_async(
    state: Arc<Mutex<UpdateState>>,
    updates_dir: PathBuf,
    auto_download: bool,
) {
    {
        if let Ok(mut guard) = state.lock() {
            if matches!(
                guard.phase,
                UpdatePhase::Checking | UpdatePhase::Downloading | UpdatePhase::Installing
            ) {
                return;
            }
            guard.phase = UpdatePhase::Checking;
        }
    }

    std::thread::spawn(move || {
        let resp = ureq::get(GITHUB_LATEST_API)
            .set("User-Agent", "UPHOLD-Updater/1.0")
            .set("Accept", "application/vnd.github+json")
            .call();

        let release: GhRelease = match resp {
            Ok(r) => match r.into_json() {
                Ok(j) => j,
                Err(e) => {
                    if let Ok(mut g) = state.lock() {
                        g.phase = UpdatePhase::Error(format!("Failed to parse release info: {}", e));
                    }
                    return;
                }
            },
            Err(e) => {
                if let Ok(mut g) = state.lock() {
                    g.phase = UpdatePhase::Error(format!("Update check failed: {}", e));
                }
                return;
            }
        };

        let latest_ver = release.tag_name.trim().trim_start_matches('v').to_string();
        let notes = release.body.unwrap_or_default();
        let url = release
            .html_url
            .unwrap_or_else(|| "https://github.com/4blocksdown/uphold/releases/latest".to_string());
        let assets = release.assets.unwrap_or_default();
        let picked = select_platform_asset(&assets).map(|(n, u)| (n.to_string(), u.to_string()));

        if !is_newer_version(&latest_ver, CURRENT_VERSION) {
            if let Ok(mut g) = state.lock() {
                g.latest_version = Some(latest_ver);
                g.release_notes = notes;
                g.release_url = url;
                g.phase = UpdatePhase::UpToDate;
            }
            return;
        }

        {
            if let Ok(mut g) = state.lock() {
                g.latest_version = Some(latest_ver);
                g.release_notes = notes;
                g.release_url = url;
                if let Some((ref name, ref aurl)) = picked {
                    g.asset_name = Some(name.clone());
                    g.asset_url = Some(aurl.clone());
                }
                g.phase = UpdatePhase::Available;
            }
        }

        if auto_download {
            download_update_async(state, updates_dir);
        }
    });
}

pub fn download_update_async(state: Arc<Mutex<UpdateState>>, updates_dir: PathBuf) {
    let (asset_url, asset_name) = {
        let Ok(mut g) = state.lock() else { return };
        let Some(url) = g.asset_url.clone() else {
            g.phase = UpdatePhase::Error("No compatible installer asset found for this OS".into());
            return;
        };
        let name = g.asset_name.clone().unwrap_or_else(|| "uphold-update.bin".to_string());
        g.phase = UpdatePhase::Downloading;
        g.progress = 0.0;
        (url, name)
    };

    std::thread::spawn(move || {
        let _ = fs::create_dir_all(&updates_dir);
        let dest = updates_dir.join(&asset_name);

        let resp = match ureq::get(&asset_url)
            .set("User-Agent", "UPHOLD-Updater/1.0")
            .call()
        {
            Ok(r) => r,
            Err(e) => {
                if let Ok(mut g) = state.lock() {
                    g.phase = UpdatePhase::Error(format!("Download failed: {}", e));
                }
                return;
            }
        };

        let total_bytes: u64 = resp
            .header("Content-Length")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);

        let tmp_dest = updates_dir.join(format!("{}.part", asset_name));
        let Ok(mut file) = fs::File::create(&tmp_dest) else {
            if let Ok(mut g) = state.lock() {
                g.phase = UpdatePhase::Error("Could not create update file".into());
            }
            return;
        };

        let mut reader = resp.into_reader();
        let mut buf = [0u8; 32768];
        let mut downloaded: u64 = 0;

        loop {
            match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    if file.write_all(&buf[..n]).is_err() {
                        if let Ok(mut g) = state.lock() {
                            g.phase = UpdatePhase::Error("Disk write error during update".into());
                        }
                        return;
                    }
                    downloaded += n as u64;
                    if total_bytes > 0 {
                        if let Ok(mut g) = state.lock() {
                            g.progress = (downloaded as f32 / total_bytes as f32).clamp(0.0, 1.0);
                        }
                    }
                }
                Err(e) => {
                    if let Ok(mut g) = state.lock() {
                        g.phase = UpdatePhase::Error(format!("Network read error: {}", e));
                    }
                    return;
                }
            }
        }
        let _ = file.flush();
        drop(file);

        let _ = fs::remove_file(&dest);
        if fs::rename(&tmp_dest, &dest).is_err() {
            if let Ok(mut g) = state.lock() {
                g.phase = UpdatePhase::Error("Failed to finalize update file".into());
            }
            return;
        }

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if let Ok(meta) = fs::metadata(&dest) {
                let mut perms = meta.permissions();
                perms.set_mode(0o755);
                let _ = fs::set_permissions(&dest, perms);
            }
        }

        if let Ok(mut g) = state.lock() {
            g.downloaded_path = Some(dest);
            g.progress = 1.0;
            g.phase = UpdatePhase::ReadyToInstall;
        }
    });
}

pub fn apply_downloaded_update(downloaded: &Path) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new(downloaded)
            .args(["--silent", "--relaunch"])
            .spawn()
            .map_err(|e| format!("Failed to launch updater: {}", e))?;
        std::process::exit(0);
    }

    #[cfg(target_os = "linux")]
    {
        if let Ok(appimage_env) = std::env::var("APPIMAGE") {
            let target = PathBuf::from(appimage_env);
            let backup = target.with_extension("AppImage.old");
            let _ = fs::remove_file(&backup);
            let _ = fs::rename(&target, &backup);
            fs::copy(downloaded, &target).map_err(|e| format!("Failed to replace AppImage: {}", e))?;
            {
                use std::os::unix::fs::PermissionsExt;
                if let Ok(meta) = fs::metadata(&target) {
                    let mut perms = meta.permissions();
                    perms.set_mode(0o755);
                    let _ = fs::set_permissions(&target, perms);
                }
            }
            std::process::Command::new(&target)
                .spawn()
                .map_err(|e| format!("Failed to relaunch AppImage: {}", e))?;
            std::process::exit(0);
        } else {
            let _ = std::process::Command::new("xdg-open").arg(downloaded).spawn();
            return Ok(());
        }
    }

    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(downloaded)
            .spawn()
            .map_err(|e| format!("Failed to open installer: {}", e))?;
        return Ok(());
    }

    #[cfg(target_os = "android")]
    {
        let _ = downloaded;
        return Err("On Android, please install the downloaded APK from your file manager or GitHub Releases.".into());
    }
}

pub fn built_in_release_notes(version: &str) -> String {
    format!(
        "What's New in UPHOLD v{}\n\n\
         • New \"Apple\" Theme — Clean macOS/iOS-inspired redesign with frosted sidebar, crisp hairline borders, and crimson accents.\n\
         • Categorized Settings — Organized sections for Appearance, Playback, Storage & Cache, Updates, and Diagnostics.\n\
         • Cache Management — Clear audio, artwork, and metadata caches directly in Settings.\n\
         • Time Left / Total Time Toggle — Click the duration timestamp in the player bar or toggle in Playback settings.\n\
         • Built-in Auto-Updater & Post-Update Notes — Background update checks, automatic installer handoff, and release notes.\n\
         • Normal & Crash Logs — Persistent logging with automatic crash recovery popups and one-click diagnostic copy.\n\
         • Full Playlist Import — Paginates Spotify & playlist imports beyond the first 100 tracks.\n\
         • Fixed Previous Button — Stepping back now reliably plays the previous song.\n\
         • Improved Responsive Layout — Clean alignment across mobile, cropped, and widescreen windows.",
        version
    )
}
