//! Typesetting: a page of the book becomes Typst markup, compiled against an
//! in-memory `World` (embedded fonts, template, art, the vendored droplet
//! package), and rendered to one pixmap per screen.

use std::fmt::Write as _;
use std::sync::OnceLock;

use typst::diag::{FileError, FileResult, SourceDiagnostic};
use typst::foundations::{Bytes, Datetime, Label};
use typst::introspection::Introspector;
use typst::syntax::package::PackageSpec;
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook};
use typst::utils::{LazyHash, PicoStr, Scalar};
use typst::{Library, LibraryExt, World};
use typst_layout::PagedDocument;

use crate::content::{self, Block, Page, Run};

// ---- themes ----------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Theme {
    Day,
    Night,
}

impl Theme {
    pub fn toggle(self) -> Self {
        match self {
            Theme::Day => Theme::Night,
            Theme::Night => Theme::Day,
        }
    }
}

/// The site's palette (prayers.css :root and its night theme).
pub struct Palette {
    pub bg: &'static str,
    pub ink: &'static str,
    pub soft: &'static str,
    pub rubric: &'static str,
    pub rule: &'static str,
}

pub fn palette(theme: Theme) -> Palette {
    match theme {
        Theme::Day => Palette { bg: "#f5edda", ink: "#3b3226", soft: "#6f6352", rubric: "#8f1f1f", rule: "#dccfae" },
        Theme::Night => Palette { bg: "#0f0e0c", ink: "#e6e1d5", soft: "#96907f", rubric: "#cf5b58", rule: "#2e2b25" },
    }
}

// ---- geometry --------------------------------------------------------------

/// Page geometry in device pixels; the document is set at one point per
/// pixel, so these are also Typst points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Geometry {
    pub width: f64,
    pub height: f64,
    /// Body text size.
    pub body: f64,
}

impl Geometry {
    /// Size the body text from the terminal's own cell height, so the page
    /// reads at about the size of the reader's terminal font, and fit the
    /// site's 34em column inside the window.
    pub fn for_screen(width: f64, height: f64, cell_height: f64) -> Self {
        let mut body = (cell_height * 0.92).max(12.0);
        // Never fewer than ~38 em across (about 70 characters of Garamond)
        // unless the window itself is that narrow.
        let max_body = width / 30.0;
        if body > max_body {
            body = max_body.max(10.0);
        }
        Geometry { width, height, body }
    }

    /// prayers.css: `main.page` is 34em of 16 px less 3rem of padding, set in
    /// 1.16rem type, so the text column is 496 px / 18.56 px = 26.7 body em.
    fn column(&self) -> f64 {
        let margin = 1.5 * self.body / 1.16;
        (self.width - 2.0 * margin).min(SITE_MEASURE * self.body).max(self.body * 8.0)
    }
}

const SITE_MEASURE: f64 = 26.7;

// ---- markup generation -----------------------------------------------------

fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Inline runs as a Typst content block.
fn runs(rs: &[Run], gloss_seen: &mut Vec<String>) -> String {
    let mut out = String::from("[");
    for r in rs {
        if r.has("leaf") {
            out.push_str("#leaf()");
            continue;
        }
        if r.s == "\n" {
            out.push_str("#linebreak()");
            continue;
        }
        let mut e = quote(&r.s);
        if r.has("sc") {
            e = format!("sc({e})");
        }
        if r.has("speaker") {
            e = format!("speaker({e})");
        }
        if r.has("name") {
            e = format!("nm({e})");
        }
        if r.has("italic") {
            e = format!("emph({e})");
        }
        if r.has("bold") {
            e = format!("strong({e})");
        }
        if r.has("rubric") {
            e = format!("rb({e})");
        }
        if let Some(id) = r.gloss() {
            if !gloss_seen.iter().any(|g| g == id) {
                gloss_seen.push(id.to_string());
            }
            e = format!("gl({e})");
        }
        if r.link().is_some() {
            e = format!("lk({e})");
        }
        out.push('#');
        out.push_str(&e);
    }
    out.push(']');
    out
}

/// Split an opening paragraph into drop cap, small-caps run-in and the rest,
/// as the site's markRunIn() does: the rest of the first word runs in small
/// caps; after a one-letter word ("O Lord") the run-in takes the next word.
fn opening_parts(rs: &[Run]) -> Option<(String, String, bool, Vec<Run>)> {
    let first = rs.first()?;
    if !first.st.is_empty() {
        return None;
    }
    let text = first.s.trim_start();
    let mut words = text.splitn(3, ' ');
    let w1 = words.next()?;
    let mut cap_chars = w1.chars();
    let cap = cap_chars.next()?;
    if !cap.is_alphabetic() {
        return None;
    }
    let (mut run, one_letter, consumed) = if w1.chars().count() == 1 {
        let w2 = words.next().unwrap_or("");
        (w2.to_string(), true, w1.len() + 1 + w2.len())
    } else {
        (cap_chars.as_str().to_string(), false, w1.len())
    };
    let mut tail = String::new();
    while let Some(c) = run.chars().last() {
        if ",.;:!?'\"\u{2019}\u{201d}".contains(c) {
            tail.insert(0, c);
            run.pop();
        } else {
            break;
        }
    }
    let mut rest = vec![Run { s: format!("{tail}{}", &text[consumed.min(text.len())..]), st: vec![] }];
    rest.extend(rs[1..].iter().cloned());
    Some((cap.to_string(), run, one_letter, rest))
}

pub struct Selection {
    /// Index into the page's table-of-contents entries, in order.
    pub index: usize,
}

struct Gen<'a> {
    page: &'a Page,
    out: String,
    gloss: Vec<String>,
    toc_index: usize,
    selection: Option<usize>,
    today: u32,
}

impl Gen<'_> {
    fn blocks(&mut self, blocks: &[Block], group: &str) {
        for b in blocks {
            self.block(b, group);
        }
    }

    fn r(&mut self, rs: &[Run]) -> String {
        runs(rs, &mut self.gloss)
    }

    fn block(&mut self, b: &Block, group: &str) {
        let line = match b {
            Block::P { cls, runs: rs } => {
                let has = |c: &str| cls.iter().any(|x| x == c);
                if has("opening") {
                    if let Some((cap, run, one, rest)) = opening_parts(rs) {
                        let run = if run.is_empty() {
                            "none".to_string()
                        } else if one {
                            format!("[#h(0.16em)#{}]", quote(&run))
                        } else {
                            format!("[#{}]", quote(&run))
                        };
                        let rest = self.r(&rest);
                        format!("#opening({}, {run}, {rest})", quote(&cap))
                    } else {
                        format!("#plain({})", self.r(rs))
                    }
                } else if has("refrain") {
                    format!("#refrain({})", self.r(rs))
                } else if has("coming") {
                    format!("#coming({})", self.r(rs))
                } else if group == "notes" {
                    format!("#block(below: 1em, par(first-line-indent: 0pt, {}))", self.r(rs))
                } else {
                    format!("#plain({})", self.r(rs))
                }
            }
            Block::H1 { runs: rs } => format!("#title({})", self.r(rs)),
            Block::H2 { runs: rs } => format!("#psalm-head({})", self.r(rs)),
            Block::H3 { runs: rs } => format!("#canon-head({})", self.r(rs)),
            Block::TocHead { runs: rs } => format!("#toc-head({})", self.r(rs)),
            Block::Toc { items } => {
                let mut s = String::new();
                for it in items {
                    let selected = self.selection == Some(self.toc_index);
                    let today = it.kathisma.as_deref().and_then(|k| k.parse::<u32>().ok())
                        == Some(content::kathisma_for_day(self.today));
                    if selected {
                        s.push_str("#metadata(none) <sel>\n");
                    }
                    let _ = writeln!(
                        s,
                        "#toc-entry(selected: {}, {}, {})",
                        selected || (self.selection.is_none() && today),
                        quote(&it.title),
                        quote(&it.who)
                    );
                    self.toc_index += 1;
                }
                s
            }
            Block::List { items } => {
                let mut s = String::from("#list(");
                for it in items {
                    let _ = write!(s, "{}, ", self.r(it));
                }
                s.push(')');
                s
            }
            Block::Knav { prev, next } => {
                let p = prev.as_ref().map(|l| quote(&l.title)).unwrap_or_else(|| "none".into());
                let n = next.as_ref().map(|l| quote(&l.title)).unwrap_or_else(|| "none".into());
                format!("#knav({p}, {n})")
            }
            Block::Cross { place } => {
                if place == "head" { "#head-cross()".into() } else { "#finis()".into() }
            }
            Block::SectionLabel { runs: rs } => format!("#section-label({})", self.r(rs)),
            Block::Attribution { runs: rs } => format!("#attribution({})", self.r(rs)),
            Block::RubricLine { italic, leaf, runs: rs } => {
                format!("#rubric-line(italic: {italic}, leafed: {leaf}, {})", self.r(rs))
            }
            Block::Inscription { runs: rs } => format!("#inscription({})", self.r(rs)),
            Block::Glory { runs: rs } => format!("#glory({})", self.r(rs)),
            Block::Prostration { runs: rs } => format!("#prostration({})", self.r(rs)),
            Block::Speaker { runs: rs } => format!("#speaker-line({})", self.r(rs)),
            Block::Verse { lines } => {
                let mut s = String::from("#verse((");
                for l in lines {
                    let _ = write!(s, "({}, {}), ", l.inset, self.r(&l.runs));
                }
                s.push_str("))");
                s
            }
            Block::Group { kind, children } => {
                let mut inner = Gen {
                    page: self.page,
                    out: String::new(),
                    gloss: std::mem::take(&mut self.gloss),
                    toc_index: self.toc_index,
                    selection: self.selection,
                    today: self.today,
                };
                inner.blocks(children, kind);
                self.gloss = inner.gloss;
                self.toc_index = inner.toc_index;
                match kind.as_str() {
                    "indented" => format!(
                        "#block(below: 1.15em)[#set par(justify: false, first-line-indent: (amount: 1.25em, all: true))\n{}]",
                        inner.out
                    ),
                    _ => format!("#[\n{}]", inner.out),
                }
            }
            Block::Rule => "#hrule()".into(),
            Block::Today => {
                let k = content::kathisma_for_day(self.today);
                format!(
                    "#today-line[Today is day {} of the month — read the #text(fill: red)[{} kathisma].]",
                    self.today,
                    content::ordinal_word(k)
                )
            }
        };
        self.out.push_str(&line);
        self.out.push_str("\n\n");
    }
}

/// Typst source for one page of the book.
pub fn markup(page: &Page, selection: Option<&Selection>, today: u32) -> String {
    let mut g = Gen {
        page,
        out: String::new(),
        gloss: Vec::new(),
        toc_index: 0,
        selection: selection.map(|s| s.index),
        today,
    };
    g.blocks(&page.blocks, "prayer");
    let mut src = String::from("#import \"/prayers.typ\": *\n#show: setup\n#ornament()\n\n");
    src.push_str(&g.out);
    let notes: Vec<_> = g.gloss.iter().filter_map(|id| page.notes.get(id)).collect();
    if !notes.is_empty() {
        let mut ng = Vec::new();
        let mut s = String::from("#notes((");
        for n in notes {
            let _ = write!(s, "({}, {}), ", quote(&n.term), runs(&n.runs, &mut ng));
        }
        s.push_str("))\n");
        src.push_str(&s);
    }
    src
}

// ---- the world -------------------------------------------------------------

static TEMPLATE: &str = include_str!("../assets/typst/prayers.typ");
static DROPLET: [(&str, &str); 6] = [
    ("/typst.toml", include_str!("../assets/typst/droplet/typst.toml")),
    ("/src/lib.typ", include_str!("../assets/typst/droplet/src/lib.typ")),
    ("/src/droplet.typ", include_str!("../assets/typst/droplet/src/droplet.typ")),
    ("/src/extract.typ", include_str!("../assets/typst/droplet/src/extract.typ")),
    ("/src/split.typ", include_str!("../assets/typst/droplet/src/split.typ")),
    ("/src/util.typ", include_str!("../assets/typst/droplet/src/util.typ")),
];
static FONTS: [&[u8]; 4] = [
    include_bytes!("../assets/fonts/EBGaramond-400.ttf"),
    include_bytes!("../assets/fonts/EBGaramond-500.ttf"),
    include_bytes!("../assets/fonts/EBGaramond-Italic-400.ttf"),
    include_bytes!("../assets/fonts/EBGaramond-Italic-500.ttf"),
];
static BARS: [(&str, &str); 6] = [
    ("bar2", include_str!("../assets/art/bar2.svg")),
    ("bar8", include_str!("../assets/art/bar8.svg")),
    ("bar12", include_str!("../assets/art/bar12.svg")),
    ("bar13", include_str!("../assets/art/bar13.svg")),
    ("bar19", include_str!("../assets/art/bar19.svg")),
    ("bar20", include_str!("../assets/art/bar20.svg")),
];
static CROSS: &str = include_str!("../assets/art/cross-pattee.svg");
static LEAF: &str = include_str!("../assets/art/leaf.svg");

struct Shared {
    library: LazyHash<Library>,
    book: LazyHash<FontBook>,
    fonts: Vec<Font>,
    droplet: PackageSpec,
}

fn shared() -> &'static Shared {
    static S: OnceLock<Shared> = OnceLock::new();
    S.get_or_init(|| {
        let fonts: Vec<Font> = FONTS.iter().flat_map(|b| Font::iter(Bytes::new(*b))).collect();
        Shared {
            library: LazyHash::new(Library::builder().build()),
            book: LazyHash::new(FontBook::from_fonts(&fonts)),
            fonts,
            droplet: "@preview/droplet:0.3.1".parse().expect("package spec"),
        }
    })
}

/// Tint an SVG that carries no fill of its own.
fn tint(svg: &str, color: &str, opacity: f64) -> String {
    svg.replacen("<svg ", &format!("<svg fill=\"{color}\" fill-opacity=\"{opacity}\" "), 1)
}

/// Ornament bar appointed for today (theme.js: local calendar day since the
/// epoch plus the page's rotate offset, modulo the six bars).
fn bar_for(page: &Page, epoch_day: i64) -> &'static str {
    let names: Vec<&str> = content::book().bars.iter().map(|b| b.name.as_str()).collect();
    let name = names[((epoch_day + page.rotate).rem_euclid(names.len() as i64)) as usize];
    BARS.iter().find(|(n, _)| *n == name).map(|(_, s)| *s).unwrap_or(BARS[0].1)
}

struct BookWorld {
    main: FileId,
    files: Vec<(FileId, Bytes)>,
    sources: Vec<Source>,
}

impl BookWorld {
    fn new(main_src: String, config: String, bar: String, cross: String, leaf: String) -> Self {
        let project = |p: &str| RootedPath::new(VirtualRoot::Project, VirtualPath::new(p).expect("path")).intern();
        let main = project("/main.typ");
        let mut sources = vec![
            Source::new(main, main_src),
            Source::new(project("/prayers.typ"), TEMPLATE.to_string()),
            Source::new(project("/config.typ"), config),
        ];
        let spec = shared().droplet.clone();
        for (p, s) in DROPLET {
            let id = RootedPath::new(VirtualRoot::Package(spec.clone()), VirtualPath::new(p).expect("path")).intern();
            sources.push(Source::new(id, s.to_string()));
        }
        let files = vec![
            (project("/art/bar.svg"), Bytes::from_string(bar)),
            (project("/art/cross.svg"), Bytes::from_string(cross)),
            (project("/art/leaf.svg"), Bytes::from_string(leaf)),
        ];
        BookWorld { main, files, sources }
    }
}

impl World for BookWorld {
    fn library(&self) -> &LazyHash<Library> {
        &shared().library
    }
    fn book(&self) -> &LazyHash<FontBook> {
        &shared().book
    }
    fn main(&self) -> FileId {
        self.main
    }
    fn source(&self, id: FileId) -> FileResult<Source> {
        self.sources
            .iter()
            .find(|s| s.id() == id)
            .cloned()
            .ok_or_else(|| FileError::NotFound(id.get().vpath().get_without_slash().into()))
    }
    fn file(&self, id: FileId) -> FileResult<Bytes> {
        if let Some((_, b)) = self.files.iter().find(|(f, _)| *f == id) {
            return Ok(b.clone());
        }
        self.source(id).map(|s| Bytes::from_string(s.text().to_string()))
    }
    fn font(&self, index: usize) -> Option<Font> {
        shared().fonts.get(index).cloned()
    }
    fn today(&self, _offset: Option<typst::foundations::Duration>) -> Option<Datetime> {
        let now = chrono::Local::now().date_naive();
        use chrono::Datelike;
        Datetime::from_ymd(now.year(), now.month() as u8, now.day() as u8)
    }
}

pub struct Typeset {
    pub pages: Vec<tiny_skia::Pixmap>,
    /// Zero-based screen holding the selected table-of-contents entry.
    pub selected_page: Option<usize>,
}

pub fn typeset(
    page: &Page,
    geo: Geometry,
    theme: Theme,
    selection: Option<&Selection>,
    today: u32,
    epoch_day: i64,
) -> Result<Typeset, String> {
    let pal = palette(theme);
    let column = geo.column();
    let rem = geo.body / 1.16;
    let config = format!(
        "#let cfg = (width: {w}pt, height: {h}pt, column: {c}pt, top: {t}pt, bottom: {b}pt, body: {s}pt, \
         bg: \"{bg}\", ink: \"{ink}\", soft: \"{soft}\", rubric: \"{rb}\", rule: \"{rule}\")\n",
        w = geo.width,
        h = geo.height,
        c = column,
        t = (2.0 * rem).min(geo.height / 8.0),
        b = (1.6 * rem).min(geo.height / 10.0),
        s = geo.body,
        bg = pal.bg,
        ink = pal.ink,
        soft = pal.soft,
        rb = pal.rubric,
        rule = pal.rule,
    );
    let bar_color = if theme == Theme::Night { "#e6e1d5" } else { "#000000" };
    let world = BookWorld::new(
        markup(page, selection, today),
        config,
        tint(bar_for(page, epoch_day), bar_color, if theme == Theme::Night { 0.7 } else { 0.92 }),
        tint(CROSS, pal.rubric, 1.0),
        tint(LEAF, pal.rubric, 1.0),
    );
    let result = typst::compile::<PagedDocument>(&world);
    let doc = result.output.map_err(|errs| describe(&world, &errs))?;
    let selected_page = Label::new(PicoStr::intern("sel")).and_then(|label| {
        let intro = doc.introspector();
        let el = intro.query_label(label).ok()?;
        intro.page(el.location()?).map(|n| n.get() - 1)
    });
    let opts = typst_render::RenderOptions { pixel_per_pt: Scalar::new(1.0), render_bleed: false };
    let pages = doc.pages().iter().map(|p| typst_render::render(p, &opts)).collect();
    Ok(Typeset { pages, selected_page })
}

fn describe(world: &BookWorld, errs: &[SourceDiagnostic]) -> String {
    use typst::WorldExt;
    let mut s = String::new();
    for e in errs {
        let at = e
            .span
            .id()
            .and_then(|id| Some((world.source(id).ok()?, world.range(e.span)?)))
            .map(|(src, r)| {
                let line = src.text()[..r.start].matches('\n').count() + 1;
                format!("{}:{}: ", src.id().get().vpath().get_without_slash(), line)
            })
            .unwrap_or_default();
        let _ = writeln!(s, "{at}{}", e.message);
    }
    s
}
