use serde::Deserialize;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
const GITHUB_LATEST_API: &str = "https://api.github.com/repos/projectuphold/uphold/releases/latest";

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
            release_url: "https://github.com/projectuphold/uphold/releases/latest".to_string(),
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
    select_asset_for(assets, std::env::consts::OS, std::env::consts::ARCH)
}

fn select_asset_for<'a>(assets: &'a [GhAsset], os: &str, arch: &str) -> Option<(&'a str, &'a str)> {
    match os {
        "windows" => {
            if let Some(a) = assets.iter().find(|a| a.name.eq_ignore_ascii_case("uphold-setup.exe")) {
                return Some((&a.name, &a.browser_download_url));
            }
            if let Some(a) = assets.iter().find(|a| a.name.to_ascii_lowercase().ends_with(".exe")) {
                return Some((&a.name, &a.browser_download_url));
            }
        }
        "linux" => {
            let is_arm = arch == "aarch64" || arch == "arm64";
            if let Some(a) = assets.iter().find(|a| {
                let n = a.name.to_ascii_lowercase();
                n.ends_with(".appimage")
                    && if is_arm {
                        n.contains("aarch64") || n.contains("arm64")
                    } else {
                        n.contains("x86_64") || n.contains("amd64") || (!n.contains("aarch64") && !n.contains("arm64"))
                    }
            }) {
                return Some((&a.name, &a.browser_download_url));
            }
            if let Some(a) = assets.iter().find(|a| a.name.to_ascii_lowercase().ends_with(".appimage")) {
                return Some((&a.name, &a.browser_download_url));
            }
        }
        "macos" => {
            let is_arm = arch == "aarch64" || arch == "arm64";
            if let Some(a) = assets.iter().find(|a| {
                let n = a.name.to_ascii_lowercase();
                n.ends_with(".dmg")
                    && if is_arm {
                        n.contains("aarch64") || n.contains("arm64") || n.contains("silicon")
                    } else {
                        n.contains("x86_64") || n.contains("intel")
                    }
            }) {
                return Some((&a.name, &a.browser_download_url));
            }
            if let Some(a) = assets.iter().find(|a| {
                let n = a.name.to_ascii_lowercase();
                n.ends_with(".dmg")
                    && if is_arm {
                        !n.contains("x86_64") && !n.contains("intel")
                    } else {
                        !n.contains("aarch64") && !n.contains("arm64") && !n.contains("silicon")
                    }
            }) {
                return Some((&a.name, &a.browser_download_url));
            }
        }
        "android" => {
            if let Some(a) = assets.iter().find(|a| a.name.to_ascii_lowercase().ends_with(".apk")) {
                return Some((&a.name, &a.browser_download_url));
            }
        }
        _ => {}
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
            .unwrap_or_else(|| "https://github.com/projectuphold/uphold/releases/latest".to_string());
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
        let mount_dir = std::env::temp_dir().join(format!("uphold_dmg_{}", std::process::id()));
        let _ = fs::remove_dir_all(&mount_dir);
        let _ = fs::create_dir_all(&mount_dir);

        let attached = std::process::Command::new("hdiutil")
            .args(["attach", "-nobrowse", "-quiet", "-mountpoint"])
            .arg(&mount_dir)
            .arg(downloaded)
            .status()
            .map(|s| s.success())
            .unwrap_or(false);

        if attached {
            let src_app = fs::read_dir(&mount_dir)
                .ok()
                .and_then(|rd| {
                    rd.flatten()
                        .map(|e| e.path())
                        .find(|p| p.extension().and_then(|s| s.to_str()) == Some("app"))
                });

            if let Some(src_app) = src_app {
                let target_app = std::env::current_exe()
                    .ok()
                    .and_then(|exe| {
                        exe.ancestors()
                            .find(|p| p.extension().and_then(|s| s.to_str()) == Some("app"))
                            .map(|p| p.to_path_buf())
                    })
                    .unwrap_or_else(|| PathBuf::from("/Applications/UPHOLD.app"));

                let backup_app = target_app.with_extension("app.old");
                let _ = fs::remove_dir_all(&backup_app);
                let moved_old = if target_app.exists() {
                    fs::rename(&target_app, &backup_app).is_ok()
                } else {
                    true
                };

                let copied = moved_old
                    && std::process::Command::new("ditto")
                        .arg(&src_app)
                        .arg(&target_app)
                        .status()
                        .map(|s| s.success())
                        .unwrap_or(false);

                let _ = std::process::Command::new("hdiutil")
                    .args(["detach", "-quiet"])
                    .arg(&mount_dir)
                    .status();
                let _ = fs::remove_dir_all(&mount_dir);

                if copied {
                    let _ = fs::remove_dir_all(&backup_app);
                    let _ = std::process::Command::new("open")
                        .args(["-n"])
                        .arg(&target_app)
                        .spawn();
                    std::process::exit(0);
                } else if backup_app.exists() && !target_app.exists() {
                    let _ = fs::rename(&backup_app, &target_app);
                }
            } else {
                let _ = std::process::Command::new("hdiutil")
                    .args(["detach", "-quiet"])
                    .arg(&mount_dir)
                    .status();
                let _ = fs::remove_dir_all(&mount_dir);
            }
        }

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
         • Automatic Cloud Sync — Signed-in accounts now automatically sync settings, liked songs, and playlists (including adding/removing tracks) across PC and Android.\n\
         • Content & Explicit Filters — Added a Bad Words & Slurs Censor (f*ck, sh*t — enabled by default) and an optional Block Explicit Content filter.\n\
         • New Player Settings — Added Mono Audio, Pause Playback Automatically When Muted, Default Playback Speed (0.75x–1.5x), Clear Queue on Single Song, Remember Last Song on Startup, and Confirm Playlist Deletion.\n\
         • Word-by-Word Synced Lyrics — Crisp per-word karaoke highlighting across Fullscreen, Mobile, Mini-Player, and the Lyrics Drawer.\n\
         • Android Auto & Lyrics Widget — Full Android Auto dashboard/split-screen support plus a resizable home-screen widget with live synced lyrics and playback controls.\n\
         • Playback & Mobile Fixes — Fixed Repeat + Shuffle single-song looping, minimized/background playback muting, and narrow mobile layout overlaps.",
        version
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_asset(name: &str) -> GhAsset {
        GhAsset {
            name: name.to_string(),
            browser_download_url: format!("https://example.com/{name}"),
        }
    }

    #[test]
    fn macos_selects_matching_arch_dmg() {
        let assets = vec![
            mk_asset("UPHOLD-aarch64-apple-darwin.dmg"),
            mk_asset("UPHOLD-x86_64-apple-darwin.dmg"),
            mk_asset("uphold-setup-x86_64.exe"),
        ];
        assert_eq!(
            select_asset_for(&assets, "macos", "x86_64").map(|(n, _)| n),
            Some("UPHOLD-x86_64-apple-darwin.dmg")
        );
        assert_eq!(
            select_asset_for(&assets, "macos", "aarch64").map(|(n, _)| n),
            Some("UPHOLD-aarch64-apple-darwin.dmg")
        );
    }
}
