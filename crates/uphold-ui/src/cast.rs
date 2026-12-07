use std::io::{Read, Seek, SeekFrom, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, UdpSocket};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CastProtocol {
    Dlna,
    Chromecast,
    AirPlay,
}

impl CastProtocol {
    pub fn label(self) -> &'static str {
        match self {
            Self::Dlna => "DLNA / UPnP",
            Self::Chromecast => "Chromecast",
            Self::AirPlay => "AirPlay",
        }
    }
}

#[derive(Debug, Clone)]
pub struct CastDevice {
    pub id: String,
    pub name: String,
    pub protocol: CastProtocol,
    pub host: String,
    pub port: u16,
    pub control_url: Option<String>,
}

pub struct CastManager {
    pub devices: Arc<Mutex<Vec<CastDevice>>>,
    pub scanning: Arc<AtomicBool>,
    pub active_device: Option<CastDevice>,
    pub status_msg: Option<String>,
    http_stop: Option<Arc<AtomicBool>>,
    served_file: Arc<Mutex<Option<PathBuf>>>,
    http_port: Option<u16>,
}

impl Default for CastManager {
    fn default() -> Self {
        Self {
            devices: Arc::new(Mutex::new(Vec::new())),
            scanning: Arc::new(AtomicBool::new(false)),
            active_device: None,
            status_msg: None,
            http_stop: None,
            served_file: Arc::new(Mutex::new(None)),
            http_port: None,
        }
    }
}

impl CastManager {
    pub fn start_scan(&mut self) {
        if self.scanning.swap(true, Ordering::SeqCst) {
            return;
        }
        self.status_msg = Some("Scanning local network for speakers...".to_string());
        let devices_arc = self.devices.clone();
        let scanning_arc = self.scanning.clone();
        std::thread::spawn(move || {
            let mut found = Vec::new();
            discover_ssdp(&mut found);
            discover_mdns(&mut found, "_googlecast._tcp.local", CastProtocol::Chromecast, 8009);
            discover_mdns(&mut found, "_airplay._tcp.local", CastProtocol::AirPlay, 7000);
            discover_mdns(&mut found, "_raop._tcp.local", CastProtocol::AirPlay, 7000);

            let mut dedup = Vec::new();
            for d in found {
                if !dedup.iter().any(|x: &CastDevice| x.host == d.host && x.protocol == d.protocol) {
                    dedup.push(d);
                }
            }
            if let Ok(mut guard) = devices_arc.lock() {
                *guard = dedup;
            }
            scanning_arc.store(false, Ordering::SeqCst);
        });
    }

    pub fn devices_snapshot(&self) -> Vec<CastDevice> {
        self.devices.lock().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn is_scanning(&self) -> bool {
        self.scanning.load(Ordering::Relaxed)
    }

    fn ensure_http_server(&mut self) -> Result<String, String> {
        let lan_ip = local_ipv4().ok_or_else(|| "Could not determine local LAN IP".to_string())?;
        if let Some(port) = self.http_port {
            return Ok(format!("http://{}:{}/stream", lan_ip, port));
        }
        let listener = TcpListener::bind("0.0.0.0:0").map_err(|e| format!("HTTP bind failed: {}", e))?;
        let port = listener.local_addr().map_err(|e| e.to_string())?.port();
        let _ = listener.set_nonblocking(true);
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = stop.clone();
        let file_arc = self.served_file.clone();

        std::thread::spawn(move || {
            while !stop_bg.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let f = file_arc.clone();
                        std::thread::spawn(move || {
                            let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                            let _ = stream.set_write_timeout(Some(Duration::from_secs(15)));
                            let mut req_buf = [0u8; 2048];
                            let n = stream.read(&mut req_buf).unwrap_or(0);
                            let req = String::from_utf8_lossy(&req_buf[..n]);
                            let path_opt = f.lock().ok().and_then(|g| g.clone());
                            let Some(path) = path_opt else {
                                let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
                                return;
                            };
                            let Ok(mut file) = std::fs::File::open(&path) else {
                                let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
                                return;
                            };
                            let total = file.metadata().map(|m| m.len()).unwrap_or(0);
                            let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
                            let mime = match ext.as_str() {
                                "mp3" => "audio/mpeg",
                                "flac" => "audio/flac",
                                "wav" => "audio/wav",
                                _ => "audio/mp4",
                            };
                            let mut start: u64 = 0;
                            let mut end: u64 = total.saturating_sub(1);
                            let mut is_range = false;
                            for line in req.lines() {
                                if let Some(rest) = line.strip_prefix("Range: bytes=").or_else(|| line.strip_prefix("range: bytes=")) {
                                    if let Some((a, b)) = rest.trim().split_once('-') {
                                        if let Ok(s) = a.parse::<u64>() {
                                            start = s.min(total.saturating_sub(1));
                                            if let Ok(e) = b.parse::<u64>() {
                                                end = e.min(total.saturating_sub(1));
                                            }
                                            is_range = true;
                                        }
                                    }
                                }
                            }
                            let len = if total == 0 { 0 } else { end.saturating_sub(start) + 1 };
                            let header = if is_range {
                                format!(
                                    "HTTP/1.1 206 Partial Content\r\nContent-Type: {}\r\nAccept-Ranges: bytes\r\nContent-Range: bytes {}-{}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                    mime, start, end, total, len
                                )
                            } else {
                                format!(
                                    "HTTP/1.1 200 OK\r\nContent-Type: {}\r\nAccept-Ranges: bytes\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                    mime, len
                                )
                            };
                            if stream.write_all(header.as_bytes()).is_err() {
                                return;
                            }
                            if req.starts_with("HEAD ") || len == 0 {
                                return;
                            }
                            let _ = file.seek(SeekFrom::Start(start));
                            let mut rem = len;
                            let mut buf = [0u8; 32 * 1024];
                            while rem > 0 {
                                let want = (rem as usize).min(buf.len());
                                match file.read(&mut buf[..want]) {
                                    Ok(0) | Err(_) => break,
                                    Ok(r) => {
                                        if stream.write_all(&buf[..r]).is_err() {
                                            break;
                                        }
                                        rem -= r as u64;
                                    }
                                }
                            }
                        });
                    }
                    Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(60));
                    }
                    Err(_) => break,
                }
            }
        });

        self.http_stop = Some(stop);
        self.http_port = Some(port);
        Ok(format!("http://{}:{}/stream", lan_ip, port))
    }

    pub fn cast_file(
        &mut self,
        device: CastDevice,
        file_path: Option<PathBuf>,
        title: &str,
        artist: &str,
    ) {
        let Some(path) = file_path else {
            self.status_msg = Some("Start playing a track first to cast to speakers.".to_string());
            return;
        };
        if let Ok(mut g) = self.served_file.lock() {
            *g = Some(path);
        }
        let stream_url = match self.ensure_http_server() {
            Ok(u) => u,
            Err(e) => {
                self.status_msg = Some(e);
                return;
            }
        };

        match device.protocol {
            CastProtocol::Dlna => {
                if let Some(ref ctrl) = device.control_url {
                    match send_dlna_play(ctrl, &stream_url, title, artist) {
                        Ok(()) => {
                            self.status_msg = Some(format!("Casting to {} (DLNA)", device.name));
                            self.active_device = Some(device);
                        }
                        Err(e) => {
                            self.status_msg = Some(format!("DLNA cast failed: {}", e));
                        }
                    }
                } else {
                    self.status_msg = Some(format!("{} does not expose DLNA AVTransport.", device.name));
                }
            }
            CastProtocol::Chromecast => {
                self.status_msg = Some(format!(
                    "Detected {} ({}). Stream ready at {} — use system Cast or DLNA speaker.",
                    device.name, device.host, stream_url
                ));
                self.active_device = Some(device);
            }
            CastProtocol::AirPlay => {
                self.status_msg = Some(format!(
                    "Detected {} ({}). Select it in your OS AirPlay output or cast via DLNA.",
                    device.name, device.host
                ));
                self.active_device = Some(device);
            }
        }
    }

    pub fn stop_casting(&mut self) {
        if let Some(dev) = self.active_device.take() {
            if dev.protocol == CastProtocol::Dlna {
                if let Some(ref ctrl) = dev.control_url {
                    let _ = send_dlna_stop(ctrl);
                }
            }
        }
        self.status_msg = Some("Stopped casting — playing on this device.".to_string());
    }
}

impl Drop for CastManager {
    fn drop(&mut self) {
        if let Some(ref stop) = self.http_stop {
            stop.store(true, Ordering::Relaxed);
        }
    }
}

fn local_ipv4() -> Option<Ipv4Addr> {
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("8.8.8.8:80").ok()?;
    match sock.local_addr().ok()?.ip() {
        IpAddr::V4(v4) => Some(v4),
        _ => None,
    }
}

fn discover_ssdp(out: &mut Vec<CastDevice>) {
    let Ok(sock) = UdpSocket::bind("0.0.0.0:0") else { return };
    let _ = sock.set_read_timeout(Some(Duration::from_millis(350)));
    let msg = concat!(
        "M-SEARCH * HTTP/1.1\r\n",
        "HOST: 239.255.255.250:1900\r\n",
        "MAN: \"ssdp:discover\"\r\n",
        "MX: 2\r\n",
        "ST: urn:schemas-upnp-org:device:MediaRenderer:1\r\n\r\n"
    );
    let _ = sock.send_to(msg.as_bytes(), "239.255.255.250:1900");
    let deadline = Instant::now() + Duration::from_millis(1200);
    let mut locations = Vec::new();
    let mut buf = [0u8; 2048];
    while Instant::now() < deadline {
        match sock.recv_from(&mut buf) {
            Ok((n, _addr)) => {
                let text = String::from_utf8_lossy(&buf[..n]);
                for line in text.lines() {
                    if let Some(loc) = line.strip_prefix("LOCATION:").or_else(|| line.strip_prefix("location:")).or_else(|| line.strip_prefix("Location:")) {
                        let url = loc.trim().to_string();
                        if !url.is_empty() && !locations.contains(&url) {
                            locations.push(url);
                        }
                    }
                }
            }
            Err(_) => break,
        }
    }

    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(2))
        .timeout_read(Duration::from_secs(2))
        .build();
    for loc in locations {
        if let Ok(resp) = agent.get(&loc).call() {
            if let Ok(xml) = resp.into_string() {
                let name = extract_xml_tag(&xml, "friendlyName").unwrap_or_else(|| "DLNA Speaker".to_string());
                let host = loc
                    .split("://")
                    .nth(1)
                    .and_then(|s| s.split('/').next())
                    .unwrap_or("lan")
                    .to_string();
                let base = loc
                    .split("://")
                    .nth(1)
                    .and_then(|s| s.split('/').next())
                    .map(|h| format!("http://{}", h))
                    .unwrap_or_default();
                let control_url = extract_avtransport_control(&xml).map(|u| {
                    if u.starts_with("http") {
                        u
                    } else if u.starts_with('/') {
                        format!("{}{}", base, u)
                    } else {
                        format!("{}/{}", base, u)
                    }
                });
                out.push(CastDevice {
                    id: loc.clone(),
                    name,
                    protocol: CastProtocol::Dlna,
                    host,
                    port: 1900,
                    control_url,
                });
            }
        }
    }
}

fn extract_xml_tag(xml: &str, tag: &str) -> Option<String> {
    let open = format!("<{}>", tag);
    let close = format!("</{}>", tag);
    let s = xml.find(&open)? + open.len();
    let e = xml[s..].find(&close)?;
    Some(xml[s..s + e].trim().to_string())
}

fn extract_avtransport_control(xml: &str) -> Option<String> {
    let idx = xml.find("AVTransport")?;
    let tail = &xml[idx..];
    extract_xml_tag(tail, "controlURL")
}

fn build_mdns_ptr_query(service: &str) -> Vec<u8> {
    let mut pkt = vec![
        0x00, 0x00, // ID
        0x00, 0x00, // Flags
        0x00, 0x01, // QDCOUNT = 1
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    ];
    for label in service.split('.') {
        pkt.push(label.len() as u8);
        pkt.extend_from_slice(label.as_bytes());
    }
    pkt.push(0x00);
    pkt.extend_from_slice(&[0x00, 0x0C, 0x00, 0x01]); // QTYPE=PTR, QCLASS=IN
    pkt
}

fn discover_mdns(out: &mut Vec<CastDevice>, service: &str, protocol: CastProtocol, default_port: u16) {
    let Ok(sock) = UdpSocket::bind("0.0.0.0:0") else { return };
    let _ = sock.set_read_timeout(Some(Duration::from_millis(300)));
    let query = build_mdns_ptr_query(service);
    let target: SocketAddr = "224.0.0.251:5353".parse().unwrap();
    let _ = sock.send_to(&query, target);
    let deadline = Instant::now() + Duration::from_millis(900);
    let mut buf = [0u8; 2048];
    while Instant::now() < deadline {
        match sock.recv_from(&mut buf) {
            Ok((n, src)) => {
                let host = src.ip().to_string();
                let name = parse_mdns_friendly_name(&buf[..n]).unwrap_or_else(|| {
                    format!("{} ({})", protocol.label(), host)
                });
                out.push(CastDevice {
                    id: format!("{:?}:{}", protocol, host),
                    name,
                    protocol,
                    host,
                    port: default_port,
                    control_url: None,
                });
            }
            Err(_) => break,
        }
    }
}

fn parse_mdns_friendly_name(pkt: &[u8]) -> Option<String> {
    let s = String::from_utf8_lossy(pkt);
    for key in ["fn=", "md="] {
        if let Some(idx) = s.find(key) {
            let tail = &s[idx + key.len()..];
            let name: String = tail
                .chars()
                .take_while(|c| !c.is_control() && *c != '\u{fffd}')
                .take(40)
                .collect();
            if !name.trim().is_empty() {
                return Some(name.trim().to_string());
            }
        }
    }
    None
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn send_dlna_play(control_url: &str, media_url: &str, title: &str, artist: &str) -> Result<(), String> {
    let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(5)).build();
    let set_uri_body = format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/" s:encodingStyle="http://schemas.xmlsoap.org/soap/encoding/">
  <s:Body>
    <u:SetAVTransportURI xmlns:u="urn:schemas-upnp-org:service:AVTransport:1">
      <InstanceID>0</InstanceID>
      <CurrentURI>{}</CurrentURI>
      <CurrentURIMetaData>&lt;DIDL-Lite xmlns="urn:schemas-upnp-org:metadata-1-0/DIDL-Lite/" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:upnp="urn:schemas-upnp-org:metadata-1-0/upnp/"&gt;&lt;item id="0" parentID="0" restricted="1"&gt;&lt;dc:title&gt;{}&lt;/dc:title&gt;&lt;dc:creator&gt;{}&lt;/dc:creator&gt;&lt;upnp:class&gt;object.item.audioItem.musicTrack&lt;/upnp:class&gt;&lt;/item&gt;&lt;/DIDL-Lite&gt;</CurrentURIMetaData>
    </u:SetAVTransportURI>
  </s:Body>
</s:Envelope>"#,
        xml_escape(media_url),
        xml_escape(title),
        xml_escape(artist)
    );
    agent
        .post(control_url)
        .set("Content-Type", "text/xml; charset=\"utf-8\"")
        .set("SOAPACTION", "\"urn:schemas-upnp-org:service:AVTransport:1#SetAVTransportURI\"")
        .send_string(&set_uri_body)
        .map_err(|e| e.to_string())?;

    let play_body = r#"<?xml version="1.0" encoding="utf-8"?>
<s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/" s:encodingStyle="http://schemas.xmlsoap.org/soap/encoding/">
  <s:Body>
    <u:Play xmlns:u="urn:schemas-upnp-org:service:AVTransport:1">
      <InstanceID>0</InstanceID>
      <Speed>1</Speed>
    </u:Play>
  </s:Body>
</s:Envelope>"#;
    agent
        .post(control_url)
        .set("Content-Type", "text/xml; charset=\"utf-8\"")
        .set("SOAPACTION", "\"urn:schemas-upnp-org:service:AVTransport:1#Play\"")
        .send_string(play_body)
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn send_dlna_stop(control_url: &str) -> Result<(), String> {
    let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(4)).build();
    let body = r#"<?xml version="1.0" encoding="utf-8"?>
<s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/" s:encodingStyle="http://schemas.xmlsoap.org/soap/encoding/">
  <s:Body>
    <u:Stop xmlns:u="urn:schemas-upnp-org:service:AVTransport:1">
      <InstanceID>0</InstanceID>
    </u:Stop>
  </s:Body>
</s:Envelope>"#;
    agent
        .post(control_url)
        .set("Content-Type", "text/xml; charset=\"utf-8\"")
        .set("SOAPACTION", "\"urn:schemas-upnp-org:service:AVTransport:1#Stop\"")
        .send_string(body)
        .map_err(|e| e.to_string())?;
    Ok(())
}
