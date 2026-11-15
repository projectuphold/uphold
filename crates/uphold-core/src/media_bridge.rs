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
