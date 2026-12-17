//! Advanced paragraph tools (#5043): converting and cleaning up paragraphs, like WPS Office's
//! paragraph tools. Each command works on the paragraphs the selection covers, or on the whole
//! document with `scope: "all"`, and runs as one undo step. Deletions respect Track Changes.

use serde_json::{Value, json};

use wordcraft_doc::para::LINE_BREAK;
use wordcraft_doc::{Path, Pos, RevisionKind, StoryRef};

use super::{CmdError, CmdResult, Session, p, sel_result};
use crate::cmd::{has_next_para, new_revision, split_para, track_delete};

/// The maximum number of paragraphs one call may touch: the work, and the blank paragraphs a
/// command can add, stay bounded whatever the document says.
const MAX_TOOL_PARAS: usize = 10_000;

/// Leading spaces one paragraph may gain from an indent, whatever the file's indent says.
const MAX_INDENT_SPACES: usize = 1_000;

/// The scope of a tools command: `{"scope": "selection|all"}`, `selection` by default.
/// `all` selects the whole document first, so the command, its undo step and the result all
/// follow the full selection like any other command.
fn scope_all(s: &mut Session, v: &Value) -> Result<(), CmdError> {
    match p::str(v, "scope").unwrap_or("selection") {
        "selection" => Ok(()),
        "all" => {
            s.run("select.all", &json!({"whole": true}))?;
            Ok(())
        }
        x => Err(CmdError::Params(format!("unknown scope `{x}` (selection|all)"))),
    }
}

/// Refuse a paragraph rewrite that would touch content locked against editing. Commands operate
/// on whole paragraphs, so checking each full paragraph also covers controls outside the exact
/// selection offsets in a selected paragraph.
fn check_target_edits(s: &mut Session, story: StoryRef, paths: &[Path]) -> Result<(), CmdError> {
    let ranges: Vec<(Pos, Pos)> = paths
        .iter()
        .filter_map(|path| {
            let len = s.doc.para(story, path)?.len();
            Some((Pos { story, path: path.clone(), off: 0 }, Pos { story, path: path.clone(), off: len }))
        })
        .collect();
    for (a, b) in ranges {
        crate::cmd::controls::check_edit(s, &a, &b)?;
    }
    Ok(())
}

/// The paragraphs a command runs over, in document order, and the story they are in.
fn targets(s: &Session) -> Result<(StoryRef, Vec<Path>), CmdError> {
    let (a, b) = s.sel.ordered();
    let paths = s.doc.para_paths_in(&a, &b);
    if paths.is_empty() {
        return Err(CmdError::Failed("no paragraphs selected".into()));
    }
    if paths.len() > MAX_TOOL_PARAS {
        return Err(CmdError::Params(format!("select at most {MAX_TOOL_PARAS} paragraphs to process them in one command")));
    }
    Ok((a.story, paths))
}

/// Deletes `a..b` inside one paragraph, recording a tracked deletion when Track Changes is on.
/// Offsets past the paragraph's end are clamped, so the document is never half-edited.
fn delete_in_para(s: &mut Session, story: StoryRef, path: &Path, a: usize, b: usize) -> Result<(), CmdError> {
    let len = s.doc.para(story, path).ok_or_else(|| CmdError::Failed("no paragraph here".into()))?.len();
    let (a, b) = (a.min(b).min(len), b.min(len));
    if a >= b {
        return Ok(());
    }
    let at = |off: usize| Pos { story, path: path.clone(), off };
    crate::cmd::controls::check_delete(s, &at(a), &at(b))?;
    if s.doc.settings.track_changes {
        track_delete(s, &at(a), &at(b))?;
    } else {
        s.doc.delete_range(&at(a), &at(b))?;
    }
    Ok(())
}

/// The deletions to make in one paragraph, as byte ranges, merged where they touch and applied
/// last first so the earlier offsets stay valid.
fn apply_deletions(s: &mut Session, story: StoryRef, path: &Path, mut ranges: Vec<(usize, usize)>) -> Result<(), CmdError> {
    ranges.sort();
    let mut merged: Vec<(usize, usize)> = Vec::new();
    for (a, b) in ranges {
        match merged.last_mut() {
            Some(last) if a <= last.1 => last.1 = last.1.max(b),
            _ => merged.push((a, b)),
        }
    }
    for (a, b) in merged.into_iter().rev() {
        delete_in_para(s, story, path, a, b)?;
    }
    Ok(())
}

/// The characters of the paragraph that are not tracked-deleted, as (byte offset, char). Under
/// Track Changes deleted text stays in `para.text`, so every scan that decides what to delete or
/// count goes through this.
fn live_chars(para: &wordcraft_doc::Paragraph) -> impl Iterator<Item = (usize, char)> + '_ {
    para.run_ranges().filter(|(_, c)| c.del.is_none()).flat_map(|(r, _)| para.text[r.clone()].char_indices().map(move |(i, c)| (r.start + i, c)))
}

/// The byte ranges of every manual line break in the paragraph that is not already deleted.
fn break_ranges(para: &wordcraft_doc::Paragraph) -> Vec<(usize, usize)> {
    live_chars(para).filter(|(_, c)| *c == LINE_BREAK).map(|(i, _)| (i, i + 1)).collect()
}

/// `para.convertBreaks`: every manual line break (Shift+Enter) in the selection becomes a
/// paragraph break. Paragraphs are handled last first: a split only shifts the paths after it.
pub(super) fn convert_breaks(s: &mut Session, v: &Value) -> CmdResult {
    scope_all(s, v)?;
    let (story, paths) = targets(s)?;
    check_target_edits(s, story, &paths)?;
    let breaks: usize = paths.iter().filter_map(|path| s.doc.para(story, path)).map(|p| break_ranges(p).len()).sum();
    if breaks > MAX_TOOL_PARAS {
        return Err(CmdError::Params(format!("convert at most {MAX_TOOL_PARAS} line breaks at once")));
    }
    for path in paths.iter().rev() {
        let Some(para) = s.doc.para(story, path) else { continue };
        for (i, _) in break_ranges(para).into_iter().rev() {
            let new = split_para(s, &Pos { story, path: path.clone(), off: i })?;
            // The break stays at the head of the new paragraph; the paragraph break replaces it.
            delete_in_para(s, story, &new.path, 0, 1)?;
        }
    }
    sel_result(s)
}

/// `para.blankBetween`: insert one empty paragraph between the selected paragraphs; `after`
/// adds one blank paragraph after the last selected paragraph too.
pub(super) fn blank_between(s: &mut Session, v: &Value) -> CmdResult {
    let after = p::bool(v, "after").unwrap_or(false);
    scope_all(s, v)?;
    let (story, paths) = targets(s)?;
    check_target_edits(s, story, &paths)?;
    let count = paths.len().saturating_sub(1) + usize::from(after);
    if count > MAX_TOOL_PARAS {
        return Err(CmdError::Params(format!("insert at most {MAX_TOOL_PARAS} blank paragraphs at once")));
    }
    // Last first, each split at a paragraph's end: a split only shifts the paths after it.
    if after {
        let last = paths.last().ok_or_else(|| CmdError::Failed("no paragraph selected".into()))?;
        let len = s.doc.para(story, last).map(|p| p.len()).unwrap_or(0);
        split_para(s, &Pos { story, path: last.clone(), off: len })?;
    }
    for path in paths[..paths.len().saturating_sub(1)].iter().rev() {
        let len = s.doc.para(story, path).map(|p| p.len()).unwrap_or(0);
        split_para(s, &Pos { story, path: path.clone(), off: len })?;
    }
    sel_result(s)
}

/// `para.separateParagraphs`: every selected paragraph becomes a paragraph of its own with a
/// blank line between them.
pub(super) fn separate_paragraphs(s: &mut Session, v: &Value) -> CmdResult {
    blank_between(s, &json!({"scope": p::str(v, "scope").unwrap_or("selection"), "after": true}))
}

/// `para.removeBlank`: delete every empty paragraph in the selection.
pub(super) fn remove_blank(s: &mut Session, v: &Value) -> CmdResult {
    scope_all(s, v)?;
    let (story, paths) = targets(s)?;
    check_target_edits(s, story, &paths)?;
    // Last first: removing a block leaves the paths before it as they are.
    for path in paths.iter().rev() {
        let Some(para) = s.doc.para(story, path) else { continue };
        // A paragraph must be empty, carry no section break and have a paragraph after it in
        // its container: a story's, part's or cell's last mark can't be removed, and a paragraph
        // before a table can't be joined across it.
        if !para.is_empty() || para.section.is_some() || !has_next_para(s, story, path) {
            continue;
        }
        let next = path.with_last(path.last() + 1);
        let (a, b) = (Pos { story, path: path.clone(), off: 0 }, Pos { story, path: next, off: 0 });
        crate::cmd::controls::check_delete(s, &a, &b)?;
        if s.doc.settings.track_changes {
            track_delete(s, &a, &b)?;
        } else {
            s.doc.remove_block(story, path)?;
        }
    }
    sel_result(s)
}

/// The number of leading spaces in the paragraph's text, deleted ones included (the range
/// `trimLeadingSpaces` deletes).
fn leading_spaces(para: &wordcraft_doc::Paragraph) -> usize {
    para.text.chars().take_while(|c| *c == ' ').count()
}

/// The byte offsets of the paragraph's leading spaces that are not tracked-deleted.
fn live_leading_spaces(para: &wordcraft_doc::Paragraph) -> Vec<usize> {
    live_chars(para).take_while(|(_, c)| *c == ' ').map(|(i, _)| i).collect()
}

/// `para.trimLeadingSpaces`: delete the spaces at the start of each selected paragraph.
pub(super) fn trim_leading(s: &mut Session, v: &Value) -> CmdResult {
    scope_all(s, v)?;
    let (story, paths) = targets(s)?;
    check_target_edits(s, story, &paths)?;
    for path in paths {
        let Some(para) = s.doc.para(story, &path) else { continue };
        let n = leading_spaces(para);
        apply_deletions(s, story, &path, vec![(0, n)])?;
    }
    sel_result(s)
}

/// `para.removeExtraSpaces`: every run of spaces outside the paragraph's start becomes one
/// space. Tabs and page breaks are document structure, not redundant spaces, and stay in place.
/// Leading spaces stay (that is `para.trimLeadingSpaces`).
pub(super) fn remove_extra_spaces(s: &mut Session, v: &Value) -> CmdResult {
    scope_all(s, v)?;
    let (story, paths) = targets(s)?;
    check_target_edits(s, story, &paths)?;
    for path in paths {
        let Some(para) = s.doc.para(story, &path) else { continue };
        // Runs of live spaces (deleted characters are skipped, as if absent). A run at the
        // paragraph's start stays; a run inside the text collapses to its last space, and one
        // that reaches the paragraph's end to its first.
        let mut runs = Vec::new();
        let mut run: Vec<usize> = Vec::new();
        let mut leading = true;
        for (i, c) in live_chars(para) {
            if c == ' ' {
                run.push(i);
                continue;
            }
            if !leading && run.len() > 1 {
                runs.extend(run[..run.len() - 1].iter().map(|&a| (a, a + 1)));
            }
            run.clear();
            leading = false;
        }
        if !leading && run.len() > 1 {
            runs.extend(run[1..].iter().map(|&a| (a, a + 1)));
        }
        apply_deletions(s, story, &path, runs)?;
    }
    sel_result(s)
}

/// `para.spacesToIndent`: each paragraph's leading spaces become a first-line indent of 72 pt
/// per space (Word's point-based indent from typing spaces), and are deleted.
pub(super) fn spaces_to_indent(s: &mut Session, v: &Value) -> CmdResult {
    scope_all(s, v)?;
    let (story, paths) = targets(s)?;
    check_target_edits(s, story, &paths)?;
    let tracker = crate::cmd::fmt_revisions::ParaPropTracker::new(s);
    for path in paths {
        let Some(para) = s.doc.para(story, &path) else { continue };
        let live = live_leading_spaces(para);
        let spaces = live.len();
        if spaces == 0 {
            continue;
        }
        let current = para.props.indent_first.unwrap_or(0.0).clamp(-1584.0, 1584.0);
        let represented = spaces.min(((1584.0 - current).max(0.0) / 72.0).floor() as usize);
        if represented == 0 {
            continue;
        }
        let before = para.props.clone();
        let mut after = before.clone();
        after.indent_first = Some(current + represented as f32 * 72.0);
        after.cancel_char_indents(false, false, true);
        after.fmt_change = tracker.changed(s, &before, &after);
        {
            let p = s.doc.para_mut(story, &path)?;
            p.props = after;
            p.touch();
        }
        // A space is one byte; deleted spaces in between stay as they are.
        apply_deletions(s, story, &path, live[..represented].iter().map(|&a| (a, a + 1)).collect())?;
    }
    sel_result(s)
}

/// `para.indentToSpaces`: each paragraph's first-line and left indents become leading spaces
/// (72 pt per space, as typing spaces indents), and the indents go to zero.
pub(super) fn indent_to_spaces(s: &mut Session, v: &Value) -> CmdResult {
    scope_all(s, v)?;
    let (story, paths) = targets(s)?;
    check_target_edits(s, story, &paths)?;
    let tracker = crate::cmd::fmt_revisions::ParaPropTracker::new(s);
    for path in paths {
        let Some(para) = s.doc.para(story, &path) else { continue };
        let pts = para.props.indent_left.unwrap_or(0.0) + para.props.indent_first.unwrap_or(0.0);
        let n = (pts / 72.0).round().clamp(0.0, MAX_INDENT_SPACES as f32) as usize;
        if n == 0 && para.props.indent_left.unwrap_or(0.0) == 0.0 && para.props.indent_first.unwrap_or(0.0) == 0.0 {
            continue;
        }
        let mut props = s.doc.para(story, &path).map(|p| p.props_at(0)).cloned().unwrap_or_default();
        // The revision first: `new_revision` edits `s.doc`, so it runs before the paragraph borrow.
        // The spaces are marked as a tracked insertion through `props.ins`, as typing is.
        props.fmt_change = None;
        props.del = None;
        if s.doc.settings.track_changes && n > 0 {
            props.ins = Some(new_revision(s, RevisionKind::Insert));
        } else {
            props.ins = None;
        }
        let before = s.doc.para(story, &path).map(|p| p.props.clone()).unwrap_or_default();
        let mut after = before.clone();
        after.indent_first = Some(0.0);
        after.indent_left = Some(0.0);
        after.cancel_char_indents(true, false, true);
        after.fmt_change = tracker.changed(s, &before, &after);
        let p = s.doc.para_mut(story, &path)?;
        if n > 0 {
            p.insert_text(0, &" ".repeat(n), &props)?;
        }
        p.props = after;
        p.touch();
    }
    sel_result(s)
}

/// `para.removeLineBreaks`: delete every manual line break in the selection, so the lines
/// join into one paragraph.
pub(super) fn remove_line_breaks(s: &mut Session, v: &Value) -> CmdResult {
    scope_all(s, v)?;
    let (story, paths) = targets(s)?;
    check_target_edits(s, story, &paths)?;
    for path in paths {
        let Some(para) = s.doc.para(story, &path) else { continue };
        apply_deletions(s, story, &path, break_ranges(para))?;
    }
    sel_result(s)
}

/// The live text of a paragraph (tracked deletions left out), with each char's byte offset.
fn live_text(para: &wordcraft_doc::Paragraph) -> Vec<(usize, char)> {
    live_chars(para).collect()
}

/// The byte length of a leading label `prefix` + digits + "." or ")" + spaces (`Câu 12. `), or of a
/// letter option `A. ` / `A) ` when `prefix` is empty, at the start of `chars`; 0 when there is none.
fn label_len(chars: &[(usize, char)], prefix: &str, para_len: usize) -> usize {
    let mut i = 0;
    let p: Vec<char> = prefix.chars().collect();
    if !p.is_empty() {
        if chars.len() < p.len() || !chars.iter().zip(&p).all(|((_, a), b)| a.to_lowercase().eq(b.to_lowercase())) {
            return 0;
        }
        i = p.len();
        while chars.get(i).is_some_and(|(_, c)| *c == ' ') {
            i += 1;
        }
        let digits = chars[i..].iter().take_while(|(_, c)| c.is_ascii_digit()).count();
        if digits == 0 {
            return 0;
        }
        i += digits;
    } else {
        if !chars.first().is_some_and(|(_, c)| matches!(*c, 'A'..='H')) {
            return 0;
        }
        i = 1;
    }
    if !chars.get(i).is_some_and(|(_, c)| matches!(*c, '.' | ')' | ':')) {
        return 0;
    }
    i += 1;
    while chars.get(i).is_some_and(|(_, c)| *c == ' ' || *c == '\t') {
        i += 1;
    }
    chars.get(i).map_or(para_len, |(off, _)| *off)
}

/// Puts `label` (bold) and a space at the start of the paragraph at `path`, in place of an older label
/// `old` bytes long.
fn relabel(s: &mut Session, story: StoryRef, path: &Path, old: usize, label: &str) -> Result<(), CmdError> {
    if old > 0 {
        apply_deletions(s, story, path, vec![(0, old)])?;
    }
    let mut props = s.doc.para(story, path).map(|p| p.props_at(0)).cloned().unwrap_or_default();
    props.fmt_change = None;
    props.del = None;
    props.ins = if s.doc.settings.track_changes { Some(new_revision(s, RevisionKind::Insert)) } else { None };
    let mut strong = props.clone();
    strong.bold = Some(true);
    let p = s.doc.para_mut(story, path)?;
    p.insert_text(0, " ", &props)?;
    p.insert_text(0, label, &strong)?;
    p.touch();
    Ok(())
}

/// Vwrite (Teacher tab) `teacher.numberQuestions`: "Câu 1.", "Câu 2."… in bold at the start of each
/// selected paragraph that has text; a paragraph that starts with an answer option (A. B. C. D.)
/// keeps it and is not counted. A label already there is replaced, so running it again renumbers.
pub(super) fn number_questions(s: &mut Session, v: &Value) -> CmdResult {
    let start = p::u64(v, "start").unwrap_or(1).clamp(1, 100_000);
    scope_all(s, v)?;
    let (story, paths) = targets(s)?;
    check_target_edits(s, story, &paths)?;
    let mut n = start;
    for path in paths {
        let Some(para) = s.doc.para(story, &path) else { continue };
        let chars = live_text(para);
        if chars.iter().all(|(_, c)| c.is_whitespace()) || label_len(&chars, "", para.len()) > 0 {
            continue;
        }
        let old = label_len(&chars, "Câu", para.len());
        relabel(s, story, &path, old, &format!("Câu {n}."))?;
        n += 1;
    }
    sel_result(s)
}

/// Vwrite (Teacher tab) `teacher.answerOptions`: "A.", "B.", "C.", "D." in bold at the start of the
/// selected paragraphs that have text, in turn (`count` letters, 4 by default, then A again). A
/// letter already there is replaced; question lines ("Câu n.") are skipped and start a new set.
pub(super) fn answer_options(s: &mut Session, v: &Value) -> CmdResult {
    let count = p::u64(v, "count").unwrap_or(4).clamp(2, 8) as u8;
    scope_all(s, v)?;
    let (story, paths) = targets(s)?;
    check_target_edits(s, story, &paths)?;
    let mut i: u8 = 0;
    for path in paths {
        let Some(para) = s.doc.para(story, &path) else { continue };
        let chars = live_text(para);
        if chars.iter().all(|(_, c)| c.is_whitespace()) {
            continue;
        }
        if label_len(&chars, "Câu", para.len()) > 0 {
            i = 0;
            continue;
        }
        let old = label_len(&chars, "", para.len());
        let letter = char::from(b'A' + i % count);
        relabel(s, story, &path, old, &format!("{letter}."))?;
        i = i.wrapping_add(1) % count;
    }
    sel_result(s)
}

/// Vwrite (Teacher tab) `teacher.convertEncoding`: text typed in a legacy Vietnamese encoding
/// (TCVN3 in `.Vn…` fonts, VNI in `VNI-…` fonts) becomes Unicode in Times New Roman or Arial, in
/// the selected paragraphs or the whole document. `from: "auto"` converts the runs whose font says
/// they are legacy text; `tcvn3` or `vni` converts every run. Pictures and fields stay as they are.
pub(super) fn convert_encoding(s: &mut Session, v: &Value) -> CmdResult {
    use crate::cmd::teacher::{Legacy, capitals_font, convert_legacy, legacy_kind, replacement_font};
    let from = p::str(v, "from").unwrap_or("auto");
    let forced = match from {
        "auto" => None,
        "tcvn3" => Some(Legacy::Tcvn3),
        "vni" => Some(Legacy::Vni),
        x => return Err(CmdError::Params(format!("unknown encoding `{x}` (auto|tcvn3|vni)"))),
    };
    scope_all(s, v)?;
    let (story, paths) = targets(s)?;
    check_target_edits(s, story, &paths)?;
    let mut converted = 0usize;
    for path in paths {
        let Some(para) = s.doc.para(story, &path) else { continue };
        let style = para.props.style.clone();
        // Each live run with its text and the font it shows in (its own, else its style's).
        let runs: Vec<(usize, usize, wordcraft_doc::CharProps, String)> = para
            .run_ranges()
            .filter(|(_, c)| c.del.is_none())
            .map(|(r, c)| {
                let font = s.doc.styles.resolve_char(style.as_deref(), c).font;
                (r.start, r.end, c.clone(), font)
            })
            .collect();
        for (a, b, props, font) in runs.into_iter().rev() {
            let Some(kind) = forced.or_else(|| legacy_kind(&font)) else { continue };
            let Some(text) = s.doc.para(story, &path).and_then(|p| p.text.get(a..b)).map(str::to_string) else { continue };
            // Pieces between object characters, last first, so the earlier offsets stay valid.
            let mut pieces: Vec<(usize, usize)> = Vec::new();
            let mut start = None;
            for (i, c) in text.char_indices() {
                if c == wordcraft_doc::para::OBJ {
                    if let Some(st) = start.take() {
                        pieces.push((st, i));
                    }
                } else if start.is_none() {
                    start = Some(i);
                }
            }
            if let Some(st) = start {
                pieces.push((st, text.len()));
            }
            let new_font = replacement_font(&font);
            for (pa, pb) in pieces.into_iter().rev() {
                let piece = &text[pa..pb];
                let mut out = convert_legacy(piece, kind);
                if capitals_font(&font) {
                    out = out.to_uppercase();
                }
                if out == piece && new_font.is_none() {
                    continue;
                }
                let mut np = props.clone();
                np.fmt_change = None;
                np.del = None;
                np.ins = if s.doc.settings.track_changes { Some(new_revision(s, RevisionKind::Insert)) } else { None };
                if let Some(f) = new_font {
                    np.font = Some(f.to_string());
                    np.font_cs = Some(f.to_string());
                }
                delete_in_para(s, story, &path, a + pa, a + pb)?;
                let p = s.doc.para_mut(story, &path)?;
                p.insert_text(a + pa, &out, &np)?;
                p.touch();
                converted += 1;
            }
        }
    }
    let mut result = sel_result(s)?;
    result["converted"] = json!(converted);
    Ok(result)
}
