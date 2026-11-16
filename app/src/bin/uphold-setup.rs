#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui::{self, pos2, vec2, Align2, Color32, ColorImage, FontId, Rect, RichText, Sense, Stroke, TextureHandle, TextureOptions, Vec2};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

fn hidden_cmd(program: &str) -> Command {
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    cmd.creation_flags(0x08000000);
    cmd
}
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use uphold_core::config::AppConfig;
use uphold_core::models::ThemeMode;
use uphold_db::Database;
use uphold_ui::theme::ThemePalette;
use uphold_ui::widgets;

const EMBEDDED_UPHOLD_EXE: &[u8] = include_bytes!("../../../target/release/uphold.exe");
const EMBEDDED_UNINSTALL_EXE: &[u8] = include_bytes!("../../../target/release/uphold-uninstall.exe");
const YTDLP_URL: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe";
const FFMPEG_ZIP_URL: &str = "https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip";
const DENO_ZIP_URL: &str = "https://github.com/denoland/deno/releases/latest/download/deno-x86_64-pc-windows-msvc.zip";

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--cli" || a == "--silent") {
        let relaunch = args.iter().any(|a| a == "--relaunch");
        run_cli_setup(relaunch);
        return Ok(());
    }

    let icon_data = load_setup_icon();
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("UPHOLD Setup")
        .with_inner_size([660.0, 600.0])
        .with_resizable(false);

    if let Some(icon) = icon_data {
        viewport = viewport.with_icon(Arc::new(icon));
    }

    eframe::run_native(
        "UPHOLD Setup",
        eframe::NativeOptions {
            viewport,
            vsync: true,
            ..Default::default()
        },
        Box::new(|cc| Ok(Box::new(SetupWizardApp::new(cc)))),
    )
}

fn load_setup_icon() -> Option<egui::IconData> {
    let icon_bytes = include_bytes!("../../../assets/brand/uphold-logo.png");
    let img = image::load_from_memory(icon_bytes).ok()?.to_rgba8();
    let (width, height) = img.dimensions();
    Some(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    })
}

enum InstallMsg {
    Progress(f32, String),
    Done(PathBuf),
}

struct SetupWizardApp {
    user_name: String,
    selected_theme: ThemeMode,
    last_pixel_font: bool,
    install_dir_str: String,
    is_update_mode: bool,
    create_desktop_shortcut: bool,
    installed_exe_path: PathBuf,
    logo_texture: Option<TextureHandle>,
    step: SetupStep,
    progress: f32,
    log_messages: Vec<(bool, String)>,
    install_rx: Option<Receiver<InstallMsg>>,
}

#[derive(PartialEq, Eq)]
enum SetupStep {
    Welcome,
    Installing,
    Completed,
}

impl SetupWizardApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|p| p.to_path_buf()))
            .unwrap_or_else(|| PathBuf::from("."));

        let default_install_dir = detect_install_dir(&exe_dir);
        let is_update_mode = default_install_dir.join("uphold.exe").exists()
            || default_install_dir.join("config.toml").exists();
        let existing_cfg = if is_update_mode {
            AppConfig::load_or_create(&default_install_dir.join("config.toml")).ok()
        } else {
            None
        };
        let initial_user = existing_cfg
            .as_ref()
            .map(|c| c.general.user_name.clone())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "Listener".to_string());
        let initial_theme = existing_cfg
            .as_ref()
            .map(|c| c.appearance.theme)
            .unwrap_or(ThemeMode::Graphite);
        let initial_pixel = initial_theme == ThemeMode::Pixel;

        widgets::install_fonts_for_theme(&cc.egui_ctx, initial_pixel);

        let logo_bytes: &[u8] = include_bytes!("../../../assets/brand/uphold_logo_outline.png");
        let logo_texture = image::load_from_memory(logo_bytes).ok().map(|dyn_img| {
            let rgba = dyn_img.to_rgba8();
            let size = [rgba.width() as usize, rgba.height() as usize];
            let color_image = ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
            cc.egui_ctx.load_texture("setup_logo", color_image, TextureOptions::LINEAR)
        });

        Self {
            user_name: initial_user,
            selected_theme: initial_theme,
            last_pixel_font: initial_pixel,
            install_dir_str: default_install_dir.to_string_lossy().to_string(),
            is_update_mode,
            create_desktop_shortcut: true,
            installed_exe_path: default_install_dir.join("uphold.exe"),
            logo_texture,
            step: SetupStep::Welcome,
            progress: 0.0,
            log_messages: Vec::new(),
            install_rx: None,
        }
    }

    fn start_installation(&mut self) {
        self.step = SetupStep::Installing;
        self.progress = 0.06;
        self.log_messages.clear();

        let (tx, rx) = channel();
        self.install_rx = Some(rx);

        let user_name = self.user_name.trim().to_string();
        let user_name = if user_name.is_empty() { "Listener".to_string() } else { user_name };
        let selected_theme = self.selected_theme;
        let install_dir = PathBuf::from(self.install_dir_str.trim());
        let shortcut = self.create_desktop_shortcut;

        std::thread::spawn(move || {
            let data_dir = install_dir.join("data");
            let music_dir = data_dir.join("local_music");
            let cache_dir = data_dir.join("audio_cache");
            let artwork_dir = data_dir.join("artwork_cache");
            let db_path = data_dir.join("uphold.db");
            let bin_dir = install_dir.join("bin");

            let _ = tx.send(InstallMsg::Progress(0.10, "Preparing install folder...".to_string()));
            let _ = fs::create_dir_all(&install_dir);
            let _ = fs::create_dir_all(&music_dir);
            let _ = fs::create_dir_all(&cache_dir);
            let _ = fs::create_dir_all(&artwork_dir);
            let _ = fs::create_dir_all(&bin_dir);
            let _ = tx.send(InstallMsg::Progress(0.18, format!("Prepared folder: {}", install_dir.display())));

            let _ = tx.send(InstallMsg::Progress(0.22, "Setting up local database...".to_string()));
            let _ = Database::open(&db_path);
            let _ = tx.send(InstallMsg::Progress(0.28, "Initialized local SQLite library database".to_string()));

            let target_exe = install_dir.join("uphold.exe");
            let _ = tx.send(InstallMsg::Progress(0.32, "Closing any running UPHOLD instance...".to_string()));
            close_running_uphold();
            let _ = tx.send(InstallMsg::Progress(0.35, "Installing UPHOLD...".to_string()));
            if write_file_with_retry(&target_exe, EMBEDDED_UPHOLD_EXE) {
                let _ = tx.send(InstallMsg::Progress(0.45, "Installed standalone uphold.exe".to_string()));
            } else {
                let _ = tx.send(InstallMsg::Progress(0.45, "Could not write uphold.exe (close running instance)".to_string()));
            }

            let ytdlp_bin = bin_dir.join("yt-dlp.exe");
            let ytdlp_path = if command_exists("yt-dlp") {
                let _ = tx.send(InstallMsg::Progress(0.62, "Found yt-dlp in system PATH".to_string()));
                "yt-dlp".to_string()
            } else if ytdlp_bin.exists() {
                let _ = tx.send(InstallMsg::Progress(0.62, "Verified yt-dlp.exe".to_string()));
                ytdlp_bin.to_string_lossy().to_string()
            } else {
                let _ = tx.send(InstallMsg::Progress(0.52, "Installing yt-dlp...".to_string()));
                if download_to_file(YTDLP_URL, &ytdlp_bin, 90) {
                    let _ = tx.send(InstallMsg::Progress(0.65, "Installed yt-dlp.exe".to_string()));
                    ytdlp_bin.to_string_lossy().to_string()
                } else {
                    let _ = tx.send(InstallMsg::Progress(0.65, "Could not download yt-dlp.exe".to_string()));
                    "yt-dlp".to_string()
                }
            };

            let ffmpeg_bin = bin_dir.join("ffmpeg.exe");
            let ffmpeg_path = if command_exists("ffmpeg") && command_exists("ffprobe") {
                let _ = tx.send(InstallMsg::Progress(0.76, "Found ffmpeg in system PATH".to_string()));
                "ffmpeg".to_string()
            } else if ffmpeg_bin.exists() && bin_dir.join("ffprobe.exe").exists() {
                let _ = tx.send(InstallMsg::Progress(0.76, "Verified ffmpeg.exe".to_string()));
                ffmpeg_bin.to_string_lossy().to_string()
            } else {
                let _ = tx.send(InstallMsg::Progress(0.68, "Installing ffmpeg & ffprobe...".to_string()));
                let zip_path = bin_dir.join("ffmpeg.zip");
                if download_to_file(FFMPEG_ZIP_URL, &zip_path, 180)
                    && extract_exes_from_zip(&zip_path, &bin_dir, &["ffmpeg.exe", "ffprobe.exe"])
                {
                    let _ = fs::remove_file(&zip_path);
                    let _ = tx.send(InstallMsg::Progress(0.78, "Installed ffmpeg.exe & ffprobe.exe".to_string()));
                    ffmpeg_bin.to_string_lossy().to_string()
                } else {
                    let _ = fs::remove_file(&zip_path);
                    let _ = tx.send(InstallMsg::Progress(0.78, "Could not download ffmpeg.exe".to_string()));
                    "ffmpeg".to_string()
                }
            };

            let deno_bin = bin_dir.join("deno.exe");
            if command_exists("deno") {
                let _ = tx.send(InstallMsg::Progress(0.88, "Found deno JS runtime in system PATH".to_string()));
            } else if deno_bin.exists() {
                let _ = tx.send(InstallMsg::Progress(0.88, "Verified deno.exe JS runtime".to_string()));
            } else {
                let _ = tx.send(InstallMsg::Progress(0.82, "Installing JS runtime (deno) for yt-dlp...".to_string()));
                let zip_path = bin_dir.join("deno.zip");
                if download_to_file(DENO_ZIP_URL, &zip_path, 120)
                    && extract_exes_from_zip(&zip_path, &bin_dir, &["deno.exe"])
                {
                    let _ = fs::remove_file(&zip_path);
                    let _ = tx.send(InstallMsg::Progress(0.88, "Installed deno.exe".to_string()));
                } else {
                    let _ = fs::remove_file(&zip_path);
                    let _ = tx.send(InstallMsg::Progress(0.88, "Could not download deno.exe".to_string()));
                }
            }

            let _ = tx.send(InstallMsg::Progress(0.92, "Saving configuration & shortcuts...".to_string()));

            let config_path = install_dir.join("config.toml");
            let mut config = if config_path.exists() {
                AppConfig::load_or_create(&config_path).unwrap_or_default()
            } else {
                let mut c = AppConfig::default();
                c.general.user_name = user_name;
                c.appearance.theme = selected_theme;
                c.storage.music_dir = music_dir;
                c.storage.cache_dir = cache_dir;
                c.storage.artwork_dir = artwork_dir;
                c.storage.database_path = db_path;
                c
            };
            config.general.first_run_completed = true;
            if config.advanced.yt_dlp_path.trim().is_empty() {
                config.advanced.yt_dlp_path = ytdlp_path;
            }
            if config.advanced.ffmpeg_path.trim().is_empty() {
                config.advanced.ffmpeg_path = ffmpeg_path;
            }

            let _ = config.save(&config_path);
            let _ = fs::write(install_dir.join("Launch UPHOLD.bat"), "@echo off\r\nstart \"\" uphold.exe\r\n");

            let uninstall_exe = install_dir.join("uninstall.exe");
            let _ = write_file_with_retry(&uninstall_exe, EMBEDDED_UNINSTALL_EXE);

            if target_exe.exists() {
                create_shortcut(&target_exe, "Programs");
                if shortcut {
                    create_shortcut(&target_exe, "Desktop");
                    let _ = tx.send(InstallMsg::Progress(0.95, "Created Desktop & Start Menu shortcuts".to_string()));
                } else {
                    let _ = tx.send(InstallMsg::Progress(0.95, "Created Start Menu shortcut".to_string()));
                }
                register_windows_installed_app(&install_dir, &target_exe, &uninstall_exe);
                let _ = tx.send(InstallMsg::Progress(0.98, "Registered in Windows Installed Apps".to_string()));
            }

            let _ = tx.send(InstallMsg::Progress(1.0, "Setup complete".to_string()));
            let _ = tx.send(InstallMsg::Done(target_exe));
        });
    }
}

impl eframe::App for SetupWizardApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if let Some(ref rx) = self.install_rx {
            let mut finished = false;
            while let Ok(msg) = rx.try_recv() {
                match msg {
                    InstallMsg::Progress(p, text) => {
                        self.progress = p;
                        let is_warn = text.contains("Could not") || text.contains("offline");
                        self.log_messages.push((!is_warn, text));
                    }
                    InstallMsg::Done(exe_path) => {
                        self.installed_exe_path = exe_path;
                        self.step = SetupStep::Completed;
                        finished = true;
                    }
                }
            }
            if finished {
                self.install_rx = None;
            } else if self.step == SetupStep::Installing {
                ctx.request_repaint();
            }
        }

        let palette = ThemePalette::for_mode(self.selected_theme);
        let time = ctx.input(|i| i.time);
        let pulse = (time * 1.1).sin() as f32 * 0.14 + 0.86;

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(palette.bg_base).inner_margin(egui::Margin::symmetric(38.0, 28.0)))
            .show(ctx, |ui| {
                let full = ui.max_rect();
                widgets::radial_glow(
                    ui.painter(),
                    pos2(full.center().x, full.min.y + 40.0),
                    full.width() * 0.62 * pulse,
                    widgets::with_alpha(palette.accent, (42.0 * pulse) as u8),
                );
                widgets::radial_glow(
                    ui.painter(),
                    pos2(full.max.x - 40.0, full.max.y - 30.0),
                    full.width() * 0.42,
                    widgets::with_alpha(palette.accent, 20),
                );

                ui.vertical_centered(|ui| {
                    if let Some(tex) = &self.logo_texture {
                        let (logo_r, _) = ui.allocate_exact_size(Vec2::new(50.0, 50.0), Sense::hover());
                        widgets::radial_glow(ui.painter(), logo_r.center(), 44.0, widgets::with_alpha(palette.accent, 64));
                        ui.painter().image(
                            tex.id(),
                            logo_r,
                            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                            palette.text_primary,
                        );
                    }
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new("UPHOLD")
                            .family(widgets::bold())
                            .size(22.0)
                            .color(palette.text_primary)
                            .extra_letter_spacing(2.4),
                    );
                    ui.label(RichText::new("Desktop Installer & Dependencies").size(12.0).color(palette.text_dim));
                });

                ui.add_space(22.0);

                match self.step {
                    SetupStep::Welcome => {
                        ui.label(RichText::new("Display Name").size(12.0).color(palette.text_secondary));
                        ui.add_space(5.0);
                        egui::Frame::none()
                            .fill(palette.bg_surface)
                            .rounding(10.0)
                            .inner_margin(egui::Margin::symmetric(12.0, 8.0))
                            .show(ui, |ui| {
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.user_name)
                                        .desired_width(f32::INFINITY)
                                        .font(FontId::new(13.5, widgets::semibold()))
                                        .text_color(palette.text_primary)
                                        .frame(false),
                                );
                            });

                        ui.add_space(14.0);
                        ui.label(RichText::new("Install Location").size(12.0).color(palette.text_secondary));
                        ui.add_space(5.0);
                        ui.horizontal(|ui| {
                            let input_w = (ui.available_width() - 96.0).max(200.0);
                            egui::Frame::none()
                                .fill(palette.bg_surface)
                                .rounding(10.0)
                                .inner_margin(egui::Margin::symmetric(12.0, 8.0))
                                .show(ui, |ui| {
                                    ui.set_width(input_w);
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.install_dir_str)
                                            .desired_width(input_w - 8.0)
                                            .font(FontId::proportional(12.5))
                                            .text_color(palette.text_primary)
                                            .frame(false),
                                    );
                                });
                            ui.add_space(8.0);
                            let (br_r, browse_btn) = ui.allocate_exact_size(vec2(84.0, 34.0), Sense::click());
                            let br_hov = ui.ctx().animate_bool_with_time(browse_btn.id.with("h"), browse_btn.hovered(), 0.14);
                            let br_prs = ui.ctx().animate_bool_with_time(browse_btn.id.with("p"), browse_btn.is_pointer_button_down_on(), 0.08);
                            let br_rect = br_r.shrink(br_prs * 1.5);
                            ui.painter().rect_filled(br_rect, 10.0, widgets::mix(palette.bg_card, Color32::WHITE, br_hov * 0.08));
                            widgets::click_ripple(ui, browse_btn.id, br_r.center(), 20.0, palette.accent, browse_btn.clicked());
                            ui.painter().text(br_rect.center(), Align2::CENTER_CENTER, "Browse", FontId::proportional(12.5), palette.text_primary);
                            if browse_btn.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                if let Some(chosen) = pick_folder_dialog(&self.install_dir_str) {
                                    self.install_dir_str = chosen;
                                }
                            }
                        });

                        ui.add_space(14.0);
                        ui.label(RichText::new("Theme").size(12.0).color(palette.text_secondary));
                        ui.add_space(6.0);
                        let themes = [
                            ThemeMode::Apple,
                            ThemeMode::Graphite,
                            ThemeMode::Liquid,
                            ThemeMode::Aurora,
                            ThemeMode::Amoled,
                            ThemeMode::Synthwave,
                            ThemeMode::Pixel,
                            ThemeMode::Monochrome,
                        ];
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                            for &t in &themes {
                                let is_sel = self.selected_theme == t;
                                let tp = ThemePalette::for_mode(t);
                                let text_w = ui.fonts(|f| f.layout_no_wrap(t.label().to_string(), FontId::new(12.0, widgets::semibold()), palette.text_primary).size().x);
                                let pill_w = (text_w + 42.0).max(106.0);
                                let (pill_r, resp) = ui.allocate_exact_size(vec2(pill_w, 36.0), Sense::click());
                                let fb = widgets::button_feedback(ui, &resp, pill_r.center(), 24.0, tp.accent);
                                let draw_r = Rect::from_center_size(pill_r.center(), pill_r.size() * fb);
                                let bg = if is_sel {
                                    widgets::with_alpha(tp.accent, 42)
                                } else if resp.hovered() {
                                    palette.bg_hover
                                } else {
                                    palette.bg_surface
                                };
                                ui.painter().rect_filled(draw_r, 10.0 * fb, bg);
                                if is_sel {
                                    ui.painter().rect_stroke(draw_r, 10.0 * fb, Stroke::new(1.2_f32, tp.accent));
                                }
                                ui.painter().circle_filled(pos2(draw_r.min.x + 16.0 * fb, draw_r.center().y), 5.0 * fb, tp.accent);
                                ui.painter().text(
                                    pos2(draw_r.min.x + 28.0 * fb, draw_r.center().y),
                                    Align2::LEFT_CENTER,
                                    t.label(),
                                    FontId::new(12.0 * fb, if is_sel { widgets::semibold() } else { egui::FontFamily::Proportional }),
                                    palette.text_primary,
                                );
                                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                    self.selected_theme = t;
                                    let is_pixel = t == ThemeMode::Pixel;
                                    if is_pixel != self.last_pixel_font {
                                        widgets::install_fonts_for_theme(ctx, is_pixel);
                                        self.last_pixel_font = is_pixel;
                                    }
                                }
                            }
                        });

                        ui.add_space(6.0);
                        ui.checkbox(&mut self.create_desktop_shortcut, "Create Desktop shortcut & install yt-dlp + ffmpeg");

                        if self.is_update_mode {
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new("Existing UPHOLD installation detected — running instances will be closed automatically.")
                                    .size(11.5)
                                    .color(palette.accent),
                            );
                        }

                        ui.add_space(14.0);
                        ui.vertical_centered(|ui| {
                            let (btn_r, btn_resp) = ui.allocate_exact_size(vec2(240.0, 42.0), Sense::click());
                            let hov = ui.ctx().animate_bool_with_time(btn_resp.id.with("h"), btn_resp.hovered(), 0.14);
                            let prs = ui.ctx().animate_bool_with_time(btn_resp.id.with("p"), btn_resp.is_pointer_button_down_on(), 0.08);
                            let scaled = btn_r.shrink(prs * 2.0);
                            let bg = widgets::mix(palette.accent, Color32::WHITE, hov * 0.14);
                            ui.painter().rect_filled(scaled, 21.0, bg);
                            widgets::click_ripple(ui, btn_resp.id, btn_r.center(), 22.0, palette.accent, btn_resp.clicked());
                            ui.painter().text(
                                scaled.center(),
                                Align2::CENTER_CENTER,
                                if self.is_update_mode { "Update UPHOLD" } else { "Install UPHOLD" },
                                FontId::new(14.0, widgets::semibold()),
                                Color32::WHITE,
                            );
                            if btn_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                self.start_installation();
                            }
                        });
                    }

                    SetupStep::Installing => {
                        let current_action = self
                            .log_messages
                            .last()
                            .map(|(_, m)| m.as_str())
                            .unwrap_or("Preparing installation...");
                        let pct = (self.progress.clamp(0.0, 1.0) * 100.0).round() as u32;
                        ui.add_space(10.0);
                        ui.vertical_centered(|ui| {
                            ui.label(RichText::new(current_action).family(widgets::bold()).size(16.0).color(palette.text_primary));
                            ui.add_space(6.0);
                            ui.label(RichText::new(format!("{}% complete", pct)).size(12.0).color(palette.text_secondary));
                            ui.add_space(12.0);
                            ui.add(egui::ProgressBar::new(self.progress.clamp(0.0, 1.0)).desired_width(460.0).fill(palette.accent));
                        });
                        ui.add_space(16.0);
                        egui::Frame::none()
                            .fill(Color32::from_white_alpha(6))
                            .stroke(Stroke::new(1.0_f32, palette.border))
                            .rounding(10.0)
                            .inner_margin(egui::Margin::symmetric(14.0, 10.0))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                egui::ScrollArea::vertical().max_height(210.0).show(ui, |ui| {
                                    for (idx, (ok, msg)) in self.log_messages.iter().enumerate() {
                                        let is_last = idx + 1 == self.log_messages.len();
                                        ui.horizontal(|ui| {
                                            let col = if !*ok {
                                                Color32::from_rgb(251, 191, 36)
                                            } else if is_last {
                                                palette.accent
                                            } else {
                                                Color32::from_rgb(52, 211, 153)
                                            };
                                            let (ir, _) = ui.allocate_exact_size(vec2(12.0, 14.0), Sense::hover());
                                            ui.painter().circle_filled(ir.center(), 3.5, col);
                                            ui.label(
                                                RichText::new(msg)
                                                    .size(12.5)
                                                    .color(if is_last { palette.text_primary } else { palette.text_secondary }),
                                            );
                                        });
                                        ui.add_space(4.0);
                                    }
                                });
                            });
                    }

                    SetupStep::Completed => {
                        ui.add_space(12.0);
                        ui.vertical_centered(|ui| {
                            ui.label(RichText::new("UPHOLD is Ready").family(widgets::bold()).size(20.0).color(palette.text_primary));
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new(format!("Installed to {}", self.install_dir_str))
                                    .size(12.5)
                                    .color(palette.text_secondary),
                            );
                            ui.add_space(24.0);
                            let (btn_r, btn_resp) = ui.allocate_exact_size(vec2(220.0, 42.0), Sense::click());
                            let hov = ui.ctx().animate_bool_with_time(btn_resp.id.with("h"), btn_resp.hovered(), 0.14);
                            let prs = ui.ctx().animate_bool_with_time(btn_resp.id.with("p"), btn_resp.is_pointer_button_down_on(), 0.08);
                            let draw_r = btn_r.shrink(prs * 2.0);
                            let bg = widgets::mix(palette.accent, Color32::WHITE, hov * 0.14);
                            ui.painter().rect_filled(draw_r, 21.0, bg);
                            widgets::click_ripple(ui, btn_resp.id, btn_r.center(), 22.0, palette.accent, btn_resp.clicked());
                            ui.painter().text(draw_r.center(), Align2::CENTER_CENTER, "Launch UPHOLD", FontId::new(14.0, widgets::semibold()), Color32::WHITE);
                            if btn_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                if self.installed_exe_path.exists() {
                                    let _ = Command::new(&self.installed_exe_path).spawn();
                                }
                                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                        });
                    }
                }
            });
    }
}

fn command_exists(cmd: &str) -> bool {
    hidden_cmd("where").arg(cmd).output().map(|o| o.status.success()).unwrap_or(false)
}

fn download_to_file(url: &str, dest: &Path, timeout_secs: u64) -> bool {
    let agent = ureq::AgentBuilder::new()
        .timeout(std::time::Duration::from_secs(timeout_secs))
        .build();
    let Ok(resp) = agent.get(url).call() else { return false };
    let mut buf = Vec::new();
    if resp.into_reader().read_to_end(&mut buf).is_err() || buf.is_empty() {
        return false;
    }
    fs::write(dest, buf).is_ok()
}

fn extract_exes_from_zip(zip_path: &Path, bin_dir: &Path, names: &[&str]) -> bool {
    let temp_dir = bin_dir.join("_extract_tmp");
    let _ = fs::remove_dir_all(&temp_dir);
    let mut ps = format!(
        "Expand-Archive -LiteralPath '{}' -DestinationPath '{}' -Force",
        zip_path.display(),
        temp_dir.display(),
    );
    for name in names {
        ps.push_str(&format!(
            "; $item = Get-ChildItem -Path '{}' -Filter '{}' -Recurse | Select-Object -First 1; if ($item) {{ Copy-Item $item.FullName '{}' -Force }}",
            temp_dir.display(),
            name,
            bin_dir.join(name).display(),
        ));
    }
    let ok = hidden_cmd("powershell")
        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps])
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    let _ = fs::remove_dir_all(&temp_dir);
    ok && names.first().map(|n| bin_dir.join(n).exists()).unwrap_or(false)
}

fn pick_folder_dialog(initial: &str) -> Option<String> {
    let ps = format!(
        "Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.FolderBrowserDialog; $d.SelectedPath = '{}'; if ($d.ShowDialog() -eq 'OK') {{ $d.SelectedPath }}",
        initial.replace('\'', "''")
    );
    let out = hidden_cmd("powershell")
        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps])
        .output()
        .ok()?;
    let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if path.is_empty() { None } else { Some(path) }
}

fn create_shortcut(target_exe: &Path, special_folder: &str) {
    let ps = format!(
        "$s = (New-Object -COM WScript.Shell).CreateShortcut([Environment]::GetFolderPath('{}') + '\\UPHOLD.lnk'); $s.TargetPath = '{}'; $s.WorkingDirectory = '{}'; $s.IconLocation = '{},0'; $s.Save()",
        special_folder,
        target_exe.display(),
        target_exe.parent().unwrap_or(Path::new(".")).display(),
        target_exe.display(),
    );
    let _ = hidden_cmd("powershell")
        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps])
        .status();
}

fn dir_size_kb(dir: &Path) -> u32 {
    let mut total: u64 = 0;
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                total += (dir_size_kb(&p) as u64) * 1024;
            } else if let Ok(meta) = entry.metadata() {
                total += meta.len();
            }
        }
    }
    ((total / 1024).max(1)) as u32
}

fn register_windows_installed_app(install_dir: &Path, target_exe: &Path, uninstall_exe: &Path) {
    let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\UPHOLD";
    let display_icon = format!("{},0", target_exe.display());
    let uninstall_str = format!("\"{}\"", uninstall_exe.display());
    let quiet_uninstall_str = format!("\"{}\" --silent", uninstall_exe.display());
    let install_loc = install_dir.to_string_lossy().to_string();
    let est_kb = dir_size_kb(install_dir).to_string();

    let entries: &[(&str, &str, &str)] = &[
        ("DisplayName", "REG_SZ", "UPHOLD"),
        ("DisplayVersion", "REG_SZ", env!("CARGO_PKG_VERSION")),
        ("Publisher", "REG_SZ", "UPHOLD"),
        ("InstallLocation", "REG_SZ", &install_loc),
        ("DisplayIcon", "REG_SZ", &display_icon),
        ("UninstallString", "REG_SZ", &uninstall_str),
        ("QuietUninstallString", "REG_SZ", &quiet_uninstall_str),
        ("NoModify", "REG_DWORD", "1"),
        ("NoRepair", "REG_DWORD", "1"),
        ("EstimatedSize", "REG_DWORD", &est_kb),
    ];

    for (name, kind, val) in entries {
        let _ = hidden_cmd("reg")
            .args(["add", key, "/v", name, "/t", kind, "/d", val, "/f"])
            .status();
    }
}

fn detect_install_dir(exe_dir: &Path) -> PathBuf {
    if exe_dir.join("uphold.exe").exists() {
        return exe_dir.to_path_buf();
    }
    #[cfg(windows)]
    {
        if let Ok(out) = hidden_cmd("reg")
            .args([
                "query",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\UPHOLD",
                "/v",
                "InstallLocation",
            ])
            .output()
        {
            if out.status.success() {
                let text = String::from_utf8_lossy(&out.stdout);
                for line in text.lines() {
                    if line.contains("InstallLocation") && line.contains("REG_SZ") {
                        if let Some(val) = line.split("REG_SZ").nth(1) {
                            let pb = PathBuf::from(val.trim());
                            if !val.trim().is_empty() {
                                return pb;
                            }
                        }
                    }
                }
            }
        }
    }
    if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
        PathBuf::from(local_app).join("UPHOLD")
    } else {
        exe_dir.to_path_buf()
    }
}

fn close_running_uphold() {
    #[cfg(windows)]
    {
        let _ = hidden_cmd("taskkill")
            .args(["/F", "/IM", "uphold.exe"])
            .status();
        std::thread::sleep(std::time::Duration::from_millis(350));
    }
}

fn write_file_with_retry(path: &Path, data: &[u8]) -> bool {
    for _ in 0..12 {
        if fs::write(path, data).is_ok() {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    false
}

fn run_cli_setup(relaunch: bool) {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."));
    let install_dir = detect_install_dir(&exe_dir);
    let data_dir = install_dir.join("data");
    let bin_dir = install_dir.join("bin");
    let _ = fs::create_dir_all(data_dir.join("local_music"));
    let _ = fs::create_dir_all(data_dir.join("audio_cache"));
    let _ = fs::create_dir_all(data_dir.join("artwork_cache"));
    let _ = fs::create_dir_all(&bin_dir);
    close_running_uphold();
    let _ = write_file_with_retry(&install_dir.join("uphold.exe"), EMBEDDED_UPHOLD_EXE);
    let ytdlp_bin = bin_dir.join("yt-dlp.exe");
    let ytdlp_path = if command_exists("yt-dlp") {
        "yt-dlp".to_string()
    } else {
        if !ytdlp_bin.exists() {
            let _ = download_to_file(YTDLP_URL, &ytdlp_bin, 90);
        }
        ytdlp_bin.to_string_lossy().to_string()
    };
    let ffmpeg_bin = bin_dir.join("ffmpeg.exe");
    let ffmpeg_path = if command_exists("ffmpeg") && command_exists("ffprobe") {
        "ffmpeg".to_string()
    } else {
        if !ffmpeg_bin.exists() || !bin_dir.join("ffprobe.exe").exists() {
            let zip_path = bin_dir.join("ffmpeg.zip");
            if download_to_file(FFMPEG_ZIP_URL, &zip_path, 180) {
                let _ = extract_exes_from_zip(&zip_path, &bin_dir, &["ffmpeg.exe", "ffprobe.exe"]);
            }
            let _ = fs::remove_file(&zip_path);
        }
        ffmpeg_bin.to_string_lossy().to_string()
    };
    let deno_bin = bin_dir.join("deno.exe");
    if !command_exists("deno") && !deno_bin.exists() {
        let zip_path = bin_dir.join("deno.zip");
        if download_to_file(DENO_ZIP_URL, &zip_path, 120) {
            let _ = extract_exes_from_zip(&zip_path, &bin_dir, &["deno.exe"]);
        }
        let _ = fs::remove_file(&zip_path);
    }
    let _ = Database::open(&data_dir.join("uphold.db"));
    let config_path = install_dir.join("config.toml");
    let mut config = if config_path.exists() {
        AppConfig::load_or_create(&config_path).unwrap_or_default()
    } else {
        AppConfig::default()
    };
    config.general.first_run_completed = true;
    if config.advanced.yt_dlp_path.trim().is_empty() {
        config.advanced.yt_dlp_path = ytdlp_path;
    }
    if config.advanced.ffmpeg_path.trim().is_empty() {
        config.advanced.ffmpeg_path = ffmpeg_path;
    }
    let _ = config.save(&config_path);
    let target_exe = install_dir.join("uphold.exe");
    let uninstall_exe = install_dir.join("uninstall.exe");
    let _ = write_file_with_retry(&uninstall_exe, EMBEDDED_UNINSTALL_EXE);
    if target_exe.exists() {
        create_shortcut(&target_exe, "Programs");
        register_windows_installed_app(&install_dir, &target_exe, &uninstall_exe);
        if relaunch {
            let _ = Command::new(&target_exe).spawn();
        }
    }
}
