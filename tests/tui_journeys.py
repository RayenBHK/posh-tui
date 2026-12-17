"""Linux pseudo-terminal regression checks, using only disposable files."""
import fcntl
import json
import os
import pty
import re
import unicodedata
import select
import shutil
import struct
import subprocess
import sys
import tempfile
import termios
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

BINARY = str(Path(sys.argv[1]).resolve())
THEME = json.dumps({"version": 3, "blocks": [], "preserve": "legacy"}).encode()
CATALOGUE = json.dumps([{"name": name + ".omp.json"} for name in ("alpha", "beta")]).encode()


class Fixture:
    def __init__(self, root):
        self.root = root
        self.rc = root / ".bashrc"
        self.rc.write_bytes(b"# original\n")
        self.cache = root / "cache" / "posh-tui"
        self.data = root / "data" / "posh-tui"
        self.config = root / "config" / "posh-tui"
        self.bin = root / "bin"
        self.bin.mkdir()
        renderer = self.bin / "oh-my-posh"
        renderer.write_text(
            '#!/bin/sh\n'
            'case "$1" in\n'
            'print) test -s "$4" || exit 2; printf "FIXTURE PROMPT\\n";;\n'
            'init) test -s "$4" || exit 2; printf "export POSH_TEST=active\\n";;\n'
            'esac\n'
        )
        renderer.chmod(0o700)
        self.fail_catalogue = False
        self.fail_theme = False
        self.delay = False
        self.waiting = threading.Event()
        self.release = threading.Event()
        harness = self

        class Handler(BaseHTTPRequestHandler):
            def log_message(self, *_):
                pass

            def do_GET(self):
                if self.path.startswith("/repos/"):
                    self.respond(403 if harness.fail_catalogue else 200, CATALOGUE)
                else:
                    if harness.delay:
                        harness.waiting.set()
                        harness.release.wait(8)
                    self.respond(404 if harness.fail_theme else 200, THEME)

            def respond(self, status, body):
                self.send_response(status)
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                try:
                    self.wfile.write(body)
                except BrokenPipeError:
                    pass

        self.server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.api = f"http://127.0.0.1:{self.server.server_port}"
        self.thread = threading.Thread(target=self.server.serve_forever, daemon=True)
        self.thread.start()

    def close(self):
        self.release.set()
        self.server.shutdown()
        self.server.server_close()

    def populate(self):
        themes = [{"name": n, "filename": n + ".omp.json", "raw_url": "http://invalid.invalid/old"} for n in ("alpha", "beta")]
        self.cache.mkdir(parents=True, exist_ok=True)
        (self.cache / "themes_cache.json").write_text(json.dumps(themes))

    def start(self, *args, width=80, height=24, **env):
        return TerminalFixture(self, args, width, height, env)


class TerminalFixture:
    def __init__(self, fixture, args, width, height, env):
        self.master, self.slave = pty.openpty()
        self.resize(width, height)
        self.before = termios.tcgetattr(self.slave)
        self.proc = subprocess.Popen(
            [BINARY, *args], stdin=self.slave, stdout=self.slave, stderr=self.slave,
            env=dict(os.environ, HOME=str(fixture.root), SHELL="/bin/bash", TERM="xterm-256color",
                     XDG_CACHE_HOME=str(fixture.cache.parent), XDG_DATA_HOME=str(fixture.data.parent),
                     XDG_CONFIG_HOME=str(fixture.config.parent), GITHUB_API_URL=fixture.api,
                     POSH_TUI_THEME_BASE=fixture.api, PATH=f"{fixture.bin}:{os.environ['PATH']}", **env),
        )
        self.output = bytearray()

    def screen(self):
        # Ratatui emits absolute cursor moves and printable cells. Reassemble
        # those cells because an incremental update can paint part of a label.
        grid = [[" "] * self.width for _ in range(self.height)]
        x = y = 0
        characters = bytes(self.output).decode("utf-8", errors="ignore")
        for token in re.findall(r"\x1b\[[0-9;?]*[A-Za-z]|[^\x1b]", characters):
            if token.startswith("\x1b["):
                if token.endswith("H"):
                    args = token[2:-1].split(";")
                    y = int(args[0] or "1") - 1
                    x = int(args[1] or "1") - 1 if len(args) > 1 else 0
                elif token == "\x1b[2J":
                    grid = [[" "] * self.width for _ in range(self.height)]
                continue
            if token == "\r":
                x = 0
            elif token == "\n":
                y += 1
            elif token.isprintable():
                if 0 <= y < self.height and 0 <= x < self.width:
                    grid[y][x] = token
                x += 2 if unicodedata.east_asian_width(token) in ("W", "F") else 1
        return "\n".join("".join(row) for row in grid)

    def __enter__(self):
        return self

    def __exit__(self, *_):
        if self.proc.poll() is None:
            self.proc.kill()
            self.proc.wait()
        os.close(self.master)
        os.close(self.slave)

    def resize(self, width, height):
        self.width, self.height = width, height
        fcntl.ioctl(self.slave, termios.TIOCSWINSZ, struct.pack("HHHH", height, width, 0, 0))

    def send(self, keys):
        os.write(self.master, keys)

    def expect(self, text, timeout=5):
        until = time.monotonic() + timeout
        while time.monotonic() < until:
            if select.select([self.master], [], [], 0.05)[0]:
                self.output += os.read(self.master, 65536)
            screen = self.screen()
            if text in screen:
                return
            if self.proc.poll() is not None:
                break
        raise AssertionError((text, self.screen()))

    def quit(self, key=b"q"):
        self.send(key)
        assert self.proc.wait(timeout=3) == 0
        assert termios.tcgetattr(self.slave) == self.before


def apply_and_undo(f):
    old = f.rc.read_bytes()
    with f.start() as ui:
        ui.expect("alpha")
        # Apply the first selection without first pressing Space.
        ui.send(b"\r")
        ui.expect("Enter: confirm")
        ui.send(b"\x1b[<65;2;5M")
        ui.send(b"\r")
        ui.expect("Apply alpha completed.")
        assert b"# posh-tui:start" in f.rc.read_bytes()
        snapshots = list(f.data.glob("applied/*.omp.json"))
        assert len(snapshots) == 1 and snapshots[0].read_bytes() == THEME
        assert str(snapshots[0]).encode() in f.rc.read_bytes()
        ui.send(b"\x1b")
        ui.expect("?: help")
        ui.quit()
    # The installed configuration works after clearing download storage.
    if f.cache.exists():
        shutil.rmtree(f.cache)
    subprocess.run(
        ["bash", "--noprofile", "--norc", "-c", 'source "$1"; test "$POSH_TEST" = active', "fixture", str(f.rc)],
        env={"PATH": os.environ["PATH"], "HOME": str(f.root)}, check=True,
    )
    before_dry_run = {p.relative_to(f.root): p.read_bytes() for p in f.root.rglob("*") if p.is_file()}
    for command in (b"u", b"U", b"\x15"):
        with f.start("--dry-run") as ui:
            ui.expect("?: help")
            ui.send(command)
            ui.expect("Enter: close dry run")
            ui.send(b"\r")
            ui.expect("Dry run complete")
            ui.send(b"\x1b")
            ui.expect("?: help")
            ui.quit()
    assert {p.relative_to(f.root): p.read_bytes() for p in f.root.rglob("*") if p.is_file()} == before_dry_run
    with f.start() as ui:
        ui.expect("alpha")
        ui.send(b"u")
        ui.expect("Enter: confirm")
        ui.send(b"\r")
        ui.expect("Undo completed.")
        assert f.rc.read_bytes() == old
        ui.send(b"\x1b")
        ui.expect("?: help")
        ui.quit()


def stale_review_and_dry_run(f):
    f.populate()
    with f.start() as ui:
        ui.expect("alpha")
        ui.send(b"\r")
        ui.expect("Enter: confirm")
        f.rc.write_bytes(b"# external edit\n")
        ui.send(b"\r")
        ui.expect("Shell file changed.")
        assert f.rc.read_bytes() == b"# external edit\n"
        assert not f.data.exists()
        ui.send(b"\x1b")
        ui.expect("?: help")
        ui.quit()
    f.fail_catalogue = True
    before = {p.relative_to(f.root): p.read_bytes() for p in f.root.rglob("*") if p.is_file()}
    with f.start("--dry-run", width=60, height=16) as ui:
        ui.expect("alpha")
        ui.send(b"\r")
        ui.expect("Enter: close dry run")
        ui.send(b"\r")
        ui.expect("Dry run complete")
        ui.send(b"\x1b")
        ui.expect("Catalogue unavailable")
        ui.quit()
    assert {p.relative_to(f.root): p.read_bytes() for p in f.root.rglob("*") if p.is_file()} == before


def quit_during_download(f):
    f.populate()
    f.delay = True
    with f.start("--dry-run") as ui:
        ui.expect("alpha")
        ui.send(b" ")
        assert f.waiting.wait(4), "Theme request did not start"
        ui.send(b"Fp")
        ui.resize(120, 30)
        ui.quit(b"\x03")
        assert not f.release.is_set()


def editor_and_help(f):
    f.populate()
    program = f.bin / "fixture editor"
    program.write_text('#!/bin/sh\nprintf \'{"blocks":[],"changed":true}\\n\' > "$2"\n')
    program.chmod(0o700)
    with f.start(width=80, height=24, VISUAL=f"'{program}' --wait") as ui:
        ui.expect("alpha")
        ui.send(b"?")
        ui.expect("Esc: close")
        ui.send(b"\x1b")
        ui.expect("?: help")
        ui.send(b"e")
        deadline = time.monotonic() + 5
        custom = f.data / "custom" / "alpha.omp.json"
        while not custom.exists() and time.monotonic() < deadline:
            time.sleep(0.025)
        assert json.loads(custom.read_bytes())["changed"] is True
        assert f.rc.read_bytes() == b"# original\n"
        ui.quit()


def compact_preview_and_review(f):
    original = f.rc.read_bytes()
    with f.start("--dry-run", width=60, height=16) as ui:
        ui.expect("Tab: preview")
        ui.expect("alpha")
        ui.send(b"j\t")
        ui.expect("preview: beta")
        ui.expect("FIXTURE PROMPT")
        ui.send(b"p")
        ui.expect("Ctrl+A: apply")
        ui.send(b"\x1b")
        ui.expect("Tab: list")
        ui.send(b"\r")
        ui.expect("Enter: close dry run")
        ui.resize(18, 6)
        ui.expect("Resize or Esc")
        ui.resize(80, 24)
        ui.expect("Enter: close dry run")
        ui.send(b"\r")
        ui.expect("Dry run complete.")
        ui.send(b"\x1b")
        ui.expect("> beta")
        ui.quit()
    assert f.rc.read_bytes() == original


def failed_refresh_and_legacy_preferences(f):
    f.populate()
    f.fail_catalogue = True
    f.config.mkdir(parents=True)
    invalid = f.config / "config.toml"
    invalid.write_text("zoom_factor = broken")
    themes = f.cache / "themes"
    themes.mkdir()
    legacy = themes / "alpha.omp.json"
    legacy.write_bytes(THEME)
    with f.start() as ui:
        ui.expect("Preferences are in read-only recovery mode")
        ui.send(b"\x1b")
        ui.expect("Catalogue unavailable")
        ui.expect("alpha")
        f.fail_catalogue = False
        ui.send(b"r")
        deadline = time.monotonic() + 4
        while time.monotonic() < deadline:
            index = json.loads((f.cache / "themes_cache.json").read_text())
            if not any("raw_url" in row for row in index):
                break
            time.sleep(0.025)
        else:
            raise AssertionError("Refresh did not replace the cached index")
        ui.expect("?: help")
        ui.quit()
    assert invalid.read_text() == "zoom_factor = broken"
    assert legacy.read_bytes() == THEME


def stale_theme_and_hard_revert(f):
    f.populate()
    directory = f.cache / "themes"
    directory.mkdir()
    source = directory / "alpha.omp.json"
    source.write_bytes(THEME)
    with f.start() as ui:
        ui.expect("alpha")
        ui.send(b"\r")
        ui.expect("Enter: confirm")
        source.write_bytes(THEME + b" ")
        ui.send(b"\r")
        ui.expect("Theme source changed")
        assert f.rc.read_bytes() == b"# original\n"
        ui.send(b"\x1b")
        ui.expect("?: help")
        original = b"# original\n# posh-tui:start\n# managed extra\n# posh-tui:end\n# oh-my-posh\nexport KEEP=yes\n"
        f.rc.write_bytes(original)
        ui.send(b"\x15")
        ui.expect("Hard revert")
        ui.expect("# managed extra")
        ui.expect("Enter: confirm")
        ui.send(b"\r")
        ui.expect("Hard revert completed.")
        assert f.rc.read_bytes() == b"# original\nexport KEEP=yes\n"
        ui.send(b"\x1b")
        ui.expect("?: help")
        ui.quit()


def superseded_renderer_exits(f):
    f.populate()
    renderer = f.bin / "oh-my-posh"
    pid_path = f.root / "renderer.pid"
    renderer.write_text(
        '#!/bin/sh\n'
        'case "$4" in\n'
        f'  */alpha.omp.json) printf "%s\\n" "$$" > "{pid_path}"; exec sleep 30;;\n'
        '  */beta.omp.json) printf "BETA PROMPT\\n";;\n'
        'esac\n'
    )
    with f.start() as ui:
        ui.expect("alpha")
        until = time.monotonic() + 5
        while not pid_path.exists() and time.monotonic() < until:
            time.sleep(0.025)
        assert pid_path.exists(), "Alpha renderer did not start"
        process = int(pid_path.read_text())
        ui.send(b"j")
        ui.expect("BETA PROMPT")
        ui.send(b"p")
        ui.expect("Ctrl+A")
        ui.resize(120, 30)
        ui.resize(80, 24)
        ui.send(b"\x1b")
        ui.expect("?: help")
        ui.quit()
        try:
            os.kill(process, 0)
        except ProcessLookupError:
            pass
        else:
            raise AssertionError("Superseded renderer is still alive")


def terminal_setup_failure(f):
    # Let entering raw mode succeed, then fail the very first write.
    f.populate()
    master, slave = pty.openpty()
    try:
        initial = termios.tcgetattr(slave)
        with open("/dev/full", "wb", buffering=0) as unavailable:
            err = subprocess.run([BINARY, "--dry-run"], stdin=slave, stdout=unavailable,
                                 stderr=subprocess.PIPE, timeout=4,
                                 env=dict(os.environ, HOME=str(f.root), TERM="xterm-256color",
                                          XDG_CACHE_HOME=str(f.cache.parent),
                                          XDG_CONFIG_HOME=str(f.config.parent),
                                          XDG_DATA_HOME=str(f.data.parent)))
        assert err.returncode != 0
        assert termios.tcgetattr(slave) == initial
    finally:
        os.close(master)
        os.close(slave)


def terminal_draw_failure(f):
    f.populate()
    input_master, input_slave = pty.openpty()
    output_master, output_slave = pty.openpty()
    fcntl.ioctl(output_slave, termios.TIOCSWINSZ, struct.pack("HHHH", 24, 80, 0, 0))
    initial = termios.tcgetattr(input_slave)
    proc = subprocess.Popen(
        [BINARY, "--dry-run"], stdin=input_slave, stdout=output_slave, stderr=subprocess.PIPE,
        env=dict(os.environ, HOME=str(f.root), TERM="xterm-256color",
                 XDG_CACHE_HOME=str(f.cache.parent), XDG_CONFIG_HOME=str(f.config.parent),
                 XDG_DATA_HOME=str(f.data.parent), GITHUB_API_URL=f.api),
    )
    try:
        out = bytearray()
        deadline = time.monotonic() + 4
        while b"alpha" not in out and time.monotonic() < deadline:
            if select.select([output_master], [], [], 0.1)[0]:
                out += os.read(output_master, 65536)
        assert b"alpha" in out and termios.tcgetattr(input_slave) != initial
        os.close(output_master)
        output_master = None
        assert proc.wait(timeout=4) != 0
        assert termios.tcgetattr(input_slave) == initial
    finally:
        if proc.poll() is None:
            proc.kill()
            proc.wait()
        if output_master is not None:
            os.close(output_master)
        os.close(output_slave)
        os.close(input_master)
        os.close(input_slave)


if __name__ == "__main__":
    journeys = (
        apply_and_undo,
        stale_review_and_dry_run,
        quit_during_download,
        editor_and_help,
        compact_preview_and_review,
        failed_refresh_and_legacy_preferences,
        stale_theme_and_hard_revert,
        terminal_setup_failure,
        superseded_renderer_exits,
        terminal_draw_failure,
    )
    for journey in journeys:
        with tempfile.TemporaryDirectory(prefix="posh-tui-journey-") as root:
            fixture = Fixture(Path(root))
            try:
                journey(fixture)
                print(journey.__name__, "passed")
            finally:
                fixture.close()
