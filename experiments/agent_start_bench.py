#!/usr/bin/env python3
"""Time `klark worktree create --agent KIND` against a private klark server.

Starts its own headless server from --klark with a private config and state
directory, so it never talks to a running klark. The agents are the real ones
installed on this machine; no prompt is sent, so no model turn is used.

    python3 experiments/agent_start_bench.py --klark target/release/klark \\
        --repo /path/to/repo --agents claude,codex --runs 5
"""

import argparse
import json
import os
import shutil
import statistics
import subprocess
import tempfile
import time


def private_env(root, answer_trust=False):
    drop = ("KLARK_", "CLAUDECODE", "CLAUDE_CODE_", "CLAUDE_PID", "CLAUDE_EFFORT")
    env = {k: v for k, v in os.environ.items() if not k.startswith(drop)}
    env["XDG_CONFIG_HOME"] = os.path.join(root, "config")
    env["XDG_STATE_HOME"] = os.path.join(root, "state")
    # A starting klark installs its bundled skill into the real home folder.
    env["KLARK_NO_SKILL_INSTALL"] = "1"
    # A background update would replace the build being measured.
    folder = os.path.join(root, "config", "klark")
    os.makedirs(folder, exist_ok=True)
    with open(os.path.join(folder, "config.toml"), "w") as config:
        config.write("[update]\nversion_check = false\nmanifest_check = false\n")
        if not answer_trust:
            config.write('[agents]\nauto_trust = "off"\n')
    return env


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--klark", required=True)
    ap.add_argument("--repo", required=True)
    ap.add_argument("--agents", default="claude,codex,agy")
    ap.add_argument("--runs", type=int, default=5)
    ap.add_argument("--answer-trust", action="store_true",
                    help="let klark answer trust prompts; the agent then saves the folder in its own settings")
    ap.add_argument("--json")
    ap.add_argument("--extra", default="", help="extra worktree create arguments")
    args = ap.parse_args()

    klark = os.path.abspath(args.klark)
    # Short path: a unix socket path is limited to about 100 bytes.
    root = tempfile.mkdtemp(prefix="kb-", dir="/tmp")
    env = private_env(root, args.answer_trust)
    config = os.path.join(root, "config", "klark")
    os.makedirs(config, exist_ok=True)
    os.makedirs(os.path.join(root, "state"))

    def run(*cmd):
        start = time.monotonic()
        done = subprocess.run([klark, *cmd], env=env, capture_output=True, text=True)
        return time.monotonic() - start, done

    log = open(os.path.join(root, "server.log"), "w")
    server = subprocess.Popen([klark, "server"], env=env, stdout=log, stderr=log,
                              stdin=subprocess.DEVNULL, start_new_session=True)
    results = {}
    try:
        for _ in range(100):
            if run("pane", "list")[1].returncode == 0:
                break
            time.sleep(0.1)
        else:
            raise SystemExit("server did not start: " + open(log.name).read())
        if not os.path.exists(os.path.join(config, "klark.sock")):
            raise SystemExit("the private server's socket is not in the private folder")

        for kind in [None] + args.agents.split(","):
            rows = []
            for i in range(args.runs):
                tag = f"bench-{kind or 'none'}-{os.getpid()}-{i}"
                path = os.path.join(root, "wt", tag)
                agent = ["--agent", kind] if kind else ["--no-agent"]
                secs, done = run("worktree", "create", "--cwd", args.repo, "--branch", tag,
                                 "--path", path, "--label", tag, "--no-focus", *agent,
                                 *args.extra.split())
                first = done.stdout.strip().splitlines()[:1]
                workspace = None
                if first:
                    workspace = json.loads(first[0]).get("result", {}).get("workspace", {}).get("workspace_id")
                rows.append({"seconds": round(secs, 3), "exit": done.returncode,
                             "note": done.stderr.strip()[:160]})
                if workspace:
                    run("worktree", "remove", "--workspace", workspace, "--force")
                subprocess.run(["git", "-C", args.repo, "branch", "-D", tag], capture_output=True)
            name = kind or "no agent"
            results[name] = rows
            times = [r["seconds"] for r in rows]
            stopped = sum(1 for r in rows if r["note"])
            print(f"{name:9} median {statistics.median(times):.2f}s  min {min(times):.2f}  "
                  f"max {max(times):.2f}  runs {len(times)}  exits {[r['exit'] for r in rows]}  "
                  f"stopped at a prompt {stopped}", flush=True)
            if rows[-1]["note"]:
                print("   ", rows[-1]["note"])
        if args.json:
            with open(args.json, "w") as out:
                json.dump(results, out, indent=2)
    finally:
        run("server", "stop")
        try:
            server.wait(10)
        except subprocess.TimeoutExpired:
            server.kill()  # the server this script started, by its own handle
        shutil.rmtree(root, ignore_errors=True)


if __name__ == "__main__":
    main()
