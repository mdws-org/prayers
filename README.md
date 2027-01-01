# prayers

The Orthodox prayer book of https://orthodoxprayers.net in the terminal.

In a terminal that can show images (Ghostty, Kitty, WezTerm, iTerm2) each screen is typeset as a picture: EB Garamond, black and red, drop caps with small-caps run-ins, the ornament bar of the day, justified and hyphenated text. Elsewhere, over a plain SSH session, and when the output goes to a pipe, the same pages are printed as text in the terminal's own font, with the rubrics in red.

## Install

```
brew install mdws-org/tap/prayers
```

or, from a checkout, `cargo install --path .`

## Use

```
prayers                  the contents, to choose from
prayers morning rule     open a page by name
prayers today            the kathisma appointed for today's date
prayers kathisma 17      a kathisma of the Psalter
prayers list             every page and its name
prayers compline | less  plain text, for a pipe
```

Keys: space and `b` page forward and back, the arrow keys and Enter choose from a contents page, `n` and `p` go to the next and previous page (the kathismata), backspace goes back, `m` opens the contents, `t` switches between day and night, `q` quits. The colours follow the terminal's background unless `--day` or `--night` is given. `--text` forces the text view.

## How it works

`tools/extract.py` reads the site's HTML into `assets/content.json`, one list of blocks per page (rubric lines, paragraphs, psalm heads, verses, the contents lists, the gloss notes). `tools/check_content.py` compares every page's words with the HTML and fails on any difference. Run both after the site changes:

```
git -C ../orthodoxprayers archive origin/main | tar -x -C /tmp/site
tools/extract.py /tmp/site assets/content.json
tools/check_content.py /tmp/site assets/content.json
```

At run time the page becomes Typst markup (`src/typeset.rs`) against the template `assets/typst/prayers.typ`, whose sizes and spacings are taken from the site's `prayers.css`. Typst lays the page out with the screen's pixel size as the page size, so each Typst page is one screen. The screens are sent with the Kitty graphics protocol or iTerm2's inline images. The terminal is asked once at start-up for image support, its pixel size and its background colour.

The kathisma of the day and the ornament bar of the day follow the rules in the site's `app.js` and `theme.js`.

## Tests

```
cargo test
python3 tools/pty_check.py target/debug/prayers /tmp/pty graphics
python3 tools/pty_check.py target/debug/prayers /tmp/pty text
```

`pty_check.py` runs the reader in a pseudo-terminal that answers like Ghostty, presses keys, and saves every image the reader draws.

## Texts, fonts and art

See NOTICES.md.

## License

The code (`src/`, `tools/`, `assets/typst/prayers.typ`) is under the MIT License in `LICENSE`. It does not cover the texts, the fonts, the art or the vendored `droplet` package: those remain under the rights of the holders listed in NOTICES.md.
