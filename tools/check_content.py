#!/opt/homebrew/bin/python3
"""Check that assets/content.json carries every word of every page.

Usage: check_content.py <site-root> <content.json>

For each page, the words of <main> (less the gloss notes, which are checked
separately, and less scripts, styles and the dynamic today-line) must equal
the words of the extracted blocks, in order. Exit 1 on any difference.
"""

import json
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import extract  # noqa: E402

SKIP_TAGS = {"script", "style", "noscript"}


def html_words(node, notes):
    if isinstance(node, str):
        return node
    if node.tag in SKIP_TAGS:
        return " "
    if node.attrs.get("id") == "today-line":
        return " "
    if node.tag == "div" and "gloss-note" in node.cls:
        term = extract.find(node, lambda x: x.tag == "dfn")
        notes.append((extract.text_of(term) if term else "") + " " +
                     "".join(extract.text_of(c) for c in node.children if c is not term))
        return " "
    in_nav = node.parent is not None and node.parent.tag == "nav"
    sep = " " if in_nav or node.tag in ("p", "div", "li", "h1", "h2", "h3", "nav", "hr", "br", "ul") else ""
    return sep + "".join(html_words(c, notes) for c in node.children) + sep


def run_text(runs):
    return "".join(r["s"] for r in runs)


def block_text(b):
    t = b["t"]
    if t in ("group",):
        return " ".join(block_text(c) for c in b["children"])
    if t == "verse":
        return " ".join(run_text(l["runs"]) for l in b["lines"])
    if t == "toc":
        return " ".join(i["title"] + " " + i["who"] for i in b["items"])
    if t == "list":
        return " ".join(run_text(r) for r in b["items"])
    if t == "knav":
        return " ".join(("\u2190 " + b["prev"]["title"]) if "prev" in b else "" for _ in [0]) + " " + \
            " ".join((b["next"]["title"] + " \u2192") if "next" in b else "" for _ in [0])
    if t == "cross":
        return "\u2720"
    return run_text(b.get("runs", []))


def words(s):
    s = extract.CONTROL.sub("", s)
    return re.findall(r"[^\s]+", s.replace("\u00a0", " "))


def main():
    root = Path(sys.argv[1])
    data = json.loads(Path(sys.argv[2]).read_text(encoding="utf-8"))
    by_id = {p["id"]: p for p in data["pages"]}
    bad = 0
    total = 0
    for f in sorted(root.glob("**/index.html")):
        rel = f.relative_to(root)
        if rel.parts[0].startswith("."):
            continue
        pid = extract.page_id(rel)
        doc = extract.parse(f)
        main = extract.find(doc, lambda n: n.tag == "main")
        footer = extract.find(doc, lambda n: n.tag == "footer")
        notes = []
        want = words(html_words(main, notes))
        knav = extract.find(footer, lambda n: n.tag == "nav" and "knav" in n.cls) if footer else None
        if knav is not None:
            want += words(html_words(knav, []))
        page = by_id.get(pid)
        if page is None:
            print(f"MISSING page {pid}")
            bad += 1
            continue
        got = words(" ".join(block_text(b) for b in page["blocks"]))
        total += len(got)
        if want != got:
            bad += 1
            i = next((k for k, (a, b) in enumerate(zip(want, got)) if a != b), min(len(want), len(got)))
            print(f"DIFF {pid}: html {len(want)} words, json {len(got)}; first difference at word {i}:")
            print("   html:", " ".join(want[max(0, i - 6):i + 6]))
            print("   json:", " ".join(got[max(0, i - 6):i + 6]))
        want_notes = sorted(" ".join(words(n)) for n in notes)
        got_notes = sorted(" ".join(words(v["term"] + " " + run_text(v["runs"]))) for v in page["notes"].values())
        if want_notes != got_notes:
            bad += 1
            print(f"DIFF {pid}: gloss notes differ ({len(want_notes)} in html, {len(got_notes)} in json)")
    print(f"{len(by_id)} pages, {total:,} words checked, {bad} problems")
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
