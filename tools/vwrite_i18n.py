#!/usr/bin/env python3
"""Prepare a craft-i18n checkout for a Vwrite build (Vietnamese interface only).

Usage: python tools/vwrite_i18n.py <craft-i18n checkout>

- Removes every locale under locales/ except `vi`, and every catalog in locales/vi except
  common.tsv and wordcraft.tsv, so the build embeds the Vietnamese interface only.
  language-data/ (spelling and hyphenation, read by craft-proof) is left untouched.
- Rebrands the Vietnamese translations: "WordCraft" -> "Vwrite" in the translation column
  (the English keys stay, they are what the code looks up). The copyright row keeps its text.
- Merges i18n/vi/wordcraft.tsv from this repository into locales/vi/wordcraft.tsv: a row there
  replaces the craft-i18n row with the same context and English source text, new rows are added.
"""

import shutil
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
KEEP_LOCALE = "vi"
KEEP_FILES = {"common.tsv", "wordcraft.tsv"}
# Rows whose translation keeps "WordCraft" (a legal notice, the upstream project's name).
KEEP_BRAND = ("Copyright", "Based on WordCraft", "modified version of WordCraft")


def rows(path):
    """(context, source) -> raw line, in order, plus the header/comment lines."""
    header, body = [], {}
    for line in path.read_text(encoding="utf-8-sig").splitlines():
        if not line.strip() or line.startswith("#"):
            if not body:
                header.append(line)
            continue
        parts = line.split("\t")
        if len(parts) < 3:
            continue
        key = (parts[0], parts[1])
        if key not in body:
            body[key] = line
    return header, body


def rebrand(line):
    ctx, src, tr = line.split("\t", 2)
    if any(k in src for k in KEEP_BRAND):
        return line
    return "\t".join([ctx, src, tr.replace("WordCraft", "Vwrite")])


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    root = Path(sys.argv[1]).resolve()
    locales = root / "locales"
    if not (locales / KEEP_LOCALE).is_dir():
        sys.exit(f"{locales / KEEP_LOCALE} not found: not a craft-i18n checkout")
    for entry in locales.iterdir():
        if entry.name != KEEP_LOCALE:
            shutil.rmtree(entry) if entry.is_dir() else entry.unlink()
    vi = locales / KEEP_LOCALE
    for entry in vi.iterdir():
        if entry.name not in KEEP_FILES:
            entry.unlink()

    for name in KEEP_FILES:
        path = vi / name
        header, body = rows(path)
        body = {k: rebrand(v) for k, v in body.items()}
        overlay = REPO / "i18n" / KEEP_LOCALE / name
        added = replaced = 0
        if overlay.is_file():
            _, extra = rows(overlay)
            for key, line in extra.items():
                if key in body:
                    replaced += 1
                else:
                    added += 1
                body[key] = line
        path.write_text("\n".join(header + list(body.values())) + "\n", encoding="utf-8")
        print(f"{path}: {len(body)} rows ({added} added, {replaced} replaced from {overlay.name if overlay.is_file() else 'no overlay'})")
    print("locales:", sorted(p.name for p in locales.iterdir()))


if __name__ == "__main__":
    main()
