#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;
use std::path::PathBuf;
use std::sync::Arc;
use uphold_ui::UpholdApp;

// keep drivers from treating this as a 3d game
#[no_mangle]
pub static NvOptimusEnablement: u32 = 0;
#[no_mangle]
pub static AmdPowerXpressRequestHighPerformance: i32 = 0;

fn main() -> eframe::Result<()> {
    let mut args_iter = std::env::args().skip(1);
    while let Some(arg) = args_iter.next() {
        if arg == "--yt-signin" {
            if let Some(out) = args_iter.next() {
                let _ = uphold_ui::yt_signin::run_yt_signin_window(std::path::Path::new(&out));
                return Ok(());
            }
        }
    }

    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."));

    let bin_dir = exe_dir.join("bin");
    let mut extra_paths: Vec<PathBuf> = Vec::new();
    if bin_dir.is_dir() {
        extra_paths.push(bin_dir);
    }
    #[cfg(target_os = "macos")]
    {
        for p in ["/opt/homebrew/bin", "/usr/local/bin"] {
            let pb = PathBuf::from(p);
            if pb.is_dir() {
                extra_paths.push(pb);
            }
        }
    }
    #[cfg(unix)]
    {
        if let Some(home) = std::env::var_os("HOME") {
            let local_bin = PathBuf::from(home).join(".local").join("bin");
            if local_bin.is_dir() {
                extra_paths.push(local_bin);
            }
        }
        let nix_sw = PathBuf::from("/run/current-system/sw/bin");
        if nix_sw.is_dir() {
            extra_paths.push(nix_sw);
        }
    }
    if !extra_paths.is_empty() {
        if let Some(existing) = std::env::var_os("PATH") {
            extra_paths.extend(std::env::split_paths(&existing));
        }
        if let Ok(joined) = std::env::join_paths(extra_paths) {
            std::env::set_var("PATH", joined);
        }
    }

    let mut args_iter = std::env::args().skip(1);
    while let Some(arg) = args_iter.next() {
        match arg.as_str() {
            "--play-playlist" => {
                if let Some(name) = args_iter.next() {
                    std::env::set_var("UPHOLD_AUTO_PLAYLIST", name);
                }
            }
            "--repeat" => std::env::set_var("UPHOLD_AUTO_REPEAT", "1"),
            "--shuffle" => std::env::set_var("UPHOLD_AUTO_SHUFFLE", "1"),
            _ => {}
        }
    }

    let config_path = resolve_config_path(&exe_dir);
    let initial_cfg = uphold_core::config::AppConfig::load_or_create(&config_path).unwrap_or_default();
    let log_dir = initial_cfg
        .storage
        .database_path
        .parent()
        .unwrap_or_else(|| std::path::Path::new("."))
        .join("logs");
    uphold_core::logging::init_logging(&log_dir, initial_cfg.advanced.debug_logging, env!("CARGO_PKG_VERSION"));

    let icon_data = load_app_icon();

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("UPHOLD")
        .with_app_id("uphold")
        .with_inner_size([1240.0, 780.0])
        .with_min_inner_size([680.0, 480.0]);
    #[cfg(target_os = "macos")]
    {
        viewport = viewport.with_transparent(true);
    }

    if let Some(icon) = icon_data {
        viewport = viewport.with_icon(Arc::new(icon));
    }

    let native_options = eframe::NativeOptions {
        viewport,
        vsync: true,
        multisampling: 0,
        depth_buffer: 0,
        stencil_buffer: 0,
        ..Default::default()
    };

    let res = eframe::run_native(
        "UPHOLD",
        native_options,
        Box::new(move |cc| Ok(Box::new(UpholdApp::new(cc, config_path)))),
    );

    #[cfg(target_os = "linux")]
    if res.is_err()
        && std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty())
        && std::env::var_os("UPHOLD_X11_FALLBACK").is_none()
    {
        if let Ok(exe) = std::env::current_exe() {
            let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
            let mut cmd = std::process::Command::new(&exe);
            cmd.args(args)
                .env("UPHOLD_X11_FALLBACK", "1")
                .env("WINIT_UNIX_BACKEND", "x11")
                .env_remove("WAYLAND_DISPLAY");
            if let Some(lib_dir) = exe.parent().and_then(|p| p.parent()).map(|p| p.join("lib")) {
                if lib_dir.is_dir() {
                    let existing = std::env::var_os("LD_LIBRARY_PATH").unwrap_or_default();
                    let mut paths = vec![lib_dir];
                    paths.extend(std::env::split_paths(&existing));
                    if let Ok(joined) = std::env::join_paths(paths) {
                        cmd.env("LD_LIBRARY_PATH", joined);
                    }
                }
            }
            let status = cmd.status();
            if let Ok(s) = status {
                if s.success() {
                    return Ok(());
                }
            }
        }
    }

    res
}

fn resolve_config_path(exe_dir: &PathBuf) -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        let portable = exe_dir.join("config.toml");
        if portable.exists() {
            return portable;
        }
        let probe = exe_dir.join(".uphold_write_probe");
        if std::fs::write(&probe, b"").is_ok() {
            let _ = std::fs::remove_file(&probe);
            return portable;
        }
        if let Some(appdata) = std::env::var_os("APPDATA") {
            return PathBuf::from(appdata).join("UPHOLD").join("config.toml");
        }
        portable
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("UPHOLD")
                .join("config.toml");
        }
        exe_dir.join("config.toml")
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
            if !xdg.is_empty() {
                return PathBuf::from(xdg).join("uphold").join("config.toml");
            }
        }
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home)
                .join(".config")
                .join("uphold")
                .join("config.toml");
        }
        exe_dir.join("config.toml")
    }
}

fn load_app_icon() -> Option<egui::IconData> {
    let icon_bytes = include_bytes!("../../assets/brand/uphold-logo.png");
    if let Ok(img) = image::load_from_memory(icon_bytes) {
        let rgba = img.to_rgba8();
        let (width, height) = rgba.dimensions();
        return Some(egui::IconData {
            rgba: rgba.into_raw(),
            width,
            height,
        });
    }
    None
}
