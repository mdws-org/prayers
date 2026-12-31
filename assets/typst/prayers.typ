// Typography of orthodoxprayers.net, for the terminal.
//
// Every measure here comes from prayers.css: the site sets body text at
// 1.16rem in a 34em column, so `rem` below is the body size divided by 1.16.
// The CLI writes `config.typ` (page size, body size, palette) before each
// compile; this file only reads it.

#import "config.typ": cfg
#import "@preview/droplet:0.3.1": dropcap

#let ink = rgb(cfg.ink)
#let soft = rgb(cfg.soft)
#let red = rgb(cfg.rubric)
#let rulec = rgb(cfg.rule)
#let rem = cfg.body / 1.16

#let setup(body) = {
  set page(
    width: cfg.width,
    height: cfg.height,
    fill: rgb(cfg.bg),
    margin: (
      x: (cfg.width - cfg.column) / 2,
      top: cfg.top,
      bottom: cfg.bottom,
    ),
  )
  set text(
    font: "EB Garamond",
    size: cfg.body,
    fill: ink,
    lang: "en",
    region: "us",
    hyphenate: true,
    number-type: "old-style",
  )
  set par(
    justify: true,
    leading: 0.78em,
    spacing: 0.88em,
    first-line-indent: 1.25em,
    linebreaks: "optimized",
  )
  set block(spacing: 0.88em)
  body
}

// ---- inline styles --------------------------------------------------------

#let rb(s) = text(fill: red, style: "normal", s)
#let sc(s) = smallcaps(lower(s))
#let scx(s) = text(tracking: 0.05em, smallcaps(s))
#let nm(s) = emph(s)
#let speaker(s) = text(fill: red, tracking: 0.06em, smallcaps(s))
#let gl(s) = underline(stroke: (paint: soft, thickness: 0.5pt, dash: "dotted"), offset: 0.22em, s)
#let lk(s) = text(fill: red, s)
#let leaf() = box(
  height: 0.9em,
  baseline: 0.06em,
  image("/art/leaf.svg", height: 0.9em),
)

// ---- page furniture -------------------------------------------------------

#let ornament() = align(center, block(
  above: 0pt,
  below: 2.2 * rem,
  image("/art/bar.svg", width: calc.min(cfg.column * 0.88, 26 * rem)),
))

#let cross(size) = align(center, image("/art/cross.svg", width: size))

#let head-cross() = block(width: 100%, below: 0.8 * rem, cross(1.2 * rem))

#let finis() = block(width: 100%, above: 2.4 * rem, cross(1.5 * rem))

#let section-label(body) = align(center, block(below: 0.9 * rem, text(
  size: 0.8 * rem,
  fill: red,
  tracking: 0.22em,
  upper(body),
)))

#let title(body) = align(center, block(below: 0.55 * rem, text(
  size: 2 * rem,
  weight: 500,
  tracking: 0.01em,
  hyphenate: false,
  par(justify: false, first-line-indent: 0pt, body),
)))

#let attribution(body) = align(center, block(below: 2.2 * rem, text(
  size: 1 * rem,
  fill: red,
  style: "italic",
  hyphenate: false,
  par(justify: false, first-line-indent: 0pt, body),
)))

#let hrule() = align(center, block(
  below: 2.4 * rem,
  line(length: 38%, stroke: 0.6pt + rulec),
))

// ---- text blocks ----------------------------------------------------------

#let centred(above: 0pt, below: 0pt, body) = block(above: above, below: below, width: 100%,
  align(center, par(justify: false, first-line-indent: 0pt, body)))

// CSS margins sit on top of a 1.55 line box; Typst measures block spacing
// from baseline to cap height, so each margin below is the line gap (`lead`)
// plus the margin prayers.css gives.
#let lead = 0.78em

#let rubric-line(italic: false, leafed: false, body) = block(
  above: lead + 1.4 * rem,
  below: lead + 0.9 * rem,
  text(fill: red, style: if italic { "italic" } else { "normal" },
    par(first-line-indent: 0pt, {
      if leafed { leaf(); h(0.3em) }
      body
    })),
)

#let psalm-head(body) = block(above: lead + 2 * rem, below: lead + 0.4 * rem, sticky: true, width: 100%,
  align(center, text(
    size: 1.2 * rem, fill: red, weight: 500, tracking: 0.1em, hyphenate: false,
    par(justify: false, first-line-indent: 0pt, smallcaps(body)),
  )))

#let canon-head(body) = block(above: lead + 1.6 * rem, below: lead + 0.6 * rem, sticky: true, width: 100%,
  align(center, text(
    size: 1.05 * rem, fill: red, tracking: 0.12em, hyphenate: false,
    par(justify: false, first-line-indent: 0pt, smallcaps(body)),
  )))

#let inscription(body) = block(above: lead, below: lead + 0.9 * rem, sticky: true, width: 100%,
  align(center, text(fill: red, style: "italic", hyphenate: false,
    par(justify: false, first-line-indent: 0pt, body))))

#let glory(body) = block(above: lead + 1.8 * rem, below: lead + 1.8 * rem, width: 100%,
  align(center, text(fill: red, tracking: 0.18em, hyphenate: false,
    par(justify: false, first-line-indent: 0pt, smallcaps(body)))))

#let prostration(body) = block(above: lead + 0.7 * rem, below: lead + 1.15 * rem, width: 100%,
  align(center, text(fill: red, style: "italic", hyphenate: false,
    par(justify: false, first-line-indent: 0pt, body))))

#let speaker-line(body) = block(above: lead + 1em, below: lead + 0.35em, sticky: true,
  text(fill: red, tracking: 0.06em, smallcaps(body)))

#let refrain(body) = block(above: lead + 1em, below: lead + 0.3em,
  par(first-line-indent: 0pt, emph(body)))

#let plain(indent: true, body) = par(first-line-indent: if indent { 1.25em } else { 0pt }, body)

#let opening(cap, runin, rest) = block(above: lead + 1em, below: lead + 1em, {
  set par(first-line-indent: 0pt)
  dropcap(
    height: 2,
    gap: 0.06em,
    fill: red,
    weight: 500,
    cap,
    {
      if runin != none { text(tracking: 0.05em, smallcaps(runin)) }
      rest
    },
  )
})

#let verse(lines) = block(above: lead, below: lead + 1.15em, {
  set par(justify: false, first-line-indent: 0pt, hanging-indent: 1.5em)
  for (inset, body) in lines {
    block(spacing: lead, pad(left: if inset { 1.5em } else { 0pt }, par(body)))
  }
})

#let toc-head(body) = align(center, block(above: lead + 2.4 * rem, below: lead + 1 * rem, text(
  size: 0.8 * rem, fill: red, tracking: 0.22em, upper(body))))

#let toc-entry(selected: false, title, who) = block(
  above: lead + 0.9 * rem, below: lead + 0.9 * rem, width: 100%, breakable: false, {
    set par(justify: false, first-line-indent: 0pt)
    let c = if selected { red } else { ink }
    align(center, text(size: 1.25 * rem, fill: c, hyphenate: false,
      underline(stroke: 0.5pt + (if selected { red } else { rulec }), offset: 0.3em, title)))
    if who != "" {
      block(width: 100%, above: 0.55 * rem + 0.25 * rem, align(center,
        text(size: 0.78 * rem, fill: soft, tracking: 0.08em, hyphenate: false, smallcaps(who))))
    }
  },
)

#let today-line(body) = centred(below: 1.8 * rem, text(size: 1.05 * rem, body))

#let coming(body) = centred(above: 2.2 * rem, text(size: 0.98 * rem, fill: soft, style: "italic", body))

#let knav(prev, next) = block(above: 2.6 * rem, width: 100%, {
  set text(fill: soft, tracking: 0.08em)
  grid(columns: (1fr, 1fr),
    align(left, if prev != none { smallcaps("\u{2190} " + prev) }),
    align(right, if next != none { smallcaps(next + " \u{2192}") }))
})

#let notes(items) = block(above: 2.4 * rem, width: 100%, {
  align(center, block(below: 1 * rem, text(size: 0.8 * rem, fill: red, tracking: 0.22em, upper("Notes"))))
  set par(justify: true, first-line-indent: 0pt, hanging-indent: 1em, spacing: 0.6em)
  set text(size: 0.92 * cfg.body)
  for (term, body) in items {
    par[#emph(term) #h(0.3em) #body]
  }
})
