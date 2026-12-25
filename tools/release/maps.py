#!/usr/bin/env python3
"""The maps of a release: names their files as GitHub wants them, lists them,
and writes the part of the installer script that downloads them.

  maps.py list PACKED OUT      PACKED is one packed map (map-builder pack), and
                               its folder has the name of the map. Moves its
                               files into OUT, with names like
                               java--chunks-000.lnp, and writes OUT/java.json.
  maps.py unlist JSON OUT      The other way round: files beside JSON go back
                               into the folder OUT/java, and are checked.
  maps.py script OUT.ISS URL JSON...
                               URL is where the files can be downloaded.
"""

import hashlib
import json
import shutil
import sys
from pathlib import Path

def sha256(path):
    with open(path, "rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest()


def list_map(packed, out):
    out.mkdir(parents=True, exist_ok=True)
    files = []
    for path in sorted(packed.iterdir()):
        asset = f"{packed.name}--{path.name}"
        files.append(
            {
                "name": path.name,
                "asset": asset,
                "bytes": path.stat().st_size,
                "sha256": sha256(path),
            }
        )
        shutil.move(path, out / asset)
    (out / f"{packed.name}.json").write_text(json.dumps(files, indent=1) + "\n")
    size = sum(f["bytes"] for f in files)
    print(f"{packed.name}: {len(files)} files, {size:,} bytes")


def unlist_map(listed, out):
    folder = out / listed.stem
    folder.mkdir(parents=True)
    for f in json.loads(listed.read_text()):
        path = folder / f["name"]
        shutil.move(listed.with_name(f["asset"]), path)
        if sha256(path) != f["sha256"]:
            sys.exit(f"{f['asset']} is damaged")
    print(f"{listed.stem} is complete")


def script(out, url, lists):
    lines = ["[Files]"]
    for listed in lists:
        name = listed.stem
        # The manifest comes last: a map without it does not count as there.
        files = json.loads(listed.read_text())
        size = sum(f["bytes"] for f in files)
        lines.insert(0, f"#define Size_{name} {size}")
        for f in sorted(files, key=lambda f: f["name"] == "region.toml"):
            lines.append(
                f'Source: "{url}/{f["asset"]}"; DestDir: "{{app}}\\maps\\{name}"; '
                f'DestName: "{f["name"]}"; ExternalSize: {f["bytes"]}; '
                f'Hash: "{f["sha256"]}"; Components: {name}; '
                f"Flags: external download ignoreversion; "
                f"Check: IsMissing('{name}\\{f['name']}', '{f['sha256']}')"
            )
    out.write_text("\n".join(lines) + "\n")


def main():
    match sys.argv[1:]:
        case ["list", packed, out]:
            list_map(Path(packed), Path(out))
        case ["unlist", listed, out]:
            unlist_map(Path(listed), Path(out))
        case ["script", out, url, *lists] if lists:
            script(Path(out), url.rstrip("/"), [Path(p) for p in lists])
        case _:
            sys.exit(__doc__)


main()
