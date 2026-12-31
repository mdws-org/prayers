#!/opt/homebrew/bin/python3
"""Extract the orthodoxprayers.net pages into assets/content.json.

Usage: extract.py <site-root> <out.json>

The site root is a checkout (or `git archive`) of the orthodoxprayers
repository. Every page's <main class="page"> becomes a list of blocks with
inline runs; the CLI renders both its typeset and its plain-text views from
this one file, so the site stays the only place the texts are edited.
"""

import json
import re
import sys
from html.parser import HTMLParser
from pathlib import Path

VOID = {"img", "hr", "br", "meta", "link", "input", "source", "wbr"}


class Node:
    __slots__ = ("tag", "attrs", "children", "parent")

    def __init__(self, tag, attrs, parent):
        self.tag = tag
        self.attrs = dict(attrs)
        self.children = []
        self.parent = parent

    @property
    def cls(self):
        return set((self.attrs.get("class") or "").split())


class TreeBuilder(HTMLParser):
    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.root = Node("#root", [], None)
        self.cur = self.root

    def handle_starttag(self, tag, attrs):
        node = Node(tag, attrs, self.cur)
        self.cur.children.append(node)
        if tag not in VOID:
            self.cur = node

    def handle_startendtag(self, tag, attrs):
        self.cur.children.append(Node(tag, attrs, self.cur))

    def handle_endtag(self, tag):
        n = self.cur
        while n is not None and n.tag != tag:
            n = n.parent
        if n is not None and n.parent is not None:
            self.cur = n.parent

    def handle_data(self, data):
        self.cur.children.append(data)


def parse(path):
    b = TreeBuilder()
    b.feed(Path(path).read_text(encoding="utf-8"))
    return b.root


def find(node, pred):
    if isinstance(node, str):
        return None
    if pred(node):
        return node
    for c in node.children:
        r = find(c, pred)
        if r is not None:
            return r
    return None


def text_of(node):
    if isinstance(node, str):
        return node
    return "".join(text_of(c) for c in node.children)


def squash(s):
    return re.sub(r"\s+", " ", s)


# ---- inline runs ---------------------------------------------------------
# A run is {"s": text, "st": [styles]}; styles are a small closed set the
# renderers know: rubric, sc, name, speaker, italic, bold, leaf, gloss:<id>,
# link:<href>.

INLINE_CLASS_STYLE = {
    "rubric": "rubric",
    "sc": "sc",
    "name": "name",
    "speaker": "speaker",
}


def runs_of(node, styles=()):
    out = []
    for c in node.children:
        if isinstance(c, str):
            if c:
                out.append({"s": c, "st": list(styles)})
            continue
        st = list(styles)
        if c.tag in ("em", "i", "dfn"):
            st.append("italic")
        elif c.tag in ("strong", "b"):
            st.append("bold")
        elif c.tag == "br":
            out.append({"s": "\n", "st": list(styles)})
            continue
        elif c.tag == "a":
            st.append("link:" + c.attrs.get("href", ""))
        elif c.tag == "button" and "gloss" in c.cls:
            st.append("gloss:" + c.attrs.get("popovertarget", ""))
        elif c.tag == "span" and "leaf" in c.cls:
            out.append({"s": "", "st": list(styles) + ["leaf"]})
            continue
        for k, v in INLINE_CLASS_STYLE.items():
            if k in c.cls:
                st.append(v)
        out.extend(runs_of(c, st))
    return merge(out)


CONTROL = re.compile(r"[\x00-\x08\x0b\x0c\x0e-\x1f\x7f]")
STRIPPED = []


def merge(runs):
    res = []
    for r in runs:
        if CONTROL.search(r["s"]):
            STRIPPED.append(r["s"].strip()[:60])
            r["s"] = CONTROL.sub("", r["s"])
        r["s"] = re.sub(r"[ \t\r\n]+", " ", r["s"]) if r["s"] != "\n" else "\n"
        if res and res[-1]["st"] == r["st"] and "leaf" not in r["st"]:
            res[-1]["s"] += r["s"]
        else:
            res.append(r)
    # trim the outer whitespace of the whole paragraph
    if res:
        res[0]["s"] = res[0]["s"].lstrip()
        res[-1]["s"] = res[-1]["s"].rstrip()
    return [r for r in res if r["s"] or "leaf" in r["st"]]


# ---- blocks --------------------------------------------------------------

UNKNOWN = set()


def blocks_of(container):
    out = []
    for c in container.children:
        if isinstance(c, str):
            if c.strip():
                out.append({"t": "p", "cls": [], "runs": merge([{"s": c, "st": []}])})
            continue
        b = block(c)
        if b is not None:
            out.extend(b if isinstance(b, list) else [b])
    return out


def block(n):
    cls = n.cls
    if n.tag in ("noscript", "style", "script", "img", "button"):
        return None
    if n.tag == "hr":
        return {"t": "rule"}
    if n.tag == "p":
        if n.attrs.get("id") == "today-line":
            return {"t": "today"}
        return {"t": "p", "cls": sorted(cls), "runs": runs_of(n)}
    if n.tag == "h1":
        return {"t": "h1", "runs": runs_of(n)}
    if n.tag == "h2" and "toc-head" in cls:
        return {"t": "toc_head", "runs": runs_of(n)}
    if n.tag == "h2":
        return {"t": "h2", "runs": runs_of(n)}
    if n.tag == "h3":
        return {"t": "h3", "runs": runs_of(n)}
    if n.tag == "ul" and "toc" in cls:
        items = []
        for li in n.children:
            if isinstance(li, str) or li.tag != "li":
                continue
            a = find(li, lambda x: x.tag == "a")
            who = find(li, lambda x: x.tag == "span" and "who" in x.cls)
            items.append({
                "href": a.attrs.get("href", "") if a else "",
                "title": squash(text_of(a)).strip() if a else "",
                "who": squash(text_of(who)).strip() if who else "",
                "kathisma": a.attrs.get("data-kathisma") if a else None,
            })
        return {"t": "toc", "items": items}
    if n.tag == "ul":
        return {"t": "list", "items": [runs_of(li) for li in n.children
                                      if not isinstance(li, str) and li.tag == "li"]}
    if n.tag == "nav" and "knav" in cls:
        links = [a for a in n.children if not isinstance(a, str) and a.tag == "a"]
        res = {"t": "knav"}
        for a in links:
            label = squash(text_of(a)).strip()
            key = "prev" if label.startswith("\u2190") else "next"
            res[key] = {"href": a.attrs.get("href", ""), "title": label.strip("\u2190\u2192 ")}
        return res
    if n.tag == "div":
        if "gloss-note" in cls:
            return None  # collected separately
        if "head-cross" in cls or "finis" in cls:
            return {"t": "cross", "where": "head" if "head-cross" in cls else "finis"}
        if "section-label" in cls:
            return {"t": "section_label", "runs": runs_of(n)}
        if "attribution" in cls:
            return {"t": "attribution", "runs": runs_of(n)}
        if "rubric-line" in cls:
            return {"t": "rubric_line", "italic": "data-rubric" in n.attrs,
                    "leaf": n.attrs.get("data-leaf") == "open", "runs": runs_of(n)}
        for k in ("inscription", "glory", "prostration", "speaker"):
            if k in cls:
                return {"t": k, "runs": runs_of(n)}
        if "verse" in cls:
            return {"t": "verse", "lines": [
                {"in": "in" in p.cls, "runs": runs_of(p)}
                for p in n.children if not isinstance(p, str) and p.tag == "p"]}
        if "prayer" in cls:
            kind = "indented" if "indented" in cls else "notes" if "notes" in cls else "prayer"
            return {"t": "group", "kind": kind, "children": blocks_of(n)}
        UNKNOWN.add("div." + ".".join(sorted(cls)))
        return blocks_of(n)
    if n.tag in ("section", "article", "span", "main"):
        return blocks_of(n)
    UNKNOWN.add(n.tag + "." + ".".join(sorted(cls)))
    return blocks_of(n)


def page_id(rel):
    p = str(Path(rel).parent)
    return "home" if p == "." else p


def notes_of(main):
    notes = {}

    def walk(n):
        if isinstance(n, str):
            return
        if n.tag == "div" and "gloss-note" in n.cls:
            term = find(n, lambda x: x.tag == "dfn")
            body = Node("div", [], None)
            body.children = [c for c in n.children if c is not term]
            notes[n.attrs.get("id", "")] = {
                "term": squash(text_of(term)).strip() if term else "",
                "runs": runs_of(body),
            }
            return
        for c in n.children:
            walk(c)

    walk(main)
    return notes


def extract_page(root, rel):
    doc = parse(root / rel)
    main = find(doc, lambda n: n.tag == "main")
    html = find(doc, lambda n: n.tag == "html")
    title_el = find(doc, lambda n: n.tag == "title")
    desc = find(doc, lambda n: n.tag == "meta" and n.attrs.get("name") == "description")
    footer = find(doc, lambda n: n.tag == "footer")
    blocks = blocks_of(main)
    knav = find(footer, lambda n: n.tag == "nav" and "knav" in n.cls) if footer else None
    if knav is not None:
        blocks.append(block(knav))
    return {
        "id": page_id(rel),
        "title": squash(text_of(title_el)).split("\u00b7")[0].strip() if title_el else "",
        "description": desc.attrs.get("content", "") if desc else "",
        "rotate": int(html.attrs.get("data-rotate", "0") or 0),
        "blocks": blocks,
        "notes": notes_of(main),
    }


def bars(root):
    src = (root / "theme.js").read_text(encoding="utf-8")
    return [{"name": m[0], "w": int(m[1]), "h": int(m[2])}
            for m in re.findall(r'\["(bar\d+)",\s*(\d+),\s*(\d+)\]', src)]


def main():
    root = Path(sys.argv[1])
    out = Path(sys.argv[2])
    pages = []
    for f in sorted(root.glob("**/index.html")):
        rel = f.relative_to(root)
        if rel.parts[0].startswith("."):
            continue
        pages.append(extract_page(root, rel))
    data = {"pages": pages, "bars": bars(root)}
    out.write_text(json.dumps(data, ensure_ascii=False, separators=(",", ":")), encoding="utf-8")
    print(f"{len(pages)} pages -> {out} ({out.stat().st_size:,} bytes)")
    for t in STRIPPED:
        print("stripped a control character from:", repr(t), file=sys.stderr)
    if UNKNOWN:
        print("unhandled elements:", ", ".join(sorted(UNKNOWN)), file=sys.stderr)


if __name__ == "__main__":
    main()
