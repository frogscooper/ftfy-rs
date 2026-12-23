"""
API surface parity tests: verify that ftfy_rs exposes the same public
modules, constants, regexes, helper functions, and keyword argument names
as Python ftfy.
"""

from __future__ import annotations

import io
import re
import subprocess
import sys
from contextlib import redirect_stdout

import ftfy
import ftfy.badness
import ftfy.chardata
import ftfy.fixes
import ftfy.formatting
import pytest

import ftfy_rs
import ftfy_rs.badness
import ftfy_rs.chardata
import ftfy_rs.fixes
import ftfy_rs.formatting


def test_chardata_parity():
    assert ftfy_rs.chardata.CHARMAP_ENCODINGS == ftfy.chardata.CHARMAP_ENCODINGS
    assert ftfy_rs.chardata.HTML_ENTITIES == ftfy.chardata.HTML_ENTITIES
    assert ftfy_rs.chardata.CONTROL_CHARS == ftfy.chardata.CONTROL_CHARS
    assert ftfy_rs.chardata.LIGATURES == ftfy.chardata.LIGATURES
    assert ftfy_rs.chardata.WIDTH_MAP == ftfy.chardata.WIDTH_MAP
    assert ftfy_rs.chardata.UTF8_CLUES == ftfy.chardata.UTF8_CLUES

    for name in (
        "SINGLE_QUOTE_RE",
        "DOUBLE_QUOTE_RE",
        "HTML_ENTITY_RE",
        "ALTERED_UTF8_RE",
        "LOSSY_UTF8_RE",
        "C1_CONTROL_RE",
    ):
        rs_re = getattr(ftfy_rs.chardata, name)
        py_re = getattr(ftfy.chardata, name)
        assert isinstance(rs_re, re.Pattern)
        assert rs_re.pattern == py_re.pattern
        assert rs_re.flags == py_re.flags

    assert set(ftfy_rs.chardata.ENCODING_REGEXES) == set(ftfy.chardata.ENCODING_REGEXES)
    for enc, py_re in ftfy.chardata.ENCODING_REGEXES.items():
        rs_re = ftfy_rs.chardata.ENCODING_REGEXES[enc]
        assert rs_re.pattern == py_re.pattern
        assert rs_re.flags == py_re.flags

    # UTF8_DETECTOR_RE uses re.VERBOSE so indentation whitespace may differ;
    # verify identical matching behavior on mojibake and clean strings.
    samples = [
        "clean text",
        "schÃ¶n",
        "âœ” No problems",
        "Ã la mode",
        "normal text with â€œquotesâ€ embedded",
        "Ð¿Ñ€Ð¸Ð²ÐµÑ‚",
    ]
    for sample in samples:
        assert ftfy_rs.chardata.UTF8_DETECTOR_RE.findall(
            sample
        ) == ftfy.chardata.UTF8_DETECTOR_RE.findall(sample)


def test_badness_parity():
    assert ftfy_rs.badness.MOJIBAKE_CATEGORIES == ftfy.badness.MOJIBAKE_CATEGORIES
    samples = [
        "clean English text",
        "schÃ¶n",
        "âœ” No problems",
        "вЂ”",
        "ā€",
        "Renée Fleming",
    ]
    for sample in samples:
        assert ftfy_rs.badness.BADNESS_RE.findall(
            sample
        ) == ftfy.badness.BADNESS_RE.findall(sample)
        assert bool(ftfy_rs.badness.BADNESS_RE.search(sample)) == ftfy_rs.badness.is_bad(
            sample
        )
        assert len(ftfy_rs.badness.BADNESS_RE.findall(sample)) == ftfy_rs.badness.badness(
            sample
        )


def test_fixes_parity():
    for name in (
        "ANSI_RE",
        "SURROGATE_RE",
        "SURROGATE_PAIR_RE",
        "A_GRAVE_WORD_RE",
        "ESCAPE_SEQUENCE_RE",
    ):
        rs_re = getattr(ftfy_rs.fixes, name)
        py_re = getattr(ftfy.fixes, name)
        assert rs_re.pattern == py_re.pattern
        assert rs_re.flags == py_re.flags

    pair = "\ud83d\udca9"
    rs_match = ftfy_rs.fixes.SURROGATE_PAIR_RE.search(pair)
    py_match = ftfy.fixes.SURROGATE_PAIR_RE.search(pair)
    assert rs_match is not None and py_match is not None
    assert ftfy_rs.fixes.convert_surrogate_pair(rs_match) == ftfy.fixes.convert_surrogate_pair(
        py_match
    )

    # Keyword argument names must match ftfy.fixes
    assert ftfy_rs.fixes.restore_byte_a0(byts=b"\xc3 la") == ftfy.fixes.restore_byte_a0(
        byts=b"\xc3 la"
    )
    assert ftfy_rs.fixes.replace_lossy_sequences(
        byts=b"\xc3\x1a"
    ) == ftfy.fixes.replace_lossy_sequences(byts=b"\xc3\x1a")
    assert ftfy_rs.fixes.remove_bom("\ufeffhello") == ftfy.fixes.remove_bom("\ufeffhello")
    assert ftfy_rs.fixes.decode_escapes("\\u20a1") == ftfy.fixes.decode_escapes("\\u20a1")


def test_explain_unicode_and_formatting_parity():
    sample = "A\u20ac\x81ちゃぶ台返し"
    buf_rs, buf_py = io.StringIO(), io.StringIO()
    with redirect_stdout(buf_rs):
        ftfy_rs.explain_unicode(sample)
    with redirect_stdout(buf_py):
        ftfy.explain_unicode(sample)
    assert buf_rs.getvalue() == buf_py.getvalue()

    for text in ["Table flip", "(╯°□°)╯︵ ┻━┻", "ちゃぶ台返し", "\x1b[34mblue\x1b[m"]:
        assert ftfy_rs.formatting.monospaced_width(text) == ftfy.formatting.monospaced_width(text)
        assert ftfy_rs.formatting.display_ljust(text, 20, "▒") == ftfy.formatting.display_ljust(
            text, 20, "▒"
        )
        assert ftfy_rs.formatting.display_rjust(text, 20, "▒") == ftfy.formatting.display_rjust(
            text, 20, "▒"
        )
        assert ftfy_rs.formatting.display_center(text, 20, "▒") == ftfy.formatting.display_center(
            text, 20, "▒"
        )


def test_lazy_imports_stay_lazy():
    code = (
        "import sys, ftfy_rs; "
        "assert 'HTML_ENTITIES' not in ftfy_rs.chardata.__dict__; "
        "assert 'BADNESS_RE' not in ftfy_rs.badness.__dict__; "
        "assert 'wcwidth' not in sys.modules; "
        "assert 'HTML_ENTITIES' in dir(ftfy_rs.chardata); "
        "assert 'BADNESS_RE' in dir(ftfy_rs.badness)"
    )
    subprocess.run([sys.executable, "-c", code], check=True)


def test_missing_attr_raises_attribute_error():
    with pytest.raises(AttributeError):
        _ = ftfy_rs.chardata.DOES_NOT_EXIST
    with pytest.raises(AttributeError):
        _ = ftfy_rs.badness.DOES_NOT_EXIST
