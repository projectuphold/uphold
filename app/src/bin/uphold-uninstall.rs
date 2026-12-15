#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Rect, RichText, Sense, Vec2};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use uphold_core::{AppConfig, ThemeMode};
use uphold_ui::{theme::ThemePalette, widgets};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

const UNINSTALL_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\UPHOLD";

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let silent = args.iter().any(|a| a == "--silent" || a == "-s" || a == "/S");

    let exe_path = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("uninstall.exe"));
    let install_dir = exe_path
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."));

    if silent {
        perform_uninstall(&install_dir, false);
        schedule_self_cleanup(&exe_path, &install_dir, false);
        return Ok(());
    }

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("UPHOLD Uninstaller")
        .with_inner_size([480.0, 380.0])
        .with_resizable(false);

    if let Some(icon) = load_window_icon() {
        viewport = viewport.with_icon(Arc::new(icon));
    }

    let options = eframe::NativeOptions {
        viewport,
        vsync: true,
        ..Default::default()
    };

    eframe::run_native(
        "UPHOLD Uninstaller",
        options,
        Box::new(move |cc| Ok(Box::new(UninstallApp::new(cc, install_dir, exe_path)))),
    )
}

#[derive(PartialEq, Clone, Copy)]
enum UninstallStep {
    Confirm,
    Done,
}

struct UninstallApp {
    install_dir: PathBuf,
    exe_path: PathBuf,
    delete_data: bool,
    step: UninstallStep,
    theme: ThemeMode,
    logo_texture: Option<egui::TextureHandle>,
}

impl UninstallApp {
    fn new(cc: &eframe::CreationContext<'_>, install_dir: PathBuf, exe_path: PathBuf) -> Self {
        widgets::install_fonts(&cc.egui_ctx);

        let config_path = install_dir.join("config.toml");
        let theme = if config_path.exists() {
            AppConfig::load_or_create(&config_path)
                .map(|c| c.appearance.theme)
                .unwrap_or(ThemeMode::Graphite)
        } else {
            ThemeMode::Graphite
        };

        let logo_texture = load_outline_logo(&cc.egui_ctx);

        Self {
            install_dir,
            exe_path,
            delete_data: false,
            step: UninstallStep::Confirm,
            theme,
            logo_texture,
        }
    }
}

impl eframe::App for UninstallApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let palette = ThemePalette::for_mode(self.theme);
        uphold_ui::theme::apply_style(ctx, &palette, false, true);
        uphold_ui::liquid_glass::set_liquid_theme_active(palette.is_liquid);
        let time = ctx.input(|i| i.time);
        if palette.is_liquid {
            ctx.request_repaint();
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(palette.bg_base).inner_margin(egui::Margin::symmetric(34.0, 28.0)))
            .show(ctx, |ui| {
                let full = ui.max_rect();
                if palette.is_liquid {
                    uphold_ui::liquid_glass::paint_liquid_backdrop_gpu(ui.painter(), full, time, None);
                } else {
                    widgets::radial_glow(
                        ui.painter(),
                        pos2(full.center().x, full.min.y + 36.0),
                        full.width() * 0.55,
                        widgets::with_alpha(palette.accent, 34),
                    );
                }

                ui.vertical_centered(|ui| {
                    if let Some(tex) = &self.logo_texture {
                        let (logo_r, _) = ui.allocate_exact_size(Vec2::new(46.0, 46.0), Sense::hover());
                        widgets::radial_glow(ui.painter(), logo_r.center(), 38.0, widgets::with_alpha(palette.accent, 52));
                        ui.painter().image(
                            tex.id(),
                            logo_r,
                            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                            palette.text_primary,
                        );
                    }
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new("Uninstall UPHOLD")
                            .family(widgets::bold())
                            .size(20.0)
                            .color(palette.text_primary),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(self.install_dir.to_string_lossy().to_string())
                            .size(11.5)
                            .color(palette.text_dim),
                    );
                });

                ui.add_space(22.0);

                match self.step {
                    UninstallStep::Confirm => {
                        egui::Frame::none()
                            .fill(Color32::from_white_alpha(10))
                            .stroke(egui::Stroke::new(1.0_f32, palette.border))
                            .rounding(14.0)
                            .inner_margin(egui::Margin::symmetric(18.0, 16.0))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new("This will remove UPHOLD, its bundled tools (yt-dlp, ffmpeg, ffprobe, deno), shortcuts, and its Windows Installed Apps entry.")
                                        .size(12.5)
                                        .color(palette.text_secondary),
                                );
                                ui.add_space(14.0);
                                ui.horizontal(|ui| {
                                    let (tr, tresp) = ui.allocate_exact_size(vec2(38.0, 20.0), Sense::click());
                                    let t_anim = ui.ctx().animate_bool_with_time(tresp.id.with("del_sw"), self.delete_data, 0.14);
                                    let danger = Color32::from_rgb(220, 68, 70);
                                    ui.painter().rect_filled(tr, 10.0, widgets::mix(Color32::from_white_alpha(26), danger, t_anim));
                                    ui.painter().circle_filled(pos2(tr.min.x + 10.0 + 18.0 * t_anim, tr.center().y), 7.5, Color32::WHITE);
                                    if tresp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                        self.delete_data = !self.delete_data;
                                    }
                                    ui.add_space(6.0);
                                    ui.label(
                                        RichText::new("Also delete my library, playlists, and cached music (data/)")
                                            .size(12.0)
                                            .color(palette.text_primary),
                                    );
                                });
                            });

                        ui.add_space(24.0);

                        ui.horizontal(|ui| {
                            let half_w = (ui.available_width() - 12.0) * 0.5;

                            let (cancel_r, cancel_resp) = ui.allocate_exact_size(vec2(half_w, 40.0), Sense::click());
                            let c_fb = widgets::button_feedback(ui, &cancel_resp, cancel_r.center(), 20.0, palette.accent);
                            let c_draw = Rect::from_center_size(cancel_r.center(), cancel_r.size() * c_fb);
                            let c_bg = if cancel_resp.hovered() { palette.bg_hover } else { palette.bg_surface };
                            ui.painter().rect_filled(c_draw, 12.0 * c_fb, c_bg);
                            ui.painter().text(c_draw.center(), Align2::CENTER_CENTER, "Cancel", FontId::new(13.5, widgets::semibold()), palette.text_primary);
                            if cancel_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            }

                            ui.add_space(12.0);

                            let danger = Color32::from_rgb(220, 68, 70);
                            let (un_r, un_resp) = ui.allocate_exact_size(vec2(half_w, 40.0), Sense::click());
                            let u_fb = widgets::button_feedback(ui, &un_resp, un_r.center(), 20.0, danger);
                            let u_draw = Rect::from_center_size(un_r.center(), un_r.size() * u_fb);
                            let u_bg = if un_resp.hovered() {
                                widgets::mix(danger, Color32::WHITE, 0.12)
                            } else {
                                danger
                            };
                            ui.painter().rect_filled(u_draw, 12.0 * u_fb, u_bg);
                            ui.painter().text(u_draw.center(), Align2::CENTER_CENTER, "Uninstall", FontId::new(13.5, widgets::semibold()), Color32::WHITE);
                            if un_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                perform_uninstall(&self.install_dir, self.delete_data);
                                schedule_self_cleanup(&self.exe_path, &self.install_dir, self.delete_data);
                                self.step = UninstallStep::Done;
                            }
                        });
                    }
                    UninstallStep::Done => {
                        ui.vertical_centered(|ui| {
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new("UPHOLD has been uninstalled.")
                                    .family(widgets::semibold())
                                    .size(15.0)
                                    .color(palette.text_primary),
                            );
                            if !self.delete_data {
                                ui.add_space(6.0);
                                ui.label(
                                    RichText::new("Your library & cached music in data/ were preserved.")
                                        .size(12.0)
                                        .color(palette.text_dim),
                                );
                            }
                            ui.add_space(24.0);
                            let (btn_r, btn_resp) = ui.allocate_exact_size(vec2(180.0, 40.0), Sense::click());
                            let fb = widgets::button_feedback(ui, &btn_resp, btn_r.center(), 20.0, palette.accent);
                            let draw_r = Rect::from_center_size(btn_r.center(), btn_r.size() * fb);
                            ui.painter().rect_filled(draw_r, 20.0 * fb, palette.accent);
                            ui.painter().text(draw_r.center(), Align2::CENTER_CENTER, "Close", FontId::new(13.5, widgets::semibold()), Color32::WHITE);
                            if btn_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                        });
                    }
                }
            });
    }
}

fn run_hidden(program: &str, args: &[&str]) {
    let mut cmd = Command::new(program);
    cmd.args(args);
    #[cfg(windows)]
    cmd.creation_flags(0x08000000);
    let _ = cmd.status();
}

fn perform_uninstall(install_dir: &Path, delete_data: bool) {
    run_hidden("taskkill", &["/F", "/IM", "uphold.exe"]);
    std::thread::sleep(std::time::Duration::from_millis(250));

    run_hidden("reg", &["delete", UNINSTALL_KEY, "/f"]);

    if let Ok(profile) = std::env::var("USERPROFILE") {
        let _ = fs::remove_file(PathBuf::from(profile).join("Desktop").join("UPHOLD.lnk"));
    }
    if let Ok(appdata) = std::env::var("APPDATA") {
        let start_lnk = PathBuf::from(appdata)
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join("UPHOLD.lnk");
        let _ = fs::remove_file(start_lnk);
    }

    let _ = fs::remove_file(install_dir.join("uphold.exe"));
    let _ = fs::remove_file(install_dir.join("config.toml"));
    let _ = fs::remove_file(install_dir.join("Launch UPHOLD.bat"));
    let _ = fs::remove_dir_all(install_dir.join("bin"));
    if delete_data {
        let _ = fs::remove_dir_all(install_dir.join("data"));
    }
}

fn schedule_self_cleanup(exe_path: &Path, install_dir: &Path, delete_data: bool) {
    let rm_dir_cmd = if delete_data {
        format!("rmdir /s /q \"{}\"", install_dir.display())
    } else {
        format!("rmdir \"{}\"", install_dir.display())
    };
    let script = format!(
        "timeout /t 2 /nobreak >nul & del /f /q \"{}\" & {}",
        exe_path.display(),
        rm_dir_cmd
    );
    let mut cmd = Command::new("cmd");
    cmd.args(["/C", &script]);
    #[cfg(windows)]
    cmd.creation_flags(0x08000000);
    let _ = cmd.spawn();
}

fn load_outline_logo(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let bytes = include_bytes!("../../../assets/brand/uphold_logo_outline.png");
    let img = image::load_from_memory(bytes).ok()?;
    let rgba = img.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    let color_image = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
    Some(ctx.load_texture("uphold_uninstall_logo", color_image, egui::TextureOptions::LINEAR))
}

fn load_window_icon() -> Option<egui::IconData> {
    let bytes = include_bytes!("../../../assets/brand/uphold-logo.png");
    let img = image::load_from_memory(bytes).ok()?;
    let rgba = img.to_rgba8();
    let (width, height) = rgba.dimensions();
    Some(egui::IconData {
        rgba: rgba.into_raw(),
        width,
        height,
    })
}
