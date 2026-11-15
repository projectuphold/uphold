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
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."));

    let bin_dir = exe_dir.join("bin");
    if bin_dir.is_dir() {
        let mut paths = vec![bin_dir];
        if let Some(existing) = std::env::var_os("PATH") {
            paths.extend(std::env::split_paths(&existing));
        }
        if let Ok(joined) = std::env::join_paths(paths) {
            std::env::set_var("PATH", joined);
        }
    }

    let config_path = exe_dir.join("config.toml");

    let icon_data = load_app_icon();

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("UPHOLD")
        .with_inner_size([1240.0, 780.0])
        .with_min_inner_size([680.0, 480.0]);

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

    eframe::run_native(
        "UPHOLD",
        native_options,
        Box::new(move |cc| Ok(Box::new(UpholdApp::new(cc, config_path)))),
    )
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
