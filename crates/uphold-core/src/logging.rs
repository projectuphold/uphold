use chrono::Local;
use log::{Level, LevelFilter, Log, Metadata, Record};
use std::backtrace::Backtrace;
use std::collections::VecDeque;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

const MAX_RING_LINES: usize = 300;
const MAX_LOG_BYTES: u64 = 2 * 1024 * 1024;

struct LoggerState {
    log_dir: PathBuf,
    file: Option<File>,
    ring: VecDeque<String>,
}

static LOGGER_STATE: OnceLock<Mutex<LoggerState>> = OnceLock::new();
static DEBUG_ENABLED: AtomicBool = AtomicBool::new(false);
static LOGGER_INSTALLED: AtomicBool = AtomicBool::new(false);

struct UpholdLogger;

impl Log for UpholdLogger {
    fn enabled(&self, metadata: &Metadata) -> bool {
        let max_level = if DEBUG_ENABLED.load(Ordering::Relaxed) {
            Level::Debug
        } else {
            Level::Info
        };
        if metadata.level() > max_level {
            return false;
        }
        let target = metadata.target();
        if !DEBUG_ENABLED.load(Ordering::Relaxed)
            && (target.starts_with("wgpu")
                || target.starts_with("naga")
                || target.starts_with("eframe")
                || target.starts_with("egui_glow")
                || target.starts_with("ureq"))
            && metadata.level() > Level::Warn
        {
            return false;
        }
        true
    }

    fn log(&self, record: &Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let ts = Local::now().format("%Y-%m-%d %H:%M:%S");
        let line = format!(
            "[{}] [{}] [{}] {}",
            ts,
            record.level(),
            record.target(),
            record.args()
        );

        #[cfg(not(target_os = "android"))]
        eprintln!("{}", line);

        if let Some(slot) = LOGGER_STATE.get() {
            if let Ok(mut state) = slot.lock() {
                if state.ring.len() >= MAX_RING_LINES {
                    state.ring.pop_front();
                }
                state.ring.push_back(line.clone());
                if let Some(ref mut f) = state.file {
                    let _ = writeln!(f, "{}", line);
                }
            }
        }
    }

    fn flush(&self) {
        if let Some(slot) = LOGGER_STATE.get() {
            if let Ok(mut state) = slot.lock() {
                if let Some(ref mut f) = state.file {
                    let _ = f.flush();
                }
            }
        }
    }
}

static UPHOLD_LOGGER: UpholdLogger = UpholdLogger;

pub fn init_logging(log_dir: &Path, debug_enabled: bool, app_version: &str) {
    DEBUG_ENABLED.store(debug_enabled, Ordering::Relaxed);
    let _ = fs::create_dir_all(log_dir);

    let log_path = log_dir.join("uphold.log");
    if let Ok(meta) = fs::metadata(&log_path) {
        if meta.len() > MAX_LOG_BYTES {
            let _ = fs::rename(&log_path, log_dir.join("uphold_prev.log"));
        }
    }

    let file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
        .ok();

    let state = LoggerState {
        log_dir: log_dir.to_path_buf(),
        file,
        ring: VecDeque::with_capacity(MAX_RING_LINES),
    };

    if LOGGER_STATE.set(Mutex::new(state)).is_err() {
        if let Some(slot) = LOGGER_STATE.get() {
            if let Ok(mut guard) = slot.lock() {
                guard.log_dir = log_dir.to_path_buf();
            }
        }
    }

    if !LOGGER_INSTALLED.swap(true, Ordering::SeqCst) {
        let _ = log::set_logger(&UPHOLD_LOGGER);
        log::set_max_level(LevelFilter::Debug);
        install_panic_hook(log_dir.to_path_buf(), app_version.to_string());
    }

    log::info!(
        "UPHOLD v{} started on {}/{} (log dir: {})",
        app_version,
        std::env::consts::OS,
        std::env::consts::ARCH,
        log_dir.display()
    );
}

pub fn set_debug_enabled(enabled: bool) {
    DEBUG_ENABLED.store(enabled, Ordering::Relaxed);
    log::info!("Debug logging {}", if enabled { "enabled" } else { "disabled" });
}

fn install_panic_hook(log_dir: PathBuf, app_version: String) {
    let prev_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let ts = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        let epoch = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let location = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "unknown".to_string());
        let payload = if let Some(s) = info.payload().downcast_ref::<&str>() {
            (*s).to_string()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "Non-string panic payload".to_string()
        };

        let bt = Backtrace::force_capture();
        let recent_logs = read_recent_logs(60).join("\n");

        let report = format!(
            "=== UPHOLD CRASH REPORT ===\n\
             Timestamp: {}\n\
             Version: v{}\n\
             OS / Arch: {} / {}\n\
             Location: {}\n\
             Error: {}\n\n\
             --- Backtrace ---\n{}\n\
             --- Recent Logs ---\n{}\n",
            ts,
            app_version,
            std::env::consts::OS,
            std::env::consts::ARCH,
            location,
            payload,
            bt,
            recent_logs
        );

        let _ = fs::create_dir_all(&log_dir);
        let _ = fs::write(log_dir.join("crash_latest.log"), &report);
        let _ = fs::write(log_dir.join(format!("crash_{}.log", epoch)), &report);
        let _ = fs::write(log_dir.join("pending_crash.flag"), &ts);

        if let Some(slot) = LOGGER_STATE.get() {
            if let Ok(mut state) = slot.lock() {
                if let Some(ref mut f) = state.file {
                    let _ = writeln!(f, "[{}] [CRASH] {} at {}", ts, payload, location);
                    let _ = f.flush();
                }
            }
        }

        prev_hook(info);
    }));
}

pub fn read_pending_crash(log_dir: &Path) -> Option<String> {
    let flag = log_dir.join("pending_crash.flag");
    if !flag.exists() {
        return None;
    }
    fs::read_to_string(log_dir.join("crash_latest.log"))
        .ok()
        .filter(|s| !s.trim().is_empty())
}

pub fn dismiss_pending_crash(log_dir: &Path) {
    let _ = fs::remove_file(log_dir.join("pending_crash.flag"));
}

pub fn read_latest_crash(log_dir: &Path) -> Option<String> {
    fs::read_to_string(log_dir.join("crash_latest.log"))
        .ok()
        .filter(|s| !s.trim().is_empty())
}

pub fn read_recent_logs(max_lines: usize) -> Vec<String> {
    if let Some(slot) = LOGGER_STATE.get() {
        if let Ok(state) = slot.lock() {
            let len = state.ring.len();
            let skip = len.saturating_sub(max_lines);
            return state.ring.iter().skip(skip).cloned().collect();
        }
    }
    Vec::new()
}

pub fn build_diagnostic_bundle(log_dir: &Path, app_version: &str) -> String {
    let mut out = format!(
        "UPHOLD Diagnostic Bundle\nVersion: v{}\nOS: {} / {}\n\n",
        app_version,
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    if let Some(crash) = read_latest_crash(log_dir) {
        out.push_str(&crash);
        out.push_str("\n\n");
    }
    out.push_str("=== RECENT LOGS ===\n");
    let recent = read_recent_logs(200);
    if recent.is_empty() {
        if let Ok(disk) = fs::read_to_string(log_dir.join("uphold.log")) {
            let lines: Vec<&str> = disk.lines().rev().take(200).collect();
            for line in lines.into_iter().rev() {
                out.push_str(line);
                out.push('\n');
            }
        }
    } else {
        for line in recent {
            out.push_str(&line);
            out.push('\n');
        }
    }
    out
}
