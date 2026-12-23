# MOJIBAKE_CATEGORIES and BADNESS_RE are adapted from Python ftfy 6.3.1 (Apache-2.0),
# https://github.com/rspeer/python-ftfy.
"""
The heuristic that detects likely mojibake, matching `ftfy.badness`.

`badness` and `is_bad` run in Rust; `MOJIBAKE_CATEGORIES` and `BADNESS_RE` are
built lazily on first access so importing `ftfy_rs` stays fast.
"""

from __future__ import annotations

import re
import warnings
from typing import TYPE_CHECKING, Any

from ftfy_rs import _native

if TYPE_CHECKING:
    MOJIBAKE_CATEGORIES: dict[str, str]
    BADNESS_RE: re.Pattern[str]

badness = _native.badness
is_bad = _native.is_bad


def sequence_weirdness(text: str) -> int:
    """
    The name of the heuristic used in ftfy 2.x through 5.x, redirected to
    :func:`badness`.
    """
    warnings.warn(
        "`sequence_weirdness()` is an old heuristic, and the current "
        "closest equivalent is `ftfy.badness.badness()`"
    )
    return badness(text)


def _build_mojibake_categories() -> dict[str, str]:
    return {
        "common": (
            "\N{NO-BREAK SPACE}"
            "\N{SOFT HYPHEN}"
            "\N{MIDDLE DOT}"
            "\N{ACUTE ACCENT}"
            "\N{EN DASH}"
            "\N{EM DASH}"
            "\N{HORIZONTAL BAR}"
            "\N{HORIZONTAL ELLIPSIS}"
            "\N{RIGHT SINGLE QUOTATION MARK}"
        ),
        "c1": "\x80-\x9f",
        "bad": (
            "\N{BROKEN BAR}"
            "\N{CURRENCY SIGN}"
            "\N{DIAERESIS}"
            "\N{NOT SIGN}"
            "\N{MACRON}"
            "\N{CEDILLA}"
            "\N{LATIN SMALL LETTER F WITH HOOK}"
            "\N{MODIFIER LETTER CIRCUMFLEX ACCENT}"
            "\N{CARON}"
            "\N{BREVE}"
            "\N{OGONEK}"
            "\N{SMALL TILDE}"
            "\N{DAGGER}"
            "\N{DOUBLE DAGGER}"
            "\N{PER MILLE SIGN}"
            "\N{REVERSED NOT SIGN}"
            "\N{LOZENGE}"
            "\ufffd"
            "\N{FEMININE ORDINAL INDICATOR}"
            "\N{MASCULINE ORDINAL INDICATOR}"
        ),
        "law": (
            "\N{PILCROW SIGN}"
            "\N{SECTION SIGN}"
        ),
        "currency": (
            "\N{CENT SIGN}"
            "\N{POUND SIGN}"
            "\N{YEN SIGN}"
            "\N{PESETA SIGN}"
            "\N{EURO SIGN}"
        ),
        "start_punctuation": (
            "\N{INVERTED EXCLAMATION MARK}"
            "\N{LEFT-POINTING DOUBLE ANGLE QUOTATION MARK}"
            "\N{INVERTED QUESTION MARK}"
            "\N{COPYRIGHT SIGN}"
            "\N{GREEK TONOS}"
            "\N{GREEK DIALYTIKA TONOS}"
            "\N{LEFT SINGLE QUOTATION MARK}"
            "\N{SINGLE LOW-9 QUOTATION MARK}"
            "\N{LEFT DOUBLE QUOTATION MARK}"
            "\N{DOUBLE LOW-9 QUOTATION MARK}"
            "\N{BULLET}"
            "\N{SINGLE LEFT-POINTING ANGLE QUOTATION MARK}"
            "\uf8ff"
        ),
        "end_punctuation": (
            "\N{REGISTERED SIGN}"
            "\N{RIGHT-POINTING DOUBLE ANGLE QUOTATION MARK}"
            "\N{DOUBLE ACUTE ACCENT}"
            "\N{RIGHT DOUBLE QUOTATION MARK}"
            "\N{SINGLE RIGHT-POINTING ANGLE QUOTATION MARK}"
            "\N{TRADE MARK SIGN}"
        ),
        "numeric": (
            "\N{SUPERSCRIPT TWO}"
            "\N{SUPERSCRIPT THREE}"
            "\N{SUPERSCRIPT ONE}"
            "\N{PLUS-MINUS SIGN}"
            "\N{VULGAR FRACTION ONE QUARTER}"
            "\N{VULGAR FRACTION ONE HALF}"
            "\N{VULGAR FRACTION THREE QUARTERS}"
            "\N{MULTIPLICATION SIGN}"
            "\N{MICRO SIGN}"
            "\N{DIVISION SIGN}"
            "\N{FRACTION SLASH}"
            "\N{PARTIAL DIFFERENTIAL}"
            "\N{INCREMENT}"
            "\N{N-ARY PRODUCT}"
            "\N{N-ARY SUMMATION}"
            "\N{SQUARE ROOT}"
            "\N{INFINITY}"
            "\N{INTERSECTION}"
            "\N{INTEGRAL}"
            "\N{ALMOST EQUAL TO}"
            "\N{NOT EQUAL TO}"
            "\N{IDENTICAL TO}"
            "\N{LESS-THAN OR EQUAL TO}"
            "\N{GREATER-THAN OR EQUAL TO}"
            "\N{NUMERO SIGN}"
        ),
        "kaomoji": (
            "Ò-Ö"
            "Ù-Ü"
            "ò-ö"
            "ø-ü"
            "\N{LATIN CAPITAL LETTER O WITH DOUBLE ACUTE}"
            "\N{LATIN CAPITAL LETTER O WITH MACRON}"
            "\N{LATIN CAPITAL LETTER U WITH MACRON}"
            "\N{LATIN CAPITAL LETTER U WITH OGONEK}"
            "\N{DEGREE SIGN}"
        ),
        "upper_accented": (
            "\xc0-\xd1"
            "\N{LATIN CAPITAL LETTER O WITH STROKE}"
            "\N{LATIN CAPITAL LETTER U WITH DIAERESIS}"
            "\N{LATIN CAPITAL LETTER Y WITH ACUTE}"
            "\N{LATIN CAPITAL LETTER A WITH BREVE}"
            "\N{LATIN CAPITAL LETTER A WITH MACRON}"
            "\N{LATIN CAPITAL LETTER A WITH OGONEK}"
            "\N{LATIN CAPITAL LETTER C WITH ACUTE}"
            "\N{LATIN CAPITAL LETTER C WITH CARON}"
            "\N{LATIN CAPITAL LETTER D WITH CARON}"
            "\N{LATIN CAPITAL LETTER D WITH STROKE}"
            "\N{LATIN CAPITAL LETTER E WITH OGONEK}"
            "\N{LATIN CAPITAL LETTER E WITH CARON}"
            "\N{LATIN CAPITAL LETTER E WITH MACRON}"
            "\N{LATIN CAPITAL LETTER E WITH DOT ABOVE}"
            "\N{LATIN CAPITAL LETTER G WITH BREVE}"
            "\N{LATIN CAPITAL LETTER G WITH CEDILLA}"
            "\N{LATIN CAPITAL LETTER I WITH DOT ABOVE}"
            "\N{LATIN CAPITAL LETTER I WITH MACRON}"
            "\N{LATIN CAPITAL LETTER K WITH CEDILLA}"
            "\N{LATIN CAPITAL LETTER L WITH ACUTE}"
            "\N{LATIN CAPITAL LETTER L WITH CARON}"
            "\N{LATIN CAPITAL LETTER L WITH STROKE}"
            "\N{LATIN CAPITAL LETTER L WITH CEDILLA}"
            "\N{LATIN CAPITAL LETTER N WITH ACUTE}"
            "\N{LATIN CAPITAL LETTER N WITH CARON}"
            "\N{LATIN CAPITAL LETTER N WITH CEDILLA}"
            "\N{LATIN CAPITAL LIGATURE OE}"
            "\N{LATIN CAPITAL LETTER R WITH CARON}"
            "\N{LATIN CAPITAL LETTER S WITH ACUTE}"
            "\N{LATIN CAPITAL LETTER S WITH CEDILLA}"
            "\N{LATIN CAPITAL LETTER S WITH CARON}"
            "\N{LATIN CAPITAL LETTER T WITH CEDILLA}"
            "\N{LATIN CAPITAL LETTER T WITH CARON}"
            "\N{LATIN CAPITAL LETTER U WITH RING ABOVE}"
            "\N{LATIN CAPITAL LETTER U WITH DOUBLE ACUTE}"
            "\N{LATIN CAPITAL LETTER Y WITH DIAERESIS}"
            "\N{LATIN CAPITAL LETTER Z WITH ACUTE}"
            "\N{LATIN CAPITAL LETTER Z WITH DOT ABOVE}"
            "\N{LATIN CAPITAL LETTER Z WITH CARON}"
            "\N{CYRILLIC CAPITAL LETTER GHE WITH UPTURN}"
        ),
        "lower_accented": (
            "\N{LATIN SMALL LETTER SHARP S}"
            "\xe0-\xf1"
            "\N{LATIN SMALL LETTER A WITH BREVE}"
            "\N{LATIN SMALL LETTER A WITH OGONEK}"
            "\N{LATIN SMALL LETTER A WITH MACRON}"
            "\N{LATIN SMALL LETTER C WITH ACUTE}"
            "\N{LATIN SMALL LETTER C WITH CARON}"
            "\N{LATIN SMALL LETTER D WITH CARON}"
            "\N{LATIN SMALL LETTER D WITH STROKE}"
            "\N{LATIN SMALL LETTER E WITH OGONEK}"
            "\N{LATIN SMALL LETTER E WITH CARON}"
            "\N{LATIN SMALL LETTER E WITH MACRON}"
            "\N{LATIN SMALL LETTER E WITH DOT ABOVE}"
            "\N{LATIN SMALL LETTER G WITH BREVE}"
            "\N{LATIN SMALL LETTER G WITH CEDILLA}"
            "\N{LATIN SMALL LETTER I WITH OGONEK}"
            "\N{LATIN SMALL LETTER I WITH MACRON}"
            "\N{LATIN SMALL LETTER K WITH CEDILLA}"
            "\N{LATIN SMALL LETTER L WITH ACUTE}"
            "\N{LATIN SMALL LETTER L WITH CARON}"
            "\N{LATIN SMALL LETTER L WITH STROKE}"
            "\N{LATIN SMALL LETTER L WITH CEDILLA}"
            "\N{LATIN SMALL LIGATURE OE}"
            "\N{LATIN SMALL LETTER R WITH ACUTE}"
            "\N{LATIN SMALL LETTER S WITH ACUTE}"
            "\N{LATIN SMALL LETTER S WITH CEDILLA}"
            "\N{LATIN SMALL LETTER S WITH CARON}"
            "\N{LATIN SMALL LETTER T WITH CARON}"
            "\N{LATIN SMALL LETTER U WITH DIAERESIS}"
            "\N{LATIN SMALL LETTER Z WITH ACUTE}"
            "\N{LATIN SMALL LETTER Z WITH DOT ABOVE}"
            "\N{LATIN SMALL LETTER Z WITH CARON}"
            "\N{CYRILLIC SMALL LETTER GHE WITH UPTURN}"
            "\N{LATIN SMALL LIGATURE FI}"
            "\N{LATIN SMALL LIGATURE FL}"
        ),
        "upper_common": (
            "\N{LATIN CAPITAL LETTER THORN}"
            "\N{GREEK CAPITAL LETTER ALPHA}-\N{GREEK CAPITAL LETTER OMEGA}"
            "\N{GREEK CAPITAL LETTER ALPHA WITH TONOS}"
            "\N{GREEK CAPITAL LETTER EPSILON WITH TONOS}"
            "\N{GREEK CAPITAL LETTER ETA WITH TONOS}"
            "\N{GREEK CAPITAL LETTER IOTA WITH TONOS}"
            "\N{GREEK CAPITAL LETTER OMICRON WITH TONOS}"
            "\N{GREEK CAPITAL LETTER UPSILON WITH TONOS}"
            "\N{GREEK CAPITAL LETTER OMEGA WITH TONOS}"
            "\N{GREEK CAPITAL LETTER IOTA WITH DIALYTIKA}"
            "\N{GREEK CAPITAL LETTER UPSILON WITH DIALYTIKA}"
            "\N{CYRILLIC CAPITAL LETTER IO}-\N{CYRILLIC CAPITAL LETTER YA}"
        ),
        "lower_common": (
            "\N{GREEK SMALL LETTER ALPHA}-\N{GREEK SMALL LETTER OMEGA}"
            "\N{GREEK SMALL LETTER ALPHA WITH TONOS}"
            "\N{GREEK SMALL LETTER EPSILON WITH TONOS}"
            "\N{GREEK SMALL LETTER ETA WITH TONOS}"
            "\N{GREEK SMALL LETTER IOTA WITH TONOS}"
            "\N{GREEK SMALL LETTER UPSILON WITH DIALYTIKA AND TONOS}"
            "\N{CYRILLIC SMALL LETTER A}-\N{CYRILLIC SMALL LETTER DZHE}"
        ),
        "box": (
            "│┌┐┘├┤┬┼"
            "\N{BOX DRAWINGS DOUBLE HORIZONTAL}-\N{BOX DRAWINGS DOUBLE VERTICAL AND HORIZONTAL}"
            "▀▄█▌▐░▒▓"
        ),
    }


def _build_badness_re() -> re.Pattern[str]:
    categories = globals().get("MOJIBAKE_CATEGORIES")
    if categories is None:
        categories = _build_mojibake_categories()
        globals()["MOJIBAKE_CATEGORIES"] = categories
    return re.compile(
        r"""
        [{c1}]
        |
        [{bad}{lower_accented}{upper_accented}{box}{start_punctuation}{end_punctuation}{currency}{numeric}{law}] [{bad}]
        |
        [a-zA-Z] [{lower_common}{upper_common}] [{bad}]
        |
        [{bad}] [{lower_accented}{upper_accented}{box}{start_punctuation}{end_punctuation}{currency}{numeric}{law}]
        |
        [{lower_accented}{lower_common}{box}{end_punctuation}{currency}{numeric}] [{upper_accented}]
        |
        [{box}{end_punctuation}{currency}{numeric}] [{lower_accented}]
        |
        [{lower_accented}{box}{end_punctuation}] [{currency}]
        |
        \s [{upper_accented}] [{currency}]
        |
        [{upper_accented}{box}] [{numeric}{law}]
        |
        [{lower_accented}{upper_accented}{box}{currency}{end_punctuation}] [{start_punctuation}] [{numeric}]
        |
        [{lower_accented}{upper_accented}{currency}{numeric}{box}{law}] [{end_punctuation}] [{start_punctuation}]
        |
        [{currency}{numeric}{box}] [{start_punctuation}]
        |
        [a-z] [{upper_accented}] [{start_punctuation}{currency}]
        |
        [{box}] [{kaomoji}]
        |
        [{lower_accented}{upper_accented}{currency}{numeric}{start_punctuation}{end_punctuation}{law}] [{box}]
        |
        [{box}] [{end_punctuation}]
        |
        [{lower_accented}{upper_accented}] [{start_punctuation}{end_punctuation}] \w
        |

        # The ligature œ when not followed by an unaccented Latin letter
        [Œœ][^A-Za-z]
        |

        # Degree signs after capital letters
        [{upper_accented}]°
        |

        # Common Windows-1252 2-character mojibake that isn't covered by the cases above
        [ÂÃÎÐ][€œŠš¢£Ÿž\xa0\xad®©°·»{start_punctuation}{end_punctuation}–—´]
        |
        × [²³]
        |
        # Windows-1252 mojibake of Arabic words needs to include the 'common' characters.
        # To compensate, we require four characters to be matched.
          [ØÙ] [{common}{currency}{bad}{numeric}{start_punctuation}ŸŠ®°µ»]
          [ØÙ] [{common}{currency}{bad}{numeric}{start_punctuation}ŸŠ®°µ»]
        |

        # Windows-1252 mojibake that starts 3-character sequences for some South Asian
        # alphabets
        à[²µ¹¼½¾]
        |

        # MacRoman mojibake that isn't covered by the cases above
        √[±∂†≠®™´≤≥¥µø]
        |
        ≈[°¢]
        |
        ‚Ä[ìîïòôúùû†°¢π]
        |
        ‚[âó][àä°ê]
        |

        # Windows-1251 mojibake of characters in the U+2000 range
        вЂ
        |

        # Windows-1251 mojibake of Latin-1 characters and/or the Cyrillic alphabet.
        # Because the 2-character sequences involved here may be common, we require
        # seeing a 3-character sequence.
        [ВГРС][{c1}{bad}{start_punctuation}{end_punctuation}{currency}°µ][ВГРС]
        |
        # A distinctive five-character sequence of Cyrillic letters, which can be
        # Windows-1251 mojibake on top of Latin-1 mojibake of Windows-1252 characters.
        # Require a Latin letter nearby.
        ГўВЂВ.[A-Za-z ]
        |

        # Windows-1252 encodings of 'à' and 'á', as well as \xa0 itself
        Ã[\xa0¡]
        |
        [a-z]\s?[ÃÂ][ ]
        |
        ^[ÃÂ][ ]
        |

        # Cases where Â precedes a character as an encoding of exactly the same
        # character, and the character is common enough
        [a-z.,?!{end_punctuation}] Â [ {start_punctuation}{end_punctuation}]
        |

        # Windows-1253 mojibake of characters in the U+2000 range
        β€[™\xa0Ά\xad®°]
        |

        # Windows-1253 mojibake of Latin-1 characters and/or the Greek alphabet
        [ΒΓΞΟ][{c1}{bad}{start_punctuation}{end_punctuation}{currency}°][ΒΓΞΟ]
        |

        # Windows-1257 mojibake of characters in the U+2000 range
        ā€
        """.format(**categories),
        re.VERBOSE,
    )


_LAZY_ATTRS: dict[str, Any] = {
    "MOJIBAKE_CATEGORIES": _build_mojibake_categories,
    "BADNESS_RE": _build_badness_re,
}


def __getattr__(name: str) -> Any:
    builder = _LAZY_ATTRS.get(name)
    if builder is not None:
        value = builder()
        globals()[name] = value
        return value
    msg = f"module {__name__!r} has no attribute {name!r}"
    raise AttributeError(msg)


def __dir__() -> list[str]:
    return sorted(set(globals()) | set(_LAZY_ATTRS))
