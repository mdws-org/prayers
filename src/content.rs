//! The prayer book's text, as extracted from orthodoxprayers.net by
//! `tools/extract.py` and embedded at build time.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use serde::Deserialize;

static JSON: &str = include_str!("../assets/content.json");

#[derive(Debug, Deserialize)]
pub struct Book {
    pub pages: Vec<Page>,
    pub bars: Vec<Bar>,
}

#[derive(Debug, Deserialize)]
pub struct Bar {
    pub name: String,
}

#[derive(Debug, Deserialize)]
pub struct Page {
    pub id: String,
    pub title: String,
    pub description: String,
    pub rotate: i64,
    pub blocks: Vec<Block>,
    pub notes: BTreeMap<String, Note>,
}

#[derive(Debug, Deserialize)]
pub struct Note {
    pub term: String,
    pub runs: Vec<Run>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Run {
    pub s: String,
    pub st: Vec<String>,
}

impl Run {
    pub fn has(&self, style: &str) -> bool {
        self.st.iter().any(|s| s == style)
    }
    pub fn gloss(&self) -> Option<&str> {
        self.st.iter().find_map(|s| s.strip_prefix("gloss:"))
    }
    pub fn link(&self) -> Option<&str> {
        self.st.iter().find_map(|s| s.strip_prefix("link:"))
    }
}

#[derive(Debug, Deserialize)]
pub struct TocItem {
    pub href: String,
    pub title: String,
    pub who: String,
    pub kathisma: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct NavLink {
    pub href: String,
    pub title: String,
}

#[derive(Debug, Deserialize)]
pub struct VerseLine {
    #[serde(rename = "in")]
    pub inset: bool,
    pub runs: Vec<Run>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Block {
    P {
        cls: Vec<String>,
        runs: Vec<Run>,
    },
    H1 {
        runs: Vec<Run>,
    },
    H2 {
        runs: Vec<Run>,
    },
    H3 {
        runs: Vec<Run>,
    },
    TocHead {
        runs: Vec<Run>,
    },
    Toc {
        items: Vec<TocItem>,
    },
    List {
        items: Vec<Vec<Run>>,
    },
    Knav {
        prev: Option<NavLink>,
        next: Option<NavLink>,
    },
    Cross {
        #[serde(rename = "where")]
        place: String,
    },
    SectionLabel {
        runs: Vec<Run>,
    },
    Attribution {
        runs: Vec<Run>,
    },
    RubricLine {
        italic: bool,
        leaf: bool,
        runs: Vec<Run>,
    },
    Inscription {
        runs: Vec<Run>,
    },
    Glory {
        runs: Vec<Run>,
    },
    Prostration {
        runs: Vec<Run>,
    },
    Speaker {
        runs: Vec<Run>,
    },
    Verse {
        lines: Vec<VerseLine>,
    },
    Group {
        kind: String,
        children: Vec<Block>,
    },
    Rule,
    Today,
}

pub fn book() -> &'static Book {
    static BOOK: OnceLock<Book> = OnceLock::new();
    BOOK.get_or_init(|| serde_json::from_str(JSON).expect("embedded content.json is valid"))
}

pub fn page(id: &str) -> Option<&'static Page> {
    book().pages.iter().find(|p| p.id == id)
}

/// Resolve a link on page `from` (relative, as written in the site's HTML)
/// to a page id.
pub fn resolve(from: &str, href: &str) -> Option<String> {
    let href = href.split('#').next().unwrap_or("");
    if href.is_empty() {
        return None;
    }
    let mut parts: Vec<&str> = if href.starts_with('/') {
        Vec::new()
    } else if from == "home" {
        Vec::new()
    } else {
        from.split('/').collect()
    };
    for seg in href.trim_start_matches('/').split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    let id = if parts.is_empty() { "home".to_string() } else { parts.join("/") };
    page(&id).map(|p| p.id.clone())
}

/// Kathisma appointed for a day of the month: 1 on the 1st through 20 on the
/// 20th, beginning again on the 21st (the rule in the site's app.js).
pub fn kathisma_for_day(day: u32) -> u32 {
    ((day.max(1) - 1) % 20) + 1
}

pub fn ordinal_word(n: u32) -> &'static str {
    const W: [&str; 21] = [
        "", "first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth",
        "tenth", "eleventh", "twelfth", "thirteenth", "fourteenth", "fifteenth", "sixteenth",
        "seventeenth", "eighteenth", "nineteenth", "twentieth",
    ];
    W.get(n as usize).copied().unwrap_or("")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_link_resolves() {
        for p in &book().pages {
            for b in &p.blocks {
                if let Block::Toc { items } = b {
                    for i in items {
                        assert!(resolve(&p.id, &i.href).is_some(), "{} -> {}", p.id, i.href);
                    }
                }
                if let Block::Knav { prev, next } = b {
                    for l in [prev, next].into_iter().flatten() {
                        assert!(resolve(&p.id, &l.href).is_some(), "{} -> {}", p.id, l.href);
                    }
                }
            }
        }
    }

    #[test]
    fn kathisma_rule_matches_the_site() {
        assert_eq!(kathisma_for_day(1), 1);
        assert_eq!(kathisma_for_day(20), 20);
        assert_eq!(kathisma_for_day(21), 1);
        assert_eq!(kathisma_for_day(31), 11);
    }
}
