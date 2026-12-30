#!/usr/bin/env python3
"""Time what a person feels in a terminal multiplexer: start, attach, switching
workspace, typing, scrolling and a flood of output, with many panes open.

Every tool runs with its own temporary home, config and socket, so a running one
is never touched. A real client is driven through a pseudo-terminal: a key goes
in, and the clock stops when the bytes that show its effect come out. The
terminal that would draw those bytes is not part of the numbers.

    python3 experiments/ui_latency_bench.py --klark target/release/klark \\
        --klark-before /path/to/older/klark --tmux tmux --herdr herdr --panes 20
"""

import argparse
import fcntl
import json
import os
import pty
import re
import select
import shutil
import signal
import statistics
import struct
import subprocess
import tempfile
import termios
import time

ROWS, COLS = 50, 160
MARKS = "@%~^&+"
REPLIES = [
    (b"\x1b[c", b"\x1b[?62;22c"),
    (b"\x1b[6n", b"\x1b[1;1R"),
    (b"\x1b[?u", b"\x1b[?0u"),
]


class Client:
    """A client on a pseudo-terminal."""

    def __init__(self, argv, env):
        self.started = time.monotonic()
        self.pid, self.fd = pty.fork()
        if self.pid == 0:
            fcntl.ioctl(0, termios.TIOCSWINSZ, struct.pack("HHHH", ROWS, COLS, 0, 0))
            os.chdir("/tmp")
            os.execvpe(argv[0], argv, env)
        self.tail = b""

    def read(self, timeout):
        ready, _, _ = select.select([self.fd], [], [], max(0, timeout))
        if not ready:
            return b""
        try:
            data = os.read(self.fd, 1 << 16)
        except OSError:
            return b""
        for query, reply in REPLIES:
            if query in data:
                os.write(self.fd, reply)
        return data

    def quiet(self, gap=0.15, limit=5):
        """Reads until nothing came for `gap`; the time of the last bytes."""
        end, last = time.monotonic() + limit, time.monotonic()
        while time.monotonic() < end and time.monotonic() - last < gap:
            if self.read(0.01):
                last = time.monotonic()
        return last

    def until(self, wanted, limit=20):
        """Seconds until `wanted` shows; `None` when it does not."""
        start, seen = time.monotonic(), b""
        while time.monotonic() - start < limit:
            seen = seen[-(1 << 17) :] + self.read(0.05)
            if wanted(seen):
                return time.monotonic() - start
        return None

    def send(self, data):
        os.write(self.fd, data)

    def close(self):
        try:
            os.kill(self.pid, signal.SIGKILL)
        except ProcessLookupError:
            pass
        os.close(self.fd)
        for _ in range(100):
            try:
                if os.waitpid(self.pid, os.WNOHANG)[0]:
                    return
            except ChildProcessError:
                return
            time.sleep(0.02)


class Tool:
    def __init__(self, name, binary, root):
        self.name, self.binary = name, os.path.abspath(shutil.which(binary) or binary)
        self.root = os.path.join(root, name)
        for folder in ("home", "config", "state"):
            os.makedirs(os.path.join(self.root, folder))
        self.env = {
            "PATH": os.environ["PATH"],
            "HOME": self.root + "/home",
            "XDG_CONFIG_HOME": self.root + "/config",
            "XDG_STATE_HOME": self.root + "/state",
            "SHELL": "/bin/sh",
            "TERM": "xterm-256color",
            "COLORTERM": "truecolor",
            "LANG": "en_US.UTF-8",
            "KLARK_NO_SKILL_INSTALL": "1",
        }

    def run(self, *args):
        return subprocess.run(
            [self.binary, *self.prefix, *args], env=self.env, capture_output=True, text=True
        )


class Klark(Tool):
    """klark, and herdr, which has the same commands."""

    prefix = ()
    next_key = b"\x02u"

    def __init__(self, name, binary, root):
        super().__init__(name, binary, root)
        app = "herdr" if name == "herdr" else "klark"
        folder = f"{self.root}/config/{app}"
        os.makedirs(folder)
        self.socket = f"{folder}/{app}.sock"
        with open(folder + "/config.toml", "w") as config:
            config.write('onboarding = false\n[update]\nversion_check = false\nmanifest_check = false\n')
            config.write('[keys]\nnext_workspace = "prefix+u"\n')

    def client(self):
        return Client([self.binary], self.env)

    def serve(self):
        self.log = open(self.root + "/server.log", "w")
        self.server = subprocess.Popen(
            [self.binary, "server"], env=self.env, stdout=self.log, stderr=self.log,
            stdin=subprocess.DEVNULL, start_new_session=True,
        )
        while self.run("pane", "list").returncode:
            time.sleep(0.05)
        assert os.path.exists(self.socket), "the socket is not private"
        return self.server.pid

    def open(self, label, command):
        made = json.loads(
            self.run("workspace", "create", "--cwd", "/tmp", "--label", label, "--no-focus").stdout
        )["result"]
        if command:
            time.sleep(0.2)
            self.run("pane", "run", made["root_pane"]["pane_id"], command)
        return made["workspace"]["workspace_id"]

    def focus(self, opened):
        self.run("workspace", "focus", opened)

    def stop(self):
        self.run("server", "stop")
        time.sleep(0.5)


class Tmux(Tool):
    next_key = b"\x02n"

    @property
    def prefix(self):
        return ("-S", self.root + "/tmux.sock", "-f", self.root + "/tmux.conf")

    def __init__(self, name, binary, root):
        super().__init__(name, binary, root)
        with open(self.root + "/tmux.conf", "w") as config:
            config.write("set -g mouse on\nset -g history-limit 20000\nset -g default-shell /bin/sh\n")
        self.made = 0

    def client(self):
        return Client([self.binary, *self.prefix, "new-session", "-A", "-s", "b"], self.env)

    def serve(self):
        self.made = 0
        return None

    def open(self, label, command):
        first = ("new-session", "-d", "-s", "b", "-x", str(COLS), "-y", str(ROWS))
        args = first if not self.made else ("new-window", "-d", "-t", "b:")
        window = self.run(*args, "-n", label, "-P", "-F", "#{window_id}").stdout.strip()
        self.made += 1
        if command:
            self.run("send-keys", "-t", window, command, "Enter")
        return window

    def focus(self, opened):
        self.run("select-window", "-t", opened)

    def stop(self):
        self.run("kill-server")
        time.sleep(0.3)


def cpu_seconds(pid):
    text = subprocess.run(["ps", "-o", "time=", "-p", str(pid)], capture_output=True, text=True).stdout
    total = 0.0
    for part in text.strip().split(":"):
        total = total * 60 + float(part or 0)
    return total


def screen_of(letter):
    run = re.compile(re.escape(letter.encode()) + b"{20}")
    return lambda seen: run.search(seen) is not None


def millis(values):
    good = sorted(value * 1000 for value in values if value is not None)
    if not good:
        return {"missing": len(values)}
    out = {
        "median": round(statistics.median(good), 1),
        "p95": round(good[min(len(good) - 1, int(len(good) * 0.95))], 1),
        "max": round(good[-1], 1),
        "n": len(good),
    }
    if len(good) < len(values):
        out["missing"] = len(values) - len(good)
    return out


def measure(tool, panes, busy, runs):
    result = {}
    if not busy:
        starts = []
        for _ in range(runs):
            client = tool.client()
            starts.append(client.until(lambda seen: b"$ " in seen, limit=10))
            client.close()
            tool.stop()
        result["cold start"] = millis(starts)

    server = tool.serve()
    letters = [chr(65 + index) for index in range(panes)]
    fill = (
        "stty -echoctl; awk 'BEGIN{s=\"%s\"; while(length(s)<60) s=s s;"
        " for(i=1;i<=5000;i++) print s, i}'; exec cat"
    )
    opened = [tool.open(f"w{index}", fill % letter) for index, letter in enumerate(letters)]
    shell = tool.open("shell", None)
    for index in range(busy):
        tool.open(f"n{index}", "while :; do echo $RANDOM $RANDOM $RANDOM; sleep 0.05; done")
    time.sleep(3)
    server = server or int(tool.run("display-message", "-p", "#{pid}").stdout)
    tool.focus(opened[0])

    attach = []
    for _ in range(runs):
        client = tool.client()
        attach.append(client.until(screen_of(letters[0])))
        client.quiet(limit=1)
        client.close()
        time.sleep(0.2)
    result["attach"] = millis(attach)

    client = tool.client()
    client.until(screen_of(letters[0]))
    client.quiet(limit=2)

    before, start = cpu_seconds(server), time.monotonic()
    while time.monotonic() - start < 5:
        client.read(0.05)
    result["server cpu %"] = round(100 * (cpu_seconds(server) - before) / 5, 1)

    typed = []
    for index in range(60):
        mark = MARKS[index % len(MARKS)].encode()
        client.send(mark)
        typed.append(client.until(lambda seen: mark in seen, limit=2))
        client.quiet(gap=0.03, limit=0.1)
    result["typing"] = millis(typed)

    switched = []
    for index in range(1, min(panes, 3 * runs)):
        client.send(tool.next_key)
        switched.append(client.until(screen_of(letters[index]), limit=3))
        client.quiet(gap=0.05, limit=0.3)
    result["switch workspace"] = millis(switched)

    wheel, scrolled = b"\x1b[<64;100;25M", []
    client.send(wheel)
    client.quiet(limit=1)
    # Moved rows change their line numbers; what is left without the escapes.
    escapes = re.compile(rb"\x1b\][^\x07\x1b]*(\x07|\x1b\\)|\x1b\[[0-9;:?<>=]*[a-zA-Z]|\x1b\(B")
    row = re.compile(rb"\d")
    for _ in range(40):
        client.send(wheel)
        scrolled.append(client.until(lambda seen: row.search(escapes.sub(b"", seen)), limit=1))
        client.quiet(gap=0.03, limit=0.1)
    result["scroll, one notch"] = millis(scrolled)
    bursts = []
    for _ in range(runs):
        start = time.monotonic()
        client.send(wheel * 50)
        bursts.append(client.quiet(gap=0.2, limit=3) - start)
    if not busy:
        result["scroll, 50 notches"] = millis(bursts)

    tool.focus(shell)
    client.quiet(limit=1)
    floods = []
    for index in range(runs):
        # Another letter each time: the last one may still be on screen.
        end = "QRSTUVWXYZ"[index % 10]
        columns = " ".join(str(column) for column in range(22))
        client.send(f"clear; seq 1 300000; printf '{end}%.0s' {columns}; echo\r".encode())
        floods.append(client.until(screen_of(end), limit=30))
        client.quiet(limit=1)
    result["300,000 lines"] = millis(floods)
    client.close()
    tool.stop()
    return result


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--klark")
    ap.add_argument("--klark-before")
    ap.add_argument("--tmux")
    ap.add_argument("--herdr")
    ap.add_argument("--panes", type=int, default=20)
    ap.add_argument("--busy", default="0,20", help="panes printing 20 lines a second, per round")
    ap.add_argument("--runs", type=int, default=5)
    ap.add_argument("--json")
    args = ap.parse_args()
    found = {}
    for busy in map(int, args.busy.split(",")):
        for name, binary, kind in (
            ("klark-before", args.klark_before, Klark),
            ("klark", args.klark, Klark),
            ("herdr", args.herdr, Klark),
            ("tmux", args.tmux, Tmux),
        ):
            if not binary:
                continue
            root = os.path.realpath(tempfile.mkdtemp(prefix="kb-", dir="/tmp"))
            tool = kind(name, binary, root)
            try:
                found[f"{name}, {busy} busy"] = measure(tool, args.panes, busy, args.runs)
            finally:
                tool.stop()
                shutil.rmtree(root, ignore_errors=True)
            print(f"{name}, {args.panes} panes + {busy} busy")
            for what, value in found[f"{name}, {busy} busy"].items():
                print(f"  {what:20} {value}", flush=True)
    if args.json:
        with open(args.json, "w") as out:
            json.dump(found, out, indent=1)


if __name__ == "__main__":
    main()
