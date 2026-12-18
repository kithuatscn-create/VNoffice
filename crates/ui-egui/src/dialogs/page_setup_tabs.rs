//! Vwrite: Word's Page Setup dialog (Thiết lập Trang) in its three tabs, Margins | Paper | Layout, with Apply to
//! (Whole document / This point forward / This section) under them and Set As Default. OK runs what changed as one
//! undo step; the paper, orientation and margins go through the same ordering the old dialog used
//! (`page_setup::page_layout_commands`), so a size and margins that only fit together are not refused on the way.

use egui::Context;
use serde_json::{Value, json};

use craft::ui::contract::Bind;
use craft::ui::dialog::DialogId;
use craft::ui::patterns::form_dialogs::{DialogFields, HostedParamDialog, Param, ParamDialog, ParamKind, ParamResult, ParamTab, SharedRows};
use craft::ui::runtime::env::Label;

use super::host::{DialogHooks, Settle, open_with, run_as_one_step};
use crate::WordApp;

/// What the dialog shows of the caret's section, in points.
#[derive(Clone, Debug)]
struct Current {
    top: f64,
    bottom: f64,
    left: f64,
    right: f64,
    gutter: f64,
    landscape: bool,
    mirror: bool,
    width: f64,
    height: f64,
    start: String,
    valign: &'static str,
    first: bool,
    odd_even: bool,
    header: f64,
    footer: f64,
    line_numbers: &'static str,
}

fn read(app: &WordApp) -> Current {
    use wordcraft_doc::section::{LineNumberRestart, PageVAlign};
    let x = wordcraft_engine::cmd::page::sect(&app.session);
    let valign = match x.valign {
        PageVAlign::Center => "center",
        PageVAlign::Justify => "justify",
        PageVAlign::Bottom => "bottom",
        _ => "top",
    };
    let line_numbers = match x.line_numbers.as_ref().map(|l| l.restart) {
        None => "none",
        Some(LineNumberRestart::Page) => "restartPage",
        Some(LineNumberRestart::Section) => "restartSection",
        Some(LineNumberRestart::Continuous) => "continuous",
    };
    let start = serde_json::to_value(x.start).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_else(|| "nextPage".into());
    Current {
        top: f64::from(x.margin_top.abs()),
        bottom: f64::from(x.margin_bottom.abs()),
        left: f64::from(x.margin_left),
        right: f64::from(x.margin_right),
        gutter: f64::from(x.gutter),
        landscape: x.landscape,
        mirror: app.session.doc.settings.mirror_margins,
        width: f64::from(x.page_w),
        height: f64::from(x.page_h),
        start,
        valign,
        first: x.title_page,
        odd_even: app.session.doc.settings.even_odd_headers,
        header: f64::from(x.header),
        footer: f64::from(x.footer),
        line_numbers,
    }
}

/// The paper's name for a size shown either way round, or `custom`.
fn paper_of(w: f64, h: f64) -> String {
    let (a, b) = (w.min(h) as f32, w.max(h) as f32);
    wordcraft_geom::paper_name(a, b).map_or_else(|| "custom".to_string(), str::to_string)
}

/// Opens Page Setup on the caret's section.
pub(crate) fn open(app: &mut WordApp, _name: &str, _params: &Value, parent: Option<DialogId>) -> Option<DialogId> {
    let now = read(app);
    let ctx = app.ctx.clone().unwrap_or_default();
    let units = crate::options::lengths(app.session.units());
    let mut fields = DialogFields::new();
    for (key, v) in [
        ("top", now.top),
        ("bottom", now.bottom),
        ("left", now.left),
        ("right", now.right),
        ("gutter", now.gutter),
        ("width", now.width),
        ("height", now.height),
        ("header", now.header),
        ("footer", now.footer),
    ] {
        fields.set(key, v);
    }
    let paper = paper_of(now.width, now.height);
    fields.set("paper", paper.as_str());
    fields.set("paperWas", paper.as_str());
    fields.set("orientation", if now.landscape { "landscape" } else { "portrait" });
    fields.set("pages", if now.mirror { "mirror" } else { "normal" });
    fields.set("start", now.start.as_str());
    fields.set("valign", now.valign);
    fields.set("first", now.first);
    fields.set("oddEven", now.odd_even);
    fields.set("lineNumbers", now.line_numbers);
    fields.set("applyTo", "section");
    fields.set("setDefault", false);
    let shown = now.clone();
    let dialog = HostedParamDialog::new(&ctx, "pageSetup", fields, move |fields| {
        // A paper picked from the list fills in its width and height, the way the orientation shows it.
        let paper = fields.text("paper").unwrap_or("custom").to_string();
        if fields.text("paperWas") != Some(paper.as_str()) {
            if let Some(&(_, w, h)) = wordcraft_geom::PAPER_SIZES.iter().find(|(n, _, _)| *n == paper.as_str()) {
                let landscape = fields.text("orientation") == Some("landscape");
                let (w, h) = if landscape { (f64::from(w.max(h)), f64::from(w.min(h))) } else { (f64::from(w.min(h)), f64::from(w.max(h))) };
                fields.set("width", w);
                fields.set("height", h);
            }
            fields.set("paperWas", paper.as_str());
        }
        let label = |s: &str| Label::from(tl!(s).to_string());
        let length = |key: &str, text: &str, v: f64, min: f64, max: f64| {
            Param::number(key.to_string(), tl!(text).to_string(), v, units.shown.step(), 2).bounds(Some(min), Some(max)).length(units)
        };
        let margins = vec![
            Param::section(tl!("Margins").to_string()),
            length("top", "Top:", shown.top, 0.0, 1584.0),
            length("bottom", "Bottom:", shown.bottom, 0.0, 1584.0),
            length("left", "Left:", shown.left, 0.0, 1584.0),
            length("right", "Right:", shown.right, 0.0, 1584.0),
            length("gutter", "Gutter:", shown.gutter, 0.0, 1584.0),
            Param::new(
                "orientation",
                tl!("Orientation").to_string(),
                ParamKind::radio(
                    vec![("portrait".to_string(), label("Portrait")), ("landscape".to_string(), label("Landscape"))],
                    Some(if shown.landscape { "landscape" } else { "portrait" }.to_string()),
                ),
            )
            .options_in_row(),
            Param::section(tl!("Pages").to_string()),
            Param::new(
                "pages",
                tl!("Multiple pages:").to_string(),
                ParamKind::choice(
                    vec![("normal".to_string(), label("Normal pages")), ("mirror".to_string(), label("Mirror margins"))],
                    Some(if shown.mirror { "mirror" } else { "normal" }.to_string()),
                ),
            ),
        ];
        let mut papers: Vec<(String, Label)> =
            wordcraft_geom::PAPER_SIZES.iter().map(|&(n, _, _)| (n.to_string(), Label::from(if n.starts_with("Envelope ") { tl!(n) } else { n }.to_string()))).collect();
        papers.push(("custom".to_string(), label("Custom size")));
        let paper_tab = vec![
            Param::section(tl!("Paper size").to_string()),
            Param::new("paper", tl!("Paper size").to_string(), ParamKind::choice(papers, Some(paper_of(shown.width, shown.height)))),
            length("width", "Width:", shown.width, 7.2, 1584.0),
            length("height", "Height:", shown.height, 7.2, 1584.0),
        ];
        let starts = vec![
            ("continuous".to_string(), label("Continuous")),
            ("nextPage".to_string(), label("New page")),
            ("evenPage".to_string(), label("Even page")),
            ("oddPage".to_string(), label("Odd page")),
        ];
        let valigns = vec![
            ("top".to_string(), label("Top")),
            ("center".to_string(), label("Center")),
            ("justify".to_string(), label("Justified")),
            ("bottom".to_string(), label("Bottom")),
        ];
        let numbers = vec![
            ("none".to_string(), label("None")),
            ("continuous".to_string(), label("Continuous")),
            ("restartPage".to_string(), label("Restart Each Page")),
            ("restartSection".to_string(), label("Restart Each Section")),
        ];
        let layout = vec![
            Param::section(tl!("Section").to_string()),
            Param::new("start", tl!("Section start:").to_string(), ParamKind::choice(starts, Some(shown.start.clone()))),
            Param::section(tl!("Headers and footers").to_string()),
            Param::new("oddEven", tl!("Different odd and even").to_string(), ParamKind::bool(shown.odd_even)),
            Param::new("first", tl!("Different first page").to_string(), ParamKind::bool(shown.first)),
            length("header", "From edge: Header:", shown.header, 0.0, 300.0),
            length("footer", "From edge: Footer:", shown.footer, 0.0, 300.0),
            Param::section(tl!("Page").to_string()),
            Param::new("valign", tl!("Vertical alignment:").to_string(), ParamKind::choice(valigns, Some(shown.valign.to_string()))),
            Param::new("lineNumbers", tl!("Line Numbers").to_string(), ParamKind::choice(numbers, Some(shown.line_numbers.to_string()))),
        ];
        let applies = vec![
            ("section".to_string(), label("This section")),
            ("forward".to_string(), label("This point forward")),
            ("document".to_string(), label("Whole document")),
        ];
        let shared = vec![
            Param::new("applyTo", tl!("Apply to:").to_string(), ParamKind::choice(applies, Some("section".to_string()))),
            Param::new("setDefault", tl!("Set As Default for new documents").to_string(), ParamKind::bool(false)),
        ];
        ParamDialog::command("pageSetup", tl!("Page Setup").to_string(), shared)
            .tabs(vec![
                ParamTab::new(tl!("Margins").to_string(), margins).key("margins"),
                ParamTab::new(tl!("Paper").to_string(), paper_tab).key("paper"),
                ParamTab::new(tl!("Layout").to_string(), layout).key("layout"),
            ])
            .shared_rows(SharedRows::Below)
            .values(Bind::bound(fields))
            .alt_resets(false)
    });
    Some(open_with(app, parent, dialog.held_ok(), DialogHooks { prepare: None, settle }))
}

/// The section commands for what changed, in the order the old dialog ran them.
fn commands(app: &WordApp, now: &Current, result: &ParamResult) -> Result<Vec<(String, Value)>, String> {
    let f = &result.fields;
    let num = |key: &str, was: f64| f.number(key).filter(|v| v.is_finite()).unwrap_or(was);
    let changed = |key: &str, was: f64| (num(key, was) - was).abs() > 0.01;
    let mut out: Vec<(String, Value)> = Vec::new();
    let landscape = f.text("orientation").map_or(now.landscape, |o| o == "landscape");
    let mirror = f.text("pages").map_or(now.mirror, |p| p == "mirror");
    let paper = (num("width", now.width) as f32, num("height", now.height) as f32);
    let was = (now.width as f32, now.height as f32);
    let margins = ["top", "bottom", "left", "right", "gutter"];
    let olds = [now.top, now.bottom, now.left, now.right, now.gutter];
    let page_changed = changed("width", now.width)
        || changed("height", now.height)
        || landscape != now.landscape
        || mirror != now.mirror
        || margins.iter().zip(olds).any(|(k, v)| changed(k, v));
    if page_changed {
        let m = (num("top", now.top) as f32, num("bottom", now.bottom) as f32, num("left", now.left) as f32, num("right", now.right) as f32);
        let gutter = num("gutter", now.gutter) as f32;
        let mut list = super::page_setup::page_layout_commands(app, (paper, was), landscape, m, gutter).map_err(|e| tl!(e).to_string())?;
        if let Some((_, v)) = list.iter_mut().rev().find(|(id, _)| id.as_str() == "layout.margins") {
            v["mirror"] = json!(mirror);
            v["gutter"] = json!(gutter);
        }
        out.extend(list);
    }
    if let Some(start) = f.text("start").filter(|s| *s != now.start) {
        out.push(("layout.sectionStart".into(), json!({ "value": start })));
    }
    if let Some(odd_even) = f.bool("oddEven").filter(|v| *v != now.odd_even) {
        out.push(("layout.differentOddEven".into(), json!({ "value": odd_even })));
    }
    if let Some(first) = f.bool("first").filter(|v| *v != now.first) {
        out.push(("layout.differentFirstPage".into(), json!({ "value": first })));
    }
    if changed("header", now.header) || changed("footer", now.footer) {
        out.push(("hf.position".into(), json!({ "header": num("header", now.header), "footer": num("footer", now.footer) })));
    }
    if let Some(valign) = f.text("valign").filter(|v| *v != now.valign) {
        out.push(("layout.verticalAlign".into(), json!({ "value": valign })));
    }
    if let Some(numbers) = f.text("lineNumbers").filter(|v| *v != now.line_numbers) {
        out.push(("layout.lineNumbers".into(), json!({ "value": numbers })));
    }
    Ok(out)
}

/// Runs the filed OK: the section commands over the sections Apply to names, then Set As Default.
fn apply(app: &mut WordApp, result: &ParamResult) -> Result<(), String> {
    let now = read(app);
    let mut list = commands(app, &now, result)?;
    let apply_to = result.fields.text("applyTo").unwrap_or("section").to_string();
    let in_body = app.session.sel.focus.story == wordcraft_doc::StoryRef::Body;
    if !list.is_empty() {
        match apply_to.as_str() {
            "document" if in_body => {
                // Every section: the commands act on the sections the selection touches.
                let (anchor, focus) = (app.session.sel.anchor.clone(), app.session.sel.focus.clone());
                let start = app.session.doc.start_of(wordcraft_doc::StoryRef::Body);
                let end = app.session.doc.end_of(wordcraft_doc::StoryRef::Body);
                list.insert(0, ("select.range".into(), json!({ "anchor": start, "focus": end })));
                list.push(("select.range".into(), json!({ "anchor": anchor, "focus": focus })));
                run_as_one_step(app, list)?;
            }
            "forward" if in_body => {
                // A new section from the caret on (a next-page break, as Word), then it and every section after it.
                app.run("layout.break", json!({"kind": "nextPage"}))?;
                let caret = app.session.sel.focus.clone();
                let end = app.session.doc.end_of(wordcraft_doc::StoryRef::Body);
                list.insert(0, ("select.range".into(), json!({ "anchor": caret, "focus": end })));
                list.push(("select.range".into(), json!({ "anchor": caret, "focus": caret })));
                app.session.join_next_undo();
                run_as_one_step(app, list)?;
            }
            _ => run_as_one_step(app, list)?,
        }
    }
    if result.fields.bool("setDefault") == Some(true) {
        app.run("layout.setDefault", json!({})).map(|_| ())?;
    }
    Ok(())
}

fn settle(app: &mut WordApp, _: &Context, id: DialogId) -> Settle {
    let Some(dialog) = app.dialog_host.get_mut_by_id::<HostedParamDialog>(id) else {
        return Settle::Done;
    };
    let Some(result) = dialog.take_ok() else {
        return Settle::Keep;
    };
    let answer = apply(app, &result);
    if let Some(dialog) = app.dialog_host.get_mut_by_id::<HostedParamDialog>(id) {
        dialog.answer_ok(answer.map_err(Label::from));
    }
    Settle::Keep
}
