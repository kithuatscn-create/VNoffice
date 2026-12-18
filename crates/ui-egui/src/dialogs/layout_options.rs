//! Vwrite: Word's Layout dialog (Bố trí) for the selected picture, shape or text box, opened by Position ›
//! More Layout Options…: the Position, Text Wrapping and Size tabs. OK runs what changed as one undo step.

use egui::Context;
use serde_json::{Value, json};

use craft::ui::contract::Bind;
use craft::ui::dialog::DialogId;
use craft::ui::patterns::form_dialogs::{DialogFields, HostedParamDialog, Param, ParamDialog, ParamKind, ParamResult, ParamTab};
use craft::ui::runtime::env::Label;

use super::host::{DialogHooks, Settle, open_with, run_as_one_step};
use crate::WordApp;

/// Word's wrapping styles in its order: the `arrange.wrap` value, the English label, the model's value.
const WRAPS: [(&str, &str, wordcraft_doc::para::Wrap); 7] = {
    use wordcraft_doc::para::Wrap;
    [
        ("inline", "In Line with Text", Wrap::Inline),
        ("square", "Square", Wrap::Square),
        ("tight", "Tight", Wrap::Tight),
        ("through", "Through", Wrap::Through),
        ("topAndBottom", "Top and Bottom", Wrap::TopAndBottom),
        ("behindText", "Behind Text", Wrap::BehindText),
        ("inFrontOfText", "In Front of Text", Wrap::InFrontOfText),
    ]
};

/// The sides text flows on: the `arrange.wrapText` value, the English label, the model's value.
const SIDES: [(&str, &str, wordcraft_doc::para::WrapText); 4] = {
    use wordcraft_doc::para::WrapText;
    [
        ("bothSides", "Both sides", WrapText::BothSides),
        ("left", "Left only", WrapText::Left),
        ("right", "Right only", WrapText::Right),
        ("largest", "Largest only", WrapText::Largest),
    ]
};

/// What the dialog shows of the selected object, in points and degrees.
#[derive(Clone, Copy, Debug)]
struct Current {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    rot: f64,
    wrap: &'static str,
    side: &'static str,
    with_text: bool,
    picture: bool,
}

fn read(app: &mut WordApp) -> Option<Current> {
    use wordcraft_engine::cmd::objects::{drawn_frame_size, moves_with_text, selected_or_text_box};
    let (at, o) = selected_or_text_box(&app.session)?;
    let picture = matches!(o, wordcraft_doc::para::InlineObject::Image { .. });
    let (w, h, f) = o.frame()?;
    let f = f.clone();
    let (w, h) = drawn_frame_size(&mut app.session, &at, (w, h, &f));
    let wrap = WRAPS.iter().find(|(_, _, m)| *m == f.wrap).map_or("inline", |(v, _, _)| *v);
    let side = SIDES.iter().find(|(_, _, m)| *m == f.wrap_text).map_or("bothSides", |(v, _, _)| *v);
    Some(Current {
        x: f64::from(f.x),
        y: f64::from(f.y),
        w: f64::from(w),
        h: f64::from(h),
        rot: f64::from(f.rot),
        wrap,
        side,
        with_text: moves_with_text(&f),
        picture,
    })
}

/// Opens the Layout dialog over the selected object; nothing opens without one.
pub(crate) fn open(app: &mut WordApp, _name: &str, _params: &Value, parent: Option<DialogId>) -> Option<DialogId> {
    let now = read(app)?;
    let ctx = app.ctx.clone().unwrap_or_default();
    let units = crate::options::lengths(app.session.units());
    let mut fields = DialogFields::new();
    fields.set("halign", "none");
    fields.set("x", now.x);
    fields.set("y", now.y);
    fields.set("withText", now.with_text);
    fields.set("wrap", now.wrap);
    fields.set("side", now.side);
    fields.set("width", now.w);
    fields.set("height", now.h);
    fields.set("rotation", now.rot);
    let dialog = HostedParamDialog::new(&ctx, "layoutOptions", fields, move |fields| {
        let label = |s: &str| Label::from(tl!(s).to_string());
        let aligns = vec![
            ("none".to_string(), label("Absolute position")),
            ("left".to_string(), label("Left")),
            ("center".to_string(), label("Centered")),
            ("right".to_string(), label("Right")),
        ];
        let position = vec![
            Param::section(tl!("Horizontal").to_string()),
            Param::new("halign", tl!("Alignment").to_string(), ParamKind::choice(aligns, Some("none".into()))),
            Param::number("x", tl!("Absolute position to the right of Margin").to_string(), now.x, units.shown.step(), 2)
                .bounds(Some(-1584.0), Some(1584.0))
                .length(units),
            Param::section(tl!("Vertical").to_string()),
            Param::number("y", tl!("Absolute position below Margin").to_string(), now.y, units.shown.step(), 2)
                .bounds(Some(-1584.0), Some(1584.0))
                .length(units),
            Param::section(tl!("Options").to_string()),
            Param::new("withText", tl!("Move object with text").to_string(), ParamKind::bool(now.with_text)),
        ];
        let wraps: Vec<(String, Label)> = WRAPS.iter().map(|(v, l, _)| ((*v).to_string(), label(l))).collect();
        let sides: Vec<(String, Label)> = SIDES.iter().map(|(v, l, _)| ((*v).to_string(), label(l))).collect();
        let wrapping = vec![
            Param::new("wrap", tl!("Wrapping style").to_string(), ParamKind::radio(wraps, Some(now.wrap.to_string()))),
            Param::new("side", tl!("Wrap text").to_string(), ParamKind::radio(sides, Some(now.side.to_string()))),
        ];
        let size = vec![
            Param::number("width", tl!("Width").to_string(), now.w, units.shown.step(), 2).bounds(Some(1.0), Some(4000.0)).length(units),
            Param::number("height", tl!("Height").to_string(), now.h, units.shown.step(), 2).bounds(Some(1.0), Some(4000.0)).length(units),
            Param::number("rotation", tl!("Rotation:").to_string(), now.rot, 1.0, 1).bounds(Some(-360.0), Some(360.0)),
        ];
        ParamDialog::command("layoutOptions", tl!("Layout").to_string(), Vec::<Param>::new())
            .tabs(vec![
                ParamTab::new(tl!("Position").to_string(), position).key("position"),
                ParamTab::new(tl!("Text Wrapping").to_string(), wrapping).key("wrapping"),
                ParamTab::new(tl!("Layout Size").to_string(), size).key("size"),
            ])
            .values(Bind::bound(fields))
            .alt_resets(false)
    });
    Some(open_with(app, parent, dialog.held_ok(), DialogHooks { prepare: None, settle }))
}

/// The commands for what the user changed, in the order Word applies them: wrapping first (it decides whether the
/// object floats), then its place, its size and its angle.
fn commands(now: &Current, result: &ParamResult) -> Vec<(String, Value)> {
    let f = &result.fields;
    let differs = |key: &str, was: f64| f.number(key).is_some_and(|v| v.is_finite() && (v - was).abs() > 0.01);
    let mut out: Vec<(String, Value)> = Vec::new();
    let wrap = f.text("wrap").unwrap_or(now.wrap).to_string();
    if wrap != now.wrap {
        out.push(("arrange.wrap".into(), json!({ "wrap": wrap })));
    }
    let floating = wrap != "inline";
    if let Some(side) = f.text("side")
        && side != now.side
        && floating
    {
        out.push(("arrange.wrapText".into(), json!({ "side": side })));
    }
    if floating && (differs("x", now.x) || differs("y", now.y)) {
        let x = f.number("x").unwrap_or(now.x);
        let y = f.number("y").unwrap_or(now.y);
        out.push(("arrange.position".into(), json!({ "x": x, "y": y })));
    }
    if floating && let Some(align) = f.text("halign").filter(|a| *a != "none") {
        out.push(("arrange.align".into(), json!({ "value": align })));
    }
    if floating && let Some(with_text) = f.bool("withText").filter(|v| *v != now.with_text) {
        out.push(("arrange.moveWithText".into(), json!({ "value": with_text })));
    }
    if differs("width", now.w) || differs("height", now.h) {
        let id = if now.picture { "picture.size" } else { "shape.size" };
        let w = f.number("width").unwrap_or(now.w).clamp(1.0, 4000.0);
        let h = f.number("height").unwrap_or(now.h).clamp(1.0, 4000.0);
        out.push((id.into(), json!({ "width": w, "height": h, "lockAspect": false })));
    }
    if differs("rotation", now.rot) {
        out.push(("arrange.rotation".into(), json!({ "degrees": f.number("rotation").unwrap_or(now.rot) })));
    }
    out
}

fn settle(app: &mut WordApp, _: &Context, id: DialogId) -> Settle {
    let Some(dialog) = app.dialog_host.get_mut_by_id::<HostedParamDialog>(id) else {
        return Settle::Done;
    };
    let Some(result) = dialog.take_ok() else {
        return Settle::Keep;
    };
    let answer = match read(app) {
        Some(now) => {
            let list = commands(&now, &result);
            if list.is_empty() { Ok(()) } else { run_as_one_step(app, list) }
        }
        None => Err(tl!("Select a picture, shape or text box first.").to_string()),
    };
    if let Some(dialog) = app.dialog_host.get_mut_by_id::<HostedParamDialog>(id) {
        dialog.answer_ok(answer.map_err(Label::from));
    }
    Settle::Keep
}
