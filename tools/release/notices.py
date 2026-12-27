"""Licences of the libraries inside the game, for LICENSES.txt.

    python tools/release/notices.py GODOT_NOTICES OUT

GODOT_NOTICES is written by godot_notices.gd. Stops if a library names no licence.
"""

import json
import pathlib
import subprocess
import sys

TARGET = "x86_64-pc-windows-msvc"
FONTS = pathlib.Path(__file__).resolve().parents[2] / "godot/assets/fonts"


def cargo(*args):
    return subprocess.run(
        ["cargo", *args], check=True, capture_output=True, encoding="utf-8"
    ).stdout


def used():
    """Name and version of every library that the game is linked with."""
    tree = cargo("tree", "-p", "game", "--target", TARGET, "-e", "normal", "--prefix", "none")
    return {tuple(line.split()[:2]) for line in tree.splitlines() if line.strip()}


def main(godot, out):
    wanted = used()
    parts = [
        "Lintas Nusa is made with the software below. Pictures, sounds and map data are\n"
        "listed in ASSETS.md.\n",
        pathlib.Path(godot).read_text(encoding="utf-8"),
        "Libraries in Rust. All of them are used as published, with their source at the\n"
        "address given.\n",
    ]
    count = 0
    for package in json.loads(cargo("metadata", "--format-version", "1"))["packages"]:
        if package["source"] is None or (package["name"], "v" + package["version"]) not in wanted:
            continue
        name = f"{package['name']} {package['version']}"
        folder = pathlib.Path(package["manifest_path"]).parent
        files = sorted(
            f
            for f in folder.iterdir()
            if f.is_file() and f.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE", "UNLICENSE"))
        )
        if not package["license"]:
            sys.exit(f"{name} names no licence")
        by = ", ".join(a.split(" <")[0] for a in package["authors"])
        head = [name, f"License: {package['license']}"]
        head += [f"By: {by}"] if by else []
        head.append(f"https://crates.io/crates/{package['name']}/{package['version']}")
        parts.append("\n".join(head) + "\n")
        parts += [f.read_text(encoding="utf-8", errors="replace") for f in files]
        count += 1
    parts.append("Fonts\n")
    fonts = sorted(FONTS.glob("*-OFL.txt"))
    if len(fonts) != len(list(FONTS.glob("*.ttf"))):
        sys.exit("a font has no licence")
    parts += [f"{f.stem.removesuffix('-OFL')}\n\n" + f.read_text(encoding="utf-8") for f in fonts]
    if count < 5:
        sys.exit(f"only {count} libraries found")
    pathlib.Path(out).write_text(("\n" + "=" * 78 + "\n\n").join(parts), encoding="utf-8")
    print(f"{count} libraries, {out}")


if __name__ == "__main__":
    main(*sys.argv[1:])
