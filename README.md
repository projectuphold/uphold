<p align="center">
  <img src="assets/banner.png" alt="UPHOLD — Your music. Your space." width="100%">
</p>

<p align="center">
  <a href="https://music.upld.top"><b>Website</b></a> ·
  <a href="https://music.upld.top/downloads"><b>Downloads</b></a> ·
  <a href="https://music.upld.top/terms"><b>Terms of Service</b></a> ·
  <a href="https://music.upld.top/privacy"><b>Privacy Policy</b></a>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Rust-Native-orange?style=for-the-badge&logo=rust&logoColor=white" alt="Rust">
  <img src="https://img.shields.io/badge/Windows-Setup%20EXE-0078D4?style=for-the-badge&logo=windows&logoColor=white" alt="Windows">
  <img src="https://img.shields.io/badge/Android-APK-3DDC84?style=for-the-badge&logo=android&logoColor=white" alt="Android">
  <img src="https://img.shields.io/badge/Linux-AppImage%20(CI)-FCC624?style=for-the-badge&logo=linux&logoColor=black" alt="Linux">
  <img src="https://img.shields.io/badge/macOS-DMG%20(CI)-000000?style=for-the-badge&logo=apple&logoColor=white" alt="macOS">
</p>

---

> [!TIP]
> **UPHOLD is free, time isn't. If you wish to support this project, please donate here: https://ko-fi.com/4pixels**

## ⚡ Installation

No manual setup or terminal commands required — just run **`uphold-setup.exe`** and pick your install folder and theme:

1. Installs **`uphold.exe`** and **`uninstall.exe`**
2. Automatically downloads and sets up **`yt-dlp`**, **`ffmpeg`**, **`ffprobe`**, and **`deno`**
3. Creates your shortcuts and registers UPHOLD in **Windows Settings → Installed apps**

---

## ✨ Features

| | Feature | Description |
| :---: | :--- | :--- |
| ⚡ | **Native Rust Core** | Built with `eframe`/`egui`, `rodio`, `symphonia`, and bundled SQLite — no Electron or WebView, `<100 MB` RAM usage overall |
| 🎧 | **Local & Streaming Playback** | Plays `.mp3`, `.flac`, `.wav`, `.ogg`, and `.m4a` locally, with chunked streaming and a pure-Rust HTTP fallback |
| 🎤 | **Synced Karaoke Lyrics** | Real-time LRC lyrics with active-line glow and click-to-seek |
| 🔁 | **Playlist Transfer & Preload** | Import from Spotify, Apple Music, YouTube Music, `.csv`, `.m3u`, `.m3u8`, and `.json`, export portable files, and preload playlists offline |
| 🎨 | **9 Themes** | Apple, Graphite, Liquid Glass, Aurora, Pure AMOLED, Synthwave, Pixel Cyber (`PixelifySans`), Monochrome, and Custom |
| 📱 | **Desktop, Mobile & Web** | Shared Rust core across Desktop and Android |

---

<details>
<summary><b>📁 Repository Structure</b></summary>

```text
uphold-repo/
├── .github/workflows/build.yml   # Automated Windows (.exe), Linux (.AppImage), and macOS (.dmg) builds
├── .cargo/config.toml            # Static unwind + CRT config for Windows
├── app/                          # Desktop, Setup Wizard, Uninstaller & Android NativeActivity
├── assets/                       # Banner, logos, Windows .ico, and cover assets
├── crates/                       # Core, Audio, SQLite DB, yt-dlp/InnerTube, Transfer, Metadata, UI
├── website/                      # music.upld.top landing page, Terms, Privacy & Downloads
└── package_android_apk.ps1       # Android APK packaging script
```

</details>

<details>
<summary><b>🛠️ Building from Source</b></summary>

```bash
git clone https://github.com/<your-username>/uphold.git
cd uphold
```

**Windows:**
```powershell
cargo build --release --bin uphold --bin uphold-uninstall
cargo build --release --bin uphold-setup
```

**Linux (`.AppImage` via GitHub Actions or native Linux):**
```bash
cargo build --release --bin uphold
```

**macOS (`.dmg` via GitHub Actions or macOS with Xcode CLI tools):**
```bash
cargo build --release --bin uphold
```

**Android (`.apk`):**
```powershell
.\package_android_apk.ps1
```

</details>

---

## 🔗 Links

- 🌐 Website: [`music.upld.top`](https://music.upld.top)
- ⬇️ Downloads: [`music.upld.top/downloads`](https://music.upld.top/downloads)
- 📜 Terms of Service: [`music.upld.top/terms`](https://music.upld.top/terms)
- 🔒 Privacy Policy: [`music.upld.top/privacy`](https://music.upld.top/privacy)
- 🐙 GitHub: [`projectuphold/uphold`](https://github.com/projectuphold/uphold)
