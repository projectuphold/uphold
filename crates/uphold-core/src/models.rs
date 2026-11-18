use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Track {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub duration: f64,
    pub artwork_url: Option<String>,
    pub stream_url: Option<String>,
    pub local_path: Option<String>,
    pub is_local: bool,
    pub liked: bool,
    pub play_count: u64,
    pub source: String,
}

impl Track {
    pub fn new(id: impl Into<String>, title: impl Into<String>, artist: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            artist: artist.into(),
            album: None,
            duration: 0.0,
            artwork_url: None,
            stream_url: None,
            local_path: None,
            is_local: false,
            liked: false,
            play_count: 0,
            source: "ytdlp".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Album {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub year: Option<u32>,
    pub artwork_url: Option<String>,
    pub track_count: usize,
    pub tracks: Vec<Track>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Artist {
    pub id: String,
    pub name: String,
    pub image_url: Option<String>,
    pub bio: Option<String>,
    pub top_tracks: Vec<Track>,
    pub albums: Vec<Album>,
    pub is_followed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Playlist {
    pub id: String,
    pub title: String,
    pub description: Option<String>,
    pub artwork_url: Option<String>,
    pub tracks: Vec<Track>,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub favorited: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LyricWord {
    pub time_sec: f64,
    #[serde(default)]
    pub end_sec: Option<f64>,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LyricLine {
    pub time_sec: f64,
    pub text: String,
    #[serde(default)]
    pub words: Vec<LyricWord>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct LyricsData {
    pub found: bool,
    pub synced: bool,
    pub lines: Vec<LyricLine>,
    pub plain_lyrics: String,
    pub source: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum ThemeMode {
    #[default]
    Graphite,
    Liquid,
    Apple,
    Aurora,
    Amoled,
    Synthwave,
    Pixel,
    Monochrome,
    Custom,
}

impl ThemeMode {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Graphite => "Graphite",
            Self::Liquid => "Liquid",
            Self::Apple => "Apple",
            Self::Aurora => "Aurora",
            Self::Amoled => "AMOLED",
            Self::Synthwave => "Synthwave",
            Self::Pixel => "Pixel",
            Self::Monochrome => "Monochrome",
            Self::Custom => "Custom",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum AudioQuality {
    Standard,
    High,
    #[default]
    Lossless,
    Master,
}
