mod content;
mod pager;
mod term;
mod text;
mod typeset;

use std::io::{IsTerminal, Write};
use std::path::PathBuf;

use chrono::Datelike;

const HELP: &str = "\
prayers - the Orthodox prayer book of orthodoxprayers.net, in the terminal

USAGE
    prayers                      the contents, to choose from
    prayers <page>               open a page, e.g. `prayers morning rule`
    prayers today                the kathisma appointed for today
    prayers kathisma <1-20>      a kathisma of the Psalter
    prayers list                 every page and its name

OPTIONS
    --text          the terminal's own font, even where pictures work
    --day, --night  the page colours (default: follow the terminal)
    --width <cols>  text width when printing to a pipe (default 72)
    --png <dir>     write the typeset screens as PNG files and exit
    --size <WxH>    screen size in pixels for --png (default 1600x1000)
    --version, -h

KEYS
    space, b        next and previous screen      g, G   first, last
    \u{2191} \u{2193} and enter    choose from a contents page   n, p   next, previous page
    backspace       back                           m      contents
    t               day or night                   q      quit

The page is typeset as a picture in terminals that show images (Ghostty,
Kitty, WezTerm, iTerm2); elsewhere, and when piped, it is plain text.
";

fn alias(name: &str) -> Option<&'static str> {
    Some(match name {
        "home" | "menu" | "contents" | "index" => "home",
        "morning" | "philaret" | "morning-prayer" => "morning",
        "rule" | "morning-rule" | "rising" => "morning/rule",
        "daybreak" | "morning-daybreak" | "sophrony" => "morning/daybreak",
        "commemoration" | "commemorations" => "commemorations",
        "hours" => "hours",
        "typika" | "obednitsa" => "typika",
        "table" | "meals" | "grace" => "table",
        "compline" => "compline",
        "evening" => "evening",
        "evening-rule" => "evening/rule",
        "sleep" | "before-sleep" | "evening-sleep" => "evening/sleep",
        "canons" | "three-canons" => "canons",
        "communion" => "communion",
        "communion-canon" | "preparation" => "communion/canon",
        "thanksgiving" | "communion-thanksgiving" => "communion/thanksgiving",
        "psalter" | "psalms" => "psalter",
        "common" | "common-prayers" | "beginning" => "common",
        "about" => "about",
        _ => return None,
    })
}

fn resolve_name(words: &[String], today: u32) -> Result<String, String> {
    let joined = words
        .iter()
        .flat_map(|w| w.split_whitespace())
        .map(|w| w.to_lowercase())
        .collect::<Vec<_>>()
        .join("-");
    if joined.is_empty() {
        return Ok("home".into());
    }
    if joined == "today" {
        return Ok(format!("psalter/kathisma-{}", content::kathisma_for_day(today)));
    }
    for prefix in ["kathisma-", "psalter-", "k"] {
        if let Some(n) = joined.strip_prefix(prefix).and_then(|n| n.parse::<u32>().ok()) {
            if (1..=20).contains(&n) {
                return Ok(format!("psalter/kathisma-{n}"));
            }
            return Err(format!("there are twenty kathismata; {n} is not one of them"));
        }
    }
    if let Some(id) = alias(&joined) {
        return Ok(id.into());
    }
    if content::page(&joined.replace('-', "/")).is_some() {
        return Ok(joined.replace('-', "/"));
    }
    Err(format!("no page called \u{201c}{}\u{201d}; `prayers list` shows them all", words.join(" ")))
}

fn name_of(id: &str) -> String {
    match id {
        "morning/rule" => "rule".into(),
        "morning/daybreak" => "daybreak".into(),
        "evening/sleep" => "sleep".into(),
        "communion/thanksgiving" => "thanksgiving".into(),
        i if i.starts_with("psalter/kathisma-") => format!("kathisma {}", &i[17..]),
        i => i.replace('/', " "),
    }
}

fn list() {
    let mut pages: Vec<_> = content::book().pages.iter().filter(|p| !p.id.starts_with("psalter/")).collect();
    pages.sort_by_key(|p| p.id.clone());
    let w = pages.iter().map(|p| name_of(&p.id).len()).max().unwrap_or(10);
    for p in pages {
        println!("{:w$}  {}", name_of(&p.id), p.title);
    }
    println!("{:w$}  {}", "kathisma N", "The Psalter, kathismata 1 to 20");
    println!("{:w$}  {}", "today", "The kathisma for today's date");
}

struct Opts {
    words: Vec<String>,
    text: bool,
    theme: Option<typeset::Theme>,
    width: Option<usize>,
    png: Option<PathBuf>,
    size: (f64, f64),
}

fn parse_args() -> Result<Opts, String> {
    let mut o = Opts { words: vec![], text: false, theme: None, width: None, png: None, size: (1600.0, 1000.0) };
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "-h" | "--help" | "help" => {
                print!("{HELP}");
                std::process::exit(0);
            }
            "-V" | "--version" => {
                println!("prayers {}", env!("CARGO_PKG_VERSION"));
                std::process::exit(0);
            }
            "--text" => o.text = true,
            "--day" => o.theme = Some(typeset::Theme::Day),
            "--night" => o.theme = Some(typeset::Theme::Night),
            "--width" => o.width = Some(it.next().and_then(|v| v.parse().ok()).ok_or("--width needs a number")?),
            "--png" => o.png = Some(it.next().map(PathBuf::from).ok_or("--png needs a directory")?),
            "--size" => {
                let v = it.next().ok_or("--size needs WxH")?;
                let (w, h) = v.split_once('x').ok_or("--size needs WxH")?;
                o.size = (w.parse().map_err(|_| "bad width")?, h.parse().map_err(|_| "bad height")?);
            }
            s if s.starts_with('-') => return Err(format!("unknown option {s}; try --help")),
            _ => o.words.push(a),
        }
    }
    Ok(o)
}

fn main() {
    let opts = match parse_args() {
        Ok(o) => o,
        Err(e) => {
            eprintln!("prayers: {e}");
            std::process::exit(2);
        }
    };
    let now = chrono::Local::now().date_naive();
    let today = now.day();
    let epoch_day = now.num_days_from_ce() as i64 - 719_163;
    if opts.words.len() == 1 && opts.words[0] == "list" {
        list();
        return;
    }
    let id = match resolve_name(&opts.words, today) {
        Ok(id) => id,
        Err(e) => {
            eprintln!("prayers: {e}");
            std::process::exit(2);
        }
    };
    let page = content::page(&id).expect("resolved page exists");
    let colorterm = std::env::var("COLORTERM").unwrap_or_default();
    let truecolor = colorterm == "truecolor" || colorterm == "24bit";

    if let Some(dir) = opts.png {
        let (w, h) = opts.size;
        let geo = typeset::Geometry::for_screen(w, h, (h / 30.0).round());
        let theme = opts.theme.unwrap_or(typeset::Theme::Day);
        let sel = if text::toc_targets(page).is_empty() { None } else { Some(typeset::Selection { index: 0 }) };
        match typeset::typeset(page, geo, theme, sel.as_ref(), today, epoch_day) {
            Ok(t) => {
                if let Err(e) = std::fs::create_dir_all(&dir) {
                    eprintln!("prayers: {}: {e}", dir.display());
                    std::process::exit(1);
                }
                for (i, p) in t.pages.iter().enumerate() {
                    let f = dir.join(format!("{:02}.png", i + 1));
                    if let Err(e) = p.save_png(&f) {
                        eprintln!("prayers: {}: {e}", f.display());
                        std::process::exit(1);
                    }
                }
                eprintln!("{} screens written to {}", t.pages.len(), dir.display());
            }
            Err(e) => {
                eprintln!("prayers: typesetting failed:\n{e}");
                std::process::exit(1);
            }
        }
        return;
    }

    let interactive = std::io::stdout().is_terminal() && std::io::stdin().is_terminal();
    if !interactive {
        let color = std::env::var_os("NO_COLOR").is_none() && std::env::var_os("FORCE_COLOR").is_some();
        let style = text::Style { color, truecolor, theme: opts.theme.unwrap_or(typeset::Theme::Day) };
        let lines = text::render(page, style, opts.width.unwrap_or(72), today, None);
        let mut out = std::io::stdout().lock();
        for l in lines {
            if writeln!(out, "{l}").is_err() {
                break;
            }
        }
        return;
    }

    let Some(mut tty) = term::open_tty() else {
        eprintln!("prayers: cannot open the terminal");
        std::process::exit(1);
    };
    if crossterm::terminal::enable_raw_mode().is_err() {
        eprintln!("prayers: cannot put the terminal in raw mode");
        std::process::exit(1);
    }
    let caps = term::probe(&mut tty);
    let theme = opts.theme.or(caps.background).unwrap_or(typeset::Theme::Night);
    let mut pager = pager::Pager::new(caps, opts.text, theme, truecolor, today, epoch_day);
    let r = pager.run(&id);
    let _ = crossterm::terminal::disable_raw_mode();
    if let Err(e) = r {
        eprintln!("prayers: {e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_resolve() {
        let w = |s: &str| s.split(' ').map(String::from).collect::<Vec<_>>();
        assert_eq!(resolve_name(&w("morning rule"), 1).unwrap(), "morning/rule");
        assert_eq!(resolve_name(&w("kathisma 5"), 1).unwrap(), "psalter/kathisma-5");
        assert_eq!(resolve_name(&w("today"), 23).unwrap(), "psalter/kathisma-3");
        assert_eq!(resolve_name(&w("communion canon"), 1).unwrap(), "communion/canon");
        assert!(resolve_name(&w("kathisma 21"), 1).is_err());
        assert_eq!(resolve_name(&["evening rule".to_string()], 1).unwrap(), "evening/rule");
        assert!(resolve_name(&w("nonsense"), 1).is_err());
        for p in &content::book().pages {
            let n = name_of(&p.id);
            let words: Vec<String> = n.split(' ').map(String::from).collect();
            assert_eq!(resolve_name(&words, 1).unwrap(), p.id, "{n}");
        }
    }
}
