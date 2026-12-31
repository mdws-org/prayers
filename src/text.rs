//! The plain-text view: the same book in the terminal's own font, for pipes
//! and for terminals that cannot show images. Red rubrics, a justified
//! column, the drop cap and run-in as capitals.

use crate::content::{self, Block, Page, Run};
use crate::typeset::{Palette, Theme, palette};

#[derive(Clone, Copy)]
pub struct Style {
    pub color: bool,
    pub truecolor: bool,
    pub theme: Theme,
}

#[derive(Clone, Copy, Default, PartialEq)]
struct Ink {
    red: bool,
    soft: bool,
    italic: bool,
    under: bool,
}

struct Seg {
    text: String,
    ink: Ink,
}

/// A word: one or more styled segments with no space between them.
struct Word {
    segs: Vec<Seg>,
    width: usize,
}

fn width(s: &str) -> usize {
    s.chars().filter(|c| !('\u{300}'..='\u{36f}').contains(c)).count()
}

fn hex(c: &str) -> (u8, u8, u8) {
    let v = u32::from_str_radix(c.trim_start_matches('#'), 16).unwrap_or(0);
    ((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

impl Style {
    fn pal(&self) -> Palette {
        palette(self.theme)
    }

    fn sgr(&self, ink: Ink) -> String {
        if !self.color {
            return String::new();
        }
        let mut s = String::from("\x1b[0");
        if ink.italic {
            s.push_str(";3");
        }
        if ink.under {
            s.push_str(";4");
        }
        let col = if ink.red {
            Some((self.pal().rubric, if self.theme == Theme::Night { 167 } else { 124 }))
        } else if ink.soft {
            Some((self.pal().soft, 244))
        } else {
            None
        };
        if let Some((hexc, idx)) = col {
            if self.truecolor {
                let (r, g, b) = hex(hexc);
                s.push_str(&format!(";38;2;{r};{g};{b}"));
            } else {
                s.push_str(&format!(";38;5;{idx}"));
            }
        }
        s.push('m');
        s
    }

    fn reset(&self) -> &'static str {
        if self.color { "\x1b[0m" } else { "" }
    }

    fn word_str(&self, w: &Word) -> String {
        let mut s = String::new();
        let mut cur = Ink::default();
        for seg in &w.segs {
            if seg.ink != cur {
                s.push_str(&self.sgr(seg.ink));
                cur = seg.ink;
            }
            s.push_str(&seg.text);
        }
        if cur != Ink::default() {
            s.push_str(self.reset());
        }
        s
    }
}

fn ink_of(r: &Run, base: Ink) -> Ink {
    let mut ink = base;
    if r.has("rubric") || r.has("speaker") || r.link().is_some() {
        ink.red = true;
        ink.italic = false;
    }
    if r.has("italic") || r.has("name") {
        ink.italic = true;
    }
    if r.gloss().is_some() {
        ink.under = true;
    }
    ink
}

fn words(rs: &[Run], base: Ink, upper_speaker: bool) -> Vec<Word> {
    let mut out: Vec<Word> = Vec::new();
    let mut glue = false; // the next segment continues the last word
    for r in rs {
        if r.has("leaf") {
            out.push(Word { segs: vec![Seg { text: "\u{2766}".into(), ink: Ink { red: true, ..base } }], width: 1 });
            glue = false;
            continue;
        }
        let ink = ink_of(r, base);
        let text = if upper_speaker && r.has("speaker") { r.s.to_uppercase() } else { r.s.clone() };
        let starts_space = text.starts_with(char::is_whitespace);
        let ends_space = text.ends_with(char::is_whitespace);
        for (i, piece) in text.split_whitespace().enumerate() {
            let seg = Seg { text: piece.to_string(), ink };
            if i == 0 && glue && !starts_space {
                if let Some(last) = out.last_mut() {
                    last.width += width(piece);
                    last.segs.push(seg);
                    continue;
                }
            }
            out.push(Word { width: width(piece), segs: vec![seg] });
        }
        glue = !ends_space && !text.trim().is_empty();
    }
    out
}

pub struct Renderer {
    pub style: Style,
    pub width: usize,
    pub lines: Vec<String>,
    gloss: Vec<String>,
    after_par: bool,
}

/// Monospace justification opens rivers of doubled spaces; the text view is
/// set ragged-right and leaves justification to the typeset view.
const JUSTIFY: bool = false;

#[derive(Clone, Copy, PartialEq)]
enum Align {
    Justify,
    Left,
    Center,
}

impl Renderer {
    pub fn new(style: Style, width: usize) -> Self {
        Renderer { style, width: width.max(20), lines: Vec::new(), gloss: Vec::new(), after_par: false }
    }

    fn blank(&mut self) {
        if self.lines.last().is_some_and(|l| !l.is_empty()) {
            self.lines.push(String::new());
        }
    }

    fn note_glosses(&mut self, rs: &[Run]) {
        for r in rs {
            if let Some(g) = r.gloss() {
                if !self.gloss.iter().any(|x| x == g) {
                    self.gloss.push(g.to_string());
                }
            }
        }
    }

    /// Lay out words into lines. `first_indent` is the indent of line one,
    /// `indent` of the rest; `first_width` lets a drop cap shorten line one.
    fn para(&mut self, ws: Vec<Word>, align: Align, first_indent: usize, indent: usize) {
        let mut line: Vec<&Word> = Vec::new();
        let mut used = 0;
        let mut first = true;
        let mut out = Vec::new();
        let flush = |line: &Vec<&Word>, last: bool, ind: usize, out: &mut Vec<String>, r: &Renderer| {
            if line.is_empty() {
                return;
            }
            let avail = r.width - ind;
            let text_w: usize = line.iter().map(|w| w.width).sum();
            let gaps = line.len() - 1;
            let mut s = " ".repeat(ind);
            match align {
                Align::Justify if JUSTIFY && !last && gaps > 0 => {
                    let spaces = avail.saturating_sub(text_w);
                    let (base, extra) = (spaces / gaps, spaces % gaps);
                    for (i, w) in line.iter().enumerate() {
                        s.push_str(&r.style.word_str(w));
                        if i < gaps {
                            s.push_str(&" ".repeat(base + usize::from(i < extra)));
                        }
                    }
                }
                _ => {
                    let total = text_w + gaps;
                    if align == Align::Center {
                        s.push_str(&" ".repeat(avail.saturating_sub(total) / 2));
                    }
                    for (i, w) in line.iter().enumerate() {
                        s.push_str(&r.style.word_str(w));
                        if i < gaps {
                            s.push(' ');
                        }
                    }
                }
            }
            out.push(s.trim_end().to_string());
        };
        for w in &ws {
            let ind = if first { first_indent } else { indent };
            let need = if line.is_empty() { w.width } else { used + 1 + w.width };
            if need > self.width - ind && !line.is_empty() {
                flush(&line, false, ind, &mut out, self);
                line.clear();
                first = false;
                used = 0;
            }
            used = if line.is_empty() { w.width } else { used + 1 + w.width };
            line.push(w);
        }
        let ind = if first { first_indent } else { indent };
        flush(&line, true, ind, &mut out, self);
        self.lines.extend(out);
    }

    fn centred_block(&mut self, rs: &[Run], ink: Ink) {
        self.note_glosses(rs);
        let ws = words(rs, ink, true);
        self.para(ws, Align::Center, 0, 0);
    }

    fn spaced_caps(&mut self, rs: &[Run], ink: Ink, spacing: bool) {
        let t: String = rs.iter().map(|r| r.s.as_str()).collect::<String>().to_uppercase();
        let spaced = t.split(' ').map(|w| w.chars().map(String::from).collect::<Vec<_>>().join(" ")).collect::<Vec<_>>().join("   ");
        let t = if spacing && width(&spaced) <= self.width { spaced } else { t };
        if width(&t) > self.width {
            let ws = words(&[Run { s: t, st: vec![] }], ink, false);
            self.para(ws, Align::Center, 0, 0);
            return;
        }
        let w = Word { width: width(&t), segs: vec![Seg { text: t, ink }] };
        let pad = (self.width.saturating_sub(w.width)) / 2;
        self.lines.push(format!("{}{}", " ".repeat(pad), self.style.word_str(&w)));
    }

    /// One centred line, wrapped when it is wider than the column.
    fn centre(&mut self, text: String, ink: Ink) {
        if width(&text) <= self.width {
            let pad = self.width.saturating_sub(width(&text)) / 2;
            let w = Word { width: width(&text), segs: vec![Seg { text, ink }] };
            self.lines.push(format!("{}{}", " ".repeat(pad), self.style.word_str(&w)));
        } else {
            let ws = words(&[Run { s: text, st: vec![] }], ink, false);
            self.para(ws, Align::Center, 0, 0);
        }
    }

    fn red() -> Ink {
        Ink { red: true, ..Ink::default() }
    }

    pub fn blocks(&mut self, page: &Page, blocks: &[Block], group: &str, today: u32, sel: Option<usize>, toc_i: &mut usize) {
        for b in blocks {
            self.block(page, b, group, today, sel, toc_i);
        }
    }

    fn block(&mut self, page: &Page, b: &Block, group: &str, today: u32, sel: Option<usize>, toc_i: &mut usize) {
        let was_par = self.after_par;
        self.after_par = false;
        match b {
            Block::P { cls, runs } => {
                self.note_glosses(runs);
                let has = |c: &str| cls.iter().any(|x| x == c);
                if has("refrain") {
                    self.blank();
                    let ws = words(runs, Ink { italic: true, ..Ink::default() }, true);
                    self.para(ws, Align::Justify, 0, 0);
                } else if has("coming") {
                    self.blank();
                    self.centred_block(runs, Ink { soft: true, italic: true, ..Ink::default() });
                } else if has("opening") {
                    self.blank();
                    let mut ws = words(runs, Ink::default(), true);
                    if let Some(w0) = ws.first_mut() {
                        // Drop cap as a red capital, run-in in capitals.
                        let one = w0.width == 1;
                        let seg = &mut w0.segs[0];
                        let mut chars = seg.text.chars();
                        let cap: String = chars.next().map(String::from).unwrap_or_default();
                        let rest: String = chars.as_str().to_uppercase();
                        let ink = seg.ink;
                        w0.segs[0] = Seg { text: cap, ink: Ink { red: true, ..ink } };
                        w0.segs.insert(1, Seg { text: rest, ink });
                        if one && ws.len() > 1 {
                            for s in &mut ws[1].segs {
                                s.text = s.text.to_uppercase();
                            }
                        }
                    }
                    self.para(ws, Align::Justify, 0, 0);
                    self.after_par = true;
                } else {
                    let notes = group == "notes";
                    let indented = group == "indented";
                    if notes {
                        self.blank();
                    }
                    let first = if (was_par && !notes) || indented { 3 } else { 0 };
                    let ws = words(runs, Ink::default(), true);
                    self.para(ws, if indented { Align::Left } else { Align::Justify }, first, 0);
                    self.after_par = !notes;
                }
            }
            Block::H1 { runs } => {
                let ws = words(runs, Ink::default(), true);
                self.para(ws, Align::Center, 0, 0);
            }
            Block::H2 { runs } | Block::H3 { runs } => {
                self.blank();
                self.spaced_caps(runs, Self::red(), false);
                self.note_glosses(runs);
            }
            Block::TocHead { runs } => {
                self.blank();
                self.lines.push(String::new());
                self.spaced_caps(runs, Self::red(), true);
                self.lines.push(String::new());
            }
            Block::SectionLabel { runs } => self.spaced_caps(runs, Self::red(), true),
            Block::Attribution { runs } => {
                self.centred_block(runs, Ink { red: true, italic: true, ..Ink::default() });
            }
            Block::Toc { items } => {
                for it in items {
                    let kath = it.kathisma.as_deref().and_then(|k| k.parse::<u32>().ok());
                    let on = sel == Some(*toc_i) || (sel.is_none() && kath == Some(content::kathisma_for_day(today)));
                    let ink = if on { Self::red() } else { Ink::default() };
                    let title = if sel == Some(*toc_i) { format!("\u{203a} {} \u{2039}", it.title) } else { it.title.clone() };
                    self.centre(title, ink);
                    if !it.who.is_empty() {
                        self.centre(it.who.to_uppercase(), Ink { soft: true, ..Ink::default() });
                    }
                    self.lines.push(String::new());
                    *toc_i += 1;
                }
            }
            Block::List { items } => {
                for it in items {
                    let ws = words(it, Ink::default(), true);
                    self.para(ws, Align::Left, 2, 2);
                    if let Some(l) = self.lines.iter_mut().rev().nth(0) {
                        let _ = l;
                    }
                }
            }
            Block::Knav { prev, next } => {
                self.blank();
                self.lines.push(String::new());
                let p = prev.as_ref().map(|l| format!("\u{2190} {}", l.title)).unwrap_or_default();
                let n = next.as_ref().map(|l| format!("{} \u{2192}", l.title)).unwrap_or_default();
                let soft = Ink { soft: true, ..Ink::default() };
                if width(&p) + width(&n) + 2 <= self.width {
                    let gap = self.width - width(&p) - width(&n);
                    let s = format!("{}{}{}", self.style.sgr(soft), p, " ".repeat(gap)) + &n + self.style.reset();
                    self.lines.push(s);
                } else {
                    for (t, right) in [(p, false), (n, true)] {
                        if t.is_empty() {
                            continue;
                        }
                        let pad = if right { self.width.saturating_sub(width(&t)) } else { 0 };
                        self.lines.push(format!("{}{}{}{}", " ".repeat(pad), self.style.sgr(soft), t, self.style.reset()));
                    }
                }
            }
            Block::Cross { place } => {
                if place == "finis" {
                    self.blank();
                    self.lines.push(String::new());
                }
                let w = Word { width: 1, segs: vec![Seg { text: "\u{2720}".into(), ink: Self::red() }] };
                let pad = self.width.saturating_sub(1) / 2;
                self.lines.push(format!("{}{}", " ".repeat(pad), self.style.word_str(&w)));
                self.lines.push(String::new());
            }
            Block::RubricLine { italic, leaf, runs } => {
                self.blank();
                self.note_glosses(runs);
                let mut ws = words(runs, Ink { red: true, italic: *italic, ..Ink::default() }, true);
                if *leaf {
                    ws.insert(0, Word { width: 1, segs: vec![Seg { text: "\u{2766}".into(), ink: Self::red() }] });
                }
                self.para(ws, Align::Justify, 0, 0);
                self.lines.push(String::new());
            }
            Block::Inscription { runs } | Block::Prostration { runs } => {
                self.blank();
                self.centred_block(runs, Ink { red: true, italic: true, ..Ink::default() });
            }
            Block::Glory { runs } => {
                self.blank();
                self.spaced_caps(runs, Self::red(), false);
                self.lines.push(String::new());
            }
            Block::Speaker { runs } => {
                self.blank();
                let t: Vec<Run> = runs.iter().map(|r| Run { s: r.s.to_uppercase(), st: r.st.clone() }).collect();
                let ws = words(&t, Self::red(), true);
                self.para(ws, Align::Left, 0, 0);
            }
            Block::Verse { lines } => {
                self.blank();
                for l in lines {
                    self.note_glosses(&l.runs);
                    let ws = words(&l.runs, Ink::default(), true);
                    let i = if l.inset { 3 } else { 0 };
                    self.para(ws, Align::Left, i, i + 3);
                }
                self.lines.push(String::new());
            }
            Block::Group { kind, children } => {
                self.blocks(page, children, kind, today, sel, toc_i);
                if kind == "indented" {
                    self.lines.push(String::new());
                }
            }
            Block::Rule => {
                let n = (self.width * 38 / 100).max(3);
                let soft = Ink { soft: true, ..Ink::default() };
                let pad = (self.width - n) / 2;
                let s = format!("{}{}{}{}", " ".repeat(pad), self.style.sgr(soft), "\u{2500}".repeat(n), self.style.reset());
                self.lines.push(s);
                self.lines.push(String::new());
            }
            Block::Today => {
                let k = content::kathisma_for_day(today);
                let rs = vec![
                    Run { s: format!("Today is day {today} of the month \u{2014} read the "), st: vec![] },
                    Run { s: format!("{} kathisma", content::ordinal_word(k)), st: vec!["rubric".into()] },
                    Run { s: ".".into(), st: vec![] },
                ];
                self.centred_block(&rs, Ink::default());
                self.lines.push(String::new());
            }
        }
    }

    pub fn notes(&mut self, page: &Page) {
        let ids = std::mem::take(&mut self.gloss);
        let notes: Vec<_> = ids.iter().filter_map(|id| page.notes.get(id)).collect();
        if notes.is_empty() {
            return;
        }
        self.blank();
        self.lines.push(String::new());
        self.spaced_caps(&[Run { s: "Notes".into(), st: vec![] }], Self::red(), true);
        self.lines.push(String::new());
        for n in notes {
            let mut ws = vec![Word {
                width: width(&n.term),
                segs: vec![Seg { text: n.term.clone(), ink: Ink { italic: true, ..Ink::default() } }],
            }];
            ws.extend(words(&n.runs, Ink::default(), true));
            self.para(ws, Align::Justify, 0, 2);
            self.lines.push(String::new());
        }
    }
}

/// The page as lines of (possibly styled) text, `width` columns wide.
pub fn render(page: &Page, style: Style, width: usize, today: u32, sel: Option<usize>) -> Vec<String> {
    let mut r = Renderer::new(style, width);
    let mut toc_i = 0;
    r.lines.push(String::new());
    r.blocks(page, &page.blocks, "prayer", today, sel, &mut toc_i);
    r.notes(page);
    while r.lines.last().is_some_and(|l| l.is_empty()) {
        r.lines.pop();
    }
    r.lines.push(String::new());
    r.lines
}

/// Plain view of every toc entry's page link, in order, for selection.
pub fn toc_targets(page: &Page) -> Vec<String> {
    fn walk(page: &Page, bs: &[Block], out: &mut Vec<String>) {
        for b in bs {
            match b {
                Block::Toc { items } => {
                    for i in items {
                        out.push(content::resolve(&page.id, &i.href).unwrap_or_default());
                    }
                }
                Block::Group { children, .. } => walk(page, children, out),
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    walk(page, &page.blocks, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(s: &str) -> String {
        let mut out = String::new();
        let mut esc = false;
        for c in s.chars() {
            if esc {
                if c == 'm' {
                    esc = false;
                }
            } else if c == '\x1b' {
                esc = true;
            } else {
                out.push(c);
            }
        }
        out
    }

    #[test]
    fn no_line_exceeds_the_width() {
        let style = Style { color: true, truecolor: true, theme: Theme::Day };
        for p in &content::book().pages {
            for w in [40, 72] {
                for l in render(p, style, w, 1, None) {
                    assert!(width(&plain(&l)) <= w, "{} at {w}: {:?}", p.id, plain(&l));
                }
            }
        }
    }
}
