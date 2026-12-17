//! Vwrite's Teacher tab (Giáo viên), between Review and View: tools Vietnamese teachers and offices
//! use every day. Numbers in words, legacy encodings (TCVN3, VNI) to Unicode, exam formatting and
//! numbering, an equation palette, and state document templates (Nghị định 30/2020/NĐ-CP).

use super::common::menu_button;
use super::{WordApp, json};
use craft::keymap::CommandRef;
use craft::menu::{RibbonGroup, RibbonRow};
use craft::ui::buttons::{Arrangement, Button};
use craft::ui::contract::{Gap, Props as _, Show as _, ShowContainer as _};
use craft::ui::display::Divider;
use craft::ui::layout_components::Stack;
use craft::ui::menu::{Menu, MenuItem};
use egui::Ui;

/// The equation palette: each submenu's name and its items, as (label, LaTeX).
const MATH_PALETTE: &[(&str, &[(&str, &str)])] = &[
    ("Fraction", &[("a/b", r"\frac{a}{b}"), ("x/(x+1)", r"\frac{x}{x+1}"), ("1/2", r"\frac{1}{2}"), ("dy/dx", r"\frac{dy}{dx}")]),
    ("Radical", &[("√x", r"\sqrt{x}"), ("∛x", r"\sqrt[3]{x}"), ("ⁿ√x", r"\sqrt[n]{x}"), ("√(a²+b²)", r"\sqrt{a^{2}+b^{2}}")]),
    ("Script", &[("x²", r"x^{2}"), ("xₙ", r"x_{n}"), ("xᵢ²", r"x_{i}^{2}"), ("eˣ", r"e^{x}"), ("log₂x", r"\log_{2} x")]),
    (
        "Integral",
        &[
            ("∫ f(x) dx", r"\int f(x)\,dx"),
            ("∫ₐᵇ f(x) dx", r"\int_{a}^{b} f(x)\,dx"),
            ("∬ f dA", r"\iint_{D} f(x,y)\,dA"),
            ("∮ F·dr", r"\oint_{C} F\cdot dr"),
        ],
    ),
    (
        "Sum and Limit",
        &[
            ("Σ aᵢ", r"\sum_{i=1}^{n} a_{i}"),
            ("Π aᵢ", r"\prod_{i=1}^{n} a_{i}"),
            ("lim x→0", r"\lim_{x\to 0} f(x)"),
            ("lim n→∞", r"\lim_{n\to\infty} u_{n}"),
        ],
    ),
    (
        "Matrix",
        &[
            ("(2×2)", r"\begin{pmatrix} a & b \\ c & d \end{pmatrix}"),
            ("[2×2]", r"\begin{bmatrix} a & b \\ c & d \end{bmatrix}"),
            ("|2×2|", r"\begin{vmatrix} a & b \\ c & d \end{vmatrix}"),
            ("(3×3)", r"\begin{pmatrix} a & b & c \\ d & e & f \\ g & h & i \end{pmatrix}"),
        ],
    ),
    (
        "System of Equations",
        &[
            ("{ 2 phương trình", r"\begin{cases} x+y=5 \\ x-y=1 \end{cases}"),
            ("{ 3 phương trình", r"\begin{cases} x+y+z=6 \\ x-y+z=2 \\ x+y-z=0 \end{cases}"),
            ("[ hoặc", r"\left[\begin{matrix} x=1 \\ x=2 \end{matrix}\right."),
        ],
    ),
    (
        "Greek Letters",
        &[
            ("α", r"\alpha"),
            ("β", r"\beta"),
            ("γ", r"\gamma"),
            ("δ", r"\delta"),
            ("Δ", r"\Delta"),
            ("ε", r"\varepsilon"),
            ("θ", r"\theta"),
            ("λ", r"\lambda"),
            ("μ", r"\mu"),
            ("π", r"\pi"),
            ("σ", r"\sigma"),
            ("φ", r"\varphi"),
            ("ω", r"\omega"),
            ("Ω", r"\Omega"),
        ],
    ),
    ("Vector", &[("AB→", r"\overrightarrow{AB}"), ("a→", r"\vec{a}"), ("|a→|", r"\left|\vec{a}\right|"), ("a→·b→", r"\vec{a}\cdot\vec{b}")]),
    ("Angle", &[("∠ABC", r"\angle ABC"), ("ABC^", r"\widehat{ABC}"), ("⊥", r"\perp"), ("∥", r"\parallel"), ("△ABC", r"\triangle ABC")]),
    ("Degree", &[("30°", r"30^{\circ}"), ("x°", r"x^{\circ}"), ("°C", r"^{\circ}C"), ("sin 30°", r"\sin 30^{\circ}")]),
];

/// The built-in state document templates: label, file name and the template's bytes in base64.
pub(crate) const DOC_TEMPLATES: &[(&str, &str, &str)] = &[
    ("Công văn", "Cong-van.docx", include_str!("../../../../assets/templates/cong-van.docx.b64")),
    ("Quyết định", "Quyet-dinh.docx", include_str!("../../../../assets/templates/quyet-dinh.docx.b64")),
    ("Tờ trình", "To-trinh.docx", include_str!("../../../../assets/templates/to-trinh.docx.b64")),
    ("Báo cáo", "Bao-cao.docx", include_str!("../../../../assets/templates/bao-cao.docx.b64")),
    ("Thông báo", "Thong-bao.docx", include_str!("../../../../assets/templates/thong-bao.docx.b64")),
    ("Kế hoạch", "Ke-hoach.docx", include_str!("../../../../assets/templates/ke-hoach.docx.b64")),
    ("Biên bản", "Bien-ban.docx", include_str!("../../../../assets/templates/bien-ban.docx.b64")),
    ("Giấy mời", "Giay-moi.docx", include_str!("../../../../assets/templates/giay-moi.docx.b64")),
];

/// Legal normative document skeletons (Nghị định 78/2025/NĐ-CP).
pub(crate) const LAW_TEMPLATES: &[(&str, &str, &str)] = &[
    ("Nghị định", "Nghi-dinh.docx", include_str!("../../../../assets/templates/nghi-dinh.docx.b64")),
    ("Thông tư", "Thong-tu.docx", include_str!("../../../../assets/templates/thong-tu.docx.b64")),
];

/// One item of a palette: inserts `latex` as a new equation, or into the equation being edited.
fn math_item(ui: &mut Ui, app: &WordApp, label: &str, latex: &str) {
    let id = if app.session.math.is_some() { "equation.insertStructure" } else { "insert.equation" };
    MenuItem::command(CommandRef::with_params(id, json!({ "latex": latex }))).label(label.to_string()).show(ui);
}

/// The template rows of the Document Templates menu: a click opens a new, untitled document from it.
fn template_items(ui: &mut Ui, app: &mut WordApp, list: &[(&str, &str, &str)]) {
    for (label, file, data) in list {
        if MenuItem::new((*label).to_string()).show(ui).ran {
            let _ = app.run("file.newFromTemplate", json!({"path": file, "data": data.trim()}));
        }
    }
}

/// Fills the Teacher tab.
pub(super) fn teacher(row: &mut RibbonRow<'_>, app: &mut WordApp) {
    row.group(RibbonGroup::new("teacher.tools", tl!("Tools"), crate::icons::spec("wordCount")), |ui| {
        menu_button(
            ui,
            Button::new(tl!("Number\nto Words"))
                .icon(crate::icons::spec("wordCount"))
                .tooltip(tl!("Number to Words — Write the selected number in Vietnamese words, such as 1.250.000 → Một triệu hai trăm năm mươi nghìn."))
                .arrangement(Arrangement::Stacked),
            tl!("Number to Words"),
            Some("teacher.numberToWords"),
            |ui, _| {
                for (label, params) in [
                    ("In Words", json!({})),
                    ("Words, with \"đồng\"", json!({"dong": true})),
                    ("Words, \"lẻ\" for zero tens", json!({"le": true})),
                    ("Words, \"lẻ\" and \"đồng\"", json!({"le": true, "dong": true})),
                ] {
                    MenuItem::command(CommandRef::with_params("teacher.numberToWords", params)).label(tl!(label).to_string()).show(ui);
                }
            },
        );
        menu_button(
            ui,
            Button::new(tl!("Convert\nEncoding"))
                .icon(crate::icons::spec("translate"))
                .tooltip(tl!("Convert Encoding — Turn text typed in TCVN3 (ABC, .Vn fonts) or VNI (VNI- fonts) into Unicode."))
                .arrangement(Arrangement::Stacked),
            tl!("Convert Encoding"),
            Some("teacher.convertEncoding"),
            |ui, _| {
                MenuItem::heading(tl!("Selection")).show(ui);
                for (label, from) in [("TCVN3 (ABC) → Unicode", "tcvn3"), ("VNI → Unicode", "vni"), ("Detect from the font → Unicode", "auto")] {
                    MenuItem::command(CommandRef::with_params("teacher.convertEncoding", json!({"from": from})))
                        .label(tl!(label).to_string())
                        .show(ui);
                }
                MenuItem::heading(tl!("Whole Document")).show(ui);
                for (label, from) in [("TCVN3 (ABC) → Unicode", "tcvn3"), ("VNI → Unicode", "vni"), ("Detect from the font → Unicode", "auto")] {
                    MenuItem::command(CommandRef::with_params("teacher.convertEncoding", json!({"from": from, "scope": "all"})))
                        .label(tl!(label).to_string())
                        .show(ui);
                }
            },
        );
    });
    row.group(RibbonGroup::new("teacher.exam", tl!("Exam"), crate::icons::spec("margins")), |ui| {
        Button::command(CommandRef::with_params("teacher.examFormat", json!({})))
            .label(tl!("Exam\nFormat"))
            .icon(crate::icons::spec("margins"))
            .tooltip(tl!("Exam Format — A4, Times New Roman 14, margins 2 / 2 / 3 / 1.5 cm (top, bottom, left, right) as Nghị định 30/2020/NĐ-CP."))
            .arrangement(Arrangement::Stacked)
            .show(ui);
        Stack::new().gap(Gap::Tight).show(ui, |ui, _| {
            Button::command(CommandRef::with_params("teacher.numberQuestions", json!({})))
                .label(tl!("Number Questions"))
                .icon(crate::icons::spec("numbering"))
                .tooltip(tl!("Number Questions — Câu 1., Câu 2.… at the start of each selected paragraph."))
                .show(ui);
            Button::command(CommandRef::with_params("teacher.answerOptions", json!({})))
                .label(tl!("Answer Options A B C D"))
                .icon(crate::icons::spec("bullets"))
                .tooltip(tl!("Answer Options — A., B., C., D. at the start of the selected paragraphs."))
                .show(ui);
        });
    });
    row.group(RibbonGroup::new("teacher.equation", tl!("Equation"), crate::icons::spec("equation")), |ui| {
        crate::equation_tab::insert_button(ui, app);
        menu_button(
            ui,
            Button::new(tl!("Math\nSymbols"))
                .icon(crate::icons::spec("symbol"))
                .tooltip(tl!("Math Symbols — Fractions, radicals, scripts, integrals, sums, matrices, systems, Greek letters, vectors, angles and degrees."))
                .arrangement(Arrangement::Stacked),
            tl!("Math Symbols"),
            None,
            |ui, _| {
                for (name, items) in MATH_PALETTE {
                    Menu::submenu_row(ui, tl!(name).to_string(), |ui, _| {
                        for (label, latex) in *items {
                            math_item(ui, app, label, latex);
                        }
                    });
                }
            },
        );
    });
    row.group(RibbonGroup::new("teacher.templates", tl!("Document Templates"), crate::icons::spec("documentTemplate")), |ui| {
        menu_button(
            ui,
            Button::new(tl!("Document\nTemplates"))
                .icon(crate::icons::spec("documentTemplate"))
                .tooltip(tl!("Document Templates — Vietnamese administrative documents (Nghị định 30/2020/NĐ-CP) and legal documents (Nghị định 78/2025/NĐ-CP)."))
                .arrangement(Arrangement::Stacked),
            tl!("Document Templates"),
            None,
            |ui, _| {
                MenuItem::heading(tl!("Administrative Documents (Nghị định 30/2020/NĐ-CP)")).show(ui);
                template_items(ui, app, DOC_TEMPLATES);
                Divider::horizontal().show(ui);
                MenuItem::heading(tl!("Legal Documents (Nghị định 78/2025/NĐ-CP)")).show(ui);
                template_items(ui, app, LAW_TEMPLATES);
            },
        );
    });
}
