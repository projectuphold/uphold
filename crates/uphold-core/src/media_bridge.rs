use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::Mutex;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MediaCommand {
    Play,
    Pause,
    PlayPause,
    Next,
    Previous,
    Stop,
    SeekToMs(u64),
    PlayTrackId(String),
    PlayPlaylistId(String),
    PlaySearchQuery(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct AndroidMediaSnapshot {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub prev_lyric: String,
    pub active_lyric: String,
    pub next_lyric: String,
    pub cover_path: String,
    pub playing: bool,
    pub buffering: bool,
    pub duration_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AndroidBrowseItem {
    pub id: String,
    pub title: String,
    pub subtitle: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct AndroidBrowseCatalog {
    pub queue: Vec<AndroidBrowseItem>,
    pub library: Vec<AndroidBrowseItem>,
    pub playlists: Vec<AndroidBrowseItem>,
    pub lyrics: Vec<AndroidBrowseItem>,
}

static CMD_QUEUE: Mutex<VecDeque<MediaCommand>> = Mutex::new(VecDeque::new());
static META_CALLBACK: Mutex<Option<fn(&str, &str, bool)>> = Mutex::new(None);
static SNAPSHOT_CALLBACK: Mutex<Option<fn(&AndroidMediaSnapshot, i64)>> = Mutex::new(None);
static BROWSE_CALLBACK: Mutex<Option<fn(&str)>> = Mutex::new(None);
static LAST_META: Mutex<Option<(String, String, bool)>> = Mutex::new(None);
static LAST_SNAPSHOT: Mutex<Option<(AndroidMediaSnapshot, i64)>> = Mutex::new(None);
static LAST_BROWSE_JSON: Mutex<String> = Mutex::new(String::new());
static FILE_PICK_CALLBACK: Mutex<Option<fn()>> = Mutex::new(None);
static PICKED_FILE_QUEUE: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());
static CLIPBOARD_CALLBACK: Mutex<Option<fn() -> Option<String>>> = Mutex::new(None);

pub fn set_android_file_picker_callback(cb: fn()) {
    if let Ok(mut slot) = FILE_PICK_CALLBACK.lock() {
        *slot = Some(cb);
    }
}

pub fn request_android_file_pick() {
    if let Ok(slot) = FILE_PICK_CALLBACK.lock() {
        if let Some(cb) = *slot {
            cb();
        }
    }
}

pub fn push_picked_playlist_file(path: String) {
    if let Ok(mut q) = PICKED_FILE_QUEUE.lock() {
        q.push_back(path);
    }
}

pub fn pop_picked_playlist_file() -> Option<String> {
    if let Ok(mut q) = PICKED_FILE_QUEUE.lock() {
        q.pop_front()
    } else {
        None
    }
}

pub fn set_android_clipboard_callback(cb: fn() -> Option<String>) {
    if let Ok(mut slot) = CLIPBOARD_CALLBACK.lock() {
        *slot = Some(cb);
    }
}

pub fn read_android_clipboard() -> Option<String> {
    if let Ok(slot) = CLIPBOARD_CALLBACK.lock() {
        if let Some(cb) = *slot {
            return cb();
        }
    }
    None
}

pub fn push_media_command(cmd: MediaCommand) {
    if let Ok(mut q) = CMD_QUEUE.lock() {
        q.push_back(cmd);
    }
}

pub fn pop_media_command() -> Option<MediaCommand> {
    if let Ok(mut q) = CMD_QUEUE.lock() {
        q.pop_front()
    } else {
        None
    }
}

pub fn set_media_metadata_callback(cb: fn(&str, &str, bool)) {
    if let Ok(mut slot) = META_CALLBACK.lock() {
        *slot = Some(cb);
    }
}

pub fn set_android_snapshot_callback(cb: fn(&AndroidMediaSnapshot, i64)) {
    if let Ok(mut slot) = SNAPSHOT_CALLBACK.lock() {
        *slot = Some(cb);
    }
}

pub fn set_android_browse_callback(cb: fn(&str)) {
    if let Ok(mut slot) = BROWSE_CALLBACK.lock() {
        *slot = Some(cb);
    }
    if let Ok(json) = LAST_BROWSE_JSON.lock() {
        if !json.is_empty() {
            cb(&json);
        }
    }
}

pub fn notify_media_metadata(title: &str, artist: &str, playing: bool) {
    if let Ok(mut last) = LAST_META.lock() {
        let next = (title.to_string(), artist.to_string(), playing);
        if last.as_ref() == Some(&next) {
            return;
        }
        *last = Some(next);
    }
    if let Ok(mut snap_slot) = LAST_SNAPSHOT.lock() {
        if let Some((ref mut prev, pos)) = *snap_slot {
            if prev.title != title {
                prev.prev_lyric.clear();
                prev.active_lyric.clear();
                prev.next_lyric.clear();
                prev.cover_path.clear();
                prev.album.clear();
            }
            prev.title = title.to_string();
            prev.artist = artist.to_string();
            prev.playing = playing;
            let snap_clone = prev.clone();
            drop(snap_slot);
            if let Ok(cb_slot) = SNAPSHOT_CALLBACK.lock() {
                if let Some(cb) = *cb_slot {
                    cb(&snap_clone, pos);
                    return;
                }
            }
        }
    }
    if let Ok(slot) = META_CALLBACK.lock() {
        if let Some(cb) = *slot {
            cb(title, artist, playing);
        }
    }
}

pub fn notify_android_media_snapshot(snapshot: AndroidMediaSnapshot, position_ms: i64) {
    let should_emit = if let Ok(mut last) = LAST_SNAPSHOT.lock() {
        let changed = match last.as_ref() {
            Some((prev, prev_pos)) => {
                prev != &snapshot || (position_ms - *prev_pos).abs() >= 4000
            }
            None => true,
        };
        if changed {
            *last = Some((snapshot.clone(), position_ms));
        }
        changed
    } else {
        true
    };

    if !should_emit {
        return;
    }

    if let Ok(mut last_meta) = LAST_META.lock() {
        *last_meta = Some((snapshot.title.clone(), snapshot.artist.clone(), snapshot.playing));
    }

    if let Ok(slot) = SNAPSHOT_CALLBACK.lock() {
        if let Some(cb) = *slot {
            cb(&snapshot, position_ms);
            return;
        }
    }
    if let Ok(slot) = META_CALLBACK.lock() {
        if let Some(cb) = *slot {
            cb(&snapshot.title, &snapshot.artist, snapshot.playing);
        }
    }
}

pub fn notify_android_browse_catalog(catalog: &AndroidBrowseCatalog) {
    let Ok(json) = serde_json::to_string(catalog) else {
        return;
    };
    let changed = if let Ok(mut prev) = LAST_BROWSE_JSON.lock() {
        if *prev == json {
            false
        } else {
            *prev = json.clone();
            true
        }
    } else {
        true
    };
    if !changed {
        return;
    }
    if let Ok(slot) = BROWSE_CALLBACK.lock() {
        if let Some(cb) = *slot {
            cb(&json);
        }
    }
}
