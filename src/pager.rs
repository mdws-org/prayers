//! The interactive reader: one screen of the book at a time.

use std::collections::HashMap;
use std::io::{Write, stdout};

use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyModifiers};
use crossterm::{cursor, execute, terminal};

use crate::content::{self, Block};
use crate::term::{self, Caps, Graphics};
use crate::text;
use crate::typeset::{self, Geometry, Selection, Theme};

enum Screens {
    Images { pixmaps: Vec<tiny_skia::Pixmap>, png: HashMap<usize, Vec<u8>> },
    Text(Vec<Vec<String>>),
}

impl Screens {
    fn len(&self) -> usize {
        match self {
            Screens::Images { pixmaps, .. } => pixmaps.len(),
            Screens::Text(s) => s.len(),
        }
    }
}

struct View {
    id: String,
    screen: usize,
    sel: Option<usize>,
    targets: Vec<String>,
    screens: Screens,
}

pub struct Pager {
    caps: Caps,
    graphics: Graphics,
    theme: Theme,
    truecolor: bool,
    today: u32,
    epoch_day: i64,
    history: Vec<(String, usize, Option<usize>)>,
    view: Option<View>,
    message: Option<String>,
}

fn knav(id: &str) -> (Option<String>, Option<String>) {
    let page = content::page(id).expect("page");
    for b in &page.blocks {
        if let Block::Knav { prev, next } = b {
            let r = |l: &Option<content::NavLink>| l.as_ref().and_then(|l| content::resolve(id, &l.href));
            return (r(prev), r(next));
        }
    }
    (None, None)
}

impl Pager {
    pub fn new(caps: Caps, force_text: bool, theme: Theme, truecolor: bool, today: u32, epoch_day: i64) -> Self {
        let graphics = if force_text { Graphics::None } else { caps.graphics };
        Pager { caps, graphics, theme, truecolor, today, epoch_day, history: Vec::new(), view: None, message: None }
    }

    fn rows_for_page(&self) -> u16 {
        self.caps.size.rows.saturating_sub(1).max(1)
    }

    fn layout(&mut self, id: &str, screen: usize, sel: Option<usize>) {
        let page = content::page(id).expect("page");
        let targets = text::toc_targets(page);
        let sel = if targets.is_empty() {
            None
        } else {
            Some(sel.unwrap_or_else(|| self.default_selection(page, &targets)).min(targets.len() - 1))
        };
        let size = self.caps.size;
        let (screens, sel_screen) = if self.graphics != Graphics::None {
            let cell = size.cell_height();
            let height = (size.height_px as f64 - cell).max(cell * 4.0);
            let geo = Geometry::for_screen(size.width_px as f64, height, cell);
            let selection = sel.map(|index| Selection { index });
            match typeset::typeset(page, geo, self.theme, selection.as_ref(), self.today, self.epoch_day) {
                Ok(t) => (Screens::Images { pixmaps: t.pages, png: HashMap::new() }, t.selected_page),
                Err(e) => {
                    self.message = Some(format!("typesetting failed, showing text: {}", e.lines().next().unwrap_or("")));
                    self.graphics = Graphics::None;
                    return self.layout(id, screen, sel);
                }
            }
        } else {
            let width = (size.cols as usize).saturating_sub(4).clamp(20, 72);
            let style = text::Style { color: true, truecolor: self.truecolor, theme: self.theme };
            let lines = text::render(page, style, width, self.today, sel);
            let pad = " ".repeat((size.cols as usize).saturating_sub(width) / 2);
            let per = self.rows_for_page() as usize;
            let screens: Vec<Vec<String>> = lines.chunks(per).map(|c| c.iter().map(|l| format!("{pad}{l}")).collect()).collect();
            let sel_screen = sel.and_then(|s| {
                // The selected entry is marked with a single right-pointing quote.
                let _ = s;
                lines.iter().position(|l| l.contains('\u{203a}')).map(|i| i / per)
            });
            (Screens::Text(screens), sel_screen)
        };
        let n = screens.len().max(1);
        let screen = sel_screen.unwrap_or(screen).min(n - 1);
        self.view = Some(View { id: id.to_string(), screen, sel, targets, screens });
    }

    fn default_selection(&self, page: &content::Page, targets: &[String]) -> usize {
        if page.id == "psalter" {
            let k = content::kathisma_for_day(self.today);
            let want = format!("psalter/kathisma-{k}");
            return targets.iter().position(|t| *t == want).unwrap_or(0);
        }
        0
    }

    fn draw(&mut self) -> std::io::Result<()> {
        let mut out = stdout().lock();
        let size = self.caps.size;
        let rows = self.rows_for_page();
        let graphics = self.graphics;
        let Some(view) = self.view.as_mut() else { return Ok(()) };
        write!(out, "\x1b[2J\x1b[H")?;
        match &mut view.screens {
            Screens::Images { pixmaps, png } => {
                let i = view.screen;
                if let Some(p) = pixmaps.get(i) {
                    let bytes = png.entry(i).or_insert_with(|| p.encode_png().unwrap_or_default());
                    term::show_png(&mut out, graphics, bytes, size.cols, rows)?;
                }
            }
            Screens::Text(screens) => {
                term::clear_images(&mut out, Graphics::Kitty).ok();
                if let Some(lines) = screens.get(view.screen) {
                    for (r, l) in lines.iter().enumerate() {
                        write!(out, "\x1b[{};1H{}", r + 1, l)?;
                    }
                }
            }
        }
        // Status line.
        let page = content::page(&view.id).expect("page");
        let total = view.screens.len().max(1);
        let left = format!(" {}  {}/{}", page.title, view.screen + 1, total);
        let hint = match &self.message {
            Some(m) => m.clone(),
            None if !view.targets.is_empty() => "\u{2191}\u{2193} choose  enter open  t day/night  q quit ".to_string(),
            None => "space/b page  n/p next/prev  \u{232b} back  m menu  t day/night  q quit ".to_string(),
        };
        let cols = size.cols as usize;
        let gap = cols.saturating_sub(left.chars().count() + hint.chars().count());
        let line: String = format!("{left}{}{hint}", " ".repeat(gap)).chars().take(cols).collect();
        write!(out, "\x1b[{};1H\x1b[2K\x1b[2m{line}\x1b[0m", size.rows)?;
        out.flush()
    }

    fn open(&mut self, id: String) {
        if let Some(v) = &self.view {
            self.history.push((v.id.clone(), v.screen, v.sel));
        }
        self.layout(&id, 0, None);
    }

    fn relayout(&mut self) {
        if let Some(v) = self.view.take() {
            // Keep the reader at the same fraction of the page.
            let frac = v.screen as f64 / v.screens.len().max(1) as f64;
            let id = v.id.clone();
            let sel = v.sel;
            self.layout(&id, 0, sel);
            if let Some(nv) = self.view.as_mut() {
                if nv.targets.is_empty() {
                    nv.screen = ((frac * nv.screens.len() as f64).round() as usize).min(nv.screens.len().saturating_sub(1));
                }
            }
        }
    }

    /// Returns false to quit.
    fn key(&mut self, k: KeyEvent) -> bool {
        self.message = None;
        let Some(view) = self.view.as_mut() else { return false };
        let n = view.screens.len();
        let toc = !view.targets.is_empty();
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        match k.code {
            KeyCode::Char('q') | KeyCode::Esc => return false,
            KeyCode::Char('c') if ctrl => return false,
            KeyCode::Char(' ') | KeyCode::PageDown | KeyCode::Right | KeyCode::Char('l') | KeyCode::Char('f') => {
                if view.screen + 1 < n {
                    view.screen += 1;
                }
            }
            KeyCode::Char('b') | KeyCode::PageUp | KeyCode::Left | KeyCode::Char('h') => {
                view.screen = view.screen.saturating_sub(1);
            }
            KeyCode::Down | KeyCode::Char('j') | KeyCode::Tab if toc => {
                let s = view.sel.unwrap_or(0);
                if s + 1 < view.targets.len() {
                    let (id, scr) = (view.id.clone(), view.screen);
                    self.layout(&id, scr, Some(s + 1));
                }
            }
            KeyCode::Up | KeyCode::Char('k') | KeyCode::BackTab if toc => {
                let s = view.sel.unwrap_or(0);
                if s > 0 {
                    let (id, scr) = (view.id.clone(), view.screen);
                    self.layout(&id, scr, Some(s - 1));
                }
            }
            KeyCode::Down | KeyCode::Char('j') => {
                if view.screen + 1 < n {
                    view.screen += 1;
                }
            }
            KeyCode::Up | KeyCode::Char('k') => view.screen = view.screen.saturating_sub(1),
            KeyCode::Enter if toc => {
                if let Some(t) = view.sel.and_then(|s| view.targets.get(s)).cloned() {
                    if !t.is_empty() {
                        self.open(t);
                    }
                }
            }
            KeyCode::Char('g') | KeyCode::Home => view.screen = 0,
            KeyCode::Char('G') | KeyCode::End => view.screen = n.saturating_sub(1),
            KeyCode::Char('n') => {
                let id = view.id.clone();
                match knav(&id).1 {
                    Some(next) => self.open(next),
                    None => self.message = Some("no next page here".into()),
                }
            }
            KeyCode::Char('p') => {
                let id = view.id.clone();
                match knav(&id).0 {
                    Some(prev) => self.open(prev),
                    None => self.message = Some("no previous page here".into()),
                }
            }
            KeyCode::Backspace | KeyCode::Delete | KeyCode::Char('u') => {
                if let Some((id, screen, sel)) = self.history.pop() {
                    self.layout(&id, screen, sel);
                } else if view.id != "home" {
                    self.layout("home", 0, None);
                }
            }
            KeyCode::Char('m') => {
                if view.id != "home" {
                    self.open("home".into());
                }
            }
            KeyCode::Char('t') => {
                self.theme = self.theme.toggle();
                self.relayout();
            }
            _ => {}
        }
        true
    }

    pub fn run(&mut self, id: &str) -> std::io::Result<()> {
        self.layout(id, 0, None);
        execute!(stdout(), terminal::EnterAlternateScreen, cursor::Hide)?;
        let result = (|| -> std::io::Result<()> {
            self.draw()?;
            loop {
                match event::read()? {
                    Event::Key(k) if k.kind != event::KeyEventKind::Release => {
                        if !self.key(k) {
                            break;
                        }
                        self.draw()?;
                    }
                    Event::Resize(_, _) => {
                        if let Some(tty) = term::open_tty() {
                            if let Some(mut s) = term::winsize(std::os::fd::AsRawFd::as_raw_fd(&tty)) {
                                if s.width_px == 0 {
                                    // Keep the old cell size when the ioctl gives no pixels.
                                    let old = self.caps.size;
                                    s.width_px = old.width_px * s.cols as u32 / old.cols.max(1) as u32;
                                    s.height_px = old.height_px * s.rows as u32 / old.rows.max(1) as u32;
                                }
                                self.caps.size = s;
                            }
                        }
                        self.relayout();
                        self.draw()?;
                    }
                    _ => {}
                }
            }
            Ok(())
        })();
        let mut out = stdout();
        term::clear_images(&mut out, self.graphics).ok();
        execute!(out, cursor::Show, terminal::LeaveAlternateScreen)?;
        result
    }
}
