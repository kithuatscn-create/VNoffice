//! Vwrite: the contextual Header & Footer tab (Đầu trang & Chân trang), shown while a header or footer is being
//! edited, as Word 365 shows it: Header & Footer, Insert, Navigation, Options, Position and Close.

use std::ops::RangeInclusive;

use craft::behavior::IconId;
use craft::keymap::CommandRef;
use craft::menu::ribbon::{RibbonGroup, RibbonRow};
use craft::ui::buttons::{Arrangement, Button, ToggleButton};
use craft::ui::choice::Checkbox;
use craft::ui::contract::{Bind, Gap, Props as _, Show as _, ShowContainer as _, Sizing, TooltipSpec};
use craft::ui::display::Divider;
use craft::ui::form::Field;
use craft::ui::layout_components::{Row, Stack};
use craft::ui::menu::MenuItem;
use craft::ui::text::NumberField;

use super::common::menu_button;
use super::{Ui, WordApp, json};
use crate::undo_marks::apply_edits;

/// The tab's name (the English key; shown as "Đầu trang & Chân trang").
pub(crate) const HEADER_FOOTER_TAB: &str = "Header & Footer";

/// Whether the caret is in a header (`Some(true)`) or a footer (`Some(false)`); `None` anywhere else.
pub(crate) fn editing_header(s: &wordcraft_engine::Session) -> Option<bool> {
    let wordcraft_doc::StoryRef::Part(id) = s.sel.focus.story else { return None };
    match s.doc.parts.get(&id).map(|p| &p.kind) {
        Some(wordcraft_doc::PartKind::Header) => Some(true),
        Some(wordcraft_doc::PartKind::Footer) => Some(false),
        _ => None,
    }
}

/// The Header & Footer tab's groups.
pub(super) fn header_footer(row: &mut RibbonRow<'_>, app: &mut WordApp) {
    let in_header = editing_header(&app.session).unwrap_or(true);
    let page = app.session.page_hint;
    // The section the caret's page shows: a section linked to the one before shows that one's header.
    let index = wordcraft_engine::cmd::page::hf_section_of_focus(&mut app.session);
    let section = app.session.doc.sections().get(index).map(|(_, x)| (*x).clone()).unwrap_or_default();
    let set = if in_header { &section.headers } else { &section.footers };
    let linked = index > 0 && set.default.is_none() && set.first.is_none() && set.even.is_none();
    let first_page = section.title_page;
    let odd_even = app.session.doc.settings.even_odd_headers;
    let (header_pt, footer_pt) = (section.header, section.footer);

    row.group(RibbonGroup::new("hf.headerFooter", tl!("Header & Footer"), IconId::new("header").into()), |ui| {
        super::insert::header_footer_menus(ui);
    });

    row.group(RibbonGroup::new("hf.insert", tl!("Insert"), crate::icons::spec("dateTime")), |ui| {
        Button::command(CommandRef::with_params("ui.dialog", json!({"name": "dateTime"})))
            .label(tl!("Date &\nTime"))
            .icon(crate::icons::spec("dateTime"))
            .tooltip(tl!("Date & Time"))
            .arrangement(Arrangement::Stacked)
            .show(ui);
        menu_button(
            ui,
            Button::new(tl!("Document\nInfo")).icon(IconId::new("vwDocInfo")).tooltip(tl!("Document Info")).arrangement(Arrangement::Stacked),
            tl!("Document Info"),
            Some("insert.field"),
            |ui, _| {
                for (label, instr) in [
                    ("Author", "AUTHOR"),
                    ("File Name", "FILENAME"),
                    ("File Path", "FILENAME \\p"),
                    ("Document Title", "TITLE"),
                ] {
                    MenuItem::command(CommandRef::with_params("insert.field", json!({ "instr": instr }))).label(tl!(label)).show(ui);
                }
                Divider::horizontal().show(ui);
                MenuItem::command(CommandRef::with_params("ui.dialog", json!({"name": "field"}))).label(tl!("Field…")).show(ui);
            },
        );
        Button::command(CommandRef::with_params("insert.picture", json!({})))
            .label(tl!("Pictures"))
            .icon(IconId::new("picture"))
            .tooltip(tl!("Pictures"))
            .arrangement(Arrangement::Stacked)
            .show(ui);
    });

    row.group(RibbonGroup::new("hf.navigation", tl!("Navigation"), IconId::new("vwGoToHeader").into()), |ui| {
        Button::command(CommandRef::with_params("insert.editHeader", json!({ "page": page })))
            .label(tl!("Go to\nHeader"))
            .icon(IconId::new("vwGoToHeader"))
            .tooltip(tl!("Go to Header"))
            .arrangement(Arrangement::Stacked)
            .enabled(!in_header)
            .show(ui);
        Button::command(CommandRef::with_params("insert.editFooter", json!({ "page": page })))
            .label(tl!("Go to\nFooter"))
            .icon(IconId::new("vwGoToFooter"))
            .tooltip(tl!("Go to Footer"))
            .arrangement(Arrangement::Stacked)
            .enabled(in_header)
            .show(ui);
        Stack::new().gap(Gap::Tight).show(ui, |ui, _| {
            Button::command(CommandRef::new("hf.previous"))
                .label(tl!("Previous"))
                .icon(IconId::new("previous"))
                .tooltip(tl!("Previous Section"))
                .show(ui);
            Button::command(CommandRef::new("hf.next")).label(tl!("Next")).icon(IconId::new("next")).tooltip(tl!("Next Section")).show(ui);
            ToggleButton::command(CommandRef::with_params("layout.linkToPrevious", json!({ "footer": !in_header })))
                .label(tl!("Link to Previous"))
                .icon(IconId::new("vwLinkPrevious"))
                .selected(linked)
                .show(ui);
        });
    });

    row.group(RibbonGroup::new("hf.options", tl!("Options"), IconId::new("header").into()), |ui| {
        Stack::new().gap(Gap::Tight).show(ui, |ui, _| {
            option_check(ui, app, "Different First Page", "layout.differentFirstPage", first_page);
            option_check(ui, app, "Different Odd & Even Pages", "layout.differentOddEven", odd_even);
        });
    });

    row.group(RibbonGroup::new("hf.position", tl!("Position"), IconId::new("vwHeaderTop").into()), |ui| {
        Stack::new().gap(Gap::Tight).show(ui, |ui, _| {
            Row::new().show(ui, |ui, _| {
                distance_field(ui, app, "Header from Top:", "header", header_pt, 0.0..=300.0);
            });
            Row::new().show(ui, |ui, _| {
                distance_field(ui, app, "Footer from Bottom:", "footer", footer_pt, 0.0..=300.0);
            });
        });
    });

    row.group(RibbonGroup::new("hf.close", tl!("Close"), IconId::new("vwCloseHeaderFooter").into()), |ui| {
        Button::command(CommandRef::new("insert.closeHeader"))
            .label(tl!("Close Header\nand Footer"))
            .icon(IconId::new("vwCloseHeaderFooter"))
            .tooltip(tl!("Close Header and Footer"))
            .arrangement(Arrangement::Stacked)
            .show(ui);
    });
}

/// One of the Options check boxes: runs `id` with the new value.
fn option_check(ui: &mut Ui, app: &mut WordApp, label: &str, id: &str, on: bool) {
    let out = Checkbox::new(Bind::given(on)).label(tl!(label).to_string()).show(ui);
    if let Some(&value) = out.events.committed() {
        let _ = app.run(id, json!({ "value": value }));
    }
}

/// Header from Top / Footer from Bottom: a length in any unit, run through `hf.position`.
fn distance_field(ui: &mut Ui, app: &mut WordApp, label: &str, key: &str, pt: f32, range: RangeInclusive<f32>) {
    let lengths = crate::options::lengths(app.session.units());
    let mut events = None;
    Field::new(tl!(label).to_string()).id_salt(("hf_distance_label", key)).sizing(Sizing::Content).show(ui, |ui, _| {
        let field = NumberField::length(tl!(label).to_string(), Bind::given(Some(f64::from(pt))), lengths)
            .range(f64::from(*range.start())..=f64::from(*range.end()))
            .tooltip(TooltipSpec::new(tl!("Type a distance in any unit, such as 1.25 cm or 0.5 in.").to_string()))
            .id_salt(("hf_distance", key));
        events = Some(field.show(ui).edit.events);
    });
    let key = key.to_string();
    let Some(events) = events else { return };
    apply_edits(app, events, move |app, v: Option<f64>| {
        let Some(v) = v.map(|v| v as f32).filter(|v| range.contains(v)) else { return };
        let _ = app.run("hf.position", json!({ key.as_str(): v }));
    });
}
