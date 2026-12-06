#!/usr/bin/env python3
"""Scan the Settings + menu modules for translation keys and emit the FNV-1a id set
for the partial-translation scope gate (`SETTINGS_MENU_IDS` in crates/rf-app/src/i18n.rs).

Reads .rs files as text only. The array goes to stdout; the report to stderr.
Usage: python3 scripts/i18n_scope.py > /tmp/scope_ids.rs.txt
"""
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SRC_DIR = ROOT / "crates" / "rf-app" / "src"
# Whole files whose texts are all Settings or menu texts.
FILES = [
    "settings_view.rs", "settings_rows.rs", "settings.rs",
    "recycle_settings_view.rs", "settings_transfer.rs", "settings_merge.rs",
    "dock_page.rs", "dock/parts.rs", "dock/status_card.rs",
    "dock/size_slider.rs", "dock/parts_status.rs", "dock/app_menu.rs",
    "dock/island_menu.rs", "dock/sys_menu.rs",
    "desktop_page.rs", "open_rules_page.rs", "ferry.rs", "addons_page.rs",
    "bench_view.rs", "organizer/mod.rs", "organizer/page.rs",
    "organizer/auto.rs", "organizer/editor.rs", "organizer/preview.rs",
    "ctx_menu.rs", "fluent_menu.rs", "text_menu.rs", "command_palette.rs",
    "actions.rs", "keymap_editor.rs", "shell/desktop/menus.rs",
]
# (file, first line, last line) of the menu-building functions in files that also
# hold other texts (a whole file would pull in file-list and panel strings).
RANGES = [
    ("workspace.rs", 2003, 2094),  # tab_menu
    ("workspace.rs", 2095, 2147),  # crumb_menu
    ("sidebar_tree.rs", 1262, 1285),  # sidebar_own_menu
    ("bookmarks_bar.rs", 434, 522),  # bookmarks_bar_menu
    ("bookmarks_bar.rs", 595, 619),  # bookmark_items
    ("tags.rs", 55, 86),  # menu_items
    ("recycle_view.rs", 299, 349),  # context_menu
    ("git_ui.rs", 37, 69),  # show_sync_menu
    ("git_ui.rs", 209, 279),  # branch_menu
    ("disk_usage.rs", 186, 214),  # context_menu
    ("folder_view/prop_cols.rs", 613, 637),  # property_sort_items
    ("folder_view/prop_cols.rs", 913, 979),  # prop_status + show_header_menu (right click on the details header)
    ("folder_view/prop_cols.rs", 980, 1031),  # property_group_items
]
# Keys that are not `t!(...)` call sites but reach `t()` through a variable:
# the Settings page names in `PAGES` (settings_view.rs) are translated with
# `t(label)` when the page list is drawn.
EXTRA_KEYS = [
    "Genel", "Görünüm", "Dock", "Masaüstü", "Sayfa düzeni",
    "Dosyalar ve klasörler", "Dosya türleri", "Eylemler", "Etiketler",
    "DirectLook", "HyperSearch", "Ferry", "Eklentiler", "Gelişmiş",
    "Hız testi", "Dosya düzenleyici", "Hakkında",
]
SOURCE = ROOT / "crates" / "rf-app" / "locales" / "_source.json"

ESC = {"n": "\n", "r": "\r", "t": "\t", "0": "\0", "\\": "\\", '"': '"', "'": "'"}


def fnv(key: str) -> str:
    h = 0x811C9DC5
    for b in key.encode("utf-8"):
        h = ((h ^ b) * 0x01000193) & 0xFFFFFFFF
    return f"{h:08x}"


def parse_string(text: str, i: int):
    """Parse a Rust string literal starting at index i (at '"' or 'r').
    Returns (value, index_after) or (None, i) if not a string."""
    n = len(text)
    raw_hashes = 0
    if text[i] == "r":
        j = i + 1
        while j < n and text[j] == "#":
            raw_hashes += 1
            j += 1
        if j >= n or text[j] != '"':
            return None, i
        i = j
        end = text.find('"' + "#" * raw_hashes, i + 1)
        if end == -1:
            return None, i
        return text[i + 1:end], end + 1 + raw_hashes
    if text[i] != '"':
        return None, i
    out = []
    i += 1
    while i < n:
        c = text[i]
        if c == '"':
            return "".join(out), i + 1
        if c != "\\":
            out.append(c)
            i += 1
            continue
        nxt = text[i + 1]
        if nxt in ESC:
            out.append(ESC[nxt])
            i += 2
        elif nxt == "x":
            out.append(chr(int(text[i + 2:i + 4], 16)))
            i += 4
        elif nxt == "u":
            end = text.index("}", i + 2)
            out.append(chr(int(text[i + 3:end], 16)))
            i = end + 1
        else:  # unknown escape: keep as-is
            out.append(nxt)
            i += 2
    return None, i


def scan_file(path: Path):
    """Return list of (kind, key, line_no) translation keys found in the file."""
    text = path.read_text(encoding="utf-8")
    found = []
    i, n = 0, len(text)
    line = 1
    while i < n:
        c = text[i]
        if c == "\n":
            line += 1
            i += 1
            continue
        if c == "/" and i + 1 < n and text[i + 1] == "/":
            j = text.find("\n", i)
            i = n if j == -1 else j
            continue
        if c == "/" and i + 1 < n and text[i + 1] == "*":
            depth = 1
            j = i + 2
            while j < n and depth:
                if text[j:j + 2] == "/*":
                    depth += 1
                    j += 2
                elif text[j:j + 2] == "*/":
                    depth -= 1
                    j += 2
                else:
                    if text[j] == "\n":
                        line += 1
                    j += 1
            i = j
            continue
        if c == "'":
            # char literal or lifetime: try char literal '<c>' / escape
            m = re.match(r"'(\\u\{[0-9a-fA-F]+\}|\\x[0-9a-fA-F]{2}|\\.|[^\\'])'", text[i:])
            if m:
                i += len(m.group(0))
                continue
            i += 1
            continue
        if c == '"':
            # a bare string literal (not a call we care about): skip it
            _, j = parse_string(text, i)
            i = j if j > i else i + 1
            continue
        if c == "r" and i + 1 < n and (text[i + 1] == '"' or text[i + 1] == "#"):
            _, j = parse_string(text, i)
            i = j if j > i else i + 1
            continue
        # call patterns: t!(, tx(, t_tip(, cmd!(, t(
        m = re.match(r"(t!|tx|t_tip|cmd!|t)\s*\(", text[i:])
        if m:
            kind = m.group(1)
            # the name must start the identifier (not the tail of "format!" etc.)
            if i > 0 and (text[i - 1].isalnum() or text[i - 1] == "_"):
                i += 1
                continue
            # direct t( must not be part of a longer path like foo.t( or set_tip(
            if kind == "t":
                prev = text[i - 1] if i > 0 else " "
                if prev == "." or prev == "!":
                    i += 1
                    continue
                # must be t( or ::t( : prev char is ':' or non-ident
                if prev.isalnum() or prev == "_":
                    i += 1
                    continue
            j = i + m.end()
            # skip whitespace/comments to the string
            while j < n and text[j] in " \t\n":
                j += 1
            val, j2 = parse_string(text, j)
            if val is None:
                i += 1
                continue
            if kind == "tx":
                # second literal: the English; key is "en:<en>"
                k = j2
                while k < n and text[k] in " \t\n,":
                    k += 1
                val2, _ = parse_string(text, k)
                if val2 is None:
                    i += 1
                    continue
                found.append(("tx", "en:" + val2, line))
            else:
                found.append((kind, val, line))
            i = j2
            continue
        i += 1
    return found


def main():
    src = json.loads(SOURCE.read_text(encoding="utf-8"))
    src_ids = {e["id"]: e for e in src}
    by_id = {}   # id -> (key, [files])
    per_file = {}
    not_in_source = []
    for rel in FILES:
        p = SRC_DIR / rel
        if not p.exists():
            print(f"MISSING FILE: {rel}", file=sys.stderr)
            continue
        found = scan_file(p)
        uniq = set()
        for kind, key, ln in found:
            ident = fnv(key)
            uniq.add(ident)
            by_id.setdefault(ident, (key, []))[1].append(f"{rel}:{ln}")
        per_file[rel] = len(uniq)
    for rel, lo, hi in RANGES:
        p = SRC_DIR / rel
        if not p.exists():
            print(f"MISSING FILE: {rel}", file=sys.stderr)
            continue
        lines = p.read_text(encoding="utf-8").split("\n")[lo - 1:hi]
        tmp = p.with_name(p.name + ".range.tmp")
        tmp.write_text("\n".join(lines), encoding="utf-8")
        try:
            found = scan_file(tmp)
        finally:
            tmp.unlink()
        uniq = set()
        for kind, key, ln in found:
            ident = fnv(key)
            uniq.add(ident)
            by_id.setdefault(ident, (key, []))[1].append(f"{rel}:{lo + ln - 1}")
        per_file[f"{rel}:{lo}-{hi}"] = len(uniq)
    for key in EXTRA_KEYS:
        ident = fnv(key)
        by_id.setdefault(ident, (key, []))[1].append("PAGES")
    ids = sorted(by_id, key=lambda h: int(h, 16))
    for ident in ids:
        if ident not in src_ids:
            not_in_source.append((ident, by_id[ident][0], by_id[ident][1]))
    for rel, n in sorted(per_file.items()):
        print(f"{n:5}  {rel}", file=sys.stderr)
    print(f"total {len(ids)} unique ids", file=sys.stderr)
    for ident, key, where in not_in_source:
        print(f"NOT IN _source.json: {ident} {key!r} at {where}", file=sys.stderr)
    # the array for i18n.rs
    print("// Settings + menu texts only (generated by scripts/i18n_scope.py):")
    print("// the FNV-1a ids of the t! / tx / t_tip / cmd! keys in the settings and menu")
    print("// modules. In partial mode only these come from the language's table.")
    print("const SETTINGS_MENU_IDS: &[u32] = &[")
    for i in range(0, len(ids), 8):
        print("    " + ", ".join("0x" + h for h in ids[i:i + 8]) + ",")
    print("];")


if __name__ == "__main__":
    main()
