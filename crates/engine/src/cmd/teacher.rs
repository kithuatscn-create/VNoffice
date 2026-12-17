//! Vwrite's Teacher tab (Giáo viên): reading a number in Vietnamese words, and one-click exam
//! formatting as Vietnamese schools and offices lay documents out (Nghị định 30/2020/NĐ-CP).
//! Numbering questions and answer options lives with the paragraph tools (`para.rs`).

use serde_json::{Value, json};

use super::sel_result;
use crate::{CmdError, CmdResult, CommandSpec, Session, p};

/// Centimetres in points.
const CM: f32 = 72.0 / 2.54;

/// Nghị định 30/2020/NĐ-CP margins in centimetres: top, bottom, left, right (2 / 2 / 3 / 1.5 cm,
/// inside the decree's ranges of 2–2.5, 2–2.5, 3–3.5 and 1.5–2 cm).
pub const DECREE_30_MARGINS_CM: (f32, f32, f32, f32) = (2.0, 2.0, 3.0, 1.5);

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("teacher.numberToWords", "Number to Words", "Teacher › Tools", number_to_words_cmd).params(
            r#"{"dong"?: bool (end with "đồng"), "le"?: bool ("lẻ" instead of "linh"), "text"?: string (read this instead of the selection; nothing is changed)}"#,
        ),
        CommandSpec::new("teacher.examFormat", "Exam Format", "Teacher › Tools", exam_format)
            .params(r#"{} → A4 portrait, margins 2 / 2 / 3 / 1.5 cm (top, bottom, left, right), the whole document in Times New Roman 14 pt"#),
    ]
}

/// `teacher.numberToWords`: the selected number in Vietnamese words, replacing the selection.
fn number_to_words_cmd(s: &mut Session, v: &Value) -> CmdResult {
    let dong = p::bool(v, "dong").unwrap_or(false);
    let le = p::bool(v, "le").unwrap_or(false);
    if let Some(text) = p::str(v, "text") {
        let words = read_vietnamese(text, dong, le).ok_or_else(|| CmdError::Params(format!("`{text}` is not a number")))?;
        return Ok(json!({ "words": words }));
    }
    let selected = s.selected_text();
    let words = read_vietnamese(&selected, dong, le)
        .ok_or_else(|| CmdError::Failed("Hãy chọn một số (ví dụ 1.250.000) để đổi thành chữ.".into()))?;
    s.run("text.insert", &json!({ "text": words }))?;
    sel_result(s)
}

/// `teacher.examFormat`: A4 portrait, the decree's margins, Times New Roman 14 pt throughout. The
/// selection is put back afterwards.
fn exam_format(s: &mut Session, _v: &Value) -> CmdResult {
    let keep = s.sel.clone();
    s.run("select.all", &json!({"whole": true}))?;
    s.run("layout.size", &json!({"name": "A4"}))?;
    s.run("layout.orientation", &json!({"value": "portrait"}))?;
    let (top, bottom, left, right) = DECREE_30_MARGINS_CM;
    s.run("layout.margins", &json!({"top": top * CM, "bottom": bottom * CM, "left": left * CM, "right": right * CM}))?;
    s.run("format.font", &json!({"name": "Times New Roman"}))?;
    s.run("format.size", &json!({"size": 14.0}))?;
    s.sel = keep;
    sel_result(s)
}

const DIGITS: [&str; 10] = ["không", "một", "hai", "ba", "bốn", "năm", "sáu", "bảy", "tám", "chín"];

/// The scale words of each group of three digits, from the right.
const SCALES: [&str; 7] = ["", "nghìn", "triệu", "tỷ", "nghìn tỷ", "triệu tỷ", "tỷ tỷ"];

/// Three digits (`0..=999`) in words. `full` reads the hundreds even when they are zero ("không
/// trăm"), as a group after a larger one does; `le` says "lẻ" for the empty tens instead of "linh".
fn read_group(n: u64, full: bool, le: bool, out: &mut Vec<&'static str>) {
    let (h, t, u) = ((n / 100) as usize, ((n / 10) % 10) as usize, (n % 10) as usize);
    let hundreds = full || h > 0;
    if hundreds {
        out.push(DIGITS[h]);
        out.push("trăm");
    }
    match t {
        0 => {
            if u > 0 {
                if hundreds {
                    out.push(if le { "lẻ" } else { "linh" });
                }
                out.push(DIGITS[u]);
            }
        }
        1 => {
            out.push("mười");
            match u {
                0 => {}
                5 => out.push("lăm"),
                _ => out.push(DIGITS[u]),
            }
        }
        _ => {
            out.push(DIGITS[t]);
            out.push("mươi");
            match u {
                0 => {}
                1 => out.push("mốt"),
                4 => out.push("tư"),
                5 => out.push("lăm"),
                _ => out.push(DIGITS[u]),
            }
        }
    }
}

/// A whole number in Vietnamese words, lower case: 1250000 → "một triệu hai trăm năm mươi nghìn".
pub fn integer_words(n: u64, le: bool) -> String {
    if n == 0 {
        return DIGITS[0].to_string();
    }
    let mut groups = Vec::new();
    let mut rest = n;
    while rest > 0 {
        groups.push(rest % 1000);
        rest /= 1000;
    }
    let mut out: Vec<&'static str> = Vec::new();
    let top = groups.len() - 1;
    for i in (0..groups.len()).rev() {
        let g = groups[i];
        if g == 0 {
            continue;
        }
        read_group(g, i != top, le, &mut out);
        if let Some(scale) = SCALES.get(i).copied().filter(|s| !s.is_empty()) {
            out.push(scale);
        }
    }
    out.join(" ")
}

/// `text` read as a number in Vietnamese words with a capital first letter, or `None` when it is
/// not a number. Dots and spaces group thousands (1.250.000); a comma marks the decimals (12,5 →
/// "Mười hai phẩy năm"); a leading minus reads "âm"; a trailing "đ", "đồng" or "VNĐ" is ignored.
/// `dong` ends the words with "đồng".
pub fn read_vietnamese(text: &str, dong: bool, le: bool) -> Option<String> {
    let mut t = text.trim().to_string();
    for suffix in ["đồng", "Đồng", "VNĐ", "vnđ", "VND", "vnd", "đ", "Đ"] {
        if let Some(rest) = t.strip_suffix(suffix) {
            t = rest.trim_end().to_string();
            break;
        }
    }
    let (negative, body) = match t.strip_prefix('-') {
        Some(rest) => (true, rest.trim_start()),
        None => (false, t.as_str()),
    };
    let (int_part, frac_part) = match body.split_once(',') {
        Some((a, b)) => (a, Some(b)),
        None => (body, None),
    };
    let int_digits: String = int_part.chars().filter(|c| !matches!(c, '.' | ' ' | '\u{a0}' | '\u{202f}')).collect();
    if int_digits.is_empty() || int_digits.len() > 19 || !int_digits.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let n: u64 = int_digits.parse().ok()?;
    let mut words = String::new();
    if negative {
        words.push_str("âm ");
    }
    words.push_str(&integer_words(n, le));
    if let Some(frac) = frac_part {
        let frac = frac.trim();
        if frac.is_empty() || frac.len() > 18 || !frac.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        words.push_str(" phẩy");
        let zeros = frac.chars().take_while(|c| *c == '0').count();
        for _ in 0..zeros {
            words.push_str(" không");
        }
        let rest = &frac[zeros..];
        if !rest.is_empty() {
            let m: u64 = rest.parse().ok()?;
            words.push(' ');
            words.push_str(&integer_words(m, le));
        }
    }
    if dong {
        words.push_str(" đồng");
    }
    let mut chars = words.chars();
    let first = chars.next()?;
    Some(first.to_uppercase().chain(chars).collect())
}


/// A legacy Vietnamese encoding text may be typed in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Legacy {
    /// TCVN3 (ABC): one byte per letter, the `.Vn…` fonts (`.VnTime`, `.VnArial`; `…H` for capitals).
    Tcvn3,
    /// VNI Windows: a letter and a tone byte, the `VNI-…` fonts (`VNI-Times`, `VNI-Helve`).
    Vni,
}

/// The legacy encoding a font name says its text is in: `.Vn…` fonts are TCVN3, `VNI-…` fonts VNI.
pub fn legacy_kind(font: &str) -> Option<Legacy> {
    let f = font.trim().to_lowercase();
    if f.starts_with(".vn") {
        Some(Legacy::Tcvn3)
    } else if f.starts_with("vni-") || f.starts_with("vni ") {
        Some(Legacy::Vni)
    } else {
        None
    }
}

/// Whether a TCVN3 font draws every letter as a capital (`.VnTimeH`, `.VnArialH`): its text is
/// upper-cased when it is converted.
pub fn capitals_font(font: &str) -> bool {
    let f = font.trim();
    f.to_lowercase().starts_with(".vn") && f.ends_with('H')
}

/// The Unicode font that takes a legacy font's place: Arial for the sans-serif families, else
/// Times New Roman. `None` for a font that is not a legacy one.
pub fn replacement_font(font: &str) -> Option<&'static str> {
    legacy_kind(font)?;
    let f = font.to_lowercase();
    let sans = ["arial", "helve", "univers", "avant", "swiss", "tahoma", "verdana", "sans"].iter().any(|k| f.contains(k));
    Some(if sans { "Arial" } else { "Times New Roman" })
}

/// `text` from `kind` to Unicode. Characters that are not part of the encoding stay as they are.
pub fn convert_legacy(text: &str, kind: Legacy) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match kind {
            Legacy::Tcvn3 => {
                out.push(TCVN3.iter().find(|(from, _)| *from == c).map_or(c, |(_, to)| *to));
                i += 1;
            }
            Legacy::Vni => {
                let mut matched = None;
                for (from, to) in VNI {
                    let mut it = from.chars();
                    let (Some(a), b) = (it.next(), it.next()) else { continue };
                    let fits = match b {
                        Some(b) => a == c && chars.get(i + 1) == Some(&b),
                        None => a == c,
                    };
                    if fits {
                        matched = Some((*to, if b.is_some() { 2 } else { 1 }));
                        break;
                    }
                }
                match matched {
                    Some((to, n)) => {
                        out.push(to);
                        i += n;
                    }
                    None => {
                        out.push(c);
                        i += 1;
                    }
                }
            }
        }
    }
    out
}

/// TCVN3 (ABC) code points, as Windows-1252 text, and the Unicode letters they stand for (vietunicode.sourceforge.net/charset).
const TCVN3: &[(char, char)] = &[
    ('\u{a2}', '\u{c2}'),
    ('\u{a3}', '\u{ca}'),
    ('\u{a4}', '\u{d4}'),
    ('\u{b5}', '\u{e0}'),
    ('\u{b8}', '\u{e1}'),
    ('\u{a9}', '\u{e2}'),
    ('\u{b7}', '\u{e3}'),
    ('\u{cc}', '\u{e8}'),
    ('\u{d0}', '\u{e9}'),
    ('\u{aa}', '\u{ea}'),
    ('\u{d7}', '\u{ec}'),
    ('\u{dd}', '\u{ed}'),
    ('\u{df}', '\u{f2}'),
    ('\u{e3}', '\u{f3}'),
    ('\u{ab}', '\u{f4}'),
    ('\u{e2}', '\u{f5}'),
    ('\u{ef}', '\u{f9}'),
    ('\u{f3}', '\u{fa}'),
    ('\u{a1}', '\u{102}'),
    ('\u{a8}', '\u{103}'),
    ('\u{a7}', '\u{110}'),
    ('\u{ae}', '\u{111}'),
    ('\u{dc}', '\u{129}'),
    ('\u{f2}', '\u{169}'),
    ('\u{a5}', '\u{1a0}'),
    ('\u{ac}', '\u{1a1}'),
    ('\u{a6}', '\u{1af}'),
    ('\u{ad}', '\u{1b0}'),
    ('\u{b9}', '\u{1ea1}'),
    ('\u{b6}', '\u{1ea3}'),
    ('\u{ca}', '\u{1ea5}'),
    ('\u{c7}', '\u{1ea7}'),
    ('\u{c8}', '\u{1ea9}'),
    ('\u{c9}', '\u{1eab}'),
    ('\u{cb}', '\u{1ead}'),
    ('\u{be}', '\u{1eaf}'),
    ('\u{bb}', '\u{1eb1}'),
    ('\u{bc}', '\u{1eb3}'),
    ('\u{bd}', '\u{1eb5}'),
    ('\u{c6}', '\u{1eb7}'),
    ('\u{d1}', '\u{1eb9}'),
    ('\u{ce}', '\u{1ebb}'),
    ('\u{cf}', '\u{1ebd}'),
    ('\u{d5}', '\u{1ebf}'),
    ('\u{d2}', '\u{1ec1}'),
    ('\u{d3}', '\u{1ec3}'),
    ('\u{d4}', '\u{1ec5}'),
    ('\u{d6}', '\u{1ec7}'),
    ('\u{d8}', '\u{1ec9}'),
    ('\u{de}', '\u{1ecb}'),
    ('\u{e4}', '\u{1ecd}'),
    ('\u{e1}', '\u{1ecf}'),
    ('\u{e8}', '\u{1ed1}'),
    ('\u{e5}', '\u{1ed3}'),
    ('\u{e6}', '\u{1ed5}'),
    ('\u{e7}', '\u{1ed7}'),
    ('\u{e9}', '\u{1ed9}'),
    ('\u{ed}', '\u{1edb}'),
    ('\u{ea}', '\u{1edd}'),
    ('\u{eb}', '\u{1edf}'),
    ('\u{ec}', '\u{1ee1}'),
    ('\u{ee}', '\u{1ee3}'),
    ('\u{f4}', '\u{1ee5}'),
    ('\u{f1}', '\u{1ee7}'),
    ('\u{f8}', '\u{1ee9}'),
    ('\u{f5}', '\u{1eeb}'),
    ('\u{f6}', '\u{1eed}'),
    ('\u{f7}', '\u{1eef}'),
    ('\u{f9}', '\u{1ef1}'),
    ('\u{fa}', '\u{1ef3}'),
    ('\u{fe}', '\u{1ef5}'),
    ('\u{fb}', '\u{1ef7}'),
    ('\u{fc}', '\u{1ef9}'),
];

/// VNI Windows sequences (one or two Windows-1252 characters) and the Unicode letters they stand for, longest first.
const VNI: &[(&str, char)] = &[
    ("A\u{d8}", '\u{c0}'),
    ("A\u{d9}", '\u{c1}'),
    ("A\u{c2}", '\u{c2}'),
    ("A\u{d5}", '\u{c3}'),
    ("E\u{d8}", '\u{c8}'),
    ("E\u{d9}", '\u{c9}'),
    ("E\u{c2}", '\u{ca}'),
    ("O\u{d8}", '\u{d2}'),
    ("O\u{d9}", '\u{d3}'),
    ("O\u{c2}", '\u{d4}'),
    ("O\u{d5}", '\u{d5}'),
    ("U\u{d8}", '\u{d9}'),
    ("U\u{d9}", '\u{da}'),
    ("Y\u{d9}", '\u{dd}'),
    ("a\u{f8}", '\u{e0}'),
    ("a\u{f9}", '\u{e1}'),
    ("a\u{e2}", '\u{e2}'),
    ("a\u{f5}", '\u{e3}'),
    ("e\u{f8}", '\u{e8}'),
    ("e\u{f9}", '\u{e9}'),
    ("e\u{e2}", '\u{ea}'),
    ("o\u{f8}", '\u{f2}'),
    ("o\u{f9}", '\u{f3}'),
    ("o\u{e2}", '\u{f4}'),
    ("o\u{f5}", '\u{f5}'),
    ("u\u{f8}", '\u{f9}'),
    ("u\u{f9}", '\u{fa}'),
    ("y\u{f9}", '\u{fd}'),
    ("A\u{ca}", '\u{102}'),
    ("a\u{ea}", '\u{103}'),
    ("U\u{d5}", '\u{168}'),
    ("u\u{f5}", '\u{169}'),
    ("A\u{cf}", '\u{1ea0}'),
    ("a\u{ef}", '\u{1ea1}'),
    ("A\u{db}", '\u{1ea2}'),
    ("a\u{fb}", '\u{1ea3}'),
    ("A\u{c1}", '\u{1ea4}'),
    ("a\u{e1}", '\u{1ea5}'),
    ("A\u{c0}", '\u{1ea6}'),
    ("a\u{e0}", '\u{1ea7}'),
    ("A\u{c5}", '\u{1ea8}'),
    ("a\u{e5}", '\u{1ea9}'),
    ("A\u{c3}", '\u{1eaa}'),
    ("a\u{e3}", '\u{1eab}'),
    ("A\u{c4}", '\u{1eac}'),
    ("a\u{e4}", '\u{1ead}'),
    ("A\u{c9}", '\u{1eae}'),
    ("a\u{e9}", '\u{1eaf}'),
    ("A\u{c8}", '\u{1eb0}'),
    ("a\u{e8}", '\u{1eb1}'),
    ("A\u{da}", '\u{1eb2}'),
    ("a\u{fa}", '\u{1eb3}'),
    ("A\u{dc}", '\u{1eb4}'),
    ("a\u{fc}", '\u{1eb5}'),
    ("A\u{cb}", '\u{1eb6}'),
    ("a\u{eb}", '\u{1eb7}'),
    ("E\u{cf}", '\u{1eb8}'),
    ("e\u{ef}", '\u{1eb9}'),
    ("E\u{db}", '\u{1eba}'),
    ("e\u{fb}", '\u{1ebb}'),
    ("E\u{d5}", '\u{1ebc}'),
    ("e\u{f5}", '\u{1ebd}'),
    ("E\u{c1}", '\u{1ebe}'),
    ("e\u{e1}", '\u{1ebf}'),
    ("E\u{c0}", '\u{1ec0}'),
    ("e\u{e0}", '\u{1ec1}'),
    ("E\u{c5}", '\u{1ec2}'),
    ("e\u{e5}", '\u{1ec3}'),
    ("E\u{c3}", '\u{1ec4}'),
    ("e\u{e3}", '\u{1ec5}'),
    ("E\u{c4}", '\u{1ec6}'),
    ("e\u{e4}", '\u{1ec7}'),
    ("O\u{cf}", '\u{1ecc}'),
    ("o\u{ef}", '\u{1ecd}'),
    ("O\u{db}", '\u{1ece}'),
    ("o\u{fb}", '\u{1ecf}'),
    ("O\u{c1}", '\u{1ed0}'),
    ("o\u{e1}", '\u{1ed1}'),
    ("O\u{c0}", '\u{1ed2}'),
    ("o\u{e0}", '\u{1ed3}'),
    ("O\u{c5}", '\u{1ed4}'),
    ("o\u{e5}", '\u{1ed5}'),
    ("O\u{c3}", '\u{1ed6}'),
    ("o\u{e3}", '\u{1ed7}'),
    ("O\u{c4}", '\u{1ed8}'),
    ("o\u{e4}", '\u{1ed9}'),
    ("\u{d4}\u{d9}", '\u{1eda}'),
    ("\u{f4}\u{f9}", '\u{1edb}'),
    ("\u{d4}\u{d8}", '\u{1edc}'),
    ("\u{f4}\u{f8}", '\u{1edd}'),
    ("\u{d4}\u{db}", '\u{1ede}'),
    ("\u{f4}\u{fb}", '\u{1edf}'),
    ("\u{d4}\u{d5}", '\u{1ee0}'),
    ("\u{f4}\u{f5}", '\u{1ee1}'),
    ("\u{d4}\u{cf}", '\u{1ee2}'),
    ("\u{f4}\u{ef}", '\u{1ee3}'),
    ("U\u{cf}", '\u{1ee4}'),
    ("u\u{ef}", '\u{1ee5}'),
    ("U\u{db}", '\u{1ee6}'),
    ("u\u{fb}", '\u{1ee7}'),
    ("\u{d6}\u{d9}", '\u{1ee8}'),
    ("\u{f6}\u{f9}", '\u{1ee9}'),
    ("\u{d6}\u{d8}", '\u{1eea}'),
    ("\u{f6}\u{f8}", '\u{1eeb}'),
    ("\u{d6}\u{db}", '\u{1eec}'),
    ("\u{f6}\u{fb}", '\u{1eed}'),
    ("\u{d6}\u{d5}", '\u{1eee}'),
    ("\u{f6}\u{f5}", '\u{1eef}'),
    ("\u{d6}\u{cf}", '\u{1ef0}'),
    ("\u{f6}\u{ef}", '\u{1ef1}'),
    ("Y\u{d8}", '\u{1ef2}'),
    ("y\u{f8}", '\u{1ef3}'),
    ("Y\u{db}", '\u{1ef6}'),
    ("y\u{fb}", '\u{1ef7}'),
    ("Y\u{d5}", '\u{1ef8}'),
    ("y\u{f5}", '\u{1ef9}'),
    ("\u{d1}", '\u{110}'),
    ("\u{f1}", '\u{111}'),
    ("\u{d3}", '\u{128}'),
    ("\u{f3}", '\u{129}'),
    ("\u{d4}", '\u{1a0}'),
    ("\u{f4}", '\u{1a1}'),
    ("\u{d6}", '\u{1af}'),
    ("\u{f6}", '\u{1b0}'),
    ("\u{c6}", '\u{1ec8}'),
    ("\u{e6}", '\u{1ec9}'),
    ("\u{d2}", '\u{1eca}'),
    ("\u{f2}", '\u{1ecb}'),
    ("\u{ce}", '\u{1ef4}'),
    ("\u{ee}", '\u{1ef5}'),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn w(n: u64) -> String {
        integer_words(n, false)
    }

    #[test]
    fn small_numbers() {
        assert_eq!(w(0), "không");
        assert_eq!(w(5), "năm");
        assert_eq!(w(10), "mười");
        assert_eq!(w(11), "mười một");
        assert_eq!(w(15), "mười lăm");
        assert_eq!(w(20), "hai mươi");
        assert_eq!(w(21), "hai mươi mốt");
        assert_eq!(w(24), "hai mươi tư");
        assert_eq!(w(25), "hai mươi lăm");
        assert_eq!(w(105), "một trăm linh năm");
        assert_eq!(w(104), "một trăm linh bốn");
        assert_eq!(w(110), "một trăm mười");
        assert_eq!(w(115), "một trăm mười lăm");
        assert_eq!(w(999), "chín trăm chín mươi chín");
        assert_eq!(integer_words(101, true), "một trăm lẻ một");
    }

    #[test]
    fn large_numbers() {
        assert_eq!(w(1_000), "một nghìn");
        assert_eq!(w(1_005), "một nghìn không trăm linh năm");
        assert_eq!(w(1_250_000), "một triệu hai trăm năm mươi nghìn");
        assert_eq!(w(1_000_005), "một triệu không trăm linh năm");
        assert_eq!(w(2_000_000_000), "hai tỷ");
        assert_eq!(w(3_500_021_000), "ba tỷ năm trăm triệu không trăm hai mươi mốt nghìn");
        assert_eq!(w(1_000_000_000_000), "một nghìn tỷ");
    }

    #[test]
    fn reading_text() {
        assert_eq!(read_vietnamese("1250000", false, false).as_deref(), Some("Một triệu hai trăm năm mươi nghìn"));
        assert_eq!(read_vietnamese("1.250.000", true, false).as_deref(), Some("Một triệu hai trăm năm mươi nghìn đồng"));
        assert_eq!(read_vietnamese(" 1 250 000 đ ", true, false).as_deref(), Some("Một triệu hai trăm năm mươi nghìn đồng"));
        assert_eq!(read_vietnamese("12,5", false, false).as_deref(), Some("Mười hai phẩy năm"));
        assert_eq!(read_vietnamese("3,05", false, false).as_deref(), Some("Ba phẩy không năm"));
        assert_eq!(read_vietnamese("-7", false, false).as_deref(), Some("Âm bảy"));
        assert_eq!(read_vietnamese("abc", false, false), None);
        assert_eq!(read_vietnamese("", false, false), None);
    }

    #[test]
    fn legacy_encodings() {
        // "hộp mứt tết" typed in TCVN3.
        assert_eq!(convert_legacy("h\u{e9}p m\u{f8}t t\u{d5}t", Legacy::Tcvn3), "hộp mứt tết");
        // "Tôi đi học" typed in VNI.
        assert_eq!(convert_legacy("To\u{e2}i \u{f1}i ho\u{ef}c", Legacy::Vni), "Tôi đi học");
        assert_eq!(legacy_kind(".VnTime"), Some(Legacy::Tcvn3));
        assert_eq!(legacy_kind("VNI-Times"), Some(Legacy::Vni));
        assert_eq!(legacy_kind("Times New Roman"), None);
        assert!(capitals_font(".VnTimeH"));
        assert_eq!(replacement_font(".VnArial"), Some("Arial"));
        assert_eq!(replacement_font("VNI-Times"), Some("Times New Roman"));
    }
}
