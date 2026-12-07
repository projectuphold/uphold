use crate::firebase::ListenRoomState;
use crate::AsyncPlaybackMsg;
use std::sync::mpsc::{self, Sender};
use std::time::{Duration, Instant};
use tungstenite::{connect, Message};

#[derive(Clone)]
pub struct ListenSocketHandle {
    tx: Sender<WsCommand>,
}

enum WsCommand {
    SendEvent {
        event: String,
        room: ListenRoomState,
    },
    Close {
        is_host: bool,
    },
}

impl ListenSocketHandle {
    pub fn send_event(&self, event: impl Into<String>, room: ListenRoomState) {
        let _ = self.tx.send(WsCommand::SendEvent {
            event: event.into(),
            room,
        });
    }

    pub fn close(&self, is_host: bool) {
        let _ = self.tx.send(WsCommand::Close { is_host });
    }
}

fn normalize_worker_base(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty()
        || trimmed == "https://uphold-listen.workers.dev"
        || trimmed == "https://uphold-listen.akitoyttv.workers.dev"
    {
        "https://api.upld.top".to_string()
    } else if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else {
        format!("https://{}", trimmed)
    }
}

fn http_to_ws_url(base_http: &str, code: &str, role: &str, host_secret: &str) -> String {
    let ws_base = if let Some(rest) = base_http.strip_prefix("https://") {
        format!("wss://{}", rest)
    } else if let Some(rest) = base_http.strip_prefix("http://") {
        format!("ws://{}", rest)
    } else {
        format!("wss://{}", base_http)
    };
    if host_secret.is_empty() {
        format!("{}/listentogether/{}/ws?role={}", ws_base, code, role)
    } else {
        format!("{}/listentogether/{}/ws?role={}&token={}", ws_base, code, role, host_secret)
    }
}

fn set_stream_nonblocking(stream: &tungstenite::stream::MaybeTlsStream<std::net::TcpStream>, nonblocking: bool) {
    match stream {
        tungstenite::stream::MaybeTlsStream::Plain(tcp) => {
            let _ = tcp.set_nonblocking(nonblocking);
        }
        tungstenite::stream::MaybeTlsStream::Rustls(tls) => {
            let _ = tls.sock.set_nonblocking(nonblocking);
        }
        _ => {}
    }
}

pub fn connect_room(
    worker_url: &str,
    code: &str,
    is_host: bool,
    initial_host_room: Option<ListenRoomState>,
    msg_tx: Sender<AsyncPlaybackMsg>,
    ctx: egui::Context,
) -> ListenSocketHandle {
    let base = normalize_worker_base(worker_url);
    let clean_code: String = code
        .trim()
        .to_ascii_uppercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(12)
        .collect();
    let (cmd_tx, cmd_rx) = mpsc::channel::<WsCommand>();

    std::thread::spawn(move || {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(5))
            .timeout_read(Duration::from_secs(6))
            .build();

        let mut latest_room: Option<ListenRoomState> = initial_host_room.clone();
        let mut host_secret = String::new();
        if is_host {
            if let Some(ref room) = initial_host_room {
                let create_url = format!("{}/listentogether", base);
                match agent.post(&create_url).send_json(room) {
                    Ok(resp) => {
                        if let Ok(v) = resp.into_json::<serde_json::Value>() {
                            if let Some(sec) = v.get("host_secret").and_then(|s| s.as_str()) {
                                host_secret = sec.to_string();
                            }
                        }
                        let _ = msg_tx.send(AsyncPlaybackMsg::ListenRoomStatus(format!(
                            "Room {} live (api.upld.top instant sync).",
                            clean_code
                        )));
                        ctx.request_repaint();
                    }
                    Err(e) => {
                        let _ = msg_tx.send(AsyncPlaybackMsg::ListenRoomStatus(format!(
                            "Worker room error ({}): {}",
                            clean_code, e
                        )));
                        ctx.request_repaint();
                    }
                }
            }
        } else {
            let state_url = format!("{}/listentogether/{}", base, clean_code);
            match agent.get(&state_url).call() {
                Ok(resp) => match resp.into_json::<ListenRoomState>() {
                    Ok(room) => {
                        latest_room = Some(room.clone());
                        let _ = msg_tx.send(AsyncPlaybackMsg::ListenRoomJoined(Ok(room)));
                        ctx.request_repaint();
                    }
                    Err(e) => {
                        let _ = msg_tx.send(AsyncPlaybackMsg::ListenRoomJoined(Err(format!(
                            "Invalid room response: {}",
                            e
                        ))));
                        ctx.request_repaint();
                        return;
                    }
                },
                Err(ureq::Error::Status(404, _)) => {
                    let _ = msg_tx.send(AsyncPlaybackMsg::ListenRoomJoined(Err(format!(
                        "Room {} not found or ended.",
                        clean_code
                    ))));
                    ctx.request_repaint();
                    return;
                }
                Err(e) => {
                    let _ = msg_tx.send(AsyncPlaybackMsg::ListenRoomJoined(Err(format!(
                        "Could not join room {}: {}",
                        clean_code, e
                    ))));
                    ctx.request_repaint();
                    return;
                }
            }
        }

        let role = if is_host { "host" } else { "listener" };
        let ws_url = http_to_ws_url(&base, &clean_code, role, &host_secret);
        let Ok((mut socket, _)) = connect(&ws_url) else {
            return;
        };
        set_stream_nonblocking(socket.get_ref(), true);

        let mut last_ping = Instant::now();
        loop {
            while let Ok(cmd) = cmd_rx.try_recv() {
                match cmd {
                    WsCommand::SendEvent { event, room } => {
                        latest_room = Some(room.clone());
                        let payload = serde_json::json!({
                            "type": "event",
                            "event": event,
                            "room": room,
                        });
                        if socket.send(Message::Text(payload.to_string().into())).is_err() {
                            let ev_url = format!("{}/listentogether/{}/event", base, clean_code);
                            let mut req = agent.post(&ev_url);
                            if !host_secret.is_empty() {
                                req = req.set("Authorization", &format!("Bearer {}", host_secret));
                            }
                            let _ = req.send_json(payload);
                        }
                    }
                    WsCommand::Close { is_host: host_flag } => {
                        if host_flag {
                            let _ = socket.send(Message::Text(
                                r#"{"type":"leave_host"}"#.to_string().into(),
                            ));
                            let del_url = format!("{}/listentogether/{}", base, clean_code);
                            let mut req = agent.delete(&del_url);
                            if !host_secret.is_empty() {
                                req = req.set("Authorization", &format!("Bearer {}", host_secret));
                            }
                            let _ = req.call();
                        }
                        let _ = socket.close(None);
                        return;
                    }
                }
            }

            if last_ping.elapsed() >= Duration::from_secs(20) {
                last_ping = Instant::now();
                let _ = socket.send(Message::Text(r#"{"type":"ping"}"#.to_string().into()));
            }

            match socket.read() {
                Ok(Message::Text(txt)) => {
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(txt.as_str()) {
                        match v.get("type").and_then(|x| x.as_str()).unwrap_or("") {
                            "state" | "event" => {
                                if !is_host {
                                    if let Ok(room) = serde_json::from_value::<ListenRoomState>(v["room"].clone()) {
                                        let ev_name = v
                                            .get("event")
                                            .and_then(|x| x.as_str())
                                            .unwrap_or("state")
                                            .to_string();
                                        let _ = msg_tx.send(AsyncPlaybackMsg::ListenRoomEvent {
                                            event: ev_name,
                                            room,
                                        });
                                        ctx.request_repaint();
                                    }
                                }
                            }
                            "ended" => {
                                if !is_host {
                                    let _ = msg_tx.send(AsyncPlaybackMsg::ListenRoomEnded(
                                        "Host ended the room.".to_string(),
                                    ));
                                    ctx.request_repaint();
                                    return;
                                }
                            }
                            _ => {}
                        }
                    }
                }
                Ok(Message::Close(_)) => {
                    if !is_host {
                        let _ = msg_tx.send(AsyncPlaybackMsg::ListenRoomEnded(
                            "Room closed.".to_string(),
                        ));
                        ctx.request_repaint();
                    }
                    return;
                }
                Ok(Message::Ping(p)) => {
                    let _ = socket.send(Message::Pong(p));
                }
                Ok(_) => {}
                Err(tungstenite::Error::Io(ref e))
                    if e.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(_) => {
                    std::thread::sleep(Duration::from_millis(250));
                    if let Ok((new_sock, _)) = connect(&ws_url) {
                        set_stream_nonblocking(new_sock.get_ref(), true);
                        socket = new_sock;
                        if is_host {
                            if let Some(ref room) = latest_room {
                                let payload = serde_json::json!({
                                    "type": "event",
                                    "event": "state",
                                    "room": room,
                                });
                                let _ = socket.send(Message::Text(payload.to_string().into()));
                            }
                        }
                    } else {
                        std::thread::sleep(Duration::from_millis(500));
                    }
                }
            }

            std::thread::sleep(Duration::from_millis(8));
        }
    });

    ListenSocketHandle { tx: cmd_tx }
}
