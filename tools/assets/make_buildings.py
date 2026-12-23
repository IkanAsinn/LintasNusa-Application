"""Models houses, a roadside stall and a power pole.

usage: python tools/assets/make_buildings.py   (needs the bpy module)
Writes godot/assets/buildings/buildings.glb. x is right, y is the front, z up;
all share one material that reads its layer from UV2.x. UV2.y tells the shader
what a surface is: 0 plain, 1 wall in the house's own colour, 2 window glass.
"""

import math
import pathlib

import bpy
import numpy as np

OUT = pathlib.Path(__file__).resolve().parents[2] / "godot/assets/buildings"
# Layers of buildings_color.webp and the width one repeat covers, in metres.
CLAY, TILES, METAL, PLASTER, OLD_PLASTER, WOOD, BAMBOO, CONCRETE = range(8)
REPEAT = {CLAY: 2.4, TILES: 2.4, METAL: 2.2, PLASTER: 3.0, OLD_PLASTER: 3.0, WOOD: 2.0, BAMBOO: 1.8, CONCRETE: 3.0}
WHITE = (1, 1, 1)


class Model:
    def __init__(self):
        self.points, self.faces, self.uvs, self.kinds, self.colors = [], [], [], [], []

    def polygon(self, corners, layer, tint=WHITE, kind=0, along=None):
        """Flat face, counterclockwise from outside. `along` is the direction
        of u; v runs up the face."""
        c = np.array(corners, float)
        n = np.cross(c[1] - c[0], c[2] - c[0])
        n /= np.linalg.norm(n)
        if along is None:
            along = np.cross((0, 0, 1), n)
            if np.linalg.norm(along) < 0.1:
                along = np.array([1.0, 0, 0])
        u = np.array(along, float) / np.linalg.norm(along)
        v = np.cross(n, u)
        base = len(self.points)
        self.points += [tuple(p) for p in c]
        self.faces.append(tuple(range(base, base + len(c))))
        self.uvs += [(p.dot(u) / REPEAT[layer], p.dot(v) / REPEAT[layer]) for p in c]
        # The exporter turns v upside down.
        self.kinds += [((layer + 0.5) / 8, 1 - kind / 2)] * len(c)
        self.colors += [(*tint, 1.0)] * len(c)

    def box(self, low, high, layer, tint=WHITE, kind=0):
        (x0, y0, z0), (x1, y1, z1) = low, high
        for q in (
            [(x0, y1, z0), (x0, y0, z0), (x0, y0, z1), (x0, y1, z1)],
            [(x1, y0, z0), (x1, y1, z0), (x1, y1, z1), (x1, y0, z1)],
            [(x0, y0, z0), (x1, y0, z0), (x1, y0, z1), (x0, y0, z1)],
            [(x1, y1, z0), (x0, y1, z0), (x0, y1, z1), (x1, y1, z1)],
            [(x0, y0, z1), (x1, y0, z1), (x1, y1, z1), (x0, y1, z1)],
            [(x0, y1, z0), (x1, y1, z0), (x1, y0, z0), (x0, y0, z0)],
        ):
            self.polygon(q, layer, tint, kind)

    def slab(self, corners, layer, thickness=0.10, tint=WHITE, under=(WOOD, (0.55, 0.42, 0.32)), edge=None):
        """Roof plane with a visible edge. Corners are the upper side."""
        c = np.array(corners, float)
        self.polygon(c, layer, tint)
        low = c - (0, 0, thickness)
        self.polygon(low[::-1], *under)
        for i in range(len(c)):
            j = (i + 1) % len(c)
            self.polygon([low[i], low[j], c[j], c[i]], edge or under[0], (0.75, 0.72, 0.66) if edge else under[1])

    def tube(self, path, radii, sides, layer, tint=WHITE):
        for (a, ra), (b, rb) in zip(zip(path, radii), zip(path[1:], radii[1:])):
            a, b = np.array(a, float), np.array(b, float)
            d = (b - a) / np.linalg.norm(b - a)
            side = np.cross(d, (0.1, 1, 0.2))
            side /= np.linalg.norm(side)
            other = np.cross(d, side)
            ring = [side * math.cos(2 * math.pi * i / sides) + other * math.sin(2 * math.pi * i / sides) for i in range(sides + 1)]
            for i in range(sides):
                self.polygon([a + ring[i] * ra, a + ring[i + 1] * ra, b + ring[i + 1] * rb, b + ring[i] * rb], layer, tint)

    def window(self, x, z, w, h, y, face=1, axis="y"):
        """Framed window on a wall; axis is the direction the wall looks along."""
        frame = (0.62, 0.45, 0.32)
        t, bar = 0.05 * face, 0.07

        def put(a0, a1, b0, b1, d0, d1, layer, tint, kind=0):
            d0, d1 = sorted((y + d0, y + d1))
            if axis == "y":
                self.box((a0, d0, b0), (a1, d1, b1), layer, tint, kind)
            else:
                self.box((d0, a0, b0), (d1, a1, b1), layer, tint, kind)

        put(x - w / 2, x + w / 2, z, z + h, 0, t * 0.4, PLASTER, (0.10, 0.12, 0.13), 2)
        for a0, a1, b0, b1 in (
            (x - w / 2 - bar, x + w / 2 + bar, z - bar, z),
            (x - w / 2 - bar, x + w / 2 + bar, z + h, z + h + bar),
            (x - w / 2 - bar, x - w / 2, z, z + h),
            (x + w / 2, x + w / 2 + bar, z, z + h),
            (x - bar / 2, x + bar / 2, z, z + h),
        ):
            put(a0, a1, b0, b1, 0, t * 1.4, WOOD, frame)
        put(x - w / 2 - 0.12, x + w / 2 + 0.12, z - bar - 0.06, z - bar, 0, t * 2.6, CONCRETE, (0.9, 0.9, 0.88))

    def door(self, x, w, h, y, floor):
        self.box((x - w / 2 - 0.08, y, floor), (x + w / 2 + 0.08, y + 0.06, floor + h + 0.08), WOOD, (0.52, 0.36, 0.25))
        self.box((x - w / 2, y + 0.06, floor), (x - 0.01, y + 0.09, floor + h), WOOD, (0.80, 0.58, 0.40))
        self.box((x + 0.01, y + 0.06, floor), (x + w / 2, y + 0.09, floor + h), WOOD, (0.80, 0.58, 0.40))

    def make(self, name, material):
        m = bpy.data.meshes.new(name)
        m.from_pydata(self.points, [], self.faces)
        loops = np.array([l.vertex_index for l in m.loops])
        for layer, data in (("UVMap", self.uvs), ("UV2", self.kinds)):
            m.uv_layers.new(name=layer).data.foreach_set("uv", np.array(data)[loops].ravel())
        m.color_attributes.new("Color", "FLOAT_COLOR", "POINT").data.foreach_set("color", np.array(self.colors).ravel())
        m.materials.append(material)
        o = bpy.data.objects.new(name, m)
        bpy.context.scene.collection.objects.link(o)
        return o


def body(b, w, back, front, height, floor=0.3):
    """Plinth, floor and walls with a darker band at the foot."""
    b.box((-w - 0.15, back - 0.15, -1.6), (w + 0.15, front + 2.05, floor), CONCRETE, (0.72, 0.70, 0.66))
    b.box((-w, back, floor), (w, front, height), PLASTER, WHITE, 1)
    b.box((-w - 0.03, back - 0.03, floor), (w + 0.03, front + 0.03, floor + 0.75), OLD_PLASTER, (0.50, 0.44, 0.40))
    # Steps.
    b.box((-0.9, front + 2.05, -1.2), (0.9, front + 2.40, floor - 0.15), CONCRETE, (0.66, 0.64, 0.60))


def veranda(b, w, front, height, floor=0.3):
    for x in (-w + 0.12, -1.35, 1.35, w - 0.12):
        b.box((x - 0.10, front + 1.72, floor), (x + 0.10, front + 1.92, height), PLASTER, (0.92, 0.90, 0.85))
        b.box((x - 0.15, front + 1.67, floor), (x + 0.15, front + 1.97, floor + 0.45), OLD_PLASTER, (0.50, 0.44, 0.40))
    for side in (-1, 1):
        x0, x1 = sorted((side * 1.45, side * (w - 0.2)))
        b.box((x0, front + 1.78, floor), (x1, front + 1.86, floor + 0.62), PLASTER, WHITE, 1)
        b.box((x0, front + 1.75, floor + 0.62), (x1, front + 1.89, floor + 0.68), CONCRETE, (0.85, 0.84, 0.80))
    # Bench.
    b.box((-3.4, front + 0.15, floor + 0.38), (-1.9, front + 0.55, floor + 0.43), WOOD, (0.70, 0.50, 0.35))
    for x in (-3.3, -2.0):
        b.box((x - 0.04, front + 0.2, floor), (x + 0.04, front + 0.5, floor + 0.38), WOOD, (0.60, 0.42, 0.30))


def openings(b, w, back, front, floor=0.3):
    b.door(0, 1.5, 2.1, front, floor)
    for x in (-w * 0.58, w * 0.58):
        b.window(x, floor + 0.95, 1.5, 1.2, front)
    for side in (-1, 1):
        for y in (back + 1.6, front - 1.6):
            b.window(y, floor + 1.0, 1.1, 1.1, side * w, side, "x")
    b.window(-1.8, floor + 1.2, 0.9, 0.8, back, -1)


def ridge(b, a, c, radius=0.13, layer=CLAY):
    b.tube([np.array(a) + (0, 0, 0.02), np.array(c) + (0, 0, 0.02)], [radius, radius], 6, layer, (0.86, 0.82, 0.80))


def house_gable():
    b = Model()
    w, back, front, height = 4.4, -4.0, 2.4, 3.3
    body(b, w, back, front, height)
    openings(b, w, back, front)
    veranda(b, w, front, 3.05)
    over, slope = 0.75, math.tan(math.radians(31))
    y0, y1 = back - over, front + 1.95 + over
    middle = (y0 + y1) / 2
    top = 2.95 + (y1 - middle) * slope
    x = w + over
    b.slab([(-x, y1, 2.95), (-x, middle, top), (x, middle, top), (x, y1, 2.95)][::-1], CLAY, edge=WOOD)
    b.slab([(x, y0, 2.95), (x, middle, top), (-x, middle, top), (-x, y0, 2.95)][::-1], CLAY, edge=WOOD)
    ridge(b, (-x, middle, top), (x, middle, top))
    for side in (-1, 1):
        def roof(y):
            return top - abs(y - middle) * slope - 0.10
        q = [(side * w, back, height), (side * w, front + 1.95, roof(front + 1.95)), (side * w, middle, roof(middle)), (side * w, back, roof(back))]
        q = [(side * w, back, height - 0.2), (side * w, front + 1.95, height - 0.2)] + q[1:]
        b.polygon(q if side > 0 else q[::-1], PLASTER, WHITE, 1)
        # Air holes under the ridge.
        for i in (-1, 0, 1):
            y, z = middle + i * 0.32, top - 1.15
            low, high = sorted((side * w, side * (w + 0.03)))
            b.box((low, y - 0.1, z), (high, y + 0.1, z + 0.3), WOOD, (0.12, 0.10, 0.09))
    return b


def house_hip():
    """Limasan: a steep hipped roof over a wide, flatter skirt."""
    b = Model()
    w, back, front, height = 4.8, -4.2, 2.2, 3.4
    body(b, w, back, front, height)
    openings(b, w, back, front)
    veranda(b, w, front, 2.95)
    y0, y1 = back - 0.8, front + 2.7
    middle = (y0 + y1) / 2
    x_out, x_mid, x_top = w + 0.85, w - 0.75, 2.1
    y_mid = (y1 - y0) / 2 - 1.75
    z_out, z_mid, z_top = 2.80, 3.62, 5.95
    outer = [(-x_out, y0, z_out), (x_out, y0, z_out), (x_out, y1, z_out), (-x_out, y1, z_out)]
    inner = [(-x_mid, middle - y_mid, z_mid), (x_mid, middle - y_mid, z_mid), (x_mid, middle + y_mid, z_mid), (-x_mid, middle + y_mid, z_mid)]
    for i in range(4):
        j = (i + 1) % 4
        b.slab([outer[i], outer[j], inner[j], inner[i]], TILES, edge=WOOD)
        ridge(b, outer[i], inner[i], 0.10, TILES)
    left, right = (-x_top, middle, z_top), (x_top, middle, z_top)
    b.slab([inner[0], inner[1], right, left], TILES)
    b.slab([inner[1], inner[2], right], TILES)
    b.slab([inner[2], inner[3], left, right], TILES)
    b.slab([inner[3], inner[0], left], TILES)
    ridge(b, left, right, 0.15, TILES)
    for corner, end in zip(inner, (left, right, right, left)):
        ridge(b, corner, end, 0.11, TILES)
    return b


def warung():
    b = Model()
    w, back, front = 2.2, -1.5, 1.1
    b.box((-w - 0.1, back - 0.1, -1.4), (w + 0.1, front + 1.3, 0.12), CONCRETE, (0.62, 0.60, 0.56))
    b.box((-w, back, 0.12), (w, back + 0.06, 2.35), BAMBOO)
    for side in (-1, 1):
        low, high = sorted((side * w, side * (w - 0.06)))
        b.box((low, back, 0.12), (high, front, 2.35), BAMBOO)
    b.box((-w, front - 0.06, 0.12), (w, front, 0.95), WOOD, (0.45, 0.62, 0.66))
    b.box((-w - 0.05, front - 0.25, 0.95), (w + 0.05, front + 0.35, 1.0), WOOD, (0.80, 0.62, 0.45))
    for x in (-w, w):
        b.box((x - 0.05, front + 1.15, 0.12), (x + 0.05, front + 1.25, 2.25), WOOD, (0.60, 0.45, 0.33))
        b.box((x - 0.05, front - 0.05, 0.9), (x + 0.05, front + 0.05, 2.55), WOOD, (0.60, 0.45, 0.33))
    b.slab([(-w - 0.4, back - 0.4, 2.25), (w + 0.4, back - 0.4, 2.25), (w + 0.4, front, 2.78), (-w - 0.4, front, 2.78)], METAL, 0.04, under=(METAL, (0.7, 0.7, 0.7)))
    b.slab([(-w - 0.4, front - 0.1, 2.80), (w + 0.4, front - 0.1, 2.80), (w + 0.4, front + 1.6, 2.20), (-w - 0.4, front + 1.6, 2.20)], METAL, 0.04, (0.62, 0.78, 0.92), under=(METAL, (0.55, 0.62, 0.7)))
    rng = np.random.default_rng(12)
    colors = [(0.85, 0.12, 0.08), (0.95, 0.72, 0.08), (0.08, 0.38, 0.75), (0.10, 0.55, 0.22), (0.9, 0.9, 0.88), (0.85, 0.35, 0.05)]
    # Shelves with goods and strips of sachets under the awning.
    for z in (0.55, 1.05, 1.55, 2.0):
        b.box((-w + 0.1, back + 0.06, z - 0.03), (w - 0.1, back + 0.42, z), WOOD, (0.6, 0.46, 0.33))
        x = -w + 0.2
        while x < w - 0.35:
            wide, tall = rng.uniform(0.09, 0.24), rng.uniform(0.16, 0.36)
            b.box((x, back + 0.12, z), (x + wide, back + 0.34, z + tall), PLASTER, colors[rng.integers(6)])
            x += wide + rng.uniform(0.01, 0.06)
    for i in range(16):
        x = -w + 0.15 + i * (2 * w - 0.3) / 15
        color = colors[rng.integers(6)]
        length = rng.uniform(0.35, 0.8)
        b.box((x - 0.045, front + 0.02, 2.55 - length), (x + 0.045, front + 0.03, 2.55), PLASTER, color)
    for x in (-1.6, -1.35, -1.1, 0.9, 1.2, 1.5):
        tall = rng.uniform(0.2, 0.32)
        b.tube([(x, front + 0.05, 1.0), (x, front + 0.05, 1.0 + tall)], [0.07, 0.06], 8, PLASTER, colors[rng.integers(6)])
    # Bench and a cloth banner without any brand.
    b.box((-1.7, front + 0.75, 0.52), (1.5, front + 1.05, 0.57), WOOD, (0.75, 0.56, 0.40))
    for x in (-1.5, 1.3):
        b.box((x - 0.05, front + 0.8, 0.12), (x + 0.05, front + 1.0, 0.52), WOOD, (0.62, 0.45, 0.33))
    y = front + 1.30
    b.box((-w, y, 1.75), (w, y + 0.01, 2.22), PLASTER, (0.80, 0.14, 0.10))
    b.box((-w, y + 0.01, 1.92), (w, y + 0.013, 2.05), PLASTER, (0.95, 0.90, 0.75))
    return b


def pole():
    b = Model()
    b.tube([(0, 0, -0.5), (0, 0, 11.4)], [0.17, 0.095], 10, CONCRETE, (0.95, 0.94, 0.90))
    steel = (0.45, 0.46, 0.47)
    b.box((-1.05, -0.15, 10.75), (1.05, -0.07, 10.85), CONCRETE, steel)
    b.tube([(-0.65, -0.11, 10.75), (0, -0.1, 10.15), (0.65, -0.11, 10.75)], [0.02, 0.02, 0.02], 4, CONCRETE, steel)
    for x, z in ((-0.95, 10.85), (0.95, 10.85), (0.0, 11.4)):
        y = 0 if x == 0 else -0.11
        profile = [(0, 0.02), (0.08, 0.02), (0.09, 0.07), (0.14, 0.05), (0.15, 0.08), (0.20, 0.05), (0.25, 0.03)]
        b.tube([(x, y, z + dz) for dz, _ in profile], [r for _, r in profile], 8, PLASTER, (0.36, 0.20, 0.14))
    b.box((0.08, -0.05, 8.15), (0.24, 0.05, 8.25), CONCRETE, steel)
    b.box((0.08, -0.05, 7.25), (0.20, 0.05, 7.32), CONCRETE, steel)
    return b


if __name__ == "__main__":
    bpy.ops.wm.read_factory_settings(use_empty=True)
    OUT.mkdir(parents=True, exist_ok=True)
    material = bpy.data.materials.new("building")
    models = {"HouseGable": house_gable, "HouseHip": house_hip, "Warung": warung, "PowerPole": pole}
    for name, model in models.items():
        o = model().make(name, material)
        print(f"{name}: {sum(len(p.vertices) - 2 for p in o.data.polygons)} triangles")
    bpy.ops.export_scene.gltf(
        filepath=str(OUT / "buildings.glb"), export_yup=True, export_normals=True,
        export_vertex_color="ACTIVE", export_materials="EXPORT", export_animations=False,
    )
