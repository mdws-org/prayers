//! What the terminal can do, asked of the terminal itself, and how to put a
//! picture on it.

use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::os::fd::AsRawFd;
use std::time::{Duration, Instant};

use base64::Engine;

use crate::typeset::Theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Graphics {
    /// The Kitty graphics protocol (Kitty, Ghostty, WezTerm, Konsole, ...).
    Kitty,
    /// iTerm2's inline images (OSC 1337).
    Iterm,
    None,
}

#[derive(Debug, Clone, Copy)]
pub struct Size {
    pub cols: u16,
    pub rows: u16,
    pub width_px: u32,
    pub height_px: u32,
}

impl Size {
    pub fn cell_height(&self) -> f64 {
        if self.rows == 0 { 0.0 } else { self.height_px as f64 / self.rows as f64 }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Caps {
    pub graphics: Graphics,
    pub size: Size,
    pub background: Option<Theme>,
}

pub fn open_tty() -> Option<File> {
    OpenOptions::new().read(true).write(true).open("/dev/tty").ok()
}

pub fn winsize(fd: i32) -> Option<Size> {
    let mut ws: libc::winsize = unsafe { std::mem::zeroed() };
    let ok = unsafe { libc::ioctl(fd, libc::TIOCGWINSZ, &mut ws) } == 0;
    if !ok || ws.ws_col == 0 {
        return None;
    }
    Some(Size { cols: ws.ws_col, rows: ws.ws_row, width_px: ws.ws_xpixel as u32, height_px: ws.ws_ypixel as u32 })
}

fn read_until(tty: &mut File, done: impl Fn(&[u8]) -> bool, timeout: Duration) -> Vec<u8> {
    let fd = tty.as_raw_fd();
    let start = Instant::now();
    let mut buf = Vec::new();
    let mut chunk = [0u8; 256];
    while start.elapsed() < timeout && !done(&buf) {
        let left = timeout.saturating_sub(start.elapsed()).as_millis() as i32;
        let mut pfd = libc::pollfd { fd, events: libc::POLLIN, revents: 0 };
        if unsafe { libc::poll(&mut pfd, 1, left.max(1)) } <= 0 {
            break;
        }
        match tty.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
        }
    }
    buf
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// The primary device attributes reply, `ESC [ ? ... c`, which every
/// terminal sends; it comes after the replies to the queries before it.
fn has_da1(buf: &[u8]) -> bool {
    let mut i = 0;
    while let Some(p) = find(&buf[i..], b"\x1b[?") {
        let start = i + p + 3;
        let mut j = start;
        while j < buf.len() && (buf[j].is_ascii_digit() || buf[j] == b';') {
            j += 1;
        }
        if j < buf.len() && buf[j] == b'c' {
            return true;
        }
        i = start;
    }
    false
}

fn parse_csi_t(buf: &[u8], code: &str) -> Option<(u32, u32)> {
    let s = String::from_utf8_lossy(buf);
    let key = format!("\x1b[{code};");
    let at = s.find(&key)? + key.len();
    let rest = &s[at..];
    let end = rest.find('t')?;
    let mut it = rest[..end].split(';').map(|v| v.parse::<u32>().ok());
    let h = it.next()??;
    let w = it.next()??;
    Some((h, w))
}

fn parse_background(buf: &[u8]) -> Option<Theme> {
    let s = String::from_utf8_lossy(buf);
    let at = s.find("]11;rgb:")? + 8;
    let parts: Vec<f64> = s[at..]
        .split(['/', '\x07', '\x1b'])
        .take(3)
        .map(|h| {
            let h = &h[..h.len().min(4)];
            let max = (16f64).powi(h.len() as i32) - 1.0;
            u32::from_str_radix(h, 16).map(|v| v as f64 / max).unwrap_or(0.0)
        })
        .collect();
    if parts.len() < 3 {
        return None;
    }
    let lum = 0.2126 * parts[0] + 0.7152 * parts[1] + 0.0722 * parts[2];
    Some(if lum < 0.5 { Theme::Night } else { Theme::Day })
}

/// Ask the terminal in one round trip. The tty must be in raw mode.
pub fn probe(tty: &mut File) -> Caps {
    let fd = tty.as_raw_fd();
    let mut size = winsize(fd).unwrap_or(Size { cols: 80, rows: 24, width_px: 0, height_px: 0 });
    let _ = tty.write_all(b"\x1b]11;?\x1b\\\x1b_Gi=31,s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\\x1b[14t\x1b[16t\x1b[c");
    let _ = tty.flush();
    let reply = read_until(tty, has_da1, Duration::from_millis(400));
    if size.width_px == 0 || size.height_px == 0 {
        if let Some((h, w)) = parse_csi_t(&reply, "4") {
            size.width_px = w;
            size.height_px = h;
        } else if let Some((ch, cw)) = parse_csi_t(&reply, "6") {
            size.width_px = cw * size.cols as u32;
            size.height_px = ch * size.rows as u32;
        }
    }
    let env = |k: &str| std::env::var(k).unwrap_or_default();
    let forced = env("PRAYERS_GRAPHICS");
    let graphics = match forced.as_str() {
        "kitty" => Graphics::Kitty,
        "iterm" => Graphics::Iterm,
        "none" | "text" => Graphics::None,
        _ => {
            if find(&reply, b"_Gi=31;OK").is_some() {
                Graphics::Kitty
            } else if env("TERM_PROGRAM") == "iTerm.app" || env("LC_TERMINAL") == "iTerm2" {
                Graphics::Iterm
            } else {
                Graphics::None
            }
        }
    };
    let graphics = if size.width_px == 0 { Graphics::None } else { graphics };
    Caps { graphics, size, background: parse_background(&reply) }
}

/// Draw a PNG at the top-left, `cols` x `rows` cells.
pub fn show_png(out: &mut impl Write, g: Graphics, png: &[u8], cols: u16, rows: u16) -> std::io::Result<()> {
    let b64 = base64::engine::general_purpose::STANDARD.encode(png);
    out.write_all(b"\x1b[H")?;
    match g {
        Graphics::Kitty => {
            // Replace whatever we showed before.
            out.write_all(b"\x1b_Ga=d,d=A,q=2\x1b\\")?;
            let chunks: Vec<&[u8]> = b64.as_bytes().chunks(4096).collect();
            for (i, c) in chunks.iter().enumerate() {
                let more = u8::from(i + 1 < chunks.len());
                if i == 0 {
                    write!(out, "\x1b_Ga=T,f=100,q=2,C=1,c={cols},r={rows},m={more};")?;
                } else {
                    write!(out, "\x1b_Gm={more};")?;
                }
                out.write_all(c)?;
                out.write_all(b"\x1b\\")?;
            }
        }
        Graphics::Iterm => {
            write!(out, "\x1b]1337;File=inline=1;size={};width={cols};height={rows};preserveAspectRatio=0:", png.len())?;
            out.write_all(b64.as_bytes())?;
            out.write_all(b"\x07")?;
        }
        Graphics::None => {}
    }
    Ok(())
}

pub fn clear_images(out: &mut impl Write, g: Graphics) -> std::io::Result<()> {
    if g == Graphics::Kitty {
        out.write_all(b"\x1b_Ga=d,d=A,q=2\x1b\\")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_replies() {
        let r = b"\x1b]11;rgb:0f0f/0e0e/0c0c\x1b\\\x1b_Gi=31;OK\x1b\\\x1b[4;1800;2880t\x1b[6;36;16t\x1b[?62;22c";
        assert!(has_da1(r));
        assert_eq!(parse_csi_t(r, "4"), Some((1800, 2880)));
        assert_eq!(parse_csi_t(r, "6"), Some((36, 16)));
        assert_eq!(parse_background(r), Some(Theme::Night));
        assert_eq!(parse_background(b"\x1b]11;rgb:f5f5/eded/dada\x07"), Some(Theme::Day));
        assert!(!has_da1(b"\x1b[4;1;2t"));
    }
}
