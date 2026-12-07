pub mod detail;
pub mod explore;
pub mod home;
pub mod icons;
pub mod library;
pub mod now_playing;
pub mod search;
pub mod settings;
pub mod sheets;
pub mod shell;
pub mod tokens;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MobileTab {
    Listen,
    Explore,
    Search,
    Library,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibrarySection {
    Collections,
    Songs,
    Playlists,
    Artists,
    Albums,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MobileSettingsPage {
    Root,
    Appearance,
    NowPlaying,
    Lyrics,
    Playback,
    AudioAmbience,
    Content,
    LanguageProfile,
    Storage,
    Performance,
    Updates,
    Privacy,
    Account,
}
