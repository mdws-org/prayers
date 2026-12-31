#!/usr/bin/env python3
"""Drive the interactive reader through a pseudo-terminal.

Usage: pty_check.py <prayers-binary> <out-dir> [graphics|text]

Plays a terminal: answers the startup queries the way Ghostty does (Kitty
graphics OK, a dark background, pixel size from the window size), sends a
few keys, and writes every image the program draws (Kitty graphics
protocol) to <out-dir>/frame-NN.png. In text mode it writes the screen
text instead. Exit 1 if the program does not draw, does not answer keys or
does not exit on `q`.
"""

import base64
import fcntl
import os
import pty
import re
import select
import struct
import sys
import termios
import time

COLS, ROWS, XPIX, YPIX = 100, 30, 1600, 960


def main():
    binary, out = sys.argv[1], sys.argv[2]
    mode = sys.argv[3] if len(sys.argv) > 3 else "graphics"
    os.makedirs(out, exist_ok=True)
    pid, fd = pty.fork()
    if pid == 0:
        env = dict(os.environ, TERM="xterm-256color", COLORTERM="truecolor")
        if mode == "text":
            env["PRAYERS_GRAPHICS"] = "none"
        fcntl.ioctl(0, termios.TIOCSWINSZ, struct.pack("HHHH", ROWS, COLS, XPIX, YPIX))
        os.execve(binary, [binary], env)
    fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", ROWS, COLS, XPIX, YPIX))

    buf = bytearray()
    raw = bytearray()
    frames = []
    pending = bytearray()
    answered = False

    def pump(seconds):
        nonlocal answered, pending
        end = time.time() + seconds
        while time.time() < end:
            r, _, _ = select.select([fd], [], [], 0.05)
            if not r:
                continue
            try:
                data = os.read(fd, 65536)
            except OSError:
                return False
            if not data:
                return False
            buf.extend(data)
            raw.extend(data)
            if not answered and b"\x1b[c" in buf:
                os.write(fd, b"\x1b]11;rgb:0f0f/0e0e/0c0c\x1b\\\x1b_Gi=31;OK\x1b\\"
                         + f"\x1b[4;{YPIX};{XPIX}t\x1b[6;{YPIX // ROWS};{XPIX // COLS}t".encode() + b"\x1b[?62;22c")
                answered = True
            # Assemble Kitty graphics transmissions.
            while True:
                m = re.search(rb"\x1b_G([^;\x1b]*);?([^\x1b]*)\x1b\\", buf)
                if not m:
                    break
                ctrl, payload = m.group(1).decode(), m.group(2)
                del buf[: m.end()]
                keys = dict(kv.split("=", 1) for kv in ctrl.split(",") if "=" in kv)
                if keys.get("a") == "d" or keys.get("a") == "q":
                    continue
                pending.extend(payload)
                if keys.get("m", "0") == "0":
                    frames.append(bytes(pending))
                    pending = bytearray()
        return True

    def wait_frames(n, seconds=30):
        end = time.time() + seconds
        while len(frames) < n and time.time() < end:
            if not pump(0.2):
                break
        return len(frames) >= n

    steps = []
    if mode == "graphics":
        ok = wait_frames(1)
        steps.append(("contents drawn", ok))
        for key, label in [(b"j", "selection moved"), (b"\r", "morning rule opened"), (b" ", "next screen"),
                           (b"t", "theme toggled"), (b"\x7f", "back to contents")]:
            n = len(frames)
            os.write(fd, key)
            steps.append((label, wait_frames(n + 1)))
    else:
        pump(3)
        steps.append(("text drawn", b"Orthodox Prayers" in buf or b"O r t h o d o x" in buf or len(buf) > 500))
        open(os.path.join(out, "screen-1.txt"), "wb").write(bytes(buf))
        buf.clear()
        os.write(fd, b"\r")
        pump(2)
        open(os.path.join(out, "screen-2.txt"), "wb").write(bytes(buf))
        steps.append(("page opened", len(buf) > 500))
    os.write(fd, b"q")
    exited = False
    end = time.time() + 5
    while time.time() < end:
        done, status = os.waitpid(pid, os.WNOHANG)
        if done:
            exited = os.WIFEXITED(status) and os.WEXITSTATUS(status) == 0
            break
        pump(0.1)
    steps.append(("quit with q, exit 0", exited))
    for i, f in enumerate(frames):
        open(os.path.join(out, f"frame-{i + 1:02}.png"), "wb").write(base64.b64decode(f))
    open(os.path.join(out, "raw.bin"), "wb").write(bytes(raw))
    for label, ok in steps:
        print(("ok   " if ok else "FAIL ") + label)
    print(f"{len(frames)} frames")
    sys.exit(0 if all(ok for _, ok in steps) else 1)


if __name__ == "__main__":
    main()
