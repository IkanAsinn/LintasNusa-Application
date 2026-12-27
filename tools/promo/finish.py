"""Adds music and engines to the frames and writes the video, see README.md.

    python tools/promo/finish.py [--clips FOLDER] [--frames FOLDER] [--out FILE]
"""

import argparse
import subprocess
from pathlib import Path

HERE = Path(__file__).resolve().parent
WORK = HERE.parents[1] / "target/promo"
FPS = 24
# Engines under the music: clip, first frame in the video, frames, how loud.
ENGINES = [("o_drone", 0, 137, 0.40), ("o_ex", 137, 103, 0.50), ("o_motor", 240, 103, 0.30)]
LOUDNESS = 1.55
# music.ogg was written this much quieter than it was mixed.
MUSIC = 1 / 0.7


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    p.add_argument("--clips", type=Path, default=WORK / "clips")
    p.add_argument("--frames", type=Path, default=WORK / "frames")
    p.add_argument("--out", type=Path, default=WORK / "lintas-nusa.mp4")
    p.add_argument("--ffmpeg", default="ffmpeg")
    o = p.parse_args()
    seconds = len(list(o.frames.glob("*.jpg"))) / FPS
    inputs = ["-framerate", str(FPS), "-i", str(o.frames / "%04d.jpg"), "-i", str(HERE / "music.ogg")]
    steps, names = [f"[1]volume={MUSIC}[m]"], "[m]"
    for name, start, frames, loud in ENGINES:
        sound = o.clips / name / "f.wav"
        if not sound.exists():
            print(f"without the engine of {name}")
            continue
        # The video leaves out the first four pictures of each clip.
        skip = (float((o.clips / name / "first").read_text()) + 4) / FPS
        long, wait = frames / FPS, round(start / FPS * 1000)
        inputs += ["-ss", f"{skip:.4f}", "-t", f"{long:.4f}", "-i", str(sound)]
        steps.append(
            f"[{len(steps) + 1}]aresample=48000,volume={loud},afade=t=in:d=0.06,"
            f"afade=t=out:st={long - 1:.3f}:d=0.95,adelay={wait}|{wait}[{name}]"
        )
        names += f"[{name}]"
    count = len(steps)
    steps.append(
        f"{names}amix=inputs={count}:normalize=0,volume={LOUDNESS},"
        "alimiter=limit=.84:attack=2:release=120:level=false[a]"
    )
    subprocess.run(
        [o.ffmpeg, "-hide_banner", "-loglevel", "warning", "-y", *inputs]
        + ["-filter_complex", ";".join(steps), "-map", "0:v", "-map", "[a]"]
        + ["-c:v", "libx264", "-preset", "slow", "-crf", "17", "-pix_fmt", "yuv420p"]
        + ["-vf", "scale=out_color_matrix=bt709:out_range=tv", "-colorspace", "bt709"]
        + ["-color_primaries", "bt709", "-color_trc", "bt709", "-c:a", "aac", "-b:a", "256k"]
        + ["-t", f"{seconds:.3f}", "-movflags", "+faststart", str(o.out)],
        check=True,
    )
    print(f"{o.out}: {seconds:.1f} s")


main()
