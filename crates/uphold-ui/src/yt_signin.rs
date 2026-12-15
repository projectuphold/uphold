#[cfg(not(target_os = "android"))]
pub fn run_yt_signin_window(cookies_out: &std::path::Path) -> Result<(), String> {
    use std::collections::BTreeMap;
    use tao::dpi::LogicalSize;
    use tao::event::{Event, WindowEvent};
    use tao::event_loop::{ControlFlow, EventLoopBuilder};
    use tao::window::WindowBuilder;
    use wry::WebViewBuilder;

    let login_url = "https://accounts.google.com/ServiceLogin?service=youtube&uilel=3&passive=true&continue=https%3A%2F%2Fwww.youtube.com%2Fsignin%3Faction_handle_signin%3Dtrue%26app%3Ddesktop%26next%3Dhttps%253A%252F%252Fwww.youtube.com%252F";
    let ua = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36";

    let event_loop = EventLoopBuilder::<()>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let window = WindowBuilder::new()
        .with_title("Sign in to YouTube — UPHOLD")
        .with_inner_size(LogicalSize::new(520.0, 680.0))
        .build(&event_loop)
        .map_err(|e| format!("Failed to create sign-in window: {e}"))?;

    let webview = WebViewBuilder::new()
        .with_url(login_url)
        .with_user_agent(ua)
        .build(&window)
        .map_err(|e| format!("Failed to create WebView: {e}"))?;

    let running = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
    let r_flag = running.clone();
    std::thread::spawn(move || {
        while r_flag.load(std::sync::atomic::Ordering::Relaxed) {
            std::thread::sleep(std::time::Duration::from_millis(500));
            if proxy.send_event(()).is_err() {
                break;
            }
        }
    });

    let out_path = cookies_out.to_path_buf();
    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                running.store(false, std::sync::atomic::Ordering::Relaxed);
                *control_flow = ControlFlow::Exit;
            }
            Event::UserEvent(()) => {
                let on_yt = webview
                    .url()
                    .ok()
                    .map(|u| {
                        (u.contains("://www.youtube.com") || u.contains("://youtube.com") || u.contains("://m.youtube.com"))
                            && !u.contains("/signin")
                    })
                    .unwrap_or(false);
                if !on_yt {
                    return;
                }
                if let Ok(cookies) = webview.cookies() {
                    let mut map: BTreeMap<(String, String), (bool, String, String, String)> = BTreeMap::new();
                    let mut keys = BTreeMap::new();
                    for c in &cookies {
                        let dom = c.domain().unwrap_or("");
                        if dom.ends_with("youtube.com") || dom == "youtube.com" || dom.ends_with("google.com") {
                            let path = c.path().unwrap_or("/").to_string();
                            let secure = c.secure().unwrap_or(false);
                            let dom_norm = if dom.starts_with('.') { dom.to_string() } else { format!(".{dom}") };
                            map.insert(
                                (dom_norm.clone(), c.name().to_string()),
                                (secure, path, c.name().to_string(), c.value().to_string()),
                            );
                            if dom.ends_with("youtube.com") || dom == "youtube.com" {
                                keys.insert(c.name().to_string(), c.value().to_string());
                            }
                        }
                    }
                    let has_auth = keys.contains_key("SAPISID")
                        || keys.contains_key("__Secure-1PAPISID")
                        || keys.contains_key("__Secure-3PAPISID");
                    let has_sid = keys.contains_key("SID")
                        || keys.contains_key("__Secure-1PSID")
                        || keys.contains_key("__Secure-3PSID")
                        || keys.contains_key("LOGIN_INFO")
                        || keys.contains_key("HSID");
                    if has_auth && has_sid {
                        let mut lines = String::from("# Netscape HTTP Cookie File\n");
                        for ((dom, _), (secure, path, name, val)) in map {
                            let flag_sub = if dom.starts_with('.') { "TRUE" } else { "FALSE" };
                            let flag_sec = if secure { "TRUE" } else { "FALSE" };
                            lines.push_str(&format!("{dom}\t{flag_sub}\t{path}\t{flag_sec}\t2524608000\t{name}\t{val}\n"));
                        }
                        if let Some(parent) = out_path.parent() {
                            let _ = std::fs::create_dir_all(parent);
                        }
                        let _ = std::fs::write(&out_path, lines);
                        running.store(false, std::sync::atomic::Ordering::Relaxed);
                        *control_flow = ControlFlow::Exit;
                    }
                }
            }
            _ => {}
        }
    });
}

#[cfg(target_os = "android")]
pub fn run_yt_signin_window(_cookies_out: &std::path::Path) -> Result<(), String> {
    Err("WebView sign-in helper is desktop-only".to_string())
}
