//! Python bindings for ftfy-rs. The Python package `ftfy_rs` wraps these
//! functions with the same API as Python ftfy.

use std::borrow::Cow;

use ftfy_rs::fixes::{self, SURROGATE_ESCAPE_BASE};
use ftfy_rs::{ExplanationStep, Normalization, TextFixerConfig, UnescapeHtml};
use pyo3::exceptions::{
    PyDeprecationWarning, PyKeyError, PyTypeError, PyUnicodeError, PyValueError,
};
use pyo3::prelude::*;
use pyo3::types::{PyBytes, PyDict, PyList, PyString};
use rayon::prelude::*;

/// Texts longer than this are fixed with the GIL released.
const RELEASE_GIL_LEN: usize = 4096;

const BYTES_ERROR_TEXT: &str = "Hey wait, this isn't Unicode.

ftfy is designed to fix problems with text. Treating bytes like they're
interchangeable with Unicode text is usually something that introduces
problems with text.

You should first decode these bytes from the encoding you think they're in.
If you're not sure what encoding they're in:

- First, try to find out. 'utf-8' is a good assumption.
- If the encoding is simply unknowable, try running your bytes through
  ftfy.guess_bytes. As the name implies, this may not always be accurate.

For more information on the distinction between bytes and text, read the
Python Unicode HOWTO:

    http://docs.python.org/3/howto/unicode.html
";

/// A Python string as Rust text. Lone surrogates, which Rust strings can't
/// hold, are escaped as private-use characters (see SURROGATE_ESCAPE_BASE).
struct Text<'a> {
    text: Cow<'a, str>,
    escaped: bool,
}

fn check_pystring<'py>(text: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyString>> {
    if let Ok(s) = text.downcast::<PyString>() {
        return Ok(s.clone());
    }
    if text.is_instance_of::<PyBytes>() {
        return Err(PyUnicodeError::new_err(BYTES_ERROR_TEXT));
    }
    let kind = text.get_type().name()?;
    Err(PyTypeError::new_err(format!("expected str, got {kind}")))
}

fn extract_text<'a>(s: &'a Bound<'_, PyString>) -> PyResult<Text<'a>> {
    if let Ok(text) = s.to_str() {
        return Ok(Text {
            text: Cow::Borrowed(text),
            escaped: false,
        });
    }
    let encoded = s.call_method1("encode", ("utf-8", "surrogatepass"))?;
    let bytes = encoded.downcast::<PyBytes>()?.as_bytes();
    Ok(Text {
        text: Cow::Owned(escape_surrogates(bytes)),
        escaped: true,
    })
}

fn escape_surrogates(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() + 8);
    let mut start = 0;
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == 0xED && i + 2 < bytes.len() && bytes[i + 1] >= 0xA0 {
            out.push_str(std::str::from_utf8(&bytes[start..i]).expect("valid UTF-8"));
            let cp = (((bytes[i] & 0x0F) as u32) << 12)
                | (((bytes[i + 1] & 0x3F) as u32) << 6)
                | ((bytes[i + 2] & 0x3F) as u32);
            out.push(char::from_u32(SURROGATE_ESCAPE_BASE + cp - 0xD800).unwrap());
            i += 3;
            start = i;
        } else {
            i += 1;
        }
    }
    out.push_str(std::str::from_utf8(&bytes[start..]).expect("valid UTF-8"));
    out
}

fn to_python<'py>(py: Python<'py>, text: &str, escaped: bool) -> PyResult<Bound<'py, PyAny>> {
    if !escaped || !text.chars().any(|ch| ch as u32 >= SURROGATE_ESCAPE_BASE) {
        return Ok(PyString::new(py, text).into_any());
    }
    let mut bytes = Vec::with_capacity(text.len());
    for ch in text.chars() {
        let cp = ch as u32;
        if cp >= SURROGATE_ESCAPE_BASE {
            let surrogate = cp - SURROGATE_ESCAPE_BASE + 0xD800;
            bytes.extend([
                0xED,
                0x80 | ((surrogate >> 6) & 0x3F) as u8,
                0x80 | (surrogate & 0x3F) as u8,
            ]);
        } else {
            let mut buf = [0; 4];
            bytes.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
        }
    }
    PyBytes::new(py, &bytes).call_method1("decode", ("utf-8", "surrogatepass"))
}

fn parse_unescape_html(val: &Bound<'_, PyAny>) -> PyResult<UnescapeHtml> {
    if val
        .downcast::<PyString>()
        .is_ok_and(|s| s.to_str().ok() == Some("auto"))
    {
        Ok(UnescapeHtml::Auto)
    } else if val.is_truthy()? {
        Ok(UnescapeHtml::Always)
    } else {
        Ok(UnescapeHtml::Never)
    }
}

fn parse_normalization(val: &Bound<'_, PyAny>) -> PyResult<Option<Normalization>> {
    if val.is_none() {
        Ok(None)
    } else {
        let name: String = val.extract()?;
        Ok(Some(Normalization::from_name(&name).ok_or_else(|| {
            PyValueError::new_err("invalid normalization form")
        })?))
    }
}

/// Read a Python TextFixerConfig (a namedtuple) and optional kwargs into a
/// Rust config.
fn parse_config_with_kwargs(
    py: Python<'_>,
    config: Option<&Bound<'_, PyAny>>,
    kwargs: Option<&Bound<'_, PyDict>>,
    explain: bool,
) -> PyResult<TextFixerConfig> {
    let mut out = match config {
        None => TextFixerConfig {
            explain,
            ..Default::default()
        },
        Some(config) => {
            let field = |i: usize| config.get_item(i);
            let flag = |i: usize| field(i)?.is_truthy();
            TextFixerConfig {
                unescape_html: parse_unescape_html(&field(0)?)?,
                remove_terminal_escapes: flag(1)?,
                fix_encoding: flag(2)?,
                restore_byte_a0: flag(3)?,
                replace_lossy_sequences: flag(4)?,
                decode_inconsistent_utf8: flag(5)?,
                fix_c1_controls: flag(6)?,
                fix_latin_ligatures: flag(7)?,
                fix_character_width: flag(8)?,
                uncurl_quotes: flag(9)?,
                fix_line_breaks: flag(10)?,
                fix_surrogates: flag(11)?,
                remove_control_chars: flag(12)?,
                normalization: parse_normalization(&field(13)?)?,
                max_decode_length: field(14)?.extract()?,
                explain: flag(15)?,
                surrogates_escaped: false,
            }
        }
    };
    if let Some(kwargs) = kwargs {
        for (k, v) in kwargs.iter() {
            let key: Cow<'_, str> = k.extract()?;
            match key.as_ref() {
                "fix_entities" => {
                    PyErr::warn(
                        py,
                        &py.get_type::<PyDeprecationWarning>(),
                        c"`fix_entities` has been renamed to `unescape_html`",
                        1,
                    )?;
                    out.unescape_html = parse_unescape_html(&v)?;
                }
                "unescape_html" => out.unescape_html = parse_unescape_html(&v)?,
                "remove_terminal_escapes" => out.remove_terminal_escapes = v.is_truthy()?,
                "fix_encoding" => out.fix_encoding = v.is_truthy()?,
                "restore_byte_a0" => out.restore_byte_a0 = v.is_truthy()?,
                "replace_lossy_sequences" => out.replace_lossy_sequences = v.is_truthy()?,
                "decode_inconsistent_utf8" => out.decode_inconsistent_utf8 = v.is_truthy()?,
                "fix_c1_controls" => out.fix_c1_controls = v.is_truthy()?,
                "fix_latin_ligatures" => out.fix_latin_ligatures = v.is_truthy()?,
                "fix_character_width" => out.fix_character_width = v.is_truthy()?,
                "uncurl_quotes" => out.uncurl_quotes = v.is_truthy()?,
                "fix_line_breaks" => out.fix_line_breaks = v.is_truthy()?,
                "fix_surrogates" => out.fix_surrogates = v.is_truthy()?,
                "remove_control_chars" => out.remove_control_chars = v.is_truthy()?,
                "normalization" => out.normalization = parse_normalization(&v)?,
                "max_decode_length" => out.max_decode_length = v.extract()?,
                "explain" => out.explain = v.is_truthy()?,
                other => {
                    return Err(PyTypeError::new_err(format!(
                        "Got unexpected field names: ['{other}']"
                    )));
                }
            }
        }
    }
    Ok(out)
}

/// Run `f` on the text, releasing the GIL if the text is long.
fn run<T: Send>(py: Python<'_>, text: &str, f: impl FnOnce(&str) -> T + Send) -> T {
    if text.len() > RELEASE_GIL_LEN {
        py.allow_threads(|| f(text))
    } else {
        f(text)
    }
}

type Steps = Vec<(&'static str, &'static str)>;

fn steps_to_tuples(steps: Vec<ExplanationStep>) -> Steps {
    steps.into_iter().map(|s| (s.action, s.parameter)).collect()
}

/// Given Unicode text as input, fix inconsistencies and glitches in it,
/// such as mojibake (text that was decoded in the wrong encoding).
#[pyfunction]
#[pyo3(signature = (text, config=None, **kwargs))]
fn fix_text<'py>(
    py: Python<'py>,
    text: &Bound<'py, PyAny>,
    config: Option<&Bound<'py, PyAny>>,
    kwargs: Option<&Bound<'py, PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let s = check_pystring(text)?;
    // Fast path: default config, no kwargs, valid UTF-8 (no lone surrogates).
    if config.is_none() && kwargs.is_none() {
        if let Ok(raw) = s.to_str() {
            let cfg = TextFixerConfig::no_explain();
            return match run(py, raw, |t| fix_text_changed(t, &cfg)) {
                None => Ok(s.into_any()),
                Some(fixed) => Ok(PyString::new(py, &fixed).into_any()),
            };
        }
    }
    let t = extract_text(&s)?;
    let mut config = parse_config_with_kwargs(py, config, kwargs, false)?;
    config.surrogates_escaped = t.escaped;
    match run(py, &t.text, |s| fix_text_changed(s, &config)) {
        // Unchanged text comes back as the same object, without a copy.
        None => Ok(s.into_any()),
        Some(fixed) => to_python(py, &fixed, t.escaped && !config.fix_surrogates),
    }
}

/// The fixed text, or None if fixing leaves it unchanged.
fn fix_text_changed(text: &str, config: &TextFixerConfig) -> Option<String> {
    match ftfy_rs::fix_text_cow(text, config) {
        Cow::Borrowed(_) => None,
        Cow::Owned(fixed) => Some(fixed),
    }
}

/// Batches with less text than this are fixed on the calling thread, where
/// handing work to other threads would cost more than it saves.
const PARALLEL_MIN_LEN: usize = 64 * 1024;

/// Fix many texts at once, in parallel, with the GIL released. Equivalent to
/// `[fix_text(t, config) for t in texts]`.
#[pyfunction]
#[pyo3(signature = (texts, config=None, **kwargs))]
fn fix_texts<'py>(
    py: Python<'py>,
    texts: &Bound<'py, PyAny>,
    config: Option<&Bound<'py, PyAny>>,
    kwargs: Option<&Bound<'py, PyDict>>,
) -> PyResult<Bound<'py, PyList>> {
    let config = parse_config_with_kwargs(py, config, kwargs, false)?;
    let hint = texts.len().unwrap_or(0);
    let mut strings = Vec::with_capacity(hint);
    for (i, item) in texts.try_iter()?.enumerate() {
        let item = item?;
        match item.downcast_into::<PyString>() {
            Ok(s) => strings.push(s),
            Err(err) => {
                let item = err.into_inner();
                let kind = item.get_type().name()?;
                return Err(if item.is_instance_of::<PyBytes>() {
                    PyUnicodeError::new_err(format!(
                        "fix_texts got bytes at index {i}; decode them to str first"
                    ))
                } else {
                    PyTypeError::new_err(format!("fix_texts expects str, got {kind} at index {i}"))
                });
            }
        }
    }
    let mut extracted = Vec::with_capacity(strings.len());
    let mut total_len = 0usize;
    for s in &strings {
        let t = extract_text(s)?;
        total_len += t.text.len();
        extracted.push(t);
    }

    let fix_one = |t: &Text| {
        if t.escaped {
            let cfg = TextFixerConfig {
                surrogates_escaped: true,
                ..config.clone()
            };
            fix_text_changed(&t.text, &cfg)
        } else {
            fix_text_changed(&t.text, &config)
        }
    };
    let fixed: Vec<Option<String>> = if total_len < PARALLEL_MIN_LEN {
        extracted.iter().map(fix_one).collect()
    } else {
        py.allow_threads(|| extracted.par_iter().map(fix_one).collect())
    };

    let mut out_items = Vec::with_capacity(strings.len());
    for ((original, t), fixed) in strings.iter().zip(&extracted).zip(fixed) {
        match fixed {
            None => out_items.push(original.clone().into_any()),
            Some(fixed) => {
                out_items.push(to_python(py, &fixed, t.escaped && !config.fix_surrogates)?)
            }
        }
    }
    PyList::new(py, out_items)
}

/// Fix text as a single segment, discarding the explanation.
#[pyfunction]
#[pyo3(signature = (text, config=None, **kwargs))]
fn fix_text_segment<'py>(
    py: Python<'py>,
    text: &Bound<'py, PyAny>,
    config: Option<&Bound<'py, PyAny>>,
    kwargs: Option<&Bound<'py, PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let s = check_pystring(text)?;
    let t = extract_text(&s)?;
    let mut config = parse_config_with_kwargs(py, config, kwargs, false)?;
    config.surrogates_escaped = t.escaped;
    let fixed = run(py, &t.text, |s| ftfy_rs::fix_text_segment(s, &config));
    to_python(py, &fixed, t.escaped && !config.fix_surrogates)
}

#[pyfunction]
#[pyo3(signature = (text, config=None, **kwargs))]
fn fix_and_explain<'py>(
    py: Python<'py>,
    text: &Bound<'py, PyAny>,
    config: Option<&Bound<'py, PyAny>>,
    kwargs: Option<&Bound<'py, PyDict>>,
) -> PyResult<(Bound<'py, PyAny>, Option<Steps>)> {
    let s = check_pystring(text)?;
    let t = extract_text(&s)?;
    let mut config = parse_config_with_kwargs(py, config, kwargs, true)?;
    config.surrogates_escaped = t.escaped;
    let (fixed, steps) = run(py, &t.text, |s| ftfy_rs::fix_and_explain(s, &config));
    let restore = t.escaped && !config.fix_surrogates;
    Ok((to_python(py, &fixed, restore)?, steps.map(steps_to_tuples)))
}

#[pyfunction]
#[pyo3(signature = (text, config=None, **kwargs))]
fn fix_encoding_and_explain<'py>(
    py: Python<'py>,
    text: &Bound<'py, PyAny>,
    config: Option<&Bound<'py, PyAny>>,
    kwargs: Option<&Bound<'py, PyDict>>,
) -> PyResult<(Bound<'py, PyAny>, Steps)> {
    let s = check_pystring(text)?;
    let t = extract_text(&s)?;
    let config = parse_config_with_kwargs(py, config, kwargs, true)?;
    let (fixed, steps) = run(py, &t.text, |s| {
        ftfy_rs::fix_encoding_and_explain(s, &config)
    });
    Ok((to_python(py, &fixed, t.escaped)?, steps_to_tuples(steps)))
}

/// Apply just the encoding-fixing steps of ftfy to this text.
#[pyfunction]
#[pyo3(signature = (text, config=None, **kwargs))]
fn fix_encoding<'py>(
    py: Python<'py>,
    text: &Bound<'py, PyAny>,
    config: Option<&Bound<'py, PyAny>>,
    kwargs: Option<&Bound<'py, PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let s = check_pystring(text)?;
    let t = extract_text(&s)?;
    let config = parse_config_with_kwargs(py, config, kwargs, false)?;
    let fixed = run(py, &t.text, |s| ftfy_rs::fix_encoding(s, &config));
    to_python(py, &fixed, t.escaped)
}

/// Apply a str -> str fixer, returning the original object if it's unchanged.
fn apply_fixer<'py>(
    py: Python<'py>,
    text: &Bound<'py, PyString>,
    fixer: fn(&str) -> Cow<'_, str>,
) -> PyResult<Bound<'py, PyAny>> {
    let t = extract_text(text)?;
    match fixer(&t.text) {
        Cow::Borrowed(_) => Ok(text.clone().into_any()),
        Cow::Owned(fixed) => to_python(py, &fixed, t.escaped),
    }
}

macro_rules! text_fixers {
    ($($name:ident),* $(,)?) => {
        $(
            #[pyfunction]
            fn $name<'py>(py: Python<'py>, text: &Bound<'py, PyString>) -> PyResult<Bound<'py, PyAny>> {
                apply_fixer(py, text, fixes::$name)
            }
        )*
    };
}

text_fixers!(
    unescape_html,
    remove_terminal_escapes,
    uncurl_quotes,
    fix_latin_ligatures,
    fix_character_width,
    fix_line_breaks,
    remove_control_chars,
    decode_inconsistent_utf8,
    fix_c1_controls,
);

#[pyfunction]
fn fix_surrogates<'py>(
    py: Python<'py>,
    text: &Bound<'py, PyString>,
) -> PyResult<Bound<'py, PyAny>> {
    // Without escaped surrogates in the input there's nothing to fix, and
    // afterwards none are left, so characters in the escape range are real.
    let t = extract_text(text)?;
    match fixes::fix_escaped_surrogates(&t.text) {
        Cow::Borrowed(_) => Ok(text.clone().into_any()),
        Cow::Owned(fixed) => to_python(py, &fixed, false),
    }
}

#[pyfunction]
fn restore_byte_a0<'py>(py: Python<'py>, byts: &[u8]) -> Bound<'py, PyBytes> {
    PyBytes::new(py, &fixes::restore_byte_a0(byts))
}

#[pyfunction]
fn replace_lossy_sequences<'py>(py: Python<'py>, byts: &[u8]) -> Bound<'py, PyBytes> {
    PyBytes::new(py, &fixes::replace_lossy_sequences(byts))
}

#[pyfunction]
fn badness(text: &Bound<'_, PyString>) -> PyResult<usize> {
    Ok(ftfy_rs::badness(&extract_text(text)?.text))
}

#[pyfunction]
fn is_bad(text: &Bound<'_, PyString>) -> PyResult<bool> {
    Ok(ftfy_rs::is_bad(&extract_text(text)?.text))
}

#[pyfunction]
fn possible_encoding(text: &Bound<'_, PyString>, encoding: &str) -> PyResult<bool> {
    ftfy_rs::possible_encoding(&extract_text(text)?.text, encoding)
        .ok_or_else(|| PyKeyError::new_err(encoding.to_string()))
}

/// Characters whose normalization an older Unicode version could disagree
/// with, if it doesn't have them.
#[pyfunction]
fn _normalization_candidates() -> Vec<char> {
    ftfy_rs::normalize::candidates()
}

/// Tell normalization which characters the running Python's `unicodedata`
/// doesn't know, so it can leave them alone as Python does.
#[pyfunction]
fn _set_unassigned(chars: Vec<char>) -> bool {
    ftfy_rs::normalize::set_unassigned(chars)
}

#[pymodule]
fn _native(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(fix_text, m)?)?;
    m.add_function(wrap_pyfunction!(fix_texts, m)?)?;
    m.add_function(wrap_pyfunction!(fix_text_segment, m)?)?;
    m.add_function(wrap_pyfunction!(fix_and_explain, m)?)?;
    m.add_function(wrap_pyfunction!(fix_encoding_and_explain, m)?)?;
    m.add_function(wrap_pyfunction!(fix_encoding, m)?)?;
    m.add_function(wrap_pyfunction!(unescape_html, m)?)?;
    m.add_function(wrap_pyfunction!(remove_terminal_escapes, m)?)?;
    m.add_function(wrap_pyfunction!(uncurl_quotes, m)?)?;
    m.add_function(wrap_pyfunction!(fix_latin_ligatures, m)?)?;
    m.add_function(wrap_pyfunction!(fix_character_width, m)?)?;
    m.add_function(wrap_pyfunction!(fix_line_breaks, m)?)?;
    m.add_function(wrap_pyfunction!(fix_surrogates, m)?)?;
    m.add_function(wrap_pyfunction!(remove_control_chars, m)?)?;
    m.add_function(wrap_pyfunction!(decode_inconsistent_utf8, m)?)?;
    m.add_function(wrap_pyfunction!(fix_c1_controls, m)?)?;
    m.add_function(wrap_pyfunction!(restore_byte_a0, m)?)?;
    m.add_function(wrap_pyfunction!(replace_lossy_sequences, m)?)?;
    m.add_function(wrap_pyfunction!(badness, m)?)?;
    m.add_function(wrap_pyfunction!(is_bad, m)?)?;
    m.add_function(wrap_pyfunction!(possible_encoding, m)?)?;
    m.add_function(wrap_pyfunction!(_normalization_candidates, m)?)?;
    m.add_function(wrap_pyfunction!(_set_unassigned, m)?)?;
    Ok(())
}
