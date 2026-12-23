//! The individual fixes that [`crate::fix_text`] can perform. Each one
//! mirrors the function of the same name in Python's `ftfy.fixes`.
//!
//! Text fixers return `Cow::Borrowed` when they leave the text alone, so the
//! common case of clean text doesn't allocate.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::LazyLock;

use regex::bytes::Regex as BytesRegex;
use regex::Regex;

use crate::badness::is_bad;
use crate::chardata::sloppy_1252_char;
use crate::tables::{
    HTML_ENTITIES, LIGATURES, UTF8_DETECTOR_LOOKBEHIND, UTF8_DETECTOR_PATTERN, WIDTH_MAP,
};
use crate::{find_byte, find_either, fix_encoding, TextFixerConfig};

/// The result of a fixer that copied the text before `copied` into `out`,
/// if it changed anything.
#[inline]
fn finish(text: &str, out: Option<String>, copied: usize) -> Cow<'_, str> {
    match out {
        Some(mut out) => {
            out.push_str(&text[copied..]);
            Cow::Owned(out)
        }
        None => Cow::Borrowed(text),
    }
}

/// Decode HTML entities and character references, including some nonstandard
/// ones written in all-caps, but only the unambiguous ones that end in
/// semicolons.
pub fn unescape_html(text: &str) -> Cow<'_, str> {
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut out: Option<String> = None;
    let mut copied = 0;
    let mut i = 0;
    while i < len {
        i += find_byte(&bytes[i..], b'&');
        if i >= len {
            break;
        }
        let amp = i;
        let mut j = amp + 1;
        let is_numeric = j < len && bytes[j] == b'#';
        if is_numeric {
            j += 1;
        }
        let body_start = j;
        let limit = (body_start + 24).min(len);
        while j < limit && bytes[j].is_ascii_alphanumeric() {
            j += 1;
        }
        if j > body_start && j < len && bytes[j] == b';' {
            let end = j + 1;
            let entity = &text[amp..end];
            if is_numeric {
                if let Some(rep) = unescape_numeric(&text[body_start..j]) {
                    let out = out.get_or_insert_with(|| String::with_capacity(len));
                    out.push_str(&text[copied..amp]);
                    match rep {
                        NumericRep::Char(ch) => out.push(ch),
                        NumericRep::Empty => {}
                    }
                    copied = end;
                }
            } else if let Ok(idx) = HTML_ENTITIES.binary_search_by(|(name, _)| (*name).cmp(entity))
            {
                let out = out.get_or_insert_with(|| String::with_capacity(len));
                out.push_str(&text[copied..amp]);
                out.push_str(HTML_ENTITIES[idx].1);
                copied = end;
            }
            i = end;
        } else {
            // None of `amp+1..j` is '&' (only '#' and ASCII alnum), so jump
            // straight to `j`.
            i = j;
        }
    }
    finish(text, out, copied)
}

enum NumericRep {
    Char(char),
    Empty,
}

/// Do what ftfy does with a numeric reference: run it through Python's
/// `html.unescape`, and keep the result only if the semicolon was consumed.
fn unescape_numeric(body: &str) -> Option<NumericRep> {
    let (digits, radix) = match body.strip_prefix(['x', 'X']) {
        Some(hex) => (hex, 16),
        None => (body, 10),
    };
    if digits.is_empty() || !digits.bytes().all(|b| (b as char).is_digit(radix)) {
        return None;
    }
    let num = digits.bytes().fold(0u32, |acc, b| {
        acc.saturating_mul(radix)
            .saturating_add((b as char).to_digit(radix).unwrap())
    });
    let rep = html_charref(num);
    if matches!(rep, NumericRep::Char(';')) {
        None
    } else {
        Some(rep)
    }
}

/// Python's `html._replace_charref` for a numeric reference.
fn html_charref(num: u32) -> NumericRep {
    match num {
        0x00 => NumericRep::Char('\u{FFFD}'),
        0x0D => NumericRep::Char('\r'),
        0x80..=0x9F => NumericRep::Char(sloppy_1252_char(num as u8)),
        0xD800..=0xDFFF | 0x110000.. => NumericRep::Char('\u{FFFD}'),
        0x01..=0x08 | 0x0B | 0x0E..=0x1F | 0x7F | 0xFDD0..=0xFDEF => NumericRep::Empty,
        n if n & 0xFFFE == 0xFFFE => NumericRep::Empty,
        n => NumericRep::Char(char::from_u32(n).unwrap()),
    }
}

static ANSI_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\x1b\[[\d;]*[a-zA-Z]").unwrap());

/// Strip out "ANSI" terminal escape sequences, such as those that produce
/// colored text on Unix.
pub fn remove_terminal_escapes(text: &str) -> Cow<'_, str> {
    let bytes = text.as_bytes();
    if find_byte(bytes, 0x1B) >= bytes.len() {
        return Cow::Borrowed(text);
    }
    ANSI_RE.replace_all(text, "")
}

/// Like [`translate`], for a fixer that only replaces characters whose UTF-8
/// starts with the byte `a` or `b`. Those can be found eight bytes at a time.
fn translate_by_lead_byte(
    text: &str,
    a: u8,
    b: u8,
    f: impl Fn(char) -> Option<&'static str>,
) -> Cow<'_, str> {
    let bytes = text.as_bytes();
    let mut out: Option<String> = None;
    let mut copied = 0;
    let mut i = 0;
    loop {
        i += find_either(&bytes[i..], a, b);
        if i >= bytes.len() {
            break;
        }
        // `a` and `b` are lead bytes, so this is the start of a character.
        let ch = text[i..].chars().next().unwrap();
        if let Some(rep) = f(ch) {
            let out = out.get_or_insert_with(|| String::with_capacity(text.len()));
            out.push_str(&text[copied..i]);
            out.push_str(rep);
            copied = i + ch.len_utf8();
        }
        i += ch.len_utf8();
    }
    finish(text, out, copied)
}

/// Replace curly quotation marks with straight equivalents.
pub fn uncurl_quotes(text: &str) -> Cow<'_, str> {
    // U+02BC is CA BC in UTF-8, and U+2018 to U+201F start with E2.
    translate_by_lead_byte(text, 0xCA, 0xE2, |ch| match ch {
        '\u{2BC}' | '\u{2018}'..='\u{201B}' => Some("'"),
        '\u{201C}'..='\u{201F}' => Some("\""),
        _ => None,
    })
}

fn lookup(table: &'static [(u32, &'static str)], ch: char) -> Option<&'static str> {
    table
        .binary_search_by_key(&(ch as u32), |&(cp, _)| cp)
        .ok()
        .map(|i| table[i].1)
}

/// Replace single-character ligatures of Latin letters, such as 'ﬁ', with
/// the characters that they contain.
pub fn fix_latin_ligatures(text: &str) -> Cow<'_, str> {
    const HI: u64 = 0x8080_8080_8080_8080;
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut out: Option<String> = None;
    let mut copied = 0;
    let mut i = 0;
    while i < len {
        let b = bytes[i];
        if b < 0x80 {
            while i + 8 <= len {
                let word = u64::from_le_bytes(bytes[i..i + 8].try_into().unwrap());
                let mask = word & HI;
                if mask != 0 {
                    i += (mask.trailing_zeros() / 8) as usize;
                    break;
                }
                i += 8;
            }
            while i < len && bytes[i] < 0x80 {
                i += 1;
            }
            continue;
        }
        // All entries in LIGATURES are U+0132..=U+01F3 (lead bytes 0xC4..=0xC7)
        // or U+FB00..=U+FB06 (lead byte 0xEF).
        let (ch_len, rep) = if (0xC4..=0xC7).contains(&b) {
            let cp = (((b & 0x1F) as u32) << 6) | ((bytes[i + 1] & 0x3F) as u32);
            (2, lookup(&LIGATURES, char::from_u32(cp).unwrap()))
        } else if b == 0xEF {
            let cp = (((b & 0x0F) as u32) << 12)
                | (((bytes[i + 1] & 0x3F) as u32) << 6)
                | ((bytes[i + 2] & 0x3F) as u32);
            (3, lookup(&LIGATURES, char::from_u32(cp).unwrap()))
        } else if b < 0xE0 {
            (2, None)
        } else if b < 0xF0 {
            (3, None)
        } else {
            (4, None)
        };
        if let Some(rep) = rep {
            let out = out.get_or_insert_with(|| String::with_capacity(len + 8));
            out.push_str(&text[copied..i]);
            out.push_str(rep);
            copied = i + ch_len;
        }
        i += ch_len;
    }
    finish(text, out, copied)
}

/// Replace halfwidth and fullwidth forms with their standard-width forms.
pub fn fix_character_width(text: &str) -> Cow<'_, str> {
    // Everything in the width map is U+3000 or in U+FF01 to U+FFEF, which
    // start with E3 and EF in UTF-8 (checked by a test).
    translate_by_lead_byte(text, 0xE3, 0xEF, |ch| lookup(&WIDTH_MAP, ch))
}

/// Convert all line breaks (CRLF, CR, U+2028, U+2029, U+85) to Unix style.
pub fn fix_line_breaks(text: &str) -> Cow<'_, str> {
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut out: Option<String> = None;
    let mut copied = 0;
    let mut i = 0;
    while i < len {
        let b = bytes[i];
        if b == b'\r' {
            let out = out.get_or_insert_with(|| String::with_capacity(len));
            out.push_str(&text[copied..i]);
            out.push('\n');
            if bytes.get(i + 1) == Some(&b'\n') {
                i += 2;
            } else {
                i += 1;
            }
            copied = i;
        } else if b == 0xC2 && bytes[i + 1] == 0x85 {
            let out = out.get_or_insert_with(|| String::with_capacity(len));
            out.push_str(&text[copied..i]);
            out.push('\n');
            i += 2;
            copied = i;
        } else if b == 0xE2
            && bytes[i + 1] == 0x80
            && (bytes[i + 2] == 0xA8 || bytes[i + 2] == 0xA9)
        {
            let out = out.get_or_insert_with(|| String::with_capacity(len));
            out.push_str(&text[copied..i]);
            out.push('\n');
            i += 3;
            copied = i;
        } else {
            i += 1;
        }
    }
    finish(text, out, copied)
}

/// Lone UTF-16 surrogates can't exist in a Rust string. The Python bindings
/// carry them through the pipeline as these private-use characters in plane
/// 16 (U+10F800 + the surrogate's offset from U+D800), and turn them back
/// into surrogates on the way out.
pub const SURROGATE_ESCAPE_BASE: u32 = 0x10F800;

pub(crate) fn escaped_surrogate(ch: char) -> Option<u32> {
    let cp = ch as u32;
    (cp >= SURROGATE_ESCAPE_BASE).then(|| cp - SURROGATE_ESCAPE_BASE + 0xD800)
}

/// Replace escaped surrogates (see [`SURROGATE_ESCAPE_BASE`]) with the
/// characters they represent when properly paired, or with U+FFFD otherwise.
pub fn fix_escaped_surrogates(text: &str) -> Cow<'_, str> {
    if text.is_ascii() || !text.chars().any(|ch| escaped_surrogate(ch).is_some()) {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        match escaped_surrogate(ch) {
            None => out.push(ch),
            Some(hi @ 0xD800..=0xDBFF) => match chars.peek().copied().and_then(escaped_surrogate) {
                Some(lo @ 0xDC00..=0xDFFF) => {
                    chars.next();
                    let cp = 0x10000 + (hi - 0xD800) * 0x400 + (lo - 0xDC00);
                    out.push(char::from_u32(cp).unwrap());
                }
                _ => out.push('\u{FFFD}'),
            },
            Some(_) => out.push('\u{FFFD}'),
        }
    }
    Cow::Owned(out)
}

/// Remove control characters that have no displayed effect on text: most
/// ASCII controls, deprecated Arabic controls, interlinear annotation
/// characters, the object replacement character, and the byte order mark.
pub fn remove_control_chars(text: &str) -> Cow<'_, str> {
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut out: Option<String> = None;
    let mut copied = 0;
    let mut i = 0;
    while i < len {
        let b = bytes[i];
        if b < 0x80 {
            while i + 8 <= len {
                let word = u64::from_le_bytes(bytes[i..i + 8].try_into().unwrap());
                let mask = crate::interesting_mask(word, 0x7F, 0x7F);
                if mask != 0 {
                    i += (mask.trailing_zeros() / 8) as usize;
                    break;
                }
                i += 8;
            }
            if i < len && bytes[i] < 0x80 {
                let b = bytes[i];
                if matches!(b, 0x00..=0x08 | 0x0B | 0x0E..=0x1F | 0x7F) {
                    let out = out.get_or_insert_with(|| String::with_capacity(len));
                    out.push_str(&text[copied..i]);
                    copied = i + 1;
                }
                i += 1;
            }
        } else if b == 0xE2 && bytes[i + 1] == 0x81 && (0xAA..=0xAF).contains(&bytes[i + 2]) {
            // U+206A..=U+206F
            let out = out.get_or_insert_with(|| String::with_capacity(len));
            out.push_str(&text[copied..i]);
            i += 3;
            copied = i;
        } else if b == 0xEF
            && ((bytes[i + 1] == 0xBB && bytes[i + 2] == 0xBF)
                || (bytes[i + 1] == 0xBF && (0xB9..=0xBC).contains(&bytes[i + 2])))
        {
            // U+FEFF, U+FFF9..=U+FFFC
            let out = out.get_or_insert_with(|| String::with_capacity(len));
            out.push_str(&text[copied..i]);
            i += 3;
            copied = i;
        } else if b < 0xE0 {
            i += 2;
        } else if b < 0xF0 {
            i += 3;
        } else {
            i += 4;
        }
    }
    finish(text, out, copied)
}

#[cfg(test)]
fn is_control_char(ch: char) -> bool {
    matches!(
        ch as u32,
        0x00..=0x08 | 0x0B | 0x0E..=0x1F | 0x7F | 0x206A..=0x206F | 0xFEFF | 0xFFF9..=0xFFFC
    )
}

#[cfg(test)]
#[test]
fn control_chars_match_table() {
    use crate::tables::CONTROL_CHARS;
    let from_match: Vec<u32> = (0..=0x10FFFF)
        .filter_map(char::from_u32)
        .filter(|&ch| is_control_char(ch))
        .map(|ch| ch as u32)
        .collect();
    assert_eq!(from_match, CONTROL_CHARS);
}

#[cfg(test)]
#[test]
fn width_map_lead_bytes() {
    for &(cp, _) in WIDTH_MAP.iter() {
        let lead = char::from_u32(cp).unwrap().to_string().as_bytes()[0];
        assert!(lead == 0xE3 || lead == 0xEF, "U+{cp:04X}");
    }
}

/// Remove a byte-order mark that was accidentally decoded as if it were part
/// of the text.
pub fn remove_bom(text: &str) -> &str {
    text.trim_start_matches('\u{FEFF}')
}

/// Treat C1 control characters as their Windows-1252 equivalents, like Web
/// browsers do.
pub fn fix_c1_controls(text: &str) -> Cow<'_, str> {
    // U+0080..=U+009F are always 0xC2 0x80..=0x9F in UTF-8.
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut out: Option<String> = None;
    let mut copied = 0;
    let mut i = 0;
    loop {
        i += find_byte(&bytes[i..], 0xC2);
        if i >= len {
            break;
        }
        let b1 = bytes[i + 1];
        if b1 < 0xA0 {
            let out = out.get_or_insert_with(|| String::with_capacity(len + 8));
            out.push_str(&text[copied..i]);
            out.push(sloppy_1252_char(b1));
            copied = i + 2;
        }
        i += 2;
    }
    finish(text, out, copied)
}

/// Returns true if the text contains C1 control characters.
pub(crate) fn has_c1_controls(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        i += find_byte(&bytes[i..], 0xC2);
        if i >= bytes.len() {
            return false;
        }
        if bytes[i + 1] < 0xA0 {
            return true;
        }
        i += 2;
    }
    false
}

pub(crate) static ALTERED_UTF8_RE: LazyLock<BytesRegex> = LazyLock::new(|| {
    BytesRegex::new(concat!(
        r"(?-u)[\xC2\xC3\xC5\xCE\xD0\xD9]\x20",
        r"|[\xE2\xE3]\x20[\x80-\x84\x86-\x9F\xa1-\xBF]",
        r"|[\xE0-\xE3][\x80-\x84\x86-\x9F\xa1-\xBF]\x20",
        r"|\xF0\x20[\x80-\xBF][\x80-\xBF]",
        r"|\xF0[\x80-\xBF]\x20[\x80-\xBF]",
        r"|\xF0[\x80-\xBF][\x80-\xBF]\x20",
    ))
    .unwrap()
});

/// Put back byte A0 where a process converted it to a space, in sequences
/// that would otherwise convincingly decode as UTF-8.
pub fn restore_byte_a0(bytes: &[u8]) -> Vec<u8> {
    // First, the A_GRAVE_WORD_RE exception: "\xc3 " not followed by
    // " ", "quele", "quela", "quilo" or "s " becomes "\xc3\xa0 ".
    let mut fixed = Vec::with_capacity(bytes.len() + 8);
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == 0xC3 && bytes.get(i + 1) == Some(&b' ') {
            let rest = &bytes[i + 2..];
            let excluded = [&b" "[..], b"quele", b"quela", b"quilo", b"s "]
                .iter()
                .any(|prefix| rest.starts_with(prefix));
            if !excluded {
                fixed.extend_from_slice(b"\xC3\xA0 ");
                i += 2;
                continue;
            }
        }
        fixed.push(bytes[i]);
        i += 1;
    }

    ALTERED_UTF8_RE
        .replace_all(&fixed, |caps: &regex::bytes::Captures| {
            caps[0]
                .iter()
                .map(|&b| if b == b' ' { 0xA0 } else { b })
                .collect::<Vec<u8>>()
        })
        .into_owned()
}

static LOSSY_UTF8_RE: LazyLock<BytesRegex> = LazyLock::new(|| {
    BytesRegex::new(concat!(
        r"(?-u)[\xC2-\xDF]\x1A",
        r"|[\xC2-\xC3]\?",
        r"|\xED[\xA0-\xAF][\x1A?]\xED[\xB0-\xBF][\x1A?\x80-\xBF]",
        r"|\xED[\xA0-\xAF][\x1A?\x80-\xBF]\xED[\xB0-\xBF][\x1A?]",
        r"|[\xE0-\xEF][\x1A?][\x1A\x80-\xBF]",
        r"|[\xE0-\xEF][\x1A\x80-\xBF][\x1A?]",
        r"|[\xF0-\xF4][\x1A?][\x1A\x80-\xBF][\x1A\x80-\xBF]",
        r"|[\xF0-\xF4][\x1A\x80-\xBF][\x1A?][\x1A\x80-\xBF]",
        r"|[\xF0-\xF4][\x1A\x80-\xBF][\x1A\x80-\xBF][\x1A?]",
        r"|\x1A",
    ))
    .unwrap()
});

/// Replace UTF-8 sequences where information was lost in a "sloppy" codec
/// (marked by byte 1A, or sometimes '?') with the UTF-8 encoding of U+FFFD.
pub fn replace_lossy_sequences(bytes: &[u8]) -> Vec<u8> {
    replace_lossy_sequences_cow(bytes).into_owned()
}

pub(crate) fn replace_lossy_sequences_cow(bytes: &[u8]) -> Cow<'_, [u8]> {
    if find_either(bytes, 0x1A, b'?') >= bytes.len() {
        return Cow::Borrowed(bytes);
    }
    LOSSY_UTF8_RE.replace_all(bytes, &b"\xEF\xBF\xBD"[..])
}

// Fast L1-resident bitmask scanner for Python's `UTF8_DETECTOR_RE`:
//   (?<! [utf8_continuation_strict])
//   (
//       [utf8_first_of_2] [utf8_continuation]
//     | [utf8_first_of_3] [utf8_continuation]{2}
//     | [utf8_first_of_4] [utf8_continuation]{3}
//   )+
//
// All five character classes are below U+2200, and the three `first_of_*`
// classes are mutually disjoint (verified at init), so matching is completely
// deterministic with no backtracking.
const CLUE_TABLE_LEN: usize = 0x2200;
const CLUE_CONT: u8 = 1 << 2;
const CLUE_CONT_STRICT: u8 = 1 << 3;

/// Parse a generated character class body containing `\x{HEX}` literals and
/// `\x{HEX}-\x{HEX}` ranges, calling `f` for every codepoint in it.
fn parse_hex_class(class_body: &str, mut f: impl FnMut(usize)) {
    let bytes = class_body.as_bytes();
    let mut i = 0;
    let parse_escape = |pos: &mut usize| -> usize {
        assert_eq!(&bytes[*pos..*pos + 3], b"\\x{");
        *pos += 3;
        let start = *pos;
        while bytes[*pos] != b'}' {
            *pos += 1;
        }
        let cp = usize::from_str_radix(&class_body[start..*pos], 16).unwrap();
        *pos += 1;
        cp
    };
    while i < bytes.len() {
        let start = parse_escape(&mut i);
        if i < bytes.len() && bytes[i] == b'-' {
            i += 1;
            let end = parse_escape(&mut i);
            for cp in start..=end {
                f(cp);
            }
        } else {
            f(start);
        }
    }
}

static UTF8_CLUE_TABLE: LazyLock<Box<[u8]>> = LazyLock::new(|| {
    let mut table = vec![0u8; CLUE_TABLE_LEN].into_boxed_slice();
    // Extract the 6 `[...]` character classes from UTF8_DETECTOR_PATTERN:
    //   0: first_of_2, 1: cont, 2: first_of_3, 3: cont, 4: first_of_4, 5: cont
    let mut classes = Vec::with_capacity(6);
    let mut rest = UTF8_DETECTOR_PATTERN;
    while let Some(open) = rest.find('[') {
        rest = &rest[open + 1..];
        let close = rest
            .find(']')
            .expect("unclosed class in UTF8_DETECTOR_PATTERN");
        classes.push(&rest[..close]);
        rest = &rest[close + 1..];
    }
    assert_eq!(classes.len(), 6);
    for (idx, needed) in [(0, 1u8), (2, 2u8), (4, 3u8)] {
        parse_hex_class(classes[idx], |cp| {
            debug_assert!(cp < CLUE_TABLE_LEN);
            debug_assert_eq!(table[cp] & 3, 0, "first_of_* classes must be disjoint");
            table[cp] |= needed;
        });
    }
    parse_hex_class(classes[1], |cp| {
        debug_assert!(cp < CLUE_TABLE_LEN);
        table[cp] |= CLUE_CONT;
    });
    let lb = UTF8_DETECTOR_LOOKBEHIND
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .expect("UTF8_DETECTOR_LOOKBEHIND should be a single class");
    parse_hex_class(lb, |cp| {
        debug_assert!(cp < CLUE_TABLE_LEN);
        table[cp] |= CLUE_CONT_STRICT;
    });
    table
});

/// Decode one UTF-8 character starting at `bytes[i]`, returning `(cp, len)`.
#[inline(always)]
fn decode_utf8_at(bytes: &[u8], i: usize) -> (usize, usize) {
    let b = bytes[i];
    if b < 0x80 {
        (b as usize, 1)
    } else if b < 0xE0 {
        (
            (((b & 0x1F) as usize) << 6) | ((bytes[i + 1] & 0x3F) as usize),
            2,
        )
    } else if b < 0xF0 {
        (
            (((b & 0x0F) as usize) << 12)
                | (((bytes[i + 1] & 0x3F) as usize) << 6)
                | ((bytes[i + 2] & 0x3F) as usize),
            3,
        )
    } else {
        (0x10000, 4)
    }
}

#[inline(always)]
fn clue_at(table: &[u8], cp: usize) -> u8 {
    if cp < CLUE_TABLE_LEN {
        table[cp]
    } else {
        0
    }
}

/// Try to match one `(first_of_2 cont | first_of_3 cont{2} | first_of_4 cont{3})`
/// unit starting at `i` whose first character has clue entry `first_entry` and
/// byte length `first_len`. Returns `(end_pos, last_char_entry)` if matched.
#[inline(always)]
fn match_utf8_unit(
    bytes: &[u8],
    table: &[u8],
    i: usize,
    first_entry: u8,
    first_len: usize,
) -> Option<(usize, u8)> {
    let needed = (first_entry & 3) as usize;
    if needed == 0 {
        return None;
    }
    let mut pos = i + first_len;
    let mut last_entry = 0u8;
    for _ in 0..needed {
        if pos >= bytes.len() {
            return None;
        }
        let (cp, clen) = decode_utf8_at(bytes, pos);
        let entry = clue_at(table, cp);
        if entry & CLUE_CONT == 0 {
            return None;
        }
        last_entry = entry;
        pos += clen;
    }
    Some((pos, last_entry))
}

/// Find matches of Python's UTF8_DETECTOR_RE, including its negative
/// lookbehind, in a single deterministic pass.
fn utf8_detector_matches(text: &str) -> impl Iterator<Item = (usize, usize)> + '_ {
    const HI: u64 = 0x8080_8080_8080_8080;
    let bytes = text.as_bytes();
    let len = bytes.len();
    let table: &[u8] = &UTF8_CLUE_TABLE;
    let mut i = 0;
    let mut prev_strict = false;
    std::iter::from_fn(move || {
        while i < len {
            let b = bytes[i];
            if b < 0x80 {
                while i + 8 <= len {
                    let word = u64::from_le_bytes(bytes[i..i + 8].try_into().unwrap());
                    let mask = word & HI;
                    if mask != 0 {
                        prev_strict = false;
                        i += (mask.trailing_zeros() / 8) as usize;
                        break;
                    }
                    prev_strict = false;
                    i += 8;
                }
                while i < len && bytes[i] < 0x80 {
                    prev_strict = false;
                    i += 1;
                }
                continue;
            }
            let (cp, clen) = decode_utf8_at(bytes, i);
            let entry = clue_at(table, cp);
            if !prev_strict {
                if let Some((mut end, mut last_entry)) =
                    match_utf8_unit(bytes, table, i, entry, clen)
                {
                    let start = i;
                    // Greedily extend with additional adjacent units (`+`).
                    while end < len {
                        if bytes[end] < 0x80 {
                            break;
                        }
                        let (ncp, nlen) = decode_utf8_at(bytes, end);
                        let nentry = clue_at(table, ncp);
                        match match_utf8_unit(bytes, table, end, nentry, nlen) {
                            Some((next_end, next_last)) => {
                                end = next_end;
                                last_entry = next_last;
                            }
                            None => break,
                        }
                    }
                    i = end;
                    prev_strict = last_entry & CLUE_CONT_STRICT != 0;
                    return Some((start, end));
                }
            }
            prev_strict = entry & CLUE_CONT_STRICT != 0;
            i += clen;
        }
        None
    })
}

#[doc(hidden)]
pub fn has_utf8_mojibake(text: &str) -> bool {
    utf8_detector_matches(text).next().is_some()
}

/// The same few mojibake sequences (like "â€™") tend to recur throughout a
/// text, so the fixes for short ones are remembered per thread.
const MEMO_MAX_LEN: usize = 64;
const MEMO_MAX_ENTRIES: usize = 4096;

thread_local! {
    static EMBEDDED_MOJIBAKE_MEMO: RefCell<HashMap<Box<str>, Option<Rc<str>>>> =
        RefCell::new(HashMap::new());
}

/// Fix one sequence found by the UTF-8 detector, or None to leave it alone.
fn fix_embedded_mojibake(substr: &str) -> Option<Rc<str>> {
    let compute =
        || is_bad(substr).then(|| Rc::from(fix_encoding(substr, &TextFixerConfig::no_explain())));
    if substr.len() > MEMO_MAX_LEN {
        return compute();
    }
    EMBEDDED_MOJIBAKE_MEMO.with(|memo| {
        if let Some(fixed) = memo.borrow().get(substr) {
            return fixed.clone();
        }
        let fixed = compute();
        let mut memo = memo.borrow_mut();
        if memo.len() >= MEMO_MAX_ENTRIES {
            memo.clear();
        }
        memo.insert(substr.into(), fixed.clone());
        fixed
    })
}

/// Fix sequences that distinctly look like UTF-8 mojibake, even when there's
/// no consistent way to reinterpret the whole string in a new encoding.
pub fn decode_inconsistent_utf8(text: &str) -> Cow<'_, str> {
    let mut out: Option<String> = None;
    let mut last = 0;
    for (start, end) in utf8_detector_matches(text) {
        let substr = &text[start..end];
        // Require the match to be shorter, so that this doesn't recurse forever
        if substr.len() < text.len() {
            if let Some(fixed) = fix_embedded_mojibake(substr) {
                let out = out.get_or_insert_with(|| String::with_capacity(text.len()));
                out.push_str(&text[last..start]);
                out.push_str(&fixed);
                last = end;
            }
        }
    }
    match out {
        None => Cow::Borrowed(text),
        Some(mut out) => {
            out.push_str(&text[last..]);
            Cow::Owned(out)
        }
    }
}

#[cfg(test)]
#[test]
fn utf8_detector_matches_regex() {
    use crate::badness::build;
    let re = build(UTF8_DETECTOR_PATTERN);
    let lb = build(&format!(r"\A(?:{UTF8_DETECTOR_LOOKBEHIND})\z"));
    let regex_matches = |text: &str| -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        let mut pos = 0;
        while pos <= text.len() {
            let Some(m) = re.find_at(text, pos) else {
                break;
            };
            let start = m.start();
            let prev = text[..start].chars().next_back();
            if prev.is_some_and(|ch| lb.is_match(ch.encode_utf8(&mut [0; 4]))) {
                pos = start + text[start..].chars().next().map_or(1, char::len_utf8);
                continue;
            }
            pos = m.end();
            out.push((start, m.end()));
        }
        out
    };
    let samples = [
        "plain ascii",
        "schÃ¶n",
        "âœ” No problems, schÃ¶n",
        "€Ã©",
        "€â€™",
        "RenÃ©e Fleming sang â€œAve Mariaâ€\u{9d} â€” Ã\u{a0} la franÃ§aise.",
        "Ð¡ÑŠÐµÑˆÑŒ Ð¶Ðµ ÐµÑ‰Ñ‘ Ñ\u{8d}Ñ‚Ð¸Ñ…",
        "Ã¦â€”Â¥Ã¦Å“Â¬Ã¨ÂªÅ¾",
        "normal text with â€œquotesâ€ embedded",
        "ðŸ˜€ and Ã la mode",
    ];
    for s in samples {
        let fast: Vec<_> = utf8_detector_matches(s).collect();
        assert_eq!(fast, regex_matches(s), "{s:?}");
    }
}
