use std::collections::VecDeque;
use std::sync::Mutex;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaCommand {
    PlayPause,
    Next,
    Previous,
}

static CMD_QUEUE: Mutex<VecDeque<MediaCommand>> = Mutex::new(VecDeque::new());
static META_CALLBACK: Mutex<Option<fn(&str, &str, bool)>> = Mutex::new(None);
static LAST_META: Mutex<Option<(String, String, bool)>> = Mutex::new(None);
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

pub fn notify_media_metadata(title: &str, artist: &str, playing: bool) {
    if let Ok(mut last) = LAST_META.lock() {
        let next = (title.to_string(), artist.to_string(), playing);
        if last.as_ref() == Some(&next) {
            return;
        }
        *last = Some(next);
    }
    if let Ok(slot) = META_CALLBACK.lock() {
        if let Some(cb) = *slot {
            cb(title, artist, playing);
        }
    }
}
