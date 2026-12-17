#!/usr/bin/env python3
"""Builds Vwrite's built-in Vietnamese state document templates (Teacher tab › Document Templates).

Usage: python tools/vwrite_templates.py   (needs python-docx)

Writes assets/templates/<name>.docx.b64: each template as a base64 .docx the app embeds and opens with
`file.newFromTemplate`. The layout follows the public rules of Nghị định 30/2020/NĐ-CP, Phụ lục I
(administrative documents) and Nghị định 78/2025/NĐ-CP (legal normative documents): A4 portrait, margins
top 20 mm, bottom 20 mm, left 30 mm, right 15 mm; Times New Roman; body 14 pt, justified, single line
spacing, 6 pt between paragraphs; page numbers centred in the top margin, not on the first page. The text is
placeholder text written for Vwrite.
"""

import base64
import io
from pathlib import Path

from docx import Document
from docx.enum.section import WD_ORIENT
from docx.enum.table import WD_TABLE_ALIGNMENT
from docx.enum.text import WD_ALIGN_PARAGRAPH, WD_LINE_SPACING
from docx.oxml import OxmlElement
from docx.oxml.ns import qn
from docx.shared import Cm, Mm, Pt, RGBColor

OUT = Path(__file__).resolve().parent.parent / "assets" / "templates"
FONT = "Times New Roman"
DOTS = "……"
NBSP = "\u00a0"


def set_run_font(run, size, bold=False, italic=False, underline=False):
    run.font.name = FONT
    run.font.size = Pt(size)
    run.font.bold = bold
    run.font.italic = italic
    run.font.underline = underline
    run.font.color.rgb = RGBColor(0, 0, 0)
    rpr = run._element.get_or_add_rPr()
    fonts = rpr.find(qn("w:rFonts"))
    if fonts is None:
        fonts = OxmlElement("w:rFonts")
        rpr.insert(0, fonts)
    for attr in ("w:ascii", "w:hAnsi", "w:cs", "w:eastAsia"):
        fonts.set(qn(attr), FONT)


def para(container, text="", size=14, bold=False, italic=False, align="justify", indent=True, before=6, after=0, keep=False):
    p = container.add_paragraph()
    fmt = p.paragraph_format
    fmt.alignment = {
        "justify": WD_ALIGN_PARAGRAPH.JUSTIFY,
        "center": WD_ALIGN_PARAGRAPH.CENTER,
        "left": WD_ALIGN_PARAGRAPH.LEFT,
        "right": WD_ALIGN_PARAGRAPH.RIGHT,
    }[align]
    fmt.first_line_indent = Cm(1.27) if indent and align == "justify" else Cm(0)
    fmt.space_before = Pt(before)
    fmt.space_after = Pt(after)
    fmt.line_spacing_rule = WD_LINE_SPACING.SINGLE
    fmt.keep_with_next = keep
    if text:
        set_run_font(p.add_run(text), size, bold, italic)
    return p


def rich(container, parts, size=14, align="justify", indent=True, before=6):
    """A paragraph of (text, bold, italic) parts."""
    p = para(container, "", size, align=align, indent=indent, before=before)
    for text, bold, italic in parts:
        set_run_font(p.add_run(text), size, bold, italic)
    return p


def short_line(container, width_chars=18, size=13):
    """The short rule under a heading: underlined no-break spaces, centred."""
    p = para(container, "", size, align="center", indent=False, before=0)
    set_run_font(p.add_run(NBSP * width_chars), size, underline=True)
    return p


def no_borders(table):
    tbl = table._tbl
    pr = tbl.tblPr
    borders = OxmlElement("w:tblBorders")
    for edge in ("top", "left", "bottom", "right", "insideH", "insideV"):
        el = OxmlElement(f"w:{edge}")
        el.set(qn("w:val"), "nil")
        borders.append(el)
    pr.append(borders)


def two_columns(doc, widths=(Cm(6.5), Cm(10.0))):
    table = doc.add_table(rows=1, cols=2)
    table.alignment = WD_TABLE_ALIGNMENT.CENTER
    table.autofit = False
    no_borders(table)
    cells = table.rows[0].cells
    for cell, width in zip(cells, widths):
        cell.width = width
        # python-docx adds one empty paragraph to each cell: drop it, the callers add their own.
        for p in list(cell.paragraphs):
            p._element.getparent().remove(p._element)
    return cells


def page_number_header(section):
    section.different_first_page_header_footer = True
    header = section.header
    p = header.paragraphs[0]
    p.alignment = WD_ALIGN_PARAGRAPH.CENTER
    run = p.add_run()
    set_run_font(run, 14)
    for kind, text in (("begin", None), (None, " PAGE "), ("separate", None), (None, None), ("end", None)):
        if kind:
            fld = OxmlElement("w:fldChar")
            fld.set(qn("w:fldCharType"), kind)
            run._element.append(fld)
        elif text:
            instr = OxmlElement("w:instrText")
            instr.set(qn("xml:space"), "preserve")
            instr.text = text
            run._element.append(instr)
        else:
            t = OxmlElement("w:t")
            t.text = "2"
            run._element.append(t)


def new_document():
    doc = Document()
    section = doc.sections[0]
    section.orientation = WD_ORIENT.PORTRAIT
    section.page_width, section.page_height = Mm(210), Mm(297)
    section.top_margin, section.bottom_margin = Mm(20), Mm(20)
    section.left_margin, section.right_margin = Mm(30), Mm(15)
    section.header_distance, section.footer_distance = Mm(10), Mm(10)
    normal = doc.styles["Normal"]
    normal.font.name = FONT
    normal.font.size = Pt(14)
    rpr = normal.element.get_or_add_rPr()
    fonts = rpr.find(qn("w:rFonts"))
    if fonts is None:
        fonts = OxmlElement("w:rFonts")
        rpr.insert(0, fonts)
    for attr in ("w:ascii", "w:hAnsi", "w:cs", "w:eastAsia"):
        fonts.set(qn(attr), FONT)
    normal.paragraph_format.space_after = Pt(0)
    normal.paragraph_format.line_spacing_rule = WD_LINE_SPACING.SINGLE
    page_number_header(section)
    doc.core_properties.author = "Vwrite"
    doc.core_properties.title = ""
    # Drop the blank paragraph python-docx's starting document has.
    body = doc.element.body
    for p in body.findall(qn("w:p")):
        body.remove(p)
    return doc


def heading_block(doc, parent="TÊN CQ, TC CHỦ QUẢN", issuer="TÊN CƠ QUAN, TỔ CHỨC", number="Số: ……/……-……", subject=None, place="……"):
    left, right = two_columns(doc)
    if parent:
        para(left, parent, 13, align="center", indent=False, before=0)
    para(left, issuer, 13, bold=True, align="center", indent=False, before=0)
    short_line(left, 14)
    para(left, number, 13, align="center", indent=False, before=0)
    if subject:
        para(left, subject, 12, align="center", indent=False, before=0)
    para(right, "CỘNG HÒA XÃ HỘI CHỦ NGHĨA VIỆT NAM", 13, bold=True, align="center", indent=False, before=0)
    para(right, "Độc lập - Tự do - Hạnh phúc", 14, bold=True, align="center", indent=False, before=0)
    short_line(right, 30)
    para(right, f"{place}, ngày …… tháng …… năm 20……", 14, italic=True, align="center", indent=False, before=0)


def title_block(doc, kind, subject):
    para(doc, kind, 14, bold=True, align="center", indent=False, before=18, keep=True)
    if subject:
        para(doc, subject, 14, bold=True, align="center", indent=False, before=0, keep=True)
    short_line(doc, 22)


def signature_block(doc, recipients=("- Như trên;", "- Lưu: VT, ……."), roles=("QUYỀN HẠN, CHỨC VỤ CỦA NGƯỜI KÝ",), left_title=None):
    left, right = two_columns(doc, (Cm(7.5), Cm(9.0)))
    if left_title:
        para(left, left_title[0], 14, bold=True, align="center", indent=False, before=12)
        para(left, "(Chữ ký)", 14, italic=True, align="center", indent=False, before=0)
        for _ in range(3):
            para(left, "", 14, align="center", indent=False, before=0)
        para(left, left_title[1], 14, bold=True, align="center", indent=False, before=0)
    else:
        para(left, "Nơi nhận:", 12, bold=True, italic=True, align="left", indent=False, before=12)
        for r in recipients:
            para(left, r, 11, align="left", indent=False, before=0)
    for i, role in enumerate(roles):
        para(right, role, 14, bold=True, align="center", indent=False, before=12 if i == 0 else 0)
    para(right, "(Chữ ký, dấu)", 14, italic=True, align="center", indent=False, before=0)
    for _ in range(3):
        para(right, "", 14, align="center", indent=False, before=0)
    para(right, "Họ và tên", 14, bold=True, align="center", indent=False, before=0)


def body(doc, lines):
    for line in lines:
        if isinstance(line, tuple):
            rich(doc, line)
        else:
            para(doc, line)


def cong_van():
    doc = new_document()
    heading_block(doc, subject="V/v ……………………………")
    para(doc, "Kính gửi: ……………………………………", 14, align="center", indent=False, before=18)
    body(doc, [
        "Nội dung công văn: nêu rõ mục đích, yêu cầu, nội dung cần trao đổi, đề nghị hoặc trả lời ……………………………",
        "……………………………………………………………………………………………………………",
        "Trân trọng./.",
    ])
    signature_block(doc, recipients=("- Như trên;", "- ……;", "- Lưu: VT, ……."))
    return doc


def quyet_dinh():
    doc = new_document()
    heading_block(doc, number="Số: ……/QĐ-……")
    title_block(doc, "QUYẾT ĐỊNH", "Về việc ……………………………")
    para(doc, "THẨM QUYỀN BAN HÀNH", 14, bold=True, align="center", indent=False, before=12)
    for c in ["Căn cứ ……………………………………;", "Căn cứ ……………………………………;", "Theo đề nghị của ……………………………………."]:
        para(doc, c, 14, italic=True)
    para(doc, "QUYẾT ĐỊNH:", 14, bold=True, align="center", indent=False, before=12)
    body(doc, [
        (("Điều 1. ", True, False), ("……………………………………………………………………", False, False)),
        (("Điều 2. ", True, False), ("……………………………………………………………………", False, False)),
        (("Điều 3. ", True, False), ("Quyết định này có hiệu lực kể từ ngày ký. ……………………… chịu trách nhiệm thi hành Quyết định này./.", False, False)),
    ])
    signature_block(doc, recipients=("- Như Điều 3;", "- ……;", "- Lưu: VT, ……."))
    return doc


def simple(kind, subject, lines, number_suffix, kinh_gui=False, recipients=("- Như trên;", "- ……;", "- Lưu: VT, …….")):
    doc = new_document()
    heading_block(doc, number=f"Số: ……/{number_suffix}-……")
    title_block(doc, kind, subject)
    if kinh_gui:
        para(doc, "Kính gửi: ……………………………………", 14, align="center", indent=False, before=12)
    body(doc, lines)
    signature_block(doc, recipients=recipients)
    return doc


def bien_ban():
    doc = new_document()
    heading_block(doc, number="Số: ……/BB-……")
    title_block(doc, "BIÊN BẢN", "……………………………")
    body(doc, [
        (("Thời gian bắt đầu: ", True, False), ("…… giờ …… phút, ngày …… tháng …… năm 20……", False, False)),
        (("Địa điểm: ", True, False), ("……………………………………", False, False)),
        (("Thành phần tham dự: ", True, False), ("……………………………………", False, False)),
        (("Chủ trì (chủ tọa): ", True, False), ("……………………; ", False, False), ("Thư ký (người ghi biên bản): ", True, False), ("……………………", False, False)),
        (("Nội dung (theo diễn biến cuộc họp/hội nghị/hội thảo):", True, False),),
        "……………………………………………………………………………………………………………",
        "Cuộc họp (hội nghị, hội thảo) kết thúc vào …… giờ …… phút, ngày …… tháng …… năm 20……/.",
    ])
    signature_block(doc, roles=("CHỦ TỌA",), left_title=("THƯ KÝ", "Họ và tên"))
    return doc


def nghi_dinh():
    doc = new_document()
    heading_block(doc, parent=None, issuer="CHÍNH PHỦ", number="Số: ……/20……/NĐ-CP", place="Hà Nội")
    title_block(doc, "NGHỊ ĐỊNH", "……………………………………")
    for c in ["Căn cứ Luật Tổ chức Chính phủ ngày …… tháng …… năm ……;", "Căn cứ ……………………………………;", "Theo đề nghị của ……………………………………;"]:
        para(doc, c, 14, italic=True)
    para(doc, "Chính phủ ban hành Nghị định ……………………………….", 14, italic=True)
    n = 0
    for chapter, name, articles in [
        ("Chương I", "QUY ĐỊNH CHUNG", ["Phạm vi điều chỉnh", "Đối tượng áp dụng", "Giải thích từ ngữ"]),
        ("Chương II", "……………………………", ["……………………………", "……………………………"]),
        ("Chương III", "ĐIỀU KHOẢN THI HÀNH", ["Hiệu lực thi hành", "Trách nhiệm thi hành"]),
    ]:
        para(doc, chapter, 14, bold=True, align="center", indent=False, before=12, keep=True)
        para(doc, name, 14, bold=True, align="center", indent=False, before=0, keep=True)
        for title in articles:
            n += 1
            rich(doc, ((f"Điều {n}. ", True, False), (title, True, False)), before=6)
            para(doc, "1. ……………………………………………………………")
            para(doc, "2. ……………………………………………………………")
    signature_block(doc, recipients=("- Ban Bí thư Trung ương Đảng;", "- Thủ tướng, các Phó Thủ tướng Chính phủ;", "- ……;", "- Lưu: VT, …… (……)."), roles=("TM. CHÍNH PHỦ", "THỦ TƯỚNG"))
    return doc


def thong_tu():
    doc = new_document()
    heading_block(doc, parent=None, issuer="BỘ ……………", number="Số: ……/20……/TT-B……", place="Hà Nội")
    title_block(doc, "THÔNG TƯ", "……………………………………")
    for c in ["Căn cứ ……………………………………;", "Căn cứ Nghị định số ……/20……/NĐ-CP ngày …… tháng …… năm …… của Chính phủ ……;", "Theo đề nghị của ……………………………;"]:
        para(doc, c, 14, italic=True)
    para(doc, "Bộ trưởng Bộ …………… ban hành Thông tư ……………………………….", 14, italic=True)
    n = 0
    for chapter, name, articles in [
        ("Chương I", "QUY ĐỊNH CHUNG", ["Phạm vi điều chỉnh", "Đối tượng áp dụng"]),
        ("Chương II", "……………………………", ["……………………………"]),
        ("Chương III", "ĐIỀU KHOẢN THI HÀNH", ["Hiệu lực thi hành", "Trách nhiệm thi hành"]),
    ]:
        para(doc, chapter, 14, bold=True, align="center", indent=False, before=12, keep=True)
        para(doc, name, 14, bold=True, align="center", indent=False, before=0, keep=True)
        for title in articles:
            n += 1
            rich(doc, ((f"Điều {n}. ", True, False), (title, True, False)), before=6)
            para(doc, "1. ……………………………………………………………")
            para(doc, "2. ……………………………………………………………")
    signature_block(doc, recipients=("- ……;", "- Lưu: VT, …… (……)."), roles=("BỘ TRƯỞNG",))
    return doc


TEMPLATES = {
    "cong-van": cong_van,
    "quyet-dinh": quyet_dinh,
    "to-trinh": lambda: simple("TỜ TRÌNH", "Về việc ……………………………", [
        "Sự cần thiết, cơ sở đề xuất: ……………………………………………………",
        "Nội dung đề xuất: ……………………………………………………",
        "Kiến nghị: ……………………………………………………",
        "Kính trình …………… xem xét, quyết định./.",
    ], "TTr", kinh_gui=True),
    "bao-cao": lambda: simple("BÁO CÁO", "……………………………", [
        (("I. KẾT QUẢ THỰC HIỆN", True, False),),
        "……………………………………………………………………………………",
        (("II. TỒN TẠI, HẠN CHẾ VÀ NGUYÊN NHÂN", True, False),),
        "……………………………………………………………………………………",
        (("III. PHƯƠNG HƯỚNG, NHIỆM VỤ VÀ KIẾN NGHỊ", True, False),),
        "……………………………………………………………………………………/.",
    ], "BC"),
    "thong-bao": lambda: simple("THÔNG BÁO", "……………………………", [
        "……………………………………………………………………………………",
        "……………………………………………………………………………………/.",
    ], "TB"),
    "ke-hoach": lambda: simple("KẾ HOẠCH", "……………………………", [
        (("I. MỤC ĐÍCH, YÊU CẦU", True, False),),
        "……………………………………………………………………………………",
        (("II. NỘI DUNG", True, False),),
        "……………………………………………………………………………………",
        (("III. TỔ CHỨC THỰC HIỆN", True, False),),
        "……………………………………………………………………………………/.",
    ], "KH"),
    "bien-ban": bien_ban,
    "giay-moi": lambda: simple("GIẤY MỜI", "……………………………", [
        "…………………… trân trọng kính mời: ……………………………………",
        "Tới dự: ……………………………………………………",
        "Thời gian: …… giờ …… phút, ngày …… tháng …… năm 20……",
        "Địa điểm: ……………………………………………………",
        "Rất mong …………… đến dự đúng thời gian./.",
    ], "GM"),
    "nghi-dinh": nghi_dinh,
    "thong-tu": thong_tu,
}


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    for name, build in TEMPLATES.items():
        doc = build()
        buf = io.BytesIO()
        doc.save(buf)
        (OUT / f"{name}.docx.b64").write_text(base64.b64encode(buf.getvalue()).decode("ascii") + "\n", encoding="ascii")
        print(name, len(buf.getvalue()))


if __name__ == "__main__":
    main()
