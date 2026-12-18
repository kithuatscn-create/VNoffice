use craft::behavior::{ColumnWidth, IconId};
use craft::menu::ribbon::{RibbonGroup, RibbonRow};
use craft::theme::ControlSize;
use craft::ui::buttons::{Arrangement, Button};
use craft::ui::contract::{Bind, Gap, Props as _, Show as _, ShowContainer as _};
use craft::ui::display::{Divider, Text};
use craft::ui::layout_components::{Grid, Row, Stack};
use craft::ui::menu::MenuItem;
use craft::ui::runtime::commands::CommandRef;
use craft::ui::runtime::env::UnitKind;
use craft::ui::style::TypeRole;
use craft::ui::text::NumberField;

use super::arrange::{align_menu, group_menu, position_menu, rotate_menu, wrap_menu};
use super::common::{menu_button, size_menu};
use super::{Ui, WordApp, json};
use crate::undo_marks::apply_edits;

/// The columns of each half of the Paragraph group: a label and its field.
const PARAGRAPH_GRID: [ColumnWidth; 2] = [ColumnWidth::Content; 2];

/// Shows `heading` at the top of the first of the ribbon's three small rows and keeps the rest of that row and the gap
/// under it, so what follows takes the second and third rows and lines up with the small buttons beside it. The room
/// left is measured by how far the heading moved the cursor, not by its response's rect, which isn't the heading's
/// height in every layout pass: sized from the rect, the column measured a caption line taller than the three rows
/// in one pass, and the group, and so the whole ribbon, grew to match.
fn heading_row(ui: &mut Ui, heading: Text) {
    let top = ui.cursor().top();
    heading.show(ui);
    let used = ui.cursor().top() - top;
    ui.add_space((f32::from(super::RIBBON_LOOK.row) + Gap::Tight.points(ui) - used).max(0.0));
}

// Layout › Margins, Orientation, Size and Columns: the caret section's setting is marked, as
// Text Direction's is (#1206).
// Vwrite: as Word, every preset shows its measurements, and Last Custom Setting comes first once the section has had
// margins of its own.
pub(super) fn margins_items(ui: &mut Ui, app: &mut WordApp) {
    let current = wordcraft_engine::cmd::page::margins_preset_at(&app.session);
    let mirrored = app.session.doc.settings.mirror_margins;
    let x = wordcraft_engine::cmd::page::sect(&app.session);
    let now = [x.margin_top.abs(), x.margin_bottom.abs(), x.margin_left, x.margin_right];
    let key = egui::Id::new("vwrite.lastCustomMargins");
    if current.is_none() && !mirrored {
        ui.ctx().data_mut(|d| d.insert_temp(key, now));
    }
    let last: Option<[f32; 4]> = ui.ctx().data_mut(|d| d.get_temp::<[f32; 4]>(key));
    let measures = |app: &WordApp, m: [f32; 4], mirror: bool| {
        let pattern = if mirror {
            tl!("Top: {top}  Bottom: {bottom}  Inside: {left}  Outside: {right}")
        } else {
            tl!("Top: {top}  Bottom: {bottom}  Left: {left}  Right: {right}")
        };
        let (t, b, l, r) =
            (app.session.format_length(m[0]), app.session.format_length(m[1]), app.session.format_length(m[2]), app.session.format_length(m[3]));
        crate::i18n::fmt(pattern, &[("top", &t), ("bottom", &b), ("left", &l), ("right", &r)])
    };
    if let Some(m) = last {
        let label = format!("{}    {}", tl!("Last Custom Setting"), measures(app, m, false));
        MenuItem::command(CommandRef::with_params("layout.margins", json!({"top": m[0], "bottom": m[1], "left": m[2], "right": m[3], "mirror": false})))
            .label(label)
            .radio_mark(current.is_none() && !mirrored)
            .show(ui);
    }
    for (l, k) in [
        ("Margins Normal", "normal"),
        ("Narrow", "narrow"),
        ("Moderate", "moderate"),
        ("Wide", "wide"),
        ("Mirrored", "mirrored"),
        ("Office 2003 Default", "office2003"),
    ] {
        let preset = wordcraft_engine::cmd::page::MARGIN_PRESETS.iter().find(|(id, _)| *id == k).map(|(_, m)| *m).unwrap_or([72.0; 4]);
        let label = format!("{}    {}", tl!(l), measures(app, preset, k == "mirrored"));
        // Mirrored margins come from the document as well as from the preset (#1181).
        let on = current == Some(k) || (k == "mirrored" && mirrored);
        MenuItem::command(CommandRef::with_params("layout.margins", json!({"preset": k}))).label(label).radio_mark(on).show(ui);
    }
    Divider::horizontal().show(ui);
    MenuItem::command(CommandRef::with_params("ui.dialog", json!({"name": "pageSetup"}))).label(tl!("Custom Margins…")).show(ui);
}

pub(super) fn orientation_items(ui: &mut Ui, app: &mut WordApp) {
    let land = wordcraft_engine::cmd::page::sect(&app.session).landscape;
    MenuItem::command(CommandRef::with_params("layout.orientation", json!({"value": "portrait"}))).label(tl!("Portrait")).radio_mark(!land).show(ui);
    MenuItem::command(CommandRef::with_params("layout.orientation", json!({"value": "landscape"}))).label(tl!("Landscape")).radio_mark(land).show(ui);
}

pub(super) fn columns_items(ui: &mut Ui, app: &mut WordApp) {
    let current = wordcraft_engine::cmd::page::columns_preset_at(&app.session);
    for (l, k, params) in [
        ("One", "one", json!({"count": 1})),
        ("Two", "two", json!({"count": 2})),
        ("Three", "three", json!({"count": 3})),
        ("Left", "left", json!({"preset": "left"})),
        ("Right", "right", json!({"preset": "right"})),
    ] {
        MenuItem::command(CommandRef::with_params("layout.columns", params)).label(tl!(l)).radio_mark(current == Some(k)).show(ui);
    }
    Divider::horizontal().show(ui);
    MenuItem::command(CommandRef::with_params("ui.dialog", json!({"name": "columns"}))).label(tl!("More Columns…")).show(ui);
}

/// Fills the Layout ribbon tab (Page Setup, Paragraph, Arrange).
pub(super) fn layout(row: &mut RibbonRow<'_>, app: &mut WordApp) {
    row.group(
        RibbonGroup::new("layout.pageSetup", tl!("Page Setup"), IconId::new("wordcraft.more").into()).launcher(CommandRef::new("layout.pageSetup")),
        |ui| {
            // Text Direction works on what the caret is in: table cells, a text box, else the section.
            let dir = wordcraft_engine::cmd::page::text_direction_at(&app.session);
            let stacked =
                |label: &'static str, icon: &'static str| Button::new(tl!(label)).icon(crate::icons::spec(icon)).arrangement(Arrangement::Stacked);
            menu_button(ui, stacked("Margins", "margins"), tl!("Margins"), Some("layout.margins"), |ui, _| margins_items(ui, app));
            menu_button(ui, stacked("Orientation", "orientation"), tl!("Orientation"), Some("layout.orientation"), |ui, _| {
                orientation_items(ui, app)
            });
            menu_button(ui, stacked("Size", "size"), tl!("Size"), Some("layout.size"), |ui, _| size_menu(ui, app));
            menu_button(ui, stacked("Columns", "columns"), tl!("Columns"), Some("layout.columns"), |ui, _| columns_items(ui, app));
            Stack::new().gap(Gap::Tight).show(ui, |ui, _| {
                let inline = |label: &'static str, icon: &'static str| Button::new(tl!(label)).icon(crate::icons::spec(icon));
                menu_button(ui, inline("Breaks", "breaks"), tl!("Breaks"), Some("layout.break"), |ui, _| {
                    MenuItem::heading(tl!("Page Breaks")).show(ui);
                    for (l, k) in [("Page", "page"), ("Column", "column"), ("Text Wrapping", "textWrapping")] {
                        MenuItem::command(CommandRef::with_params("layout.break", json!({"kind": k}))).label(tl!(l)).show(ui);
                    }
                    MenuItem::heading(tl!("Section Breaks")).show(ui);
                    for (l, k) in [("Next Page", "nextPage"), ("Continuous", "continuous"), ("Even Page", "evenPage"), ("Odd Page", "oddPage")] {
                        MenuItem::command(CommandRef::with_params("layout.break", json!({"kind": k}))).label(tl!(l)).show(ui);
                    }
                });
                menu_button(ui, inline("Line Numbers", "lineNumbers"), tl!("Line Numbers"), Some("layout.lineNumbers"), |ui, _| {
                    for (l, v) in [
                        ("None", "none"),
                        ("Continuous", "continuous"),
                        ("Restart Each Page", "restartPage"),
                        ("Restart Each Section", "restartSection"),
                    ] {
                        MenuItem::command(CommandRef::with_params("layout.lineNumbers", json!({"value": v}))).label(tl!(l)).show(ui);
                    }
                    // Vwrite: as Word, Suppress for Current Paragraph (the paragraphs of the selection).
                    let suppressed = wordcraft_engine::cmd::para::selection_para(&app.session).suppress_line_numbers;
                    MenuItem::command(CommandRef::with_params("para.set", json!({"props": {"suppressLineNumbers": !suppressed}})))
                        .label(tl!("Suppress for Current Paragraph"))
                        .check(suppressed)
                        .show(ui);
                    Divider::horizontal().show(ui);
                    MenuItem::command(CommandRef::with_params("ui.dialog", json!({"name": "lineNumbers"})))
                        .label(tl!("Line Numbering Options…"))
                        .show(ui);
                });
                let hy = app.session.doc.settings.auto_hyphenation;
                menu_button(ui, inline("Hyphenation", "hyphenation"), tl!("Hyphenation"), Some("layout.hyphenation"), |ui, _| {
                    // Word's order: None, Automatic, Manual, Hyphenation Options….
                    MenuItem::command(CommandRef::with_params("layout.hyphenation", json!({"value": false})))
                        .label(tl!("None"))
                        .radio_mark(!hy)
                        .show(ui);
                    MenuItem::command(CommandRef::with_params("layout.hyphenation", json!({"value": true})))
                        .label(tl!("Automatic"))
                        .radio_mark(hy)
                        .show(ui);
                    MenuItem::command(CommandRef::with_params("ui.dialog", json!({"name": "manualHyphenation"}))).label(tl!("Manual…")).show(ui);
                    Divider::horizontal().show(ui);
                    MenuItem::command(CommandRef::with_params("ui.dialog", json!({"name": "hyphenation"})))
                        .label(tl!("Hyphenation Options…"))
                        .show(ui);
                });
            });
            // Vwrite: Word's order first (Margins, Orientation, Size, Columns, Breaks, Line Numbers, Hyphenation),
            // then Vwrite's extras.
            menu_button(ui, stacked("Text\nDirection", "textDirection"), tl!("Text Direction"), Some("layout.textDirection"), |ui, _| {
                use wordcraft_doc::props::TextDirection;
                for (label, d) in [
                    ("Horizontal", TextDirection::Horizontal),
                    ("Rotate all text 90°", TextDirection::Down),
                    ("Rotate all text 270°", TextDirection::Up),
                ] {
                    MenuItem::command(CommandRef::with_params("layout.textDirection", json!({"value": d.ooxml()})))
                        .label(tl!(label))
                        .radio_mark(dir == d)
                        .show(ui);
                }
            });
            Button::command(CommandRef::new("layout.fitOnePage"))
                .label(tl!("Fit\nOne Page"))
                .icon(IconId::new("fitOnePage"))
                .arrangement(Arrangement::Stacked)
                .show(ui);
        },
    );
    row.group(
        RibbonGroup::new("layout.paragraph", tl!("Paragraph"), IconId::new("alignLeft").into()).launcher(CommandRef::new("para.dialog")),
        |ui| {
            if app.session.doc.para_at(&app.session.sel.focus).is_none() {
                return;
            }
            let rp = wordcraft_engine::cmd::para::selection_para(&app.session);
            let lengths = crate::options::lengths(app.session.units());
            let mut left = Some(f64::from(rp.indent_left));
            let mut right = Some(f64::from(rp.indent_right));
            let mut before = Some(f64::from(rp.space_before));
            let mut after = Some(f64::from(rp.space_after));
            let caption = |label: &'static str| Text::new(tl!(label)).role(TypeRole::Caption);
            // As the old ribbon: two columns of small fields (a header over each label column), labels close to their
            // fields, rows close together, and a wider gap before the Spacing column. Indents show two decimals ("0.00").
            // Each header takes the first of the ribbon's three small rows and the fields, as tall as the small
            // buttons, the other two, so they line up with the small buttons beside them (`heading_row`).
            Row::new().gap(Gap::Section).show(ui, |ui, _| {
                Stack::new().gap(Gap::None).show(ui, |ui, _| {
                    heading_row(ui, caption("Indent"));
                    Grid::new(&PARAGRAPH_GRID).gap(Gap::Tight).show(ui, |ui, _| {
                        caption("Left:").show(ui);
                        let field = NumberField::length(tl!("Left"), Bind::bound(&mut left), lengths).range(-792.0..=1584.0).fixed_decimals(2);
                        let out = field.size(ControlSize::Md).show(ui);
                        apply_edits(app, out.edit.events, |app, v: Option<f64>| {
                            if let Some(pt) = v {
                                let _ = app.run("para.indents", json!({"left": pt}));
                            }
                        });
                        caption("Right:").show(ui);
                        let field = NumberField::length(tl!("Right"), Bind::bound(&mut right), lengths).range(-792.0..=1584.0).fixed_decimals(2);
                        let out = field.size(ControlSize::Md).show(ui);
                        apply_edits(app, out.edit.events, |app, v: Option<f64>| {
                            if let Some(pt) = v {
                                let _ = app.run("para.indents", json!({"right": pt}));
                            }
                        });
                    });
                });
                Stack::new().gap(Gap::None).show(ui, |ui, _| {
                    heading_row(ui, caption("Spacing"));
                    Grid::new(&PARAGRAPH_GRID).gap(Gap::Tight).show(ui, |ui, _| {
                        caption("Before:").show(ui);
                        let field = NumberField::new(tl!("Before"), Bind::bound(&mut before)).unit_kind(UnitKind::Points).range(0.0..=1584.0);
                        let out = field.size(ControlSize::Md).show(ui);
                        apply_edits(app, out.edit.events, |app, v: Option<f64>| {
                            if let Some(pt) = v {
                                let _ = app.run("para.spacing", json!({"before": pt}));
                            }
                        });
                        caption("After:").show(ui);
                        let field = NumberField::new(tl!("After"), Bind::bound(&mut after)).unit_kind(UnitKind::Points).range(0.0..=1584.0);
                        let out = field.size(ControlSize::Md).show(ui);
                        apply_edits(app, out.edit.events, |app, v: Option<f64>| {
                            if let Some(pt) = v {
                                let _ = app.run("para.spacing", json!({"after": pt}));
                            }
                        });
                    });
                });
            });
        },
    );
    row.group(RibbonGroup::new("layout.arrange", tl!("Arrange"), IconId::new("wordcraft.more").into()), |ui| {
        position_menu(ui);
        wrap_menu(ui, app);
        Stack::new().gap(Gap::Tight).show(ui, |ui, _| {
            Button::command(CommandRef::new("arrange.bringForward")).icon(IconId::new("bringForward")).show(ui);
            Button::command(CommandRef::new("arrange.sendBackward")).icon(IconId::new("sendBackward")).show(ui);
            Button::command(CommandRef::new("arrange.selectionPane")).icon(IconId::new("selectionPane")).show(ui);
        });
        // Align, Group and Rotate show their icons alone, as the old ribbon showed them.
        super::common::icon_only(ui, |ui| {
            Stack::new().gap(Gap::Tight).show(ui, |ui, _| {
                align_menu(ui);
                group_menu(ui, app);
                rotate_menu(ui);
            });
        });
    });    // Vwrite: Paragraph Tools (no Word equivalent), moved here from Home so Home matches Word.
    super::home::paragraph_tools(row, app);
}
