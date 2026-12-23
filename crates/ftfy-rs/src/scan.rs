//! A single pass over the text that finds which fixers could possibly change
//! it, so the pipeline can skip the rest without scanning the text again for
//! each one.
//!
//! A clear bit guarantees the fixer would leave the text unchanged; a set bit
//! only means it has to run.

// The 8 bits that can be set by a BMP non-ASCII character (U+0080..=U+FFFF)
// live in bits 0..8 so they pack directly into the low byte of `BMP_INFO`,
// while the high byte holds `badness::class(cp)`.
pub const C1_CONTROL: u16 = 1 << 0;
pub const LIGATURE: u16 = 1 << 1;
pub const WIDTH: u16 = 1 << 2;
pub const CURLY_QUOTE: u16 = 1 << 3;
pub const LINE_BREAK: u16 = 1 << 4;
pub const CONTROL: u16 = 1 << 5;
/// A character that NFC might change, or that might change a neighbor.
/// Text without one is already in NFC.
pub const NFC_ACTIVE: u16 = 1 << 6;
/// Likewise for NFKC.
pub const NFKC_ACTIVE: u16 = 1 << 7;

pub const AMPERSAND: u16 = 1 << 8;
pub const ESCAPE: u16 = 1 << 9;
pub const ESCAPED_SURROGATE: u16 = 1 << 10;
pub const NON_ASCII: u16 = 1 << 11;
/// A character that meets a necessary condition for a badness match (see
/// `badness::has_trigger`).
/// Without one, the text isn't bad and fix_encoding leaves it unchanged.
pub const MAYBE_BAD: u16 = 1 << 12;

use std::sync::LazyLock;

use crate::badness;
use crate::tables::{NFC_NOT_INERT, NFKC_NOT_INERT};

const fn ascii_bits(b: u8) -> u16 {
    match b {
        b'&' => AMPERSAND,
        0x1B => ESCAPE | CONTROL,
        b'\r' => LINE_BREAK,
        0x00..=0x08 | 0x0B | 0x0E..=0x1F | 0x7F => CONTROL,
        _ => 0,
    }
}

static ASCII_BITS: [u16; 128] = {
    let mut table = [0; 128];
    let mut i = 0;
    while i < 128 {
        table[i] = ascii_bits(i as u8);
        i += 1;
    }
    table
};

fn bmp_non_ascii_bits(cp: u32) -> u8 {
    let mut bits = match cp {
        0x85 => (C1_CONTROL | LINE_BREAK) as u8,
        0x80..=0x9F => C1_CONTROL as u8,
        0x132..=0x1F3 => LIGATURE as u8,
        0x2BC | 0x2018..=0x201F => CURLY_QUOTE as u8,
        0x2028 | 0x2029 => LINE_BREAK as u8,
        0x206A..=0x206F | 0xFEFF | 0xFFF9..=0xFFFC => CONTROL as u8,
        0x3000 | 0xFF01..=0xFFEF => WIDTH as u8,
        0xFB00..=0xFB06 => LIGATURE as u8,
        _ => 0,
    };
    if in_ranges(&NFC_NOT_INERT, cp) {
        bits |= NFC_ACTIVE as u8;
    }
    if in_ranges(&NFKC_NOT_INERT, cp) {
        bits |= NFKC_ACTIVE as u8;
    }
    bits
}

fn non_bmp_bits(cp: u32) -> u16 {
    let mut bits = NON_ASCII;
    if cp >= 0x10F800 {
        bits |= ESCAPED_SURROGATE;
    }
    if in_ranges(&NFC_NOT_INERT, cp) {
        bits |= NFC_ACTIVE;
    }
    if in_ranges(&NFKC_NOT_INERT, cp) {
        bits |= NFKC_ACTIVE;
    }
    bits
}

fn in_ranges(ranges: &[(u32, u32)], cp: u32) -> bool {
    let i = ranges.partition_point(|&(start, _)| start <= cp);
    i > 0 && cp <= ranges[i - 1].1
}

/// Combined BMP lookup table: low byte = fixer/normalization bits (0..8),
/// high byte = `badness::class(cp)`. One cache-line lookup per character.
static BMP_INFO: LazyLock<Box<[u16]>> = LazyLock::new(|| {
    (0..0x10000u32)
        .map(|cp| {
            if cp < 0x80 || (0xD800..=0xDFFF).contains(&cp) {
                0
            } else {
                let low = bmp_non_ascii_bits(cp) as u16;
                let high = (badness::class(cp) as u16) << 8;
                low | high
            }
        })
        .collect()
});

pub fn scan(text: &str) -> u16 {
    let bytes = text.as_bytes();
    let bmp: &[u16] = &BMP_INFO;
    let mut bits: u16 = 0;
    // The badness prefilter class of the previous character.
    let mut prev_class: u8 = 0;
    let mut i = 0;
    let len = bytes.len();
    while i < len {
        let b = bytes[i];
        if b < 0x80 {
            // Fast-skip clean ASCII bytes 8 at a time, jumping straight to
            // the first interesting byte via trailing_zeros when one is found.
            while i + 8 <= len {
                let word = u64::from_le_bytes(bytes[i..i + 8].try_into().unwrap());
                let mask = crate::interesting_mask(word, b'&', b'&');
                if mask != 0 {
                    let skip = (mask.trailing_zeros() / 8) as usize;
                    if skip > 0 {
                        prev_class = 0;
                        i += skip;
                    }
                    break;
                }
                prev_class = 0;
                i += 8;
            }
            if i < len && bytes[i] < 0x80 {
                bits |= ASCII_BITS[bytes[i] as usize];
                prev_class = 0;
                i += 1;
            }
        } else if b < 0xE0 {
            // 2-byte UTF-8: U+0080..=U+07FF
            let cp = (((b & 0x1F) as usize) << 6) | ((bytes[i + 1] & 0x3F) as usize);
            let entry = bmp[cp];
            bits |= (entry & 0xFF) | NON_ASCII;
            let class = (entry >> 8) as u8;
            if class != 0 && badness::is_trigger(prev_class, class) {
                bits |= MAYBE_BAD;
            }
            prev_class = class;
            i += 2;
        } else if b < 0xF0 {
            // 3-byte UTF-8: U+0800..=U+FFFF
            // CJK Unified Ideographs (U+4E00..=U+9FFF) are completely inert
            // (zero fixer bits, zero norm bits, badness class 0) — skip table
            // lookup to avoid L1/L2 cache misses on CJK text.
            if (0xE5..=0xE9).contains(&b) || (b == 0xE4 && bytes[i + 1] >= 0xB8) {
                bits |= NON_ASCII;
                prev_class = 0;
                i += 3;
                continue;
            }
            let cp = (((b & 0x0F) as usize) << 12)
                | (((bytes[i + 1] & 0x3F) as usize) << 6)
                | ((bytes[i + 2] & 0x3F) as usize);
            let entry = bmp[cp];
            bits |= (entry & 0xFF) | NON_ASCII;
            let class = (entry >> 8) as u8;
            if class != 0 && badness::is_trigger(prev_class, class) {
                bits |= MAYBE_BAD;
            }
            prev_class = class;
            i += 3;
        } else {
            // 4-byte UTF-8: U+10000..=U+10FFFF (badness class is always 0)
            let cp = (((b & 0x07) as u32) << 18)
                | (((bytes[i + 1] & 0x3F) as u32) << 12)
                | (((bytes[i + 2] & 0x3F) as u32) << 6)
                | ((bytes[i + 3] & 0x3F) as u32);
            bits |= non_bmp_bits(cp);
            prev_class = 0;
            i += 4;
        }
    }
    bits
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixes;
    use crate::Normalization;

    #[test]
    fn cjk_fast_path_is_inert() {
        for cp in 0x4E00..=0x9FFFu32 {
            assert_eq!(BMP_INFO[cp as usize], 0, "U+{cp:04X}");
        }
    }

    /// Every character whose bit is clear must be left alone by the fixer.
    #[test]
    fn clear_bits_mean_no_change() {
        type Fixer = fn(&str) -> std::borrow::Cow<'_, str>;
        let fixers: [(u16, Fixer); 9] = [
            (AMPERSAND, fixes::unescape_html),
            (ESCAPE, fixes::remove_terminal_escapes),
            (C1_CONTROL, fixes::fix_c1_controls),
            (LIGATURE, fixes::fix_latin_ligatures),
            (WIDTH, fixes::fix_character_width),
            (CURLY_QUOTE, fixes::uncurl_quotes),
            (LINE_BREAK, fixes::fix_line_breaks),
            (CONTROL, fixes::remove_control_chars),
            (ESCAPED_SURROGATE, fixes::fix_escaped_surrogates),
        ];
        for ch in (0..=0x10FFFF).filter_map(char::from_u32) {
            let s = ch.to_string();
            let bits = scan(&s);
            for (bit, fixer) in fixers {
                if bits & bit == 0 {
                    assert_eq!(fixer(&s), s, "U+{:04X}", ch as u32);
                }
            }
            for (bit, form) in [
                (NFC_ACTIVE, Normalization::Nfc),
                (NFKC_ACTIVE, Normalization::Nfkc),
            ] {
                if bits & bit == 0 {
                    assert_eq!(crate::normalize(&s, form), s, "U+{:04X}", ch as u32);
                }
            }
            if bits & MAYBE_BAD == 0 {
                assert!(!crate::is_bad(&s), "U+{:04X}", ch as u32);
            }
            assert_eq!(bits & NON_ASCII != 0, !ch.is_ascii());
        }
    }
}
