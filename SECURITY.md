# Security

## What prayers is exposed to

prayers carries its texts, fonts and art compiled into the binary (`assets/`). It doesn't open network connections or read data files at run time. Its inputs are the command line, a few environment variables that describe the terminal (`PRAYERS_GRAPHICS`, `COLORTERM`, `NO_COLOR`, `FORCE_COLOR`, `TERM` and the like), and, in the interactive reader, the keyboard and the terminal's replies to its queries (cell size, graphics support), read through `/dev/tty`. A reply that makes it crash, hang, allocate without bound or write outside the terminal is a valid report.

It writes to the terminal: Kitty graphics escape sequences carrying the typeset page as PNG data, or plain text. The one file write is `--png <dir>`, which saves the typeset screens as PNG files in the directory given. Text is never passed through from outside the binary, so a page cannot carry terminal escape sequences of its own.

## Reporting

Report a vulnerability privately through GitHub's private vulnerability reporting on this repository (Security tab, "Report a vulnerability"), or by email to steam-gab-shape@duck.com (the same address as the security contact on https://thebenmeadows.com).

Reports are acknowledged within seven days. A fix is published as a release with the report credited unless the reporter asks otherwise.
