"""Makes the motorcycles of tools/assets/bikes and their rider.

    python tools/assets/make_bikes.py NAME...
    python tools/assets/make_bikes.py rider
"""

import importlib
import pathlib
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))


def main():
    import bpy

    import bikekit

    for name in sys.argv[1:]:
        if name == "rider":
            bpy.ops.wm.read_factory_settings(use_empty=True)
            bikekit.make_rider()
            bikekit.write(bikekit.ROOT / "assets/cars/rider")
        else:
            bikekit.make(importlib.import_module(f"bikes.{name}").design, name)


if __name__ == "__main__":
    main()
