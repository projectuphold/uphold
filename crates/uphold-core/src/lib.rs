pub mod config;
pub mod content_filter;
pub mod error;
pub mod logging;
pub mod media_bridge;
pub mod models;
pub mod romanize;
pub mod text_shape;

pub use config::AppConfig;
pub use error::{Result, UpholdError};
pub use models::*;

pub fn primary_artist_name(artist: &str) -> &str {
    let s = artist.trim();
    if s.is_empty() {
        return s;
    }
    let lower = s.to_ascii_lowercase();
    const KNOWN_COMMA_ARTISTS: &[&str] = &[
        "tyler, the creator",
        "black country, new road",
        "earth, wind & fire",
        "earth, wind and fire",
        "crosby, stills, nash & young",
        "crosby, stills & nash",
        "blood, sweat & tears",
        "emerson, lake & palmer",
        "peter, paul and mary",
        "simon, garfunkel",
    ];
    for known in KNOWN_COMMA_ARTISTS {
        if lower.starts_with(known) {
            let len = known.len();
            let rest = &s[len..];
            if rest.is_empty() || rest.starts_with(',') || rest.starts_with(" &") || rest.starts_with(" feat") || rest.starts_with(" ft.") {
                return s[..len].trim();
            }
        }
    }
    if let Some(comma_idx) = s.find(',') {
        let after = s[comma_idx + 1..].trim_start();
        if after.to_ascii_lowercase().starts_with("the ") {
            let offset = s.len() - after.len();
            if let Some(next_comma) = after.find(',') {
                return s[..offset + next_comma].trim();
            }
            return s;
        }
        return s[..comma_idx].trim();
    }
    s
}

#[cfg(test)]
mod artist_name_tests {
    use super::primary_artist_name;

    #[test]
    fn preserves_comma_in_artist_names() {
        assert_eq!(primary_artist_name("Tyler, The Creator"), "Tyler, The Creator");
        assert_eq!(primary_artist_name("Tyler, The Creator, Frank Ocean"), "Tyler, The Creator");
        assert_eq!(primary_artist_name("Earth, Wind & Fire"), "Earth, Wind & Fire");
        assert_eq!(primary_artist_name("Drake, Future"), "Drake");
    }
}
