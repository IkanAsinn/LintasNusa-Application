"""Downloads the CC0 source assets listed in sources.json into data/raw/assets.

Only needed to rebuild what is in godot/assets; the game itself does not use it.
usage: python tools/assets/fetch.py [name ...]
"""

import concurrent.futures
import io
import json
import pathlib
import sys
import urllib.request
import zipfile

ROOT = pathlib.Path(__file__).resolve().parents[2]
RAW = ROOT / "data/raw/assets"
SOURCES = json.loads((pathlib.Path(__file__).parent / "sources.json").read_text())


def get(url):
    request = urllib.request.Request(url, headers={"User-Agent": "Mozilla/5.0 asset-fetch"})
    with urllib.request.urlopen(request, timeout=120) as response:
        return response.read()


def save(path, url):
    if path.exists():
        return
    path.parent.mkdir(parents=True, exist_ok=True)
    data = get(url)
    path.write_bytes(data)


def polyhaven(name, spec):
    files = json.loads(get(f"https://api.polyhaven.com/files/{name}"))
    size = spec.get("size", "2k")
    out = RAW / name
    if spec["kind"] == "texture":
        for key in ("Diffuse", "nor_gl", "arm", "Displacement"):
            if key in files:
                save(out / f"{key.lower()}.jpg", files[key][size]["jpg"]["url"])
    else:
        entry = files["gltf"][size]["gltf"]
        save(out / f"{name}.gltf", entry["url"])
        for relative, item in entry["include"].items():
            save(out / relative, item["url"])


def ambientcg(name, spec):
    out = RAW / name
    if out.exists():
        return
    size = spec.get("size", "2K")
    data = get(f"https://ambientcg.com/get?file={name}_{size}-JPG.zip")
    out.mkdir(parents=True)
    zipfile.ZipFile(io.BytesIO(data)).extractall(out)


def fetch(name):
    spec = SOURCES[name]
    {"polyhaven": polyhaven, "ambientcg": ambientcg}[spec["site"]](name, spec)
    return name


if __name__ == "__main__":
    names = sys.argv[1:] or list(SOURCES)
    with concurrent.futures.ThreadPoolExecutor(6) as pool:
        for done in pool.map(fetch, names):
            print("ok", done)
