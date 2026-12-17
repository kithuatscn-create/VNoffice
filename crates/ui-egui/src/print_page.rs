//! File › Print (#641): the print settings and a preview of the pages.
//!
//! Page range and parity shape the PDF. Native printer settings and copy collation go to
//! the shared spooler; browser printing and saved print PDFs retain copies in the PDF.

mod preview;

use std::sync::Arc;

use craft::theme::Variant;
use craft::theme::variant::Tone;
use craft::ui::buttons::{Arrangement, Button, ButtonFrame, Link};
use craft::ui::contract::{
    Bind, Entry, FieldLayout, Gap, LeastWidth, Props as _, Scroll, Show as _, ShowContainer as _, Sizing, Trigger, WrapWidth, clicked,
};
use craft::ui::display::{Shade, Text};
use craft::ui::form::Field;
use craft::ui::layout_components::{Row, Stack};
use craft::ui::menu::Menu;
use craft::ui::patterns::form_dialogs::PreviewView;
use craft::ui::pickers::Select;
use craft::ui::primitives::HAlign;
use craft::ui::runtime::env::Label;
use craft::ui::runtime::memory::Remember as _;
use craft::ui::style::TypeRole;
use craft::ui::text::{NumberField, TextField};
use egui::Ui;
use serde_json::{Value, json};
use wordcraft_layout::DocLayout;

use crate::WordApp;

/// The Print page's settings. Not saved with the document or the UI state.
#[derive(Clone, Debug, PartialEq)]
pub struct PrintSettings {
    /// `all`, `current`, `selection` or `custom`.
    pub range: String,
    /// The custom range text, like `1-3, 5`.
    pub pages: String,
    /// `all`, `odd` or `even`.
    pub parity: String,
    pub copies: u32,
    pub collate: bool,
    /// The physical sheet side shown in the planned print job (0-based).
    pub preview: usize,
    /// `auto`, `portrait` or `landscape`.
    pub orientation: String,
    /// Scale to paper size (#2108): `none` prints the document's page sizes, a Layout › Size
    /// name scales every page onto that paper. The document itself is unchanged.
    pub paper: String,
    /// Physical grid size or booklet binding, independent of document page setup.
    pub pages_per_sheet: String,
}

impl Default for PrintSettings {
    /// Start with one page per sheet and the document's paper size.
    fn default() -> Self {
        PrintSettings {
            range: "all".into(),
            pages: String::new(),
            parity: "all".into(),
            copies: 1,
            collate: true,
            preview: 0,
            orientation: "auto".into(),
            paper: NO_SCALING.into(),
            pages_per_sheet: "1".into(),
        }
    }
}

impl PrintSettings {
    /// The params of `ui.print` and `file.printPdf` for these settings.
    pub fn params(&self) -> Value {
        let mut v = json!({
            "range": self.range,
            "parity": self.parity,
            "copies": self.copies,
            "collate": self.collate,
            "orientation": self.orientation,
            "pagesPerSheet": self.pages_per_sheet.parse::<u32>().map_or_else(|_| json!(self.pages_per_sheet), |n| json!(n)),
        });
        if self.range == "custom" {
            v["pages"] = json!(self.pages);
        }
        if self.paper != NO_SCALING {
            v["paper"] = json!(self.paper);
        }
        v
    }

    /// The paper pages are scaled to, as (width, height) in points, or `None` for their own size.
    pub fn paper_size(&self) -> Option<(f32, f32)> {
        wordcraft_geom::paper_by_name(&self.paper).map(|(_, w, h)| (w, h))
    }
}

/// The Print page's state, per window: the settings, what was said of the last job, and the preview's view.
pub struct PrintPage {
    /// What gets printed.
    pub settings: PrintSettings,
    /// The generation (`WordApp::print_gen`) of the job result this window has already said, in
    /// its status bar or on this page: a result of the same text from a later job is another one.
    pub(crate) said: Option<u64>,
    /// The generation of the result held back on this opening of the page.
    pub(crate) hidden: Option<u64>,
    /// The frame whose first pass decided what this opening holds back: the page counts as appearing through every
    /// pass of that frame, and the later passes must not read the page's own "said" mark of the first one.
    opened_in: Option<u64>,
    /// The preview's zoom and pan; it follows the pane until the user zooms or pans.
    pub(crate) view: PreviewView,
    /// The output layout, kept while what it is made from ([`LayoutKey`]) is unchanged.
    layout: Option<(LayoutKey, Arc<DocLayout>)>,
}

impl PrintPage {
    /// The preview's zoom range: 10% to 500%, as the status bar's.
    const ZOOM: std::ops::RangeInclusive<f32> = 0.1..=5.0;

    /// A view that follows the preview pane.
    pub(crate) fn fit_view() -> PreviewView {
        PreviewView::fitting().zoom_range(Self::ZOOM)
    }
}

impl Default for PrintPage {
    fn default() -> Self {
        PrintPage { settings: PrintSettings::default(), said: None, hidden: None, opened_in: None, view: PrintPage::fit_view(), layout: None }
    }
}

pub(crate) const RANGES: [(&str, &str); 4] =
    [("all", "All pages"), ("current", "Current page"), ("selection", "Selected pages"), ("custom", "Custom range")];
pub(crate) const PARITIES: [(&str, &str); 3] = [("all", "All pages in the range"), ("odd", "Odd pages only"), ("even", "Even pages only")];
/// The Scale to paper size choice that keeps each page's own size.
pub(crate) const NO_SCALING: &str = "none";
pub(crate) const ORIENTATIONS: [(&str, &str); 3] = [("auto", "Auto orientation"), ("portrait", "Portrait"), ("landscape", "Landscape")];
/// The Pages per sheet choices: grids and the two booklet bindings.
pub(crate) const PAGES_PER_SHEET: [(&str, &str); 8] = [
    ("1", "1"),
    ("2", "2"),
    ("4", "4"),
    ("6", "6"),
    ("9", "9"),
    ("16", "16"),
    ("booklet", "Booklet (left binding)"),
    ("bookletReverse", "Booklet (right binding)"),
];

/// The settings that decide how tracked changes and comments look in the print preview:
/// Print Markup and Track Changes Options.
type MarkupKey = (bool, wordcraft_layout::display::MarkupOptions);

/// The [`MarkupKey`] now.
fn markup_key(app: &WordApp) -> MarkupKey {
    (app.session.prefs.print_markup, app.session.prefs.markup.clone())
}

/// What the preview's layout is made from besides the document's text: the document id, the
/// revision, Print Markup and Track Changes Options, the file name and path FILENAME fields show
/// (#6282: Save As and Rename change them without an edit), the numeral mode (#6265: it changes
/// the display without an edit or a revision), and the font database generation the app has seen
/// (#6283: `WordApp::watch_fonts` moves it when fonts are added or removed).
type LayoutKey = (u64, u64, MarkupKey, wordcraft_layout::NumeralMode, (String, String), u64);

/// The [`LayoutKey`] now.
fn layout_key(app: &WordApp) -> LayoutKey {
    (app.session.document_id(), app.session.rev(), markup_key(app), app.session.view.numeral, app.session.resolved_filenames(), app.font_generation)
}

/// The output layout, kept in `cache` while what it is made from ([`LayoutKey`]) is unchanged.
// lean: keyed on the app's own inputs until the engine has an export/layout generation (#6282, #6283).
fn layout_of(app: &WordApp, cache: &mut Option<(LayoutKey, Arc<DocLayout>)>) -> Arc<DocLayout> {
    let key = layout_key(app);
    if let Some((k, l)) = cache
        && *k == key
    {
        return l.clone();
    }
    let l = app.session.print_layout(app.session.prefs.print_markup);
    *cache = Some((key, l.clone()));
    l
}

/// How the preview draws a page: tracked changes marked as the print job marks them, headers and
/// footers at full strength (the preview is the printed page, not the editing view).
pub(super) fn preview_options(app: &WordApp) -> wordcraft_render::RenderOptions {
    let mut opts = wordcraft_render::RenderOptions::default();
    opts.display.markup = app.session.prefs.print_markup;
    opts.display.revisions = app.session.prefs.markup.clone();
    opts.display.dim_header = false;
    opts
}

/// One choice list over `(id, label)` pairs, named `label`; true when the choice changed.
fn choice(ui: &mut Ui, label: &str, salt: &str, current: &mut String, items: &[(&str, &str)]) -> bool {
    let mut changed = false;
    // The name above its list, as production's settings column.
    Field::new(label.to_owned()).id_salt(salt).layout(FieldLayout::Above).show(ui, |ui, _| {
        changed = unlabelled_choice(ui, label, salt, current, items);
    });
    changed
}

/// The list of `choice` with no name above it, `label` only its accessible name: production's second Pages list
/// (Pages in the range) sits under the first, which the one "Pages" heads.
fn unlabelled_choice(ui: &mut Ui, label: &str, salt: &str, current: &mut String, items: &[(&str, &str)]) -> bool {
    let entries: Vec<Entry<String>> = items.iter().map(|(id, name)| Entry::new((*id).to_owned(), tl!(name).to_owned())).collect();
    let picked = Select::new(label.to_owned(), Bind::given(current.clone()), &entries).id_salt(salt).show(ui);
    match picked.value() {
        Some(value) if value != current => {
            *current = value.clone();
            true
        }
        _ => false,
    }
}

/// The Print page: settings on the left, the preview on the right.
pub fn show(app: &mut WordApp, ui: &mut Ui) {
    let mut cache = app.print.layout.take();
    let lay = layout_of(app, &mut cache);
    app.print.layout = cache;
    let total = lay.pages.len();
    app.print.settings.preview = app.print.settings.preview.min(total.saturating_sub(1));
    let chooses = app.services.print.as_ref().is_some_and(|spool| spool.chooses_printer());
    let can_print = app.services.print.is_some();
    Stack::new().fill().show(ui, |ui, cx| {
        // Opened afresh, the page doesn't repeat how the last job went when this window already said
        // it (its status bar, or this page): `printing.message` itself stays, as `ui.printSettings`
        // and other windows still report it. What the printers are doing (finding them, none found)
        // always shows.
        // `appeared` holds through every pass of the opening frame: the first pass decides.
        let frame = ui.ctx().cumulative_frame_nr();
        let opened = cx.appeared() && app.print.opened_in != Some(frame);
        if opened {
            app.print.opened_in = Some(frame);
        }
        let result = |m: &Option<crate::printing::Feedback>| {
            matches!(
                m,
                Some(crate::printing::Feedback::Submitted(_) | crate::printing::Feedback::Failed(_) | crate::printing::Feedback::WorkerStopped)
            )
        };
        let message = app.printing.message.clone();
        let generation = app.print_gen;
        if opened {
            app.print.hidden = (result(&message) && app.print.said == Some(generation)).then_some(generation);
        }
        // A later message (a job started again, then failed the same way) is shown afresh.
        if app.print.hidden != Some(generation) {
            app.print.hidden = None;
        }
        let hide_message = app.print.hidden.is_some();
        if !hide_message {
            // Shown here, so the next opening needn't repeat it.
            app.print.said = result(&message).then_some(generation);
        }
        let ready = !chooses || app.printing.ready();
        // The row takes the page, so the preview beside the settings column fills the room left (production: the
        // preview takes the page's height beside a 380 pt column).
        Row::new().fill().gap(Gap::Section).show(ui, |ui, _| {
            // Production's settings column is 380 pt (a dialog's least content width), with no frame of its own on the
            // page, scrolling down the page's height; its paragraphs wrap inside it: the column's wrap width keeps the
            // long notes from widening it over the preview.
            let _ = Stack::new()
                .sizing(Sizing::FillHeight)
                .least_width(LeastWidth::Dialog)
                .wrap_width(WrapWidth::Column)
                .scroll(Scroll::vertical())
                .label(Label::from(tl!("Print").to_owned()))
                .gap(Gap::Stack)
                .show(ui, |ui, _| settings(app, ui, &lay, hide_message, chooses, can_print, ready));
            preview::show(app, ui, &lay);
        });
    });
}

/// Enter on the Print page: prints with the page's settings when a job can start. The File page's key scope
/// routes the key here while nothing has focus; a focused control takes Enter itself.
pub(crate) fn print_requested(app: &mut WordApp, _ctx: &egui::Context) {
    let chooses = app.services.print.as_ref().is_some_and(|spool| spool.chooses_printer());
    let can_print = app.services.print.is_some();
    if can_print && (!chooses || app.printing.ready()) {
        let params = app.print.settings.params();
        let _ = app.run("ui.print", params);
    }
}

/// The settings column, laid out as Word's Print page: the Print button beside Copies, the Printer section, then the
/// Settings section of choice cards and the Page Setup link. Export lives on File › Export and File › Save As.
fn settings(app: &mut WordApp, ui: &mut Ui, lay: &Arc<DocLayout>, hide_message: bool, chooses: bool, can_print: bool, ready: bool) {
    let total = lay.pages.len();
    let current = app.session.current_pages(lay);
    if chooses && let Some(discover) = app.services.print.as_ref().map(|spool| spool.discoverer()) {
        // The printers are found once as the page first shows; Refresh finds them again.
        let never_found = app.printing.printers.is_empty() && !app.printing.discovering() && app.printing.message.is_none();
        if never_found {
            let _ = app.printing.refresh(&discover);
        }
        app.printing.poll(ui.ctx());
    }

    // Word's top row: the big Print button with the printer beside the number of copies.
    let mut print_clicked = false;
    let _ = Row::new().gap(Gap::Section).id_salt("print_top").show(ui, |ui, _| {
        if can_print {
            let button = Button::new(tl!("Print"))
                .icon(crate::icons::id("print"))
                .arrangement(Arrangement::Stacked)
                .variant(Variant::PRIMARY)
                .enabled(ready)
                .id_salt("print")
                .show(ui);
            print_clicked |= clicked(&button);
        }
        let copies = if chooses { app.printing.settings.copies } else { app.print.settings.copies };
        let free = !app.printing.busy();
        Field::new(tl!("Copies:")).id_salt("copies").layout(FieldLayout::Beside).show(ui, |ui, _| {
            let field = NumberField::new(tl!("Copies"), Bind::given(Some(f64::from(copies))))
                .step(1.0)
                .range(1.0..=f64::from(wordcraft_engine::print::MAX_COPIES))
                .commit_decimals(0)
                .enabled(free);
            if let Some(n) = field.show(ui).value().copied().flatten() {
                let n = (n.round() as u32).clamp(1, wordcraft_engine::print::MAX_COPIES);
                app.print.settings.copies = n;
                app.printing.settings.copies = n;
            }
        });
    });
    if chooses {
        app.print.settings.copies = app.printing.settings.copies;
    }
    if print_clicked {
        let params = app.print.settings.params();
        let _ = app.run("ui.print", params);
    }

    // Printer: the chosen printer and its state in a dropdown box, then Printer Properties.
    Text::new(tl!("Printer")).role(TypeRole::Title).show(ui);
    if chooses {
        printer_choice(app, ui, hide_message);
    } else if can_print {
        Text::new(tl!("Printing opens the system print dialog, where you choose the printer.")).shade(Shade::Muted).show(ui);
    } else {
        Text::new(tl!("Printing isn't available here. Use File › Export to save a PDF you can print from any viewer.")).shade(Shade::Muted).show(ui);
    }

    // Settings: one card per choice, as Word's.
    Text::new(tl!("Settings")).role(TypeRole::Title).show(ui);
    let mut restart = range_card(app, ui);
    let pages = app.print.settings.pages.clone();
    let mut typed = None;
    Field::new(tl!("Pages:")).id_salt("print_pages").layout(FieldLayout::Beside).show(ui, |ui, _| {
        let field = TextField::new(tl!("Pages"), Bind::given(pages.clone()))
            .placeholder(tl!("Pages like 1-3, 5"))
            .limit(wordcraft_engine::print::MAX_SPEC_CHARS);
        if let Some(text) = field.show(ui).value() {
            typed = Some(text.clone());
        }
    });
    if let Some(text) = typed {
        // Typing pages prints those pages, as Word's Pages box does.
        app.print.settings.range = if text.trim().is_empty() { "all".into() } else { "custom".into() };
        app.print.settings.pages = text;
        restart = true;
    }
    if restart {
        // Show the first page that will print.
        app.print.settings.preview = 0;
    }
    // Vwrite: Word's cards in Word's order: sides, collation, orientation, paper, margins, pages per sheet (with
    // Scale to Paper Size). Word has no colour card; grayscale stays in the printer's own properties.
    if chooses {
        duplex_card(app, ui);
    } else {
        let _ = card(ui, "print_duplex", "onePage", tl!("Print One Sided"), tl!("Only print on one side of the page"), &[], false);
    }
    collate_card(app, ui);
    orientation_card(app, ui);
    paper_card(app, ui, lay);
    margins_card(app, ui);
    pages_per_sheet_card(app, ui);
    if app.print.settings.pages_per_sheet.starts_with("booklet") {
        Text::new(tl!("Booklets: duplex on the short edge. Blank pages are added at the end.")).shade(Shade::Muted).show(ui);
    }
    if Link::new(tl!("Page Setup")).id_salt("page_setup").show(ui).clicked() {
        let _ = app.run("ui.dialog", json!({"name": "pageSetup"}));
    }

    // As Word: nothing under the link unless the pages typed can't print.
    if let Err(e) = wordcraft_engine::print::plan(&app.print.settings.params(), total, current) {
        Text::new(e.to_string()).tone(Tone::Bad).show(ui);
    }
}

/// One Word-style setting card: the icon, the choice's name over a muted note, and a chevron, in a dropdown's box
/// across the column. A click opens the list of `entries`; the value picked this pass is returned.
fn card(ui: &mut Ui, salt: &str, icon: &'static str, title: &str, detail: &str, entries: &[Entry<String>], enabled: bool) -> Option<String> {
    let button = Button::new(title.to_owned())
        .icon(crate::icons::id(icon))
        .trailing_icon(crate::icons::id("chevronDown"))
        .frame(ButtonFrame::Dropdown)
        .sizing(Sizing::FillWidth)
        .align(HAlign::Start)
        .enabled(enabled)
        .id_salt(salt);
    let button = if detail.is_empty() { button } else { button.detail(detail.to_owned()) };
    let out = button.show(ui);
    if !enabled {
        return None;
    }
    Menu::new(title.to_owned()).opened_by(&out.response, Trigger::Click).pick(ui, entries).picked
}

/// An entry of a card's list: `value`, named `title`, `detail` as its description, checked when it is the choice.
fn card_entry(value: &str, title: &str, detail: &str, checked: bool) -> Entry<String> {
    let entry = Entry::new(value.to_owned(), title.to_owned()).checked(checked);
    if detail.is_empty() { entry } else { entry.description(detail.to_owned()) }
}

/// The printer box: the chosen printer and what it is doing, a list of the printers found, Refresh, Cancel printing
/// while a job runs, and Printer Properties (the driver's own preferences window, on Windows).
fn printer_choice(app: &mut WordApp, ui: &mut Ui, hide_message: bool) {
    use crate::printing::{Destination, Feedback};
    let names = craft::print::ui::shown_names(&app.printing.printers);
    let chosen = match &app.printing.settings.destination {
        Destination::Printer(name) => name.clone(),
        _ => String::new(),
    };
    let shown = app
        .printing
        .printers
        .iter()
        .zip(names.iter())
        .find(|(printer, _)| printer.name == chosen)
        .map(|(_, shown)| shown.clone());
    let status = match app.printing.message.as_ref().filter(|_| !hide_message) {
        Some(message) => crate::printing::feedback(message, |label| crate::i18n::t(label).to_owned()),
        None if app.printing.discovering() => tl!("Finding printers…").to_owned(),
        None if shown.is_some() => tl!("Ready").to_owned(),
        None => String::new(),
    };
    let title = shown.unwrap_or_else(|| {
        if matches!(app.printing.message, Some(Feedback::NoPrinters | Feedback::DiscoveryFailed)) {
            tl!("No printer").to_owned()
        } else {
            tl!("Select a printer").to_owned()
        }
    });
    let entries: Vec<Entry<String>> = app
        .printing
        .printers
        .iter()
        .zip(names.iter())
        .map(|(printer, shown)| {
            let label = if printer.default { format!("{shown} {}", tl!("(default)")) } else { shown.clone() };
            Entry::new(printer.name.clone(), label).checked(printer.name == chosen)
        })
        .collect();
    let free = !app.printing.busy();
    if let Some(name) = card(ui, "print_printer", "print", &title, &status, &entries, free && !entries.is_empty()) {
        app.printing.settings.destination = Destination::Printer(name);
    }
    if let Some(note) = app.printing.printers.iter().find(|printer| printer.name == chosen).and_then(|printer| printer.own_dialog.clone()) {
        Text::new(note).shade(Shade::Muted).show(ui);
    }
    let mut refresh = false;
    let mut cancel = false;
    let mut properties = false;
    let _ = Row::new().gap(Gap::Item).id_salt("printer_links").show(ui, |ui, _| {
        if craft::print::HAS_PRINTER_PREFERENCES && !chosen.is_empty() && Link::new(tl!("Printer Properties")).id_salt("printer_properties").show(ui).clicked() {
            properties = true;
        }
        if Link::new(tl!("Refresh")).id_salt("printer_refresh").enabled(free && !app.printing.discovering()).show(ui).clicked() {
            refresh = true;
        }
        // A job can wait long on a sleeping printer's driver; Cancel frees the page.
        if app.printing.busy() && Link::new(tl!("Cancel printing")).id_salt("cancel").show(ui).clicked() {
            cancel = true;
        }
    });
    if properties && let Err(error) = craft::print::open_printer_preferences(&chosen) {
        log::warn!("printer properties: {error}");
    }
    if refresh && let Some(discover) = app.services.print.as_ref().map(|spool| spool.discoverer()) {
        let _ = app.printing.refresh(&discover);
    }
    if cancel {
        let _ = app.run("ui.printCancel", json!({}));
    }
}

/// Print All Pages, Print Selection, Print Current Page or Custom Print, then Print Markup and odd or even pages only,
/// in Word's order; true when what prints changed.
fn range_card(app: &mut WordApp, ui: &mut Ui) -> bool {
    let s = &app.print.settings;
    let markup = app.session.prefs.print_markup;
    let ranges: [(&str, &str, &str); 4] = [
        ("all", tl!("Print All Pages"), tl!("The whole thing")),
        ("selection", tl!("Print Selection"), tl!("Just what you selected")),
        ("current", tl!("Print Current Page"), tl!("Just this page")),
        ("custom", tl!("Custom Print"), tl!("Type specific pages, sections or ranges")),
    ];
    let (title, mut detail) = ranges.iter().find(|r| r.0 == s.range).map_or((ranges[0].1, ranges[0].2), |r| (r.1, r.2));
    if s.range == "custom" && !s.pages.trim().is_empty() {
        detail = s.pages.as_str();
    }
    let detail = match s.parity.as_str() {
        "odd" => format!("{detail} · {}", tl!("Only Print Odd Pages")),
        "even" => format!("{detail} · {}", tl!("Only Print Even Pages")),
        _ => detail.to_owned(),
    };
    let mut entries: Vec<Entry<String>> = ranges.iter().map(|(id, t, d)| card_entry(&format!("range:{id}"), t, d, *id == s.range)).collect();
    entries.push(Entry::separator());
    entries.push(card_entry("markup", tl!("Print Markup"), "", markup));
    entries.push(card_entry("parity:odd", tl!("Only Print Odd Pages"), "", s.parity == "odd"));
    entries.push(card_entry("parity:even", tl!("Only Print Even Pages"), "", s.parity == "even"));
    let title = title.to_owned();
    let Some(picked) = card(ui, "print_range", "file", &title, &detail, &entries, true) else { return false };
    if picked == "markup" {
        let _ = app.run("file.printMarkup", json!({"value": !markup}));
        return true;
    }
    let s = &mut app.print.settings;
    if let Some(range) = picked.strip_prefix("range:") {
        let changed = s.range != range;
        s.range = range.to_owned();
        changed
    } else if let Some(parity) = picked.strip_prefix("parity:") {
        // A checked choice picked again goes back to every page, as Word's check marks do.
        s.parity = if s.parity == parity { "all".to_owned() } else { parity.to_owned() };
        true
    } else {
        false
    }
}

/// One-sided, two-sided on either edge, or the printer's own setting (the spooler's duplex).
fn duplex_card(app: &mut WordApp, ui: &mut Ui) {
    use crate::printing::Duplex;
    let choices: [(&str, Option<Duplex>, &str, &str); 4] = [
        ("default", None, tl!("Printer Default Sides"), tl!("Use the printer's own setting")),
        ("off", Some(Duplex::Off), tl!("Print One Sided"), tl!("Only print on one side of the page")),
        ("long", Some(Duplex::LongEdge), tl!("Print on Both Sides, Long Edge"), tl!("Flip pages on the long edge")),
        ("short", Some(Duplex::ShortEdge), tl!("Print on Both Sides, Short Edge"), tl!("Flip pages on the short edge")),
    ];
    let now = app.printing.settings.duplex;
    let (title, detail) = choices.iter().find(|c| c.1 == now).map_or((choices[0].2, choices[0].3), |c| (c.2, c.3));
    let entries: Vec<Entry<String>> = choices.iter().map(|(id, value, t, d)| card_entry(id, t, d, *value == now)).collect();
    let free = !app.printing.busy();
    if let Some(picked) = card(ui, "print_duplex", "onePage", title, detail, &entries, free)
        && let Some(choice) = choices.iter().find(|c| c.0 == picked)
    {
        app.printing.settings.duplex = choice.1;
    }
}

/// Collated or uncollated copies.
fn collate_card(app: &mut WordApp, ui: &mut Ui) {
    let on = app.print.settings.collate;
    let choices: [(&str, bool, &str, &str); 2] =
        [("on", true, tl!("Collated"), "1,2,3 1,2,3 1,2,3"), ("off", false, tl!("Uncollated"), "1,1,1 2,2,2 3,3,3")];
    let (title, detail) = if on { (choices[0].2, choices[0].3) } else { (choices[1].2, choices[1].3) };
    let entries: Vec<Entry<String>> = choices.iter().map(|(id, value, t, d)| card_entry(id, t, d, *value == on)).collect();
    if let Some(picked) = card(ui, "print_collate", "copy", title, detail, &entries, !app.printing.busy()) {
        let value = picked == "on";
        app.print.settings.collate = value;
        app.printing.settings.collate = value;
    }
}

/// Color or grayscale (the spooler's grayscale setting). Vwrite shows no colour card, as Word.
#[allow(dead_code)]
fn color_card(app: &mut WordApp, ui: &mut Ui) {
    let gray = app.printing.settings.grayscale;
    let choices: [(&str, bool, &str, &str); 2] = [
        ("color", false, tl!("Print in Color"), tl!("Pages print in their own colors")),
        ("gray", true, tl!("Print in Grayscale"), tl!("Shades of gray only")),
    ];
    let (title, detail) = if gray { (choices[1].2, choices[1].3) } else { (choices[0].2, choices[0].3) };
    let entries: Vec<Entry<String>> = choices.iter().map(|(id, value, t, d)| card_entry(id, t, d, *value == gray)).collect();
    if let Some(picked) = card(ui, "print_color", "colors", title, detail, &entries, !app.printing.busy()) {
        app.printing.settings.grayscale = picked == "gray";
    }
}

/// Automatic, portrait or landscape; two pages per sheet and booklets always print landscape.
fn orientation_card(app: &mut WordApp, ui: &mut Ui) {
    let sheet = &app.print.settings;
    if sheet.pages_per_sheet == "2" || sheet.pages_per_sheet.starts_with("booklet") {
        let _ = card(ui, "print_orientation", "orientation", tl!("Landscape Orientation"), tl!("Set by the pages per sheet"), &[], false);
        return;
    }
    let choices: [(&str, &str, &str); 3] = [
        ("auto", tl!("Automatic Orientation"), tl!("Each page as it is laid out")),
        ("portrait", tl!("Portrait Orientation"), ""),
        ("landscape", tl!("Landscape Orientation"), ""),
    ];
    let (title, detail) = choices.iter().find(|c| c.0 == sheet.orientation).map_or((choices[0].1, choices[0].2), |c| (c.1, c.2));
    let entries: Vec<Entry<String>> = choices.iter().map(|(id, t, d)| card_entry(id, t, d, *id == sheet.orientation)).collect();
    if let Some(picked) = card(ui, "print_orientation", "orientation", title, detail, &entries, true) {
        app.print.settings.orientation = picked;
    }
}

/// A paper size in centimetres, as `21 cm x 29,7 cm` (the decimal comma of the Vietnamese interface).
fn paper_dimensions(w: f32, h: f32) -> String {
    let cm = |points: f32| {
        let text = format!("{:.1}", points / 72.0 * 2.54);
        let text = text.strip_suffix(".0").map_or(text.clone(), str::to_owned);
        text.replace('.', ",")
    };
    format!("{} cm x {} cm", cm(w), cm(h))
}

/// The paper, as Word's card: the document's paper size, and a pick sets the document's paper (Layout › Size), with
/// More Paper Sizes… opening Page Setup. Printing onto another paper is Scale to Paper Size, under pages per sheet.
fn paper_card(app: &mut WordApp, ui: &mut Ui, lay: &Arc<DocLayout>) {
    let own = lay.pages.first().map(|page| (page.w, page.h));
    let own_name = own.and_then(|(w, h)| wordcraft_geom::paper_name(w, h).or_else(|| wordcraft_geom::paper_name(h, w)));
    let own_size = own.map(|(w, h)| paper_dimensions(w, h)).unwrap_or_default();
    let title = own_name.map_or_else(|| tl!("Custom Size").to_owned(), str::to_owned);
    let mut entries: Vec<Entry<String>> =
        wordcraft_geom::PAPER_SIZES.iter().map(|(name, w, h)| card_entry(name, name, &paper_dimensions(*w, *h), Some(*name) == own_name)).collect();
    entries.push(Entry::separator());
    entries.push(card_entry("more", tl!("More Paper Sizes..."), "", false));
    if let Some(picked) = card(ui, "print_paper", "size", &title, &own_size, &entries, true) {
        if picked == "more" {
            let _ = app.run("ui.dialog", json!({"name": "pageSetup"}));
        } else {
            let _ = app.run("layout.size", json!({"name": picked}));
        }
    }
}

/// The margins, as Word's card: the caret section's preset (Normal, Narrow, Moderate, Wide, Mirrored, Office 2003
/// Default) or Custom Margins, and a pick sets the document's margins (Layout › Margins).
fn margins_card(app: &mut WordApp, ui: &mut Ui) {
    let current = wordcraft_engine::cmd::page::margins_preset_at(&app.session);
    let x = wordcraft_engine::cmd::page::sect(&app.session);
    let cm = |points: f32| {
        let text = format!("{:.2}", points / 72.0 * 2.54);
        let text = text.trim_end_matches('0').trim_end_matches('.').to_owned();
        format!("{} cm", text.replace('.', ","))
    };
    let summary = crate::i18n::fmt(
        tl!("Left: {left}   Right: {right}"),
        &[("left", &cm(x.margin_left)), ("right", &cm(x.margin_right))],
    );
    let presets: [(&str, &str); 6] = [
        ("normal", tl!("Normal Margins")),
        ("narrow", tl!("Narrow Margins")),
        ("moderate", tl!("Moderate Margins")),
        ("wide", tl!("Wide Margins")),
        ("mirrored", tl!("Mirrored Margins")),
        ("office2003", tl!("Office 2003 Default Margins")),
    ];
    let title = presets.iter().find(|p| Some(p.0) == current).map_or_else(|| tl!("Custom Margins").to_owned(), |p| p.1.to_owned());
    let mut entries: Vec<Entry<String>> = presets.iter().map(|(id, name)| card_entry(id, name, "", Some(*id) == current)).collect();
    entries.push(Entry::separator());
    entries.push(card_entry("custom", tl!("Custom Margins..."), "", false));
    if let Some(picked) = card(ui, "print_margins", "margins", &title, &summary, &entries, true) {
        if picked == "custom" {
            let _ = app.run("ui.dialog", json!({"name": "pageSetup"}));
        } else {
            let _ = app.run("layout.margins", json!({"preset": picked}));
        }
    }
}

/// How many pages go on each sheet, or a booklet, then Scale to Paper Size (no scaling, or a paper every page is
/// scaled onto), as Word's card.
fn pages_per_sheet_card(app: &mut WordApp, ui: &mut Ui) {
    let now = app.print.settings.pages_per_sheet.clone();
    let paper = app.print.settings.paper.clone();
    let name = |id: &str| -> String {
        match id {
            "1" => tl!("1 Page Per Sheet").to_owned(),
            "booklet" => tl!("Booklet (left binding)").to_owned(),
            "bookletReverse" => tl!("Booklet (right binding)").to_owned(),
            n => crate::i18n::fmt(tl!("{n} Pages Per Sheet"), &[("n", n)]),
        }
    };
    let mut entries: Vec<Entry<String>> = PAGES_PER_SHEET.iter().map(|(id, _)| card_entry(id, &name(*id), "", *id == now)).collect();
    entries.push(Entry::separator());
    let scale = tl!("Scale to Paper Size");
    entries.push(card_entry(&format!("scale:{NO_SCALING}"), &format!("{scale}: {}", tl!("No Scaling")), "", paper == NO_SCALING));
    entries.extend(
        wordcraft_geom::PAPER_SIZES
            .iter()
            .map(|(n, w, h)| card_entry(&format!("scale:{n}"), &format!("{scale}: {n}"), &paper_dimensions(*w, *h), *n == paper)),
    );
    let detail = match wordcraft_geom::paper_by_name(&paper) {
        Some((n, _, _)) if paper != NO_SCALING => format!("{scale}: {n}"),
        _ => String::new(),
    };
    if let Some(picked) = card(ui, "print_pages_per_sheet", "multiplePages", &name(now.as_str()), &detail, &entries, true) {
        match picked.strip_prefix("scale:") {
            Some(p) => app.print.settings.paper = p.to_owned(),
            None => app.print.settings.pages_per_sheet = picked,
        }
    }
}

/// The export "format" of a Word 2003 XML Document: an `.xml` file saved with `format: "wordml2003"`.
pub(crate) const EXPORT_WORD_2003: &str = "wordml2003";

/// The "save a copy" formats as (label, format), also the built-in browser's types when exporting.
pub(crate) const EXPORT_FORMATS: &[(&str, &str)] = &[
    ("PDF document (*.pdf)", "pdf"),
    ("Word document (*.docx)", "docx"),
    ("Word XML Document (*.xml)", "xml"),
    ("Word 2003 XML Document (*.xml)", EXPORT_WORD_2003),
    ("OpenDocument Text (*.odt)", "odt"),
    ("OpenDocument Text Template (*.ott)", "ott"),
    ("Flat OpenDocument Text (*.fodt)", "fodt"),
    ("Rich Text Format (*.rtf)", "rtf"),
    ("Web page (*.html)", "html"),
    ("Markdown (*.md)", "md"),
    ("LaTeX (*.tex)", "tex"),
    ("Plain text (*.txt)", "txt"),
    ("Page image (*.png)", "png"),
];

/// The file extension an export format writes.
pub(crate) fn export_file_ext(format: &str) -> &str {
    if format == EXPORT_WORD_2003 { "xml" } else { format }
}

/// Is `ext` an extension of a document or export type (the Export types, plus the older `.doc`
/// and `.htm`)? Such an extension on a typed name gives way to the chosen type's; any other
/// (`notes.v2`) is part of the name.
pub(crate) fn is_document_ext(ext: &str) -> bool {
    ["doc", "htm"].iter().any(|e| e.eq_ignore_ascii_case(ext)) || EXPORT_FORMATS.iter().any(|&(_, f)| export_file_ext(f).eq_ignore_ascii_case(ext))
}

/// The name an export to `format` is saved under: the chosen type's extension replaces a known
/// document extension (`notes.docx` as plain text is `notes.txt`) and is added to any other name.
pub(crate) fn export_name(name: &str, format: &str) -> String {
    let want = export_file_ext(format);
    let path = std::path::Path::new(name);
    // A dotfile name (`.docx`) has no extension for `Path::extension`, which the engine's save also
    // reads, so it is a stem and gets one (`.docx.xml`); a bare extension would be refused.
    match path.extension().and_then(|e| e.to_str()) {
        Some(e) if e.eq_ignore_ascii_case(want) => name.to_string(),
        Some(e) if is_document_ext(e) => path.with_extension(want).to_string_lossy().into_owned(),
        // `a.` has an empty extension: its dot is dropped before the type's is added.
        _ => format!("{}.{want}", name.trim_end_matches('.')),
    }
}

/// The "save a copy" formats (File › Export, and below the settings on the Print page).
pub fn export_formats(app: &mut WordApp, ui: &mut Ui) {
    // A refused or failed export, said here because Backstage hides the status bar (Export and Print pages both draw this).
    if !app.export_error.is_empty() {
        Text::new(app.export_error.clone()).show(ui);
    }
    // Each format is a button across the column, its name at the reading start, as production's 320 pt rows.
    for &(label, ext) in EXPORT_FORMATS {
        if clicked(&Button::new(tl!(label)).id_salt(ext).sizing(Sizing::FillWidth).align(HAlign::Start).show(ui)) {
            app.export_dialog(ext);
        }
    }
    // Linux and the BSDs (#3535): WordCraft's own browser when the system dialog doesn't appear.
    #[cfg(all(unix, not(target_os = "macos"), not(target_arch = "wasm32")))]
    {
        if clicked(&Button::new(tl!("Browse in WordCraft…")).id_salt("browse").sizing(Sizing::FillWidth).align(HAlign::Start).show(ui)) {
            let _ = app.run("ui.fileBrowser", json!({"purpose": "export"}));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Services;
    use wordcraft_engine::Session;

    /// Print Markup changes layout and pixels without changing the document revision.
    #[test]
    fn preview_refreshes_layout_and_texture_when_print_markup_toggles() {
        let mut session = Session::new(wordcraft_doc::Document::from_text("Synthetic print preview"));
        session.run("select.text", &json!({"text": "preview"})).unwrap();
        session.run("review.newComment", &json!({"text": "Synthetic printed comment"})).unwrap();
        session.prefs.markup.comments = true;
        let mut app = WordApp::new(session, Services::default());
        let mut cache = None;
        let rev = app.session.rev();
        let dirty = app.session.dirty;
        let mut previous = None;
        for markup in [false, true, false] {
            app.session.run("file.printMarkup", &json!({"value": markup})).unwrap();
            let layout = layout_of(&app, &mut cache);
            assert_eq!(layout.pages[0].markup > 0.0, markup);
            assert!(Arc::ptr_eq(&layout, &layout_of(&app, &mut cache)), "unchanged layout is reused");
            let revision = preview::inputs(&app);
            assert_eq!(revision, preview::inputs(&app));
            if let Some((old_layout, old_revision)) = previous.take() {
                assert!(!Arc::ptr_eq(&layout, &old_layout));
                assert_ne!(revision, old_revision, "the sheet is drawn again");
            }
            previous = Some((layout, revision));
            assert_eq!(app.session.rev(), rev);
            assert_eq!(app.session.dirty, dirty);
        }
    }

    /// Numeral display changes layout and pixels without changing the document revision
    /// (#6265): the preview must not reuse either cache.
    #[test]
    fn preview_refreshes_layout_and_texture_when_the_numeral_mode_changes() {
        let session = Session::new(wordcraft_doc::Document::from_text("2026 Report"));
        let mut app = WordApp::new(session, Services::default());
        let mut cache = None;
        let rev = app.session.rev();
        let mut previous = None;
        for mode in ["arabic", "hindi", "arabic"] {
            app.session.run("view.numeral", &json!({ "value": mode })).unwrap();
            let layout = layout_of(&app, &mut cache);
            assert!(Arc::ptr_eq(&layout, &layout_of(&app, &mut cache)), "unchanged layout is reused");
            let revision = preview::inputs(&app);
            assert_eq!(revision, preview::inputs(&app));
            if let Some((old_layout, old_revision)) = previous.take() {
                assert!(!Arc::ptr_eq(&layout, &old_layout));
                assert_ne!(revision, old_revision, "the sheet is drawn again");
            }
            previous = Some((layout, revision));
            assert_eq!(app.session.rev(), rev);
        }
    }

    /// A one-page synthetic document in a fresh preview.
    fn synthetic_app() -> (WordApp, egui::Context) {
        let session = Session::new(wordcraft_doc::Document::from_text("Synthetic print preview"));
        (WordApp::new(session, Services::default()), egui::Context::default())
    }

    /// Rename (and Save As) change what a FILENAME field shows without an edit (#6282): the
    /// preview lays the page out and draws it again.
    #[test]
    fn preview_follows_the_name_a_filename_field_shows() {
        let mut doc = wordcraft_doc::Document::new();
        let mut p = wordcraft_doc::Paragraph::new();
        let field = wordcraft_doc::InlineObject::Field {
            instr: "FILENAME".into(),
            result: String::new(),
            locked: false,
            dirty: false,
            code: false,
            form: String::new(),
        };
        p.insert_object(0, field, &Default::default()).unwrap();
        doc.body = vec![wordcraft_doc::para_block(p)];
        let mut app = WordApp::new(Session::new(doc), Services::default());
        let mut cache = None;
        let shown = |l: &DocLayout| -> String {
            l.pages[0]
                .items
                .iter()
                .filter_map(|it| {
                    if let wordcraft_layout::Placed::Lines { para, .. } = it {
                        Some(para.shown.iter().map(|s| s.1.as_str()).collect::<String>())
                    } else {
                        None
                    }
                })
                .collect()
        };
        let before = layout_of(&app, &mut cache);
        assert_eq!(shown(&before), app.session.resolved_filenames().0, "the untitled document's name");
        let revision = preview::inputs(&app);
        let rev = app.session.rev();
        app.session.run("file.rename", &json!({"name": "Quarterly report"})).unwrap();
        assert_eq!(app.session.rev(), rev, "renaming is no edit");
        let after = layout_of(&app, &mut cache);
        assert_eq!(shown(&after), "Quarterly report");
        assert_ne!(preview::inputs(&app), revision);
    }

    /// Fonts added or removed change the layout without an edit (#6283): once the app has seen the
    /// font database move, the preview lays the page out and draws it again.
    #[test]
    fn preview_follows_the_fonts() {
        let (mut app, _) = synthetic_app();
        let mut cache = None;
        let before = layout_of(&app, &mut cache);
        let revision = preview::inputs(&app);
        // What `watch_fonts` records when a font is added: not the shared database itself, which
        // tests running alongside change.
        app.font_generation = app.font_generation.wrapping_add(1);
        let after = layout_of(&app, &mut cache);
        assert!(!Arc::ptr_eq(&before, &after), "laid out again with the new fonts");
        assert!(Arc::ptr_eq(&after, &layout_of(&app, &mut cache)), "and kept while the fonts stay");
        assert_ne!(preview::inputs(&app), revision);
    }

    /// The Print page's preview shown in a harness at `ppp` pixels per point over the synthetic page.
    fn harness(ppp: f32) -> egui_kittest::Harness<'static, WordApp> {
        let (app, _) = synthetic_app();
        crate::test_harness::builder()
            .with_size(egui::vec2(1000.0, 800.0))
            .with_pixels_per_point(ppp)
            .build_ui_state(|ui, app: &mut WordApp| show(app, ui), app)
    }

    /// The texture bytes the preview holds in the store of the context's current texture limit.
    fn stored_bytes(ctx: &egui::Context) -> usize {
        preview::thumbnails(ctx).cache().statistics(ctx).bytes
    }

    /// The GPU's texture limit changes with the GPU, as when the window moves to a display on
    /// another one (#6284): after the limit drops, the sheet is drawn again within it.
    #[test]
    fn preview_texture_follows_the_gpu_texture_limit() {
        const LIMIT: usize = 1024;
        let mut h = harness(4.0);
        h.input_mut().max_texture_side = Some(4096);
        h.run_steps(6);
        let roomy = stored_bytes(&h.ctx);
        assert!(roomy > LIMIT * LIMIT * 4, "the pane's sheet outgrows the lower limit: {roomy}");
        h.input_mut().max_texture_side = Some(LIMIT);
        h.run_steps(6);
        let limited = stored_bytes(&h.ctx);
        assert!(limited > 0 && limited <= LIMIT * LIMIT * 4, "{limited}");
    }

    /// The sheet follows the pane's shown size times the pixels per point: a denser display holds a
    /// bigger picture of the same pane.
    #[test]
    fn preview_texture_follows_the_exact_width_and_pixels_per_point() {
        let at = |ppp: f32| {
            let mut h = harness(ppp);
            h.run_steps(6);
            stored_bytes(&h.ctx)
        };
        let (sparse, dense) = (at(1.0), at(2.0));
        assert!(sparse > 0 && dense > sparse * 2, "{dense} {sparse}");
    }

    /// The preview pages as the print job does (#5269 review): without Print Markup tracked
    /// deletions take no space, whatever Track Changes Options mark them with.
    #[test]
    fn the_preview_pages_as_the_print_job() {
        let text: Vec<String> = (0..200).map(|i| format!("Line {i} of the old text")).collect();
        let doc = wordcraft_doc::Document::from_text(&text.join("\n"));
        let mut app = crate::WordApp::new(wordcraft_engine::Session::new(doc), Default::default());
        let mut cache = None;
        app.run("review.trackChanges", json!({"value": true})).unwrap();
        app.run("select.all", json!({})).unwrap();
        app.run("text.insert", json!({"text": "Kept"})).unwrap();
        // The preview is the printed page: headers and footers draw at full strength (#6267).
        assert!(!preview_options(&app).display.dim_header);
        let mut pages = |app: &crate::WordApp| (layout_of(app, &mut cache).pages.len(), app.session.print_pdf(&json!({})).unwrap().1.chosen);
        app.run("file.printMarkup", json!({"value": true})).unwrap();
        let (marked, job) = pages(&app);
        assert!(marked > 1 && marked == job, "{marked} vs {job}");
        app.run("file.printMarkup", json!({"value": false})).unwrap();
        assert_eq!(pages(&app), (1, 1));
        // The cached layout follows the Delete mark option too (it changes the layout with markup).
        app.run("file.printMarkup", json!({"value": true})).unwrap();
        app.run("review.trackingOptions", json!({"deleteMark": "hidden"})).unwrap();
        assert_eq!(pages(&app), (1, 1));
        // Changing revision colours refreshes the preview revision even on the same page count.
        let rev_before = preview::inputs(&app);
        app.run("review.trackingOptions", json!({"insertColor": "0000FF", "deleteColor": "FF0000"})).unwrap();
        let rev_after = preview::inputs(&app);
        assert_ne!(rev_before, rev_after, "tracking colours refresh preview revision");
    }

    /// Two documents at the same revision drawn in one window's context (#5270 review): each
    /// preview gets its own layout, not the other's cached one.
    #[test]
    fn the_preview_cache_tells_documents_apart() {
        let long: Vec<String> = (0..200).map(|i| format!("Line {i}")).collect();
        let app = |text: &str| crate::WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text(text)), Default::default());
        let (long, short) = (app(&long.join("\n")), app("One line"));
        assert_eq!(long.session.rev(), short.session.rev(), "the test needs equal revisions");
        let mut cache = None;
        assert!(layout_of(&long, &mut cache).pages.len() > 1);
        assert_eq!(layout_of(&short, &mut cache).pages.len(), 1);
    }
}
