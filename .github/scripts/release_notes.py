"""Verify a release candidate and extract notes from CHANGELOG.md."""
import re
import subprocess
import sys
import tomllib
from pathlib import Path


def notes(tag, version, changelog):
    if not re.fullmatch(r"v\d+\.\d+\.\d+", tag) or tag[1:] != version:
        raise ValueError("Tag must match the package version")
    sections = list(re.finditer(r"^## \[([^\]]+)\].*$", changelog, re.MULTILINE))
    matches = [index for index, item in enumerate(sections) if item[1] == version]
    if len(matches) != 1:
        raise ValueError("Expected one matching changelog section")
    index = matches[0]
    end = sections[index + 1].start() if index + 1 < len(sections) else len(changelog)
    result = changelog[sections[index].end():end].strip()
    if not result:
        raise ValueError("Release notes are empty")
    return result + "\n"


def main(tag):
    manifest = tomllib.loads(Path("Cargo.toml").read_text(encoding="utf-8"))
    notes_text = notes(tag, manifest["package"]["version"], Path("CHANGELOG.md").read_text(encoding="utf-8"))
    Path("RELEASE_NOTES.txt").write_text(notes_text, encoding="utf-8")
    assets = [
        "posh-tui-x86_64-linux",
        "posh-tui-aarch64-linux",
        "posh-tui-x86_64-macos",
        "posh-tui-aarch64-macos",
        "posh-tui-x86_64-windows.exe",
    ]
    for asset in assets:
        if not Path(asset).is_file() or not Path(asset).stat().st_size:
            raise ValueError(f"Asset missing or empty: {asset}")
    checksums = subprocess.check_output(["sha256sum", *assets])
    Path("checksums.txt").write_bytes(checksums)
    subprocess.run(["sha256sum", "--check", "checksums.txt"], check=True)


if __name__ == "__main__":
    main(sys.argv[1])
