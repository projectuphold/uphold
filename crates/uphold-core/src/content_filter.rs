use crate::models::{LyricLine, LyricWord, LyricsData, Track};
use std::borrow::Cow;
use std::sync::atomic::{AtomicBool, Ordering};

static CENSOR_ENABLED: AtomicBool = AtomicBool::new(true);

const FNV_OFFSET: u64 = 0xcbf29ce484222325;
const FNV_PRIME: u64 = 0x00000100000001b3;

const fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut h = FNV_OFFSET;
    let mut i = 0;
    while i < bytes.len() {
        h ^= bytes[i] as u64;
        h = h.wrapping_mul(FNV_PRIME);
        i += 1;
    }
    h
}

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
        romaji: line.romaji.as_ref().map(|r| censor_text(r)),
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

    let lower: String = orig.iter().map(|c| c.to_ascii_lowercase()).collect();
    let mut mask = vec![false; n];

    apply_substring_masks(&lower, &mut mask);
    apply_exact_word_mask(&lower, &mut mask);

    for (ch, m) in orig.into_iter().zip(mask) {
        out.push(if m { '*' } else { ch });
    }
}

fn is_safe_allowlisted(full_hash: u64) -> bool {
    matches!(
        full_hash,
        0x838d0297d41baad7
            | 0xa4460bfd6b02f4ac
            | 0xb5b151db31ab8925
            | 0x67d76d75667a5d22
            | 0x925f2d7452ea4ce6
            | 0x717aa8fba26513e7
            | 0x9db69f952a4dc8aa
            | 0xa206d1a8e420212f
            | 0x3e75899ff9a5801b
            | 0xbfb05947bd593f24
    )
}

fn mask_window_hash(bytes: &[u8], win_len: usize, target_hash: u64, rel_offsets: &[usize], mask: &mut [bool]) {
    if bytes.len() < win_len {
        return;
    }
    let mut i = 0usize;
    while i + win_len <= bytes.len() {
        if fnv1a_64(&bytes[i..i + win_len]) == target_hash {
            for &off in rel_offsets {
                if i + off < mask.len() {
                    mask[i + off] = true;
                }
            }
            i += win_len;
        } else {
            i += 1;
        }
    }
}

fn apply_substring_masks(lower: &str, mask: &mut [bool]) {
    if !lower.is_ascii() {
        return;
    }
    let bytes = lower.as_bytes();
    let full_hash = fnv1a_64(bytes);

    mask_window_hash(bytes, 4, 0x86585b78dafe862a, &[1], mask);

    if !is_safe_allowlisted(full_hash) {
        mask_window_hash(bytes, 4, 0x46f05e18e29ecd13, &[2], mask);

        if bytes.len() >= 4 {
            for i in 0..=bytes.len() - 4 {
                if fnv1a_64(&bytes[i..i + 4]) == 0x091a23bab4d81d8e {
                    let end = (mask.len().saturating_sub(1)).max(i + 3);
                    for slot in mask.iter_mut().take(end).skip(i + 1) {
                        *slot = true;
                    }
                    break;
                }
            }
        }
    }

    mask_window_hash(bytes, 5, 0x6f0b9ec3c2bac013, &[1], mask);
    mask_window_hash(bytes, 6, 0x67ea3cbd93f2f225, &[1, 2, 3, 4], mask);
}

fn apply_exact_word_mask(lower: &str, mask: &mut [bool]) {
    let offsets: &[usize] = match fnv1a_64(lower.as_bytes()) {
        0xdc907918febcf5dd
        | 0x86737378db1576aa
        | 0x86737e78db15895b
        | 0x8bb81a5c4589ae76
        | 0xf382dbca28f2c6e3
        | 0xdcc07918fee6199f
        | 0x0127b17920fe0c04
        | 0x798917a3d7a21bb9
        | 0x4c6d7290acc036bf
        | 0x9e3077d58a9d1ca4
        | 0x9e3071d58a9d1272
        | 0xca0dc36757607e74
        | 0xb5e10f9978f625e5
        | 0xfaf6b8eca76a6a86
        | 0xdba72f2079d3be4f
        | 0x347857c2dc41d5e4
        | 0x0bb8f591194ef325
        | 0x3a3c9b8e01277b22
        | 0xd9c580106b6bcde8
        | 0x766636e6882e5e61
        | 0x0d725ee64c73568d
        | 0xbfdc150cec0b359f
        | 0xad57c77677aa55f7
        | 0x6c80080e27624e1c
        | 0x335f15192ff5b757
        | 0x4047fdcc7e86322c
        | 0x794d550d52c072f0
        | 0xdeda08a39d029499
        | 0xbed4cc0dc4e48700
        | 0x7d4207943b72da81
        | 0x6a1f9ae115986fc8
        | 0x7d41f9943b72c2b7
        | 0xf5b9ee190cc17398
        | 0x4c637f90acb7f851
        | 0xd51cc636d27e1409
        | 0x26a61fe3c6296878
        | 0xd5b03b09b85bcab1
        | 0x5e7d9bf62c23f27e
        | 0xe41d0fd8d5a532c9
        | 0x4294a77307b5320e
        | 0x2252e772f61db552
        | 0xd427466b9a9d6936
        | 0x1e359bef2e850857
        | 0xeca3e7ff6b404539
        | 0xda16256c0c0491a5
        | 0xe83509bec651e6d9
        | 0x01f48ebed4d656b8
        | 0xdcb97d18fee001bd
        | 0xef315f7916a3110a => &[1],
        0xe0f0c58862cd1066
        | 0x062fbbbfe27253af
        | 0x5df3bb0e03a07ef1
        | 0x6acf1218f748a0db
        | 0xc67c686c3068fd78
        | 0xae7a78d6427a882c
        | 0x751c24ef5fd23b69
        | 0xd10ddcbfd23a6d2e
        | 0x2f1879248c8ba920
        | 0x923f2c1ad150b809 => &[2],
        0xa32b7c5043846d15 | 0xb5e60fc218429140 | 0x992daac2073800a1 => &[4],
        0xe759ba190572f85a
        | 0xc93b93bcc2085f1a
        | 0x8fc7b5e8e955a6d0
        | 0xa600bdc47c8a26f9
        | 0x925ebfbf4dc509e1
        | 0x7c09641125cf4316
        | 0xef8b99d72158c429
        | 0x62fac28da9d5a4ee
        | 0x8b99ab19095527ea
        | 0x8b45548adbb248fb
        | 0x9ce4d5720e9c8f65
        | 0x3565c6ced4072262
        | 0x0bc610911959ab62
        | 0x5b39378e135dade3
        | 0x3da81967075841be
        | 0x1ce4f7117af7cf57 => &[1, 2],
        0x49267ce28db47b91 | 0x2eeb8a58b3b9c31d | 0x82d10028d0c344a5 => &[4, 5],
        0x561d9eecde047202
        | 0x694eb3d664f66782
        | 0x87587e49a251cc1f
        | 0x1ea1545d205dd0a7
        | 0x341a236a9bb9fc7e
        | 0x6c3f3e9169dddff4
        | 0x6aee093089a5b300 => &[5, 6],
        0x2771db81a03c57c7 | 0x5be4b67dccb90da4 => &[6, 7],
        0x622a45762504d12e | 0xd2a564c0e72fc107 => &[1, 2, 3],
        0x6062f782fec7f901
        | 0x90240596edccdcb6
        | 0x8e949f60aa6011c1
        | 0xafcaca3891836ffc
        | 0x39052d1f42568ffd => &[1, 2, 3, 4],
        0x883442217fbc98d0
        | 0x2d6501ec0d775cf9
        | 0x20ae424676455c0f
        | 0xcd7719baf7dc26b4 => &[1, 2, 3, 4, 5],
        0xb9e23d7612f1f318 | 0x2d97cd75c300e0a8 | 0xd0f08d4e4f41761d => &[1, 2, 3, 4, 5, 6],
        0x9abe5f38c3da93ea | 0xcc0f6674cc68ccfb => &[1, 2, 3, 4, 5, 6, 7],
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

    fn decode_xor(bytes: &[u8]) -> String {
        bytes.iter().map(|b| (b ^ 0x5A) as char).collect()
    }

    #[test]
    fn censors_profanity_preserving_exact_char_count() {
        let w1 = decode_xor(&[0x3C, 0x2F, 0x39, 0x31]);
        let w2 = decode_xor(&[0x29, 0x32, 0x33, 0x2E]);
        let sample = format!("Song lyric {} and {}!", w1, w2);
        let censored = censor_text(&sample);
        assert_eq!(censored, "Song lyric f*ck and sh*t!");
        assert_eq!(sample.chars().count(), censored.chars().count());
    }

    #[test]
    fn avoids_scunthorpe_false_positives() {
        let clean = "Classic glass bassoon document title spicy raccoon peacock shiitake";
        assert_eq!(censor_text(clean), clean);
        assert!(!contains_profanity(clean));
        assert!(!is_explicit_text(clean));
    }

    #[test]
    fn detects_explicit_markers() {
        assert!(is_explicit_text("Song Name (Explicit)"));
        assert!(is_explicit_text("Track [Explicit]"));
        assert!(!is_explicit_text("Morning Sun (Acoustic)"));
    }
}
