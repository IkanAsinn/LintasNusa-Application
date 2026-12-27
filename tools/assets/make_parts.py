"""Models the extras of the garage for "Raizan": wings, pipes, roof loads,
bumpers and ornaments.

usage: python tools/assets/make_parts.py   (same needs as make_car.py)
The game seats them on other cars by the "seats" of their fit.toml.
Writes godot/assets/car/parts.glb. Axes and surface codes as in make_car.py; a
roughness of 0 marks what takes the colour of the car.
"""

import bpy
import numpy as np

from make_car import CHROME, DARK, BLACK, GREY, OUT, Part, mirrored, surface
from sdf import box, capsule, cylinder, minus, torus, union

WHITE, PAINT = (1, 1, 1), 0.0
STEEL = (0.55, 0.55, 0.57)


def pipe(points, radius):
    return union(*[capsule(a, b, radius) for a, b in zip(points, points[1:])], r=0.006)


def wings():
    lip = Part("WingLip")
    lip.add(box((0, 1.055, 2.085), (0.60, 0.016, 0.190), 0.014, turn=0.12), (-0.65, 0.98, 1.85), (0.65, 1.13, 2.32), 0.009, 1600, WHITE, PAINT)
    lip.make()

    # Low enough to stay below the roof of a saloon or a coupe.
    gt = Part("WingGt")
    legs = mirrored(box((0.42, 1.105, 1.90), (0.009, 0.100, 0.045), 0.005, turn=-0.20))
    plane = union(box((0, 1.205, 1.950), (0.68, 0.011, 0.105), 0.009, turn=0.14), box((0, 1.232, 2.055), (0.68, 0.006, 0.030), 0.005, turn=0.50))
    ends = mirrored(box((0.686, 1.205, 1.970), (0.006, 0.050, 0.130), 0.005))
    gt.add(legs, (-0.45, 0.98, 1.76), (0.45, 1.23, 2.04), 0.005, 1600, DARK, 0.4, 0.6)
    gt.add(plane, (-0.71, 1.15, 1.82), (0.71, 1.28, 2.11), 0.007, 3000, WHITE, PAINT)
    gt.add(ends, (-0.71, 1.14, 1.82), (0.71, 1.27, 2.12), 0.006, 900, DARK, 0.35)
    gt.make()

    # More wing than anyone needs, but narrower than the car.
    huge = Part("WingHuge")
    legs = mirrored(union(box((0.46, 1.14, 1.90), (0.010, 0.160, 0.045), 0.006, turn=-0.22), box((0.20, 1.14, 1.90), (0.010, 0.160, 0.045), 0.006, turn=-0.22)))
    huge.add(legs, (-0.5, 0.94, 1.74), (0.5, 1.34, 2.07), 0.0055, 3000, STEEL, 0.3, 0.9)
    for y, z in ((1.19, 1.95), (1.28, 1.98), (1.37, 2.01)):
        huge.add(box((0, y, z), (0.73, 0.012, 0.105), 0.010, turn=0.18), (-0.76, y - 0.06, z - 0.14), (0.76, y + 0.06, z + 0.14), 0.008, 1600, WHITE, PAINT)
    ends = mirrored(box((0.738, 1.28, 1.98), (0.008, 0.130, 0.140), 0.007, turn=0.20))
    huge.add(ends, (-0.76, 1.11, 1.79), (0.76, 1.45, 2.17), 0.008, 1400, WHITE, PAINT)
    huge.make()


def pipes():
    twin = Part("PipesTwin")
    outer = union(cylinder((0.40, -0.300, 2.20), 2, 0.058, 0.13, 0.006), cylinder((0.54, -0.300, 2.20), 2, 0.058, 0.13, 0.006))
    inner = union(cylinder((0.40, -0.300, 2.28), 2, 0.049, 0.14), cylinder((0.54, -0.300, 2.28), 2, 0.049, 0.14))
    twin.add(mirrored(minus(outer, inner, r=0.003)), (-0.62, -0.38, 2.05), (0.62, -0.22, 2.35), 0.006, 5000, CHROME, 0.14, 1.0)
    twin.make()

    # After the pipes of Japanese street gangs, up to the boot lid. The game moves
    # what is behind z = 2.30 to the back of each car.
    tall = Part("PipesTall")
    shapes, holes = [], []
    for x, top in ((0.43, 0.25), (0.53, 0.38), (0.63, 0.51)):
        bend = np.array((x, -0.27, 2.40))
        end = np.array((x + 0.02, top, bend[2] + 0.20 * (top - bend[1])))
        shapes.append(pipe([(x, -0.30, 2.05), tuple(bend), tuple(end)], 0.032))
        along = (end - bend) / np.linalg.norm(end - bend)
        holes.append(capsule(tuple(end - along * 0.05), tuple(end + along * 0.2), 0.026))
        # Cut at a slant, like bamboo.
        holes.append(box((end[0], end[1] + 0.055, end[2] + 0.02), (0.06, 0.06, 0.12), 0.002, turn=0.9))
    tall.add(mirrored(minus(union(*shapes), *holes, r=0.002)), (-0.72, -0.36, 1.98), (0.72, 0.90, 2.72), 0.007, 9000, CHROME, 0.12, 1.0)
    tall.make()


def roof():
    bars = mirrored(union(capsule((0.0, 1.150, 0.28), (0.61, 1.140, 0.28), 0.014), capsule((0.0, 1.150, 1.16), (0.61, 1.135, 1.16), 0.014)))
    # Feet, which the game stretches down to the roof of each car.
    bars = union(bars, mirrored(union(box((0.50, 1.100, 0.28), (0.022, 0.052, 0.036), 0.008), box((0.50, 1.100, 1.16), (0.022, 0.052, 0.036), 0.008))))
    cargo = Part("RoofBox")
    cargo.add(bars, (-0.65, 1.035, 0.22), (0.65, 1.18, 1.22), 0.009, 1300, DARK, 0.45)
    lid = lambda p: np.maximum(box((0, 1.285, 0.72), (0.40, 0.130, 0.88), 0.105)(p), -(np.abs(p[:, 1] - 1.262) - 0.004) * np.where(np.abs(p[:, 0]) > 0.385, 1, 0) - 0.004)
    cargo.add(lid, (-0.44, 1.13, -0.20), (0.44, 1.44, 1.64), 0.014, 3800, DARK, 0.28)
    cargo.make()

    lights = Part("RoofBar")
    lights.add(union(box((0, 1.165, -0.16), (0.56, 0.036, 0.032), 0.012), mirrored(box((0.54, 1.110, -0.13), (0.012, 0.055, 0.020), 0.005))), (-0.60, 1.03, -0.21), (0.60, 1.22, -0.09), 0.008, 1600, BLACK, 0.4)
    lights.make()
    lamps = Part("RoofLamps")
    lamps.add(union(*[box((x, 1.165, -0.192), (0.040, 0.024, 0.006), 0.004) for x in np.linspace(-0.49, 0.49, 11)]), (-0.56, 1.13, -0.205), (0.56, 1.20, -0.18), 0.005, 1800)
    lamps.make()

    # Loudspeakers of a travelling salesman.
    toa = Part("RoofToa")
    toa.add(bars, (-0.65, 1.035, 0.22), (0.65, 1.18, 1.22), 0.009, 1300, DARK, 0.45)

    def horn(x, z, way):
        def f(p):
            t = (p[:, 2] - z) * way
            r = np.hypot(p[:, 0] - x, p[:, 1] - 1.36)
            s = np.clip(t / 0.36, 0, 1)
            bell = 0.045 + 0.155 * s**2.4
            shell = np.maximum(np.abs(r - bell) - 0.008, np.maximum(-t, t - 0.36))
            back = np.maximum(r - 0.075, np.abs(t + 0.07) - 0.085)
            return np.minimum(shell * 0.8, back)
        return f

    region = ((-0.52, 1.13, 0.12), (0.52, 1.58, 1.32))
    cones = union(horn(-0.26, 0.56, -1), horn(0.26, 0.56, -1), horn(-0.26, 0.88, 1), horn(0.26, 0.88, 1))
    toa.add(cones, *region, 0.012, 9000, (0.62, 0.62, 0.60), 0.55)
    toa.add(mirrored(box((0.26, 1.23, 0.72), (0.02, 0.09, 0.05), 0.006)), (-0.3, 1.12, 0.65), (0.3, 1.34, 0.79), 0.010, 300, DARK, 0.5)
    toa.make()


def bumpers():
    lip = Part("BumperLip")
    nose = lambda x: 2.30 - 0.16 * (x / 0.9) ** 2.6
    def blade(p):
        x = np.abs(p[:, 0])
        edge = np.maximum(-p[:, 2] - nose(x) - 0.03, p[:, 2] + nose(x) - 0.20)
        return np.maximum(np.maximum(edge * 0.8, np.abs(p[:, 1] + 0.345) - 0.012), x - 0.88)
    lip.add(blade, (-0.92, -0.39, -2.40), (0.92, -0.30, -1.85), 0.010, 2200, WHITE, PAINT)
    lip.add(mirrored(union(capsule((0.40, -0.335, -2.28), (0.40, -0.20, -2.22), 0.007), capsule((0.62, -0.335, -2.22), (0.62, -0.20, -2.16), 0.007))), (-0.65, -0.36, -2.32), (0.65, -0.17, -2.12), 0.007, 500, STEEL, 0.3, 0.9)
    fins = mirrored(union(box((0.900, -0.16, -1.98), (0.055, 0.008, 0.11), 0.005, turn=-0.25), box((0.885, -0.05, -2.00), (0.050, 0.008, 0.09), 0.005, turn=-0.25)))
    lip.add(fins, (-0.98, -0.22, -2.12), (0.98, 0.0, -1.85), 0.007, 900, DARK, 0.4)
    lip.make()

    bull = Part("BumperBull")
    hoop = [(0.0, 0.34, -2.40), (0.34, 0.34, -2.39), (0.46, 0.22, -2.38), (0.46, -0.26, -2.36), (0.40, -0.30, -2.20)]
    wide = [(0.0, -0.10, -2.42), (0.62, -0.10, -2.39), (0.82, -0.08, -2.26), (0.90, -0.06, -2.02)]
    cross = [(0.0, 0.12, -2.42), (0.46, 0.12, -2.38)]
    bull.add(mirrored(union(pipe(hoop, 0.032), pipe(wide, 0.028), pipe(cross, 0.022), r=0.008)), (-0.96, -0.36, -2.48), (0.96, 0.40, -1.95), 0.011, 7500, CHROME, 0.16, 1.0)
    bull.make()


def ornaments():
    ears = Part("OrnamentEars")
    def ear(p):
        x, y, z = np.abs(p[:, 0]) - 0.36, p[:, 1] - 1.03, p[:, 2] - 0.10
        t = np.clip(y / 0.34, 0, 1)
        return np.maximum(np.maximum(np.abs(x - 0.05 * t) - 0.155 * (1 - t) - 0.012, np.abs(z) - 0.045 * (1 - 0.5 * t)), np.maximum(-y, y - 0.34)) * 0.85
    def pink(p):
        x, y, z = np.abs(p[:, 0]) - 0.36, p[:, 1] - 1.06, p[:, 2] - 0.052
        t = np.clip(y / 0.24, 0, 1)
        return np.maximum(np.maximum(np.abs(x - 0.05 * t) - 0.095 * (1 - t), np.abs(z) - 0.012), np.maximum(-y, y - 0.24)) * 0.85
    ears.add(ear, (-0.60, 1.0, 0.03), (0.60, 1.40, 0.17), 0.009, 2600, WHITE, PAINT)
    ears.add(pink, (-0.52, 1.03, 0.02), (0.52, 1.33, 0.08), 0.007, 900, (0.85, 0.28, 0.42), 0.8)
    ears.make()

    horns = Part("OrnamentHorns")
    arc = [(0.10, 0.42, -2.02), (0.32, 0.45, -2.04), (0.52, 0.53, -2.08), (0.64, 0.68, -2.14), (0.67, 0.86, -2.22)]
    radii = [0.055, 0.052, 0.044, 0.032, 0.008]
    curve = union(*[capsule(a, b, ra, rb) for a, b, ra, rb in zip(arc, arc[1:], radii, radii[1:])], r=0.02)
    horns.add(mirrored(curve), (-0.74, 0.34, -2.28), (0.74, 0.92, -1.94), 0.010, 4200, (0.62, 0.52, 0.36), 0.35)
    horns.add(box((0, 0.40, -2.02), (0.14, 0.055, 0.060), 0.04), (-0.16, 0.33, -2.10), (0.16, 0.47, -1.94), 0.010, 500, CHROME, 0.2, 1.0)
    horns.make()

    # A clockwork key, turned by the game about its shaft.
    key = Part("OrnamentKey")
    shaft = cylinder((0, 0, 0.14), 2, 0.026, 0.16, 0.004)
    loops = mirrored(torus((0.145, 0, 0.34), 2, 0.105, 0.030))
    key.add(union(shaft, loops, box((0, 0, 0.32), (0.05, 0.035, 0.035), 0.02), r=0.03), (-0.31, -0.16, -0.04), (0.31, 0.16, 0.40), 0.009, 4200, (0.80, 0.52, 0.12), 0.22, 1.0)
    key.make()


def main():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    wings()
    pipes()
    roof()
    bumpers()
    ornaments()
    bpy.ops.export_scene.gltf(
        filepath=str(OUT / "parts.glb"), export_yup=True, export_normals=True,
        export_vertex_color="ACTIVE", export_materials="NONE", export_animations=False,
    )


if __name__ == "__main__":
    main()
