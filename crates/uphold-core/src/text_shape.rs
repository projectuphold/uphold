use std::borrow::Cow;

pub fn is_rtl_char(c: char) -> bool {
    matches!(
        c as u32,
        0x0590..=0x05FF
            | 0x0600..=0x06FF
            | 0x0700..=0x074F
            | 0x0750..=0x077F
            | 0x0780..=0x07BF
            | 0x07C0..=0x07FF
            | 0x08A0..=0x08FF
            | 0xFB1D..=0xFB4F
            | 0xFB50..=0xFDFF
            | 0xFE70..=0xFEFF
    )
}

pub fn is_rtl_text(text: &str) -> bool {
    text.chars().any(is_rtl_char)
}

fn is_arabic_transparent(c: char) -> bool {
    matches!(
        c as u32,
        0x0610..=0x061A
            | 0x064B..=0x065F
            | 0x0670
            | 0x06D6..=0x06DC
            | 0x06DF..=0x06E4
            | 0x06E7..=0x06E8
            | 0x06EA..=0x06ED
    )
}

#[derive(Copy, Clone)]
struct ArabicForms {
    isolated: char,
    final_f: char,
    initial: Option<char>,
    medial: Option<char>,
}

fn arabic_forms(c: char) -> Option<ArabicForms> {
    let f = |iso: u32, fin: u32, ini: u32, med: u32| -> ArabicForms {
        ArabicForms {
            isolated: char::from_u32(iso).unwrap(),
            final_f: char::from_u32(fin).unwrap(),
            initial: if ini == 0 { None } else { char::from_u32(ini) },
            medial: if med == 0 { None } else { char::from_u32(med) },
        }
    };
    let res = match c {
        '\u{0621}' => f(0xFE80, 0xFE80, 0, 0),
        '\u{0622}' => f(0xFE81, 0xFE82, 0, 0),
        '\u{0623}' => f(0xFE83, 0xFE84, 0, 0),
        '\u{0624}' => f(0xFE85, 0xFE86, 0, 0),
        '\u{0625}' => f(0xFE87, 0xFE88, 0, 0),
        '\u{0626}' => f(0xFE89, 0xFE8A, 0xFE8B, 0xFE8C),
        '\u{0627}' => f(0xFE8D, 0xFE8E, 0, 0),
        '\u{0628}' => f(0xFE8F, 0xFE90, 0xFE91, 0xFE92),
        '\u{0629}' => f(0xFE93, 0xFE94, 0, 0),
        '\u{062A}' => f(0xFE95, 0xFE96, 0xFE97, 0xFE98),
        '\u{062B}' => f(0xFE99, 0xFE9A, 0xFE9B, 0xFE9C),
        '\u{062C}' => f(0xFE9D, 0xFE9E, 0xFE9F, 0xFEA0),
        '\u{062D}' => f(0xFEA1, 0xFEA2, 0xFEA3, 0xFEA4),
        '\u{062E}' => f(0xFEA5, 0xFEA6, 0xFEA7, 0xFEA8),
        '\u{062F}' => f(0xFEA9, 0xFEAA, 0, 0),
        '\u{0630}' => f(0xFEAB, 0xFEAC, 0, 0),
        '\u{0631}' => f(0xFEAD, 0xFEAE, 0, 0),
        '\u{0632}' => f(0xFEAF, 0xFEB0, 0, 0),
        '\u{0633}' => f(0xFEB1, 0xFEB2, 0xFEB3, 0xFEB4),
        '\u{0634}' => f(0xFEB5, 0xFEB6, 0xFEB7, 0xFEB8),
        '\u{0635}' => f(0xFEB9, 0xFEBA, 0xFEBB, 0xFEBC),
        '\u{0636}' => f(0xFEBD, 0xFEBE, 0xFEBF, 0xFEC0),
        '\u{0637}' => f(0xFEC1, 0xFEC2, 0xFEC3, 0xFEC4),
        '\u{0638}' => f(0xFEC5, 0xFEC6, 0xFEC7, 0xFEC8),
        '\u{0639}' => f(0xFEC9, 0xFECA, 0xFECB, 0xFECC),
        '\u{063A}' => f(0xFECD, 0xFECE, 0xFECF, 0xFED0),
        '\u{0640}' => f(0x0640, 0x0640, 0x0640, 0x0640),
        '\u{0641}' => f(0xFED1, 0xFED2, 0xFED3, 0xFED4),
        '\u{0642}' => f(0xFED5, 0xFED6, 0xFED7, 0xFED8),
        '\u{0643}' => f(0xFED9, 0xFEDA, 0xFEDB, 0xFEDC),
        '\u{0644}' => f(0xFEDD, 0xFEDE, 0xFEDF, 0xFEE0),
        '\u{0645}' => f(0xFEE1, 0xFEE2, 0xFEE3, 0xFEE4),
        '\u{0646}' => f(0xFEE5, 0xFEE6, 0xFEE7, 0xFEE8),
        '\u{0647}' => f(0xFEE9, 0xFEEA, 0xFEEB, 0xFEEC),
        '\u{0648}' => f(0xFEED, 0xFEEE, 0, 0),
        '\u{0649}' => f(0xFEEF, 0xFEF0, 0, 0),
        '\u{064A}' => f(0xFEF1, 0xFEF2, 0xFEF3, 0xFEF4),
        '\u{0671}' => f(0xFB50, 0xFB51, 0, 0),
        '\u{0679}' => f(0xFB66, 0xFB67, 0xFB68, 0xFB69),
        '\u{067A}' => f(0xFB5E, 0xFB5F, 0xFB60, 0xFB61),
        '\u{067B}' => f(0xFB52, 0xFB53, 0xFB54, 0xFB55),
        '\u{067E}' => f(0xFB56, 0xFB57, 0xFB58, 0xFB59),
        '\u{067F}' => f(0xFB62, 0xFB63, 0xFB64, 0xFB65),
        '\u{0680}' => f(0xFB5A, 0xFB5B, 0xFB5C, 0xFB5D),
        '\u{0683}' => f(0xFB76, 0xFB77, 0xFB78, 0xFB79),
        '\u{0684}' => f(0xFB72, 0xFB73, 0xFB74, 0xFB75),
        '\u{0686}' => f(0xFB7A, 0xFB7B, 0xFB7C, 0xFB7D),
        '\u{0687}' => f(0xFB7E, 0xFB7F, 0xFB80, 0xFB81),
        '\u{0688}' => f(0xFB88, 0xFB89, 0, 0),
        '\u{068C}' => f(0xFB84, 0xFB85, 0, 0),
        '\u{068D}' => f(0xFB82, 0xFB83, 0, 0),
        '\u{068E}' => f(0xFB86, 0xFB87, 0, 0),
        '\u{0691}' => f(0xFB8C, 0xFB8D, 0, 0),
        '\u{0698}' => f(0xFB8A, 0xFB8B, 0, 0),
        '\u{06A4}' => f(0xFB6A, 0xFB6B, 0xFB6C, 0xFB6D),
        '\u{06A6}' => f(0xFB6E, 0xFB6F, 0xFB70, 0xFB71),
        '\u{06A9}' => f(0xFB8E, 0xFB8F, 0xFB90, 0xFB91),
        '\u{06AD}' => f(0xFBD3, 0xFBD4, 0xFBD5, 0xFBD6),
        '\u{06AF}' => f(0xFB92, 0xFB93, 0xFB94, 0xFB95),
        '\u{06B1}' => f(0xFB9A, 0xFB9B, 0xFB9C, 0xFB9D),
        '\u{06B3}' => f(0xFB96, 0xFB97, 0xFB98, 0xFB99),
        '\u{06BA}' => f(0xFB9E, 0xFB9F, 0, 0),
        '\u{06BB}' => f(0xFBA0, 0xFBA1, 0xFBA2, 0xFBA3),
        '\u{06BE}' => f(0xFBAA, 0xFBAB, 0xFBAC, 0xFBAD),
        '\u{06C0}' => f(0xFBA4, 0xFBA5, 0, 0),
        '\u{06C1}' => f(0xFBA6, 0xFBA7, 0xFBA8, 0xFBA9),
        '\u{06C2}' => f(0xFBA4, 0xFBA5, 0, 0),
        '\u{06C3}' => f(0xFE93, 0xFE94, 0, 0),
        '\u{06C5}' => f(0xFBE0, 0xFBE1, 0, 0),
        '\u{06C6}' => f(0xFBD9, 0xFBDA, 0, 0),
        '\u{06C7}' => f(0xFBD7, 0xFBD8, 0, 0),
        '\u{06C8}' => f(0xFBDB, 0xFBDC, 0, 0),
        '\u{06C9}' => f(0xFBE2, 0xFBE3, 0, 0),
        '\u{06CB}' => f(0xFBDE, 0xFBDF, 0, 0),
        '\u{06CC}' => f(0xFBFC, 0xFBFD, 0xFBFE, 0xFBFF),
        '\u{06D0}' => f(0xFBE4, 0xFBE5, 0xFBE6, 0xFBE7),
        '\u{06D2}' => f(0xFBAE, 0xFBAF, 0, 0),
        '\u{06D3}' => f(0xFBB0, 0xFBB1, 0, 0),
        '\u{200D}' => f(0x200D, 0x200D, 0x200D, 0x200D),
        _ => return None,
    };
    Some(res)
}

fn connects_left(c: char) -> bool {
    arabic_forms(c).map(|f| f.initial.is_some()).unwrap_or(false)
}

fn connects_right(c: char) -> bool {
    if c == '\u{0621}' {
        return false;
    }
    arabic_forms(c).is_some()
}

fn lam_alef_ligature(alef: char, prev_connects: bool) -> Option<char> {
    let code = match (alef, prev_connects) {
        ('\u{0622}', false) => 0xFEF5,
        ('\u{0622}', true) => 0xFEF6,
        ('\u{0623}', false) => 0xFEF7,
        ('\u{0623}', true) => 0xFEF8,
        ('\u{0625}', false) => 0xFEF9,
        ('\u{0625}', true) => 0xFEFA,
        ('\u{0627}', false) => 0xFEFB,
        ('\u{0627}', true) => 0xFEFC,
        _ => return None,
    };
    char::from_u32(code)
}

fn shape_arabic_contextual(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    let mut out = String::with_capacity(text.len() * 2);
    let mut i = 0;

    while i < n {
        let c = chars[i];
        if is_arabic_transparent(c) {
            i += 1;
            continue;
        }
        let Some(forms) = arabic_forms(c) else {
            out.push(c);
            i += 1;
            continue;
        };

        let mut prev_c = None;
        let mut p = i;
        while p > 0 {
            p -= 1;
            if !is_arabic_transparent(chars[p]) {
                prev_c = Some(chars[p]);
                break;
            }
        }

        let mut next_idx = i + 1;
        while next_idx < n && is_arabic_transparent(chars[next_idx]) {
            next_idx += 1;
        }
        let next_c = if next_idx < n { Some(chars[next_idx]) } else { None };

        let join_prev = prev_c.map(connects_left).unwrap_or(false) && connects_right(c);

        if c == '\u{0644}' {
            if let Some(nc) = next_c {
                if let Some(lig) = lam_alef_ligature(nc, join_prev) {
                    out.push(lig);
                    i = next_idx + 1;
                    continue;
                }
            }
        }

        let join_next = next_c.map(connects_right).unwrap_or(false) && forms.initial.is_some();

        let shaped = match (join_prev, join_next) {
            (true, true) => forms.medial.unwrap_or(forms.final_f),
            (true, false) => forms.final_f,
            (false, true) => forms.initial.unwrap_or(forms.isolated),
            (false, false) => forms.isolated,
        };
        if shaped != '\u{200D}' {
            out.push(shaped);
        }
        i += 1;
    }
    out
}

fn mirror_bracket(c: char) -> char {
    match c {
        '(' => ')',
        ')' => '(',
        '[' => ']',
        ']' => '[',
        '{' => '}',
        '}' => '{',
        '«' => '»',
        '»' => '«',
        '<' => '>',
        '>' => '<',
        _ => c,
    }
}

fn is_ltr_token_char(c: char) -> bool {
    c.is_ascii_alphanumeric()
        || matches!(
            c as u32,
            0x00C0..=0x024F | 0x0370..=0x052F | 0x0900..=0x1FFF | 0x3040..=0x9FFF | 0xAC00..=0xD7AF
        )
}

fn reorder_rtl_line(shaped: &str) -> String {
    let chars: Vec<char> = shaped.chars().collect();
    let mut runs: Vec<(bool, String)> = Vec::new();
    let mut i = 0;

    while i < chars.len() {
        if is_ltr_token_char(chars[i]) {
            let start = i;
            i += 1;
            while i < chars.len()
                && (is_ltr_token_char(chars[i])
                    || (matches!(chars[i], '.' | ':' | '-' | '/' | '\'' | ',')
                        && i + 1 < chars.len()
                        && is_ltr_token_char(chars[i + 1])))
            {
                i += 1;
            }
            let s: String = chars[start..i].iter().collect();
            runs.push((false, s));
        } else {
            let start = i;
            i += 1;
            while i < chars.len() && !is_ltr_token_char(chars[i]) {
                i += 1;
            }
            let s: String = chars[start..i].iter().rev().map(|&c| mirror_bracket(c)).collect();
            runs.push((true, s));
        }
    }

    runs.reverse();
    let mut out = String::with_capacity(shaped.len());
    for (_, s) in runs {
        out.push_str(&s);
    }
    out
}

pub fn shape_word_visual(word: &str) -> Cow<'_, str> {
    if !is_rtl_text(word) {
        return Cow::Borrowed(word);
    }
    let contextual = shape_arabic_contextual(word);
    Cow::Owned(reorder_rtl_line(&contextual))
}

pub fn shape_for_display(text: &str) -> Cow<'_, str> {
    if !is_rtl_text(text) {
        return Cow::Borrowed(text);
    }
    let out = text
        .split('\n')
        .map(|line| {
            if is_rtl_text(line) {
                let contextual = shape_arabic_contextual(line);
                reorder_rtl_line(&contextual)
            } else {
                line.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    Cow::Owned(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn latin_is_zero_copy() {
        let s = "Hello world 123";
        assert!(matches!(shape_for_display(s), Cow::Borrowed(_)));
    }

    #[test]
    fn urdu_word_shapes_and_reorders() {
        let out = shape_for_display("الفاظ");
        assert!(out != "الفاظ");
        assert_eq!(out.chars().count(), 5);
    }

    #[test]
    fn lam_alef_ligature_forms() {
        let out = shape_for_display("لا");
        assert_eq!(out.chars().count(), 1);
    }
}
