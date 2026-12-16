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
    #[serde(default)]
    pub monthly_listeners: Option<u64>,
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
    #[serde(default)]
    pub romaji: Option<String>,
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
    Daylight,
    Ivory,
    Blossom,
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
            Self::Daylight => "Daylight",
            Self::Ivory => "Ivory",
            Self::Blossom => "Blossom",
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

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum PlayerAppearance {
    #[default]
    Classic,
    CornerArc,
    Poster,
    Vinyl,
    Minimal,
    Waveform,
    AuroraStage,
    Custom,
}

impl PlayerAppearance {
    pub const ALL: [Self; 8] = [
        Self::Classic,
        Self::CornerArc,
        Self::Poster,
        Self::Vinyl,
        Self::Minimal,
        Self::Waveform,
        Self::AuroraStage,
        Self::Custom,
    ];

    pub fn label(&self) -> &'static str {
        match self {
            Self::Classic => "Classic Stage",
            Self::CornerArc => "Corner Orbit",
            Self::Poster => "Editorial Poster",
            Self::Vinyl => "Studio Vinyl",
            Self::Minimal => "Zen Minimal",
            Self::Waveform => "Hi-Fi Studio",
            Self::AuroraStage => "Aurora Stage",
            Self::Custom => "Custom",
        }
    }

    pub fn subtitle(&self) -> &'static str {
        match self {
            Self::Classic => "Balanced artwork & synced lyrics",
            Self::CornerArc => "Quarter-circle cover, radial EQ & pill bar",
            Self::Poster => "Full-bleed artwork canvas & glass deck",
            Self::Vinyl => "Spinning turntable with reactive grooves",
            Self::Minimal => "Calm high-contrast typography focus",
            Self::Waveform => "Live spectrum deck & studio readout",
            Self::AuroraStage => "Reactive dual-ring stage with centered lyrics",
            Self::Custom => "Build your own player layout & style",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum CustomPlayerLayout {
    #[default]
    Classic,
    CornerArc,
    Poster,
    Vinyl,
    Minimal,
}

impl CustomPlayerLayout {
    pub const ALL: [Self; 5] = [Self::Classic, Self::CornerArc, Self::Poster, Self::Vinyl, Self::Minimal];
    pub fn label(&self) -> &'static str {
        match self {
            Self::Classic => "Classic",
            Self::CornerArc => "Corner Arc",
            Self::Poster => "Poster",
            Self::Vinyl => "Vinyl",
            Self::Minimal => "Minimal",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum CustomCoverShape {
    #[default]
    Rounded,
    Square,
    Circle,
    CornerArc,
}

impl CustomCoverShape {
    pub const ALL: [Self; 4] = [Self::Rounded, Self::Square, Self::Circle, Self::CornerArc];
    pub fn label(&self) -> &'static str {
        match self {
            Self::Rounded => "Rounded",
            Self::Square => "Sharp",
            Self::Circle => "Circle",
            Self::CornerArc => "Corner Arc",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum CustomPlayerBg {
    #[default]
    AmbientGlow,
    CoverWash,
    DeepSolid,
    AccentGradient,
}

impl CustomPlayerBg {
    pub const ALL: [Self; 4] = [Self::AmbientGlow, Self::CoverWash, Self::DeepSolid, Self::AccentGradient];
    pub fn label(&self) -> &'static str {
        match self {
            Self::AmbientGlow => "Ambient Glow",
            Self::CoverWash => "Cover Wash",
            Self::DeepSolid => "Deep Solid",
            Self::AccentGradient => "Gradient",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum CustomEqStyle {
    #[default]
    Radial,
    Bars,
    Halo,
    None,
}

impl CustomEqStyle {
    pub const ALL: [Self; 4] = [Self::Radial, Self::Bars, Self::Halo, Self::None];
    pub fn label(&self) -> &'static str {
        match self {
            Self::Radial => "Radial EQ",
            Self::Bars => "Spectrum Bars",
            Self::Halo => "Cover Halo",
            Self::None => "Off",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum CustomBarStyle {
    #[default]
    FloatingPill,
    Docked,
    Minimal,
}

impl CustomBarStyle {
    pub const ALL: [Self; 3] = [Self::FloatingPill, Self::Docked, Self::Minimal];
    pub fn label(&self) -> &'static str {
        match self {
            Self::FloatingPill => "Floating Pill",
            Self::Docked => "Docked Bar",
            Self::Minimal => "Minimal",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum LyricAnimPreset {
    #[default]
    Smooth,
    Bounce,
    Typewriter,
    Wave,
    Spotlight,
    LightUp,
}

impl LyricAnimPreset {
    pub const ALL: &'static [LyricAnimPreset] = &[
        LyricAnimPreset::Smooth,
        LyricAnimPreset::Bounce,
        LyricAnimPreset::Typewriter,
        LyricAnimPreset::Wave,
        LyricAnimPreset::Spotlight,
        LyricAnimPreset::LightUp,
    ];

    pub fn label(&self) -> &'static str {
        match self {
            Self::Smooth => "Smooth",
            Self::Bounce => "Bounce",
            Self::Typewriter => "Typewriter",
            Self::Wave => "Wave",
            Self::Spotlight => "Spotlight",
            Self::LightUp => "Light Up",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum LyricsProvider {
    #[default]
    Auto,
    LrcRed,
    Lrclib,
    BetterLyrics,
    BiniLyrics,
    LyricsOvh,
}

impl LyricsProvider {
    pub const ALL: &'static [LyricsProvider] = &[
        Self::Auto,
        Self::LrcRed,
        Self::Lrclib,
        Self::BetterLyrics,
        Self::BiniLyrics,
        Self::LyricsOvh,
    ];

    pub fn label(&self) -> &'static str {
        match self {
            Self::Auto => "Auto (Best Match)",
            Self::LrcRed => "lrc.red",
            Self::Lrclib => "LRCLIB",
            Self::BetterLyrics => "BetterLyrics",
            Self::BiniLyrics => "BiniLyrics",
            Self::LyricsOvh => "lyrics.ovh",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum AudioSourceProvider {
    #[default]
    Auto,
    YouTubeMusic,
    LosslessHifi,
    LocalOnly,
}

impl AudioSourceProvider {
    pub const ALL: &'static [AudioSourceProvider] = &[
        Self::Auto,
        Self::YouTubeMusic,
        Self::LosslessHifi,
        Self::LocalOnly,
    ];

    pub fn label(&self) -> &'static str {
        match self {
            Self::Auto => "Auto (Best Match)",
            Self::YouTubeMusic => "YouTube Music",
            Self::LosslessHifi => "Lossless Hi-Fi API",
            Self::LocalOnly => "Local Files Only",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum MetadataSourceProvider {
    #[default]
    Auto,
    Itunes,
    Deezer,
    MusicBrainz,
    YouTubeMusic,
}

impl MetadataSourceProvider {
    pub const ALL: &'static [MetadataSourceProvider] = &[
        Self::Auto,
        Self::Itunes,
        Self::Deezer,
        Self::MusicBrainz,
        Self::YouTubeMusic,
    ];

    pub fn label(&self) -> &'static str {
        match self {
            Self::Auto => "Auto (Fallback Chain)",
            Self::Itunes => "iTunes / Apple Music",
            Self::Deezer => "Deezer",
            Self::MusicBrainz => "MusicBrainz / Cover Art Archive",
            Self::YouTubeMusic => "YouTube Music",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum ReverbPreset {
    #[default]
    Off,
    SmallRoom,
    Studio,
    BigEmptyRoom,
    ConcertHall,
    Cathedral,
}

impl ReverbPreset {
    pub const ALL: [Self; 6] = [
        Self::Off,
        Self::SmallRoom,
        Self::Studio,
        Self::BigEmptyRoom,
        Self::ConcertHall,
        Self::Cathedral,
    ];

    pub fn label(&self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::SmallRoom => "Small Room",
            Self::Studio => "Studio Booth",
            Self::BigEmptyRoom => "Big Empty Room",
            Self::ConcertHall => "Concert Hall",
            Self::Cathedral => "Cathedral",
        }
    }

    pub fn subtitle(&self) -> &'static str {
        match self {
            Self::Off => "Direct dry signal with no room reflections",
            Self::SmallRoom => "Tight, warm early reflections like a cozy bedroom",
            Self::Studio => "Controlled acoustic panels with crisp clarity",
            Self::BigEmptyRoom => "Wide metallic slapback and hollow open space",
            Self::ConcertHall => "Rich stereo bloom with lush auditorium tail",
            Self::Cathedral => "Massive soaring decay with deep ambient wash",
        }
    }

    pub fn room_size(&self) -> f32 {
        match self {
            Self::Off => 0.0,
            Self::SmallRoom => 0.30,
            Self::Studio => 0.42,
            Self::BigEmptyRoom => 0.68,
            Self::ConcertHall => 0.84,
            Self::Cathedral => 1.0,
        }
    }

    pub fn feedback(&self) -> f32 {
        match self {
            Self::Off => 0.0,
            Self::SmallRoom => 0.46,
            Self::Studio => 0.54,
            Self::BigEmptyRoom => 0.72,
            Self::ConcertHall => 0.79,
            Self::Cathedral => 0.88,
        }
    }

    pub fn damping(&self) -> f32 {
        match self {
            Self::Off => 0.0,
            Self::SmallRoom => 0.48,
            Self::Studio => 0.55,
            Self::BigEmptyRoom => 0.16,
            Self::ConcertHall => 0.34,
            Self::Cathedral => 0.24,
        }
    }

    pub fn default_mix(&self) -> f32 {
        match self {
            Self::Off => 0.0,
            Self::SmallRoom => 0.24,
            Self::Studio => 0.20,
            Self::BigEmptyRoom => 0.38,
            Self::ConcertHall => 0.42,
            Self::Cathedral => 0.52,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum CustomBgStyle {
    #[default]
    Solid,
    Aurora,
    RadialMesh,
    Liquid,
}

impl CustomBgStyle {
    pub const ALL: [Self; 4] = [Self::Solid, Self::Aurora, Self::RadialMesh, Self::Liquid];

    pub fn label(&self) -> &'static str {
        match self {
            Self::Solid => "Clean Solid",
            Self::Aurora => "Aurora Waves",
            Self::RadialMesh => "Radial Mesh",
            Self::Liquid => "Liquid Glow",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CustomPlayerStyle {
    #[serde(default)]
    pub layout: CustomPlayerLayout,
    #[serde(default)]
    pub cover_shape: CustomCoverShape,
    #[serde(default)]
    pub background: CustomPlayerBg,
    #[serde(default)]
    pub equalizer: CustomEqStyle,
    #[serde(default)]
    pub bar_style: CustomBarStyle,
    #[serde(default = "default_blur_strength")]
    pub lyric_blur_strength: f32,
    #[serde(default = "default_cover_scale")]
    pub cover_scale: f32,
    #[serde(default)]
    pub center_lyrics: bool,
    #[serde(default = "default_cover_pos")]
    pub cover_pos: [f32; 2],
    #[serde(default = "default_lyrics_pos")]
    pub lyrics_pos: [f32; 2],
    #[serde(default = "default_lyrics_width")]
    pub lyrics_width: f32,
    #[serde(default = "default_cover_scale")]
    pub lyrics_scale: f32,
    #[serde(default = "default_bar_y")]
    pub bar_y: f32,
    #[serde(default = "default_true_flag")]
    pub bar_show_title: bool,
    #[serde(default = "default_true_flag")]
    pub show_cover: bool,
    #[serde(default = "default_true_flag")]
    pub show_lyrics: bool,
    #[serde(default = "default_true_flag")]
    pub show_eq: bool,
    #[serde(default = "default_true_flag")]
    pub show_title: bool,
    #[serde(default = "default_title_pos")]
    pub title_pos: [f32; 2],
    #[serde(default = "default_cover_scale")]
    pub title_scale: f32,
    #[serde(default = "default_true_flag")]
    pub center_title: bool,
    #[serde(default)]
    pub lyric_anim: LyricAnimPreset,
}

fn default_title_pos() -> [f32; 2] {
    [0.50, 0.56]
}

fn default_blur_strength() -> f32 {
    0.72
}

fn default_cover_scale() -> f32 {
    1.0
}

fn default_cover_pos() -> [f32; 2] {
    [0.24, 0.44]
}

fn default_lyrics_pos() -> [f32; 2] {
    [0.68, 0.44]
}

fn default_lyrics_width() -> f32 {
    0.46
}

fn default_bar_y() -> f32 {
    0.90
}

fn default_true_flag() -> bool {
    true
}

impl Default for CustomPlayerStyle {
    fn default() -> Self {
        Self {
            layout: CustomPlayerLayout::Classic,
            cover_shape: CustomCoverShape::Rounded,
            background: CustomPlayerBg::AmbientGlow,
            equalizer: CustomEqStyle::Halo,
            bar_style: CustomBarStyle::FloatingPill,
            lyric_blur_strength: default_blur_strength(),
            cover_scale: 1.0,
            center_lyrics: false,
            cover_pos: default_cover_pos(),
            lyrics_pos: default_lyrics_pos(),
            lyrics_width: default_lyrics_width(),
            lyrics_scale: 1.0,
            bar_y: default_bar_y(),
            bar_show_title: true,
            show_cover: true,
            show_lyrics: true,
            show_eq: true,
            show_title: true,
            title_pos: default_title_pos(),
            title_scale: 1.0,
            center_title: true,
            lyric_anim: LyricAnimPreset::Smooth,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum LyricColorMode {
    #[default]
    Default,
    ArtworkColor,
    ArtworkGradient,
}

impl LyricColorMode {
    pub const ALL: &'static [LyricColorMode] = &[
        LyricColorMode::Default,
        LyricColorMode::ArtworkColor,
        LyricColorMode::ArtworkGradient,
    ];

    pub fn label(&self) -> &'static str {
        match self {
            Self::Default => "Default",
            Self::ArtworkColor => "Artwork Color",
            Self::ArtworkGradient => "Artwork Gradient",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SavedCustomPlayer {
    pub name: String,
    pub style: CustomPlayerStyle,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SavedCustomTheme {
    pub name: String,
    pub primary: String,
    pub secondary: String,
    pub background: String,
    pub text: String,
    #[serde(default)]
    pub surface: String,
    #[serde(default)]
    pub accent_2: String,
    #[serde(default)]
    pub rounding: f32,
    #[serde(default)]
    pub glass_opacity: f32,
    #[serde(default)]
    pub bg_style: CustomBgStyle,
}
