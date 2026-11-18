use crate::models::{LyricLine, LyricWord, LyricsData, Track};
use std::borrow::Cow;
use std::sync::atomic::{AtomicBool, Ordering};

static CENSOR_ENABLED: AtomicBool = AtomicBool::new(true);

pub fn set_censor_enabled(enabled: bool) {
    CENSOR_ENABLED.store(enabled, Ordering::Relaxed);
}

pub fn is_censor_enabled() -> bool {
    CENSOR_ENABLED.load(Ordering::Relaxed)
}

pub fn maybe_censor(input: &str) -> Cow<'_, str> {
    if !is_censor_enabled() || !contains_profanity(input) {
        Cow::Borrowed(input)
    } else {
        Cow::Owned(censor_text(input))
    }
}

pub fn maybe_censor_lyrics(lyrics: &LyricsData) -> Cow<'_, LyricsData> {
    if !is_censor_enabled() || !is_explicit_lyrics(lyrics) {
        Cow::Borrowed(lyrics)
    } else {
        Cow::Owned(censor_lyrics_data(lyrics))
    }
}

pub fn censor_text(input: &str) -> String {
    if input.is_empty() {
        return String::new();
    }
    let mut out = String::with_capacity(input.len());
    let mut word = String::new();

    for ch in input.chars() {
        if ch.is_alphabetic() {
            word.push(ch);
        } else {
            if !word.is_empty() {
                push_censored_word(&word, &mut out);
                word.clear();
            }
            out.push(ch);
        }
    }
    if !word.is_empty() {
        push_censored_word(&word, &mut out);
    }
    out
}

pub fn contains_profanity(input: &str) -> bool {
    if input.is_empty() {
        return false;
    }
    let mut word = String::new();
    for ch in input.chars() {
        if ch.is_alphabetic() {
            word.push(ch);
        } else if !word.is_empty() {
            if is_word_profane(&word) {
                return true;
            }
            word.clear();
        }
    }
    !word.is_empty() && is_word_profane(&word)
}

pub fn is_explicit_text(input: &str) -> bool {
    if contains_profanity(input) {
        return true;
    }
    let lower = input.to_lowercase();
    lower.contains("(explicit)")
        || lower.contains("[explicit]")
        || lower.contains("explicit version")
        || lower.contains("explicit edit")
        || input.contains('🅴')
}

pub fn is_explicit_track(track: &Track) -> bool {
    is_explicit_text(&track.title)
        || track.album.as_deref().map(is_explicit_text).unwrap_or(false)
        || contains_profanity(&track.artist)
}

pub fn is_explicit_lyrics(lyrics: &LyricsData) -> bool {
    lyrics.lines.iter().any(|l| contains_profanity(&l.text))
        || contains_profanity(&lyrics.plain_lyrics)
}

pub fn censor_lyric_line(line: &LyricLine) -> LyricLine {
    LyricLine {
        time_sec: line.time_sec,
        text: censor_text(&line.text),
        words: line
            .words
            .iter()
            .map(|w| LyricWord {
                time_sec: w.time_sec,
                end_sec: w.end_sec,
                text: censor_text(&w.text),
            })
            .collect(),
    }
}

pub fn censor_lyrics_data(lyrics: &LyricsData) -> LyricsData {
    LyricsData {
        found: lyrics.found,
        synced: lyrics.synced,
        source: lyrics.source.clone(),
        plain_lyrics: censor_text(&lyrics.plain_lyrics),
        lines: lyrics.lines.iter().map(censor_lyric_line).collect(),
    }
}

fn is_word_profane(word: &str) -> bool {
    let mut masked = String::with_capacity(word.len());
    push_censored_word(word, &mut masked);
    masked != word
}

fn push_censored_word(word: &str, out: &mut String) {
    let orig: Vec<char> = word.chars().collect();
    let n = orig.len();
    if n < 3 {
        out.push_str(word);
        return;
    }

    let lower_chars: Vec<char> = orig.iter().map(|c| c.to_ascii_lowercase()).collect();
    let lower: String = lower_chars.iter().collect();
    let mut mask = vec![false; n];

    apply_substring_masks(&lower, &mut mask);
    apply_exact_word_mask(&lower, &mut mask);

    for (ch, m) in orig.into_iter().zip(mask) {
        out.push(if m { '*' } else { ch });
    }
}

fn mask_all_occurrences(lower: &str, needle: &str, rel_offsets: &[usize], mask: &mut [bool]) {
    if !lower.is_ascii() {
        return;
    }
    let mut search_from = 0usize;
    while let Some(pos) = lower[search_from..].find(needle) {
        let base = search_from + pos;
        for &off in rel_offsets {
            if base + off < mask.len() {
                mask[base + off] = true;
            }
        }
        search_from = base + needle.len();
    }
}

fn apply_substring_masks(lower: &str, mask: &mut [bool]) {
    if !lower.is_ascii() {
        return;
    }

    mask_all_occurrences(lower, "fuck", &[1], mask);

    if !matches!(lower, "shiitake" | "shiitakes" | "mishit" | "mishits") {
        mask_all_occurrences(lower, "shit", &[2], mask);
    }

    mask_all_occurrences(lower, "bitch", &[1], mask);

    if !matches!(
        lower,
        "snigger" | "sniggered" | "sniggering" | "sniggers" | "niggard" | "niggardly"
    ) {
        if let Some(pos) = lower.find("nigg") {
            let end = (mask.len().saturating_sub(1)).max(pos + 3);
            for slot in mask.iter_mut().take(end).skip(pos + 1) {
                *slot = true;
            }
        }
    }

    mask_all_occurrences(lower, "faggot", &[1, 2, 3, 4], mask);
}

fn apply_exact_word_mask(lower: &str, mask: &mut [bool]) {
    let offsets: &[usize] = match lower {
        "fuk" | "fuks" | "fukd" | "fukin" | "fuking" => &[1],
        "fck" | "fcks" | "fcking" => &[1],
        "cunt" | "cunts" | "cunty" => &[1],
        "ass" | "asses" => &[1, 2],
        "asshole" | "assholes" | "asswipe" | "asswipes" => &[1, 2],
        "dumbass" | "dumbasses" => &[5, 6],
        "jackass" | "jackasses" | "punkass" | "headass" | "deadass" => &[5, 6],
        "badass" | "badasses" | "fatass" => &[4, 5],
        "smartass" | "bitchass" => &[6, 7],
        "dick" | "dicks" | "dickhead" | "dickheads" | "dickwad" => &[1],
        "cock" | "cocks" | "cocksucker" | "cocksuckers" | "cocksucking" => &[1],
        "pussy" | "pussies" | "puss" => &[1],
        "whore" | "whores" | "whoring" => &[2],
        "slut" | "sluts" | "slutty" => &[2],
        "hoe" | "hoes" => &[1],
        "bastard" | "bastards" => &[1],
        "piss" | "pissed" | "pissing" | "pisser" => &[1],
        "cum" | "cums" | "cumming" | "cumshot" | "cumshots" => &[1],
        "twat" | "twats" => &[2],
        "prick" | "pricks" => &[2],
        "wank" | "wanker" | "wankers" | "wanking" => &[1],
        "bollocks" => &[1],
        "tits" | "titties" | "titty" => &[1],
        "goddamn" | "goddamnit" | "goddammit" => &[4],
        "dammit" | "damnit" => &[1],
        "fag" | "fags" => &[1],
        "retard" | "retards" => &[1, 2, 3, 4],
        "retarded" | "retarted" => &[1, 2, 3, 4, 5, 6],
        "kike" | "kikes" => &[1, 2],
        "spic" | "spics" => &[1, 2],
        "chink" | "chinks" => &[1, 2, 3],
        "gook" | "gooks" => &[1, 2],
        "coon" | "coons" => &[1, 2],
        "dyke" | "dykes" => &[1, 2],
        "tranny" => &[1, 2, 3, 4],
        "trannies" => &[1, 2, 3, 4, 5, 6],
        "wetback" | "wetbacks" => &[1, 2, 3, 4, 5],
        "beaner" | "beaners" => &[1, 2, 3, 4],
        "raghead" | "ragheads" => &[1, 2, 3, 4, 5],
        "towelhead" | "towelheads" => &[1, 2, 3, 4, 5, 6, 7],
        _ => &[],
    };

    for &off in offsets {
        if off < mask.len() {
            mask[off] = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn censors_profanity_preserving_exact_char_count() {
        let sample = "Mary is the girl that I wanna fuck, no bullshit, Fuckin' BITCH!";
        let censored = censor_text(sample);
        assert_eq!(
            censored,
            "Mary is the girl that I wanna f*ck, no bullsh*t, F*ckin' B*TCH!"
        );
        assert_eq!(sample.chars().count(), censored.chars().count());
    }

    #[test]
    fn censors_slurs_and_compounds() {
        assert_eq!(censor_text("motherfucker"), "motherf*cker");
        assert_eq!(censor_text("asshole"), "a**hole");
        assert_eq!(censor_text("shit"), "sh*t");
        assert_eq!(censor_text("faggot"), "f****t");
        assert_eq!(censor_text("nigga"), "n***a");
    }

    #[test]
    fn avoids_scunthorpe_false_positives() {
        let clean = "Classic glass bassoon document title spicy raccoon peacock shiitake";
        assert_eq!(censor_text(clean), clean);
        assert!(!contains_profanity(clean));
        assert!(!is_explicit_text(clean));
    }

    #[test]
    fn detects_explicit_markers_and_profanity() {
        assert!(is_explicit_text("Song Name (Explicit)"));
        assert!(is_explicit_text("Track [Explicit]"));
        assert!(is_explicit_text("Fuck Love"));
        assert!(!is_explicit_text("Morning Sun (Acoustic)"));
    }
}
