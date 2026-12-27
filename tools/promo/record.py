"""Records the shots of the promo video in the game, see README.md.

    python tools/promo/record.py                     every shot not there yet
    python tools/promo/record.py o_motor gt          these, also if they are
    python tools/promo/record.py --trial o_motor     quickly: small, every 20th picture
"""

import argparse
import shutil
import subprocess
import sys
import tomllib
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import numpy as np
from PIL import Image

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[1]
GAME = REPO / "godot"
FPS = 24


def merge(files, out, dark):
    """The mean of the light in some frames, as an open shutter collects it."""
    light = 0
    for f in files:
        with Image.open(f) as im:
            light = light + (np.asarray(im.convert("RGB"), np.float32) / 255) ** 2.2
    mean = (light / len(files)) ** (dark / 2.2)
    Image.fromarray((mean * 255 + 0.5).astype(np.uint8)).save(out, compress_level=1)


def record(name, shot, clips, o):
    out = clips / name
    shutil.rmtree(out, ignore_errors=True)
    raw = out / "raw"
    raw.mkdir(parents=True)
    width, height = (n // 2 for n in shot["size"]) if o.small else shot["size"]
    # The picture is as large as this even where the window has to be smaller.
    (GAME / "override.cfg").write_text(
        "[display]\n"
        f"window/size/viewport_width={width}\nwindow/size/viewport_height={height}\n"
        f"window/size/window_width_override={width // 3}\n"
        f"window/size/window_height_override={height // 3}\n"
        'window/size/mode=0\nwindow/stretch/mode="viewport"\nwindow/stretch/aspect="keep"\n'
    )
    blur = shot.get("blur", 1)
    game = [
        o.godot, "--path", str(GAME), "--write-movie", str(raw / "f.png"),
        "--fixed-fps", str(FPS * blur), "res://film/film.tscn", "--",
        "--no-hud", f"--quality={o.quality}", f"--map={o.maps / shot['map']}",
        f"--clip={shot['frames']}", f"--sub={blur}", *shot["args"].split(),
    ]  # fmt: skip
    if blur > 1:
        game.append("--blur=off")
    if o.every > 1:
        game.append(f"--every={o.every}")
    if o.soft:
        game.append("--soft=1")
    log = out / "log.txt"
    with log.open("w", encoding="utf-8") as f:
        done = subprocess.run(game, stdout=f, stderr=subprocess.STDOUT)
    lines = log.read_text(encoding="utf-8", errors="replace").splitlines()
    at = next((i for i, l in enumerate(lines) if l.startswith("CLIP frames")), None)
    if done.returncode or at is None:
        sys.exit(f"{name}: the game failed, see {log}")
    first = int(lines[at].split()[2])
    places = lines[at + 1 : at + 1 + shot["frames"]]
    (out / "c.csv").write_text("\n".join(places))
    (out / "first").write_text(str(first / blur))
    # One picture later: what is drawn in a frame is written after it.
    used = max(round(blur * shot.get("shutter", 0.5)), 1)

    def one(i):
        start = int(places[i].split(",")[5]) + 1
        files = [raw / f"f{k:08d}.png" for k in range(start, start + used)]
        files = [f for f in files if f.exists()]
        if files:
            merge(files, out / f"c{i:04d}.png", shot.get("dark", 1.0))

    with ThreadPoolExecutor() as pool:
        list(pool.map(one, range(0, shot["frames"], o.every)))
    if (raw / "f.wav").exists():
        shutil.move(raw / "f.wav", out / "f.wav")
    shutil.rmtree(raw)
    kmh = [float(p.split(",")[4]) for p in places]
    up = [float(p.split(",")[3]) for p in places]
    made = len(list(out.glob("c*.png")))
    if made < len(range(0, shot["frames"], o.every)):
        sys.exit(f"{name}: only {made} pictures, see {log}")
    print(f"{name}: {made} pictures, {min(kmh):.0f} to {max(kmh):.0f} km/h, "
          f"{up[0]:.0f} to {up[-1]:.0f} m up", flush=True)  # fmt: skip


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    p.add_argument("names", nargs="*")
    p.add_argument("--godot", default="godot")
    p.add_argument("--quality", default="high")
    p.add_argument("--maps", type=Path, default=REPO / "data/build")
    p.add_argument("--out", type=Path, default=REPO / "target/promo")
    p.add_argument("--small", action="store_true", help="half as wide and high")
    p.add_argument("--every", type=int, default=1, help="draw only every Nth picture")
    p.add_argument("--soft", action="store_true", help="for a computer without a graphics card")
    p.add_argument("--trial", action="store_true", help="--small --every 20, into clips_trial")
    o = p.parse_args()
    # The game writes from its own folder.
    o.out, o.maps = o.out.resolve(), o.maps.resolve()
    if o.trial:
        o.small, o.every = True, max(o.every, 20)
    shots = tomllib.loads((HERE / "shots.toml").read_text(encoding="utf-8"))
    if unknown := set(o.names) - set(shots):
        sys.exit(f"no such shot: {', '.join(sorted(unknown))}")
    clips = o.out / ("clips_trial" if o.trial else "clips")
    names = o.names or [n for n in shots if not (clips / n / "c.csv").exists()]
    override = GAME / "override.cfg"
    if override.exists():
        sys.exit(f"{override} is there already: is another recording running? Else delete it.")
    try:
        shutil.copytree(HERE, GAME / "film", ignore=lambda _, all: [f for f in all if not f.startswith("film.")])
        for name in names:
            record(name, shots[name], clips, o)
    finally:
        override.unlink(missing_ok=True)
        shutil.rmtree(GAME / "film", ignore_errors=True)


main()
