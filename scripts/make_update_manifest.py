#!/usr/bin/env python3
"""Write latest.json, the update manifest `klark update` reads from the latest GitHub release.

Run by the release job in .github/workflows/klark.yml once every klark-<os>-<arch> binary and
its .sha256 file sit in one directory. The shape is what src/update.rs (UpdateManifest) parses:
version, notes, protocol, endpoint_generation and an assets map keyed "<os>-<arch>" with the
download url and sha256 of each release asset (plain executables; a zip for Windows).
"""
import argparse
import json
import re
import sys
from pathlib import Path

# manifest key -> release asset name. Windows ships a zip (klark.exe plus the pinned ConPTY),
# which the Windows installer unpacks; the others are plain executables.
TARGETS = {
    "linux-x86_64": "klark-linux-x86_64",
    "linux-aarch64": "klark-linux-aarch64",
    "macos-aarch64": "klark-macos-aarch64",
    "macos-x86_64": "klark-macos-x86_64",
    "windows-x86_64": "klark-windows-x86_64.zip",
}


def read_const(path: Path, name: str) -> int:
    match = re.search(rf"pub const {name}: u32 = (\d+);", path.read_text())
    if not match:
        sys.exit(f"{name} not found in {path}")
    return int(match.group(1))


def changelog_notes(changelog: Path, version: str) -> str:
    if not changelog.is_file():
        return ""
    lines = changelog.read_text().splitlines()
    out, inside = [], False
    for line in lines:
        if line.startswith("## "):
            if inside:
                break
            inside = line[3:].strip().lstrip("v").split()[0:1] == [version]
            continue
        if inside:
            out.append(line)
    return "\n".join(out).strip()


def build(args) -> dict:
    version = args.tag.removeprefix("v")
    dist = Path(args.dist)
    assets = {}
    for target, name in TARGETS.items():
        binary = dist / name
        checksum = dist / f"{name}.sha256"
        if not binary.is_file() or not checksum.is_file():
            sys.exit(f"missing {name} or {name}.sha256 in {dist}")
        digest = checksum.read_text().split()[0].lower()
        if not re.fullmatch(r"[0-9a-f]{64}", digest):
            sys.exit(f"{checksum} does not hold a sha256")
        assets[target] = {
            "url": f"https://github.com/{args.repo}/releases/download/{args.tag}/{name}",
            "sha256": digest,
        }
    notes = changelog_notes(Path(args.changelog), version) or f"klark {version}"
    return {
        "version": version,
        "notes": notes,
        "protocol": read_const(Path(args.protocol_src), "PROTOCOL_VERSION"),
        "endpoint_generation": read_const(Path(args.endpoint_src), "ENDPOINT_PROTOCOL_GENERATION"),
        "assets": assets,
    }


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--tag", required=True, help="release tag, e.g. v0.13.0")
    parser.add_argument("--repo", default="muthuishere/klark")
    parser.add_argument("--dist", required=True, help="directory holding klark-<os>-<arch>[.sha256]")
    parser.add_argument("--changelog", default="CHANGELOG.md")
    parser.add_argument("--protocol-src", default="src/protocol/wire.rs")
    parser.add_argument("--endpoint-src", default="src/protocol/endpoint.rs")
    parser.add_argument("--out", required=True)
    args = parser.parse_args()
    Path(args.out).write_text(json.dumps(build(args), indent=2) + "\n")


if __name__ == "__main__":
    main()
