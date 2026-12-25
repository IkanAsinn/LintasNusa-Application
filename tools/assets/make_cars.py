"""Makes the cars of tools/assets/cars into godot/assets/cars/NAME.

    python tools/assets/make_cars.py NAME [mask|model|cabin]
    python tools/assets/make_cars.py all

Needs Blender as a Python module (bpy), numpy, scipy, scikit-image and Pillow.
"""

import pathlib
import subprocess
import sys

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))


def main():
    name, *only = sys.argv[1:]
    if name == "all":
        for file in sorted((HERE / "cars").glob("[a-z]*.py")):
            # One process each, as Blender keeps what was made before.
            subprocess.run([sys.executable, __file__, file.stem, *only], check=True)
        return
    import carkit

    if only[:1] == ["step"]:
        carkit.work(name, *only[1:])
    else:
        carkit.make(name, *only)


if __name__ == "__main__":
    main()
