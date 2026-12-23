"""Models the traffic lights of a junction.

usage: python tools/assets/make_signals.py   (needs the bpy module)
Writes godot/assets/street/signals.glb. x is right, y the driving direction of
those who look at it, z up, so lenses face -y. The ground is at 0 and the footing
goes deeper for uneven land. Sizes follow common practice: lenses of 30 cm and
more than 5 m of room under the arm. No maker, name or logo is shown.

Two meshes: Signal, a pole beside the stop line, and SignalArm, with a second
head and a countdown over the road. Both have the materials "signal" and "halo".
UV2.x says what a surface is, in steps of 1/8 (see signal.gdshader); UV2.y holds
the lamp of a lens or halo, in steps of 1/4: red, yellow, green, countdown.
"""

import math
import pathlib

import bpy
import numpy as np

from make_buildings import sky_seen

OUT = pathlib.Path(__file__).resolve().parents[2] / "godot/assets/street"
PAINT, ZINC, PLASTIC, LENS, DISPLAY, CONCRETE, HALO = range(7)
RED, YELLOW, GREEN, COUNT = range(4)
BLACK, INNER = (0.030, 0.031, 0.033), (0.018, 0.018, 0.019)
SILVER, BOLT = (0.52, 0.53, 0.54), (0.38, 0.38, 0.38)
SAFETY, TAR = (0.78, 0.50, 0.03), (0.035, 0.035, 0.036)
CEMENT = (0.46, 0.44, 0.41)

MODULE = 0.355  # one lamp of a head, in both directions
LENS_R = 0.150
ARM_REACH, ARM_HEIGHT = 3.60, 5.95


class Mesh:
    def __init__(self):
        self.points, self.normals, self.faces, self.uvs, self.kinds, self.colors = [], [], [], [], [], []
        self.halos = set()

    def face(self, corners, normals, tint, kind, uvs=None, lamp=0):
        """Counterclockwise from outside. One normal, or one per corner."""
        c = np.array(corners, float)
        if normals is None:
            normals = np.cross(c[1] - c[0], c[-1] - c[0])
        normals = np.array(normals, float)
        if normals.ndim == 1:
            normals = np.tile(normals, (len(c), 1))
        if kind != HALO:
            # Corners that fell together leave a triangle, or nothing.
            keep = [i for i in range(len(c)) if np.linalg.norm(c[i] - c[i - 1]) > 1e-5]
            if len(keep) < 3:
                return
            c, normals = c[keep], normals[keep]
            uvs = [uvs[i] for i in keep] if uvs is not None else None
        n = len(c)
        normals /= np.linalg.norm(normals, axis=1, keepdims=True)
        base = len(self.points)
        self.points += [tuple(p) for p in c]
        self.normals += [tuple(v) for v in normals]
        self.faces.append(tuple(range(base, base + n)))
        self.uvs += [tuple(t) for t in uvs] if uvs is not None else [(p[0] + p[1], p[2]) for p in c]
        self.kinds += [((kind + 0.5) / 8, 1 - (lamp + 0.5) / 4)] * n
        self.colors += [(*tint, 1.0)] * n

    def tube(self, path, radii, tint, kind=ZINC, sides=20, caps=(False, False), flat=False):
        """Pipe along a path; smooth, or with visible edges."""
        p = np.array(path, float)
        way = np.gradient(p, axis=0)
        way /= np.linalg.norm(way, axis=1, keepdims=True)
        side = np.cross(way[0], (0.0, 1.0, 0.0) if abs(way[0][1]) < 0.9 else (1.0, 0, 0))
        rings, outs = [], []
        for i in range(len(p)):
            side = side - way[i] * side.dot(way[i])
            side /= np.linalg.norm(side)
            other = np.cross(way[i], side)
            turn = [2 * math.pi * (k + 0.5 * flat) / sides for k in range(sides)]
            out = [side * math.cos(t) + other * math.sin(t) for t in turn]
            outs.append(out)
            rings.append([p[i] + o * radii[i] for o in out])
        for i in range(len(p) - 1):
            for k in range(sides):
                j = (k + 1) % sides
                normals = None if flat else [outs[i][k], outs[i][j], outs[i + 1][j], outs[i + 1][k]]
                self.face([rings[i][k], rings[i][j], rings[i + 1][j], rings[i + 1][k]], normals, tint, kind)
        if caps[0]:
            self.face(rings[0][::-1], -way[0], tint, kind)
        if caps[1]:
            self.face(rings[-1], way[-1], tint, kind)

    def plate(self, at, size, depth, corner, tint, kind=PLASTIC, bevel=0.006, steps=5, front=None, turned=False):
        """Rounded box around `at` = (x, z), from the front y0 to the back y1 of
        `depth`. `turned` lies flat: the front then is the top."""
        (cx, cz), (w, h), (y0, y1) = at, size, depth

        def outline(shrink):
            r = max(corner - shrink, 0.001)
            out = []
            for qx, qz, first in ((1, 1, 0), (-1, 1, 90), (-1, -1, 180), (1, -1, 270)):
                for s in range(steps + 1):
                    t = math.radians(first + 90 * s / steps)
                    n = np.array((math.cos(t), math.sin(t)))
                    c = np.array((qx * (w / 2 - shrink - r), qz * (h / 2 - shrink - r)))
                    out.append((c + n * r, n))
            return out

        def place(q, y):
            return (cx + q[0], y, cz + q[1])

        whole, small = outline(0), outline(bevel)
        n = len(whole)
        rows = [(small, y0, -1.0), (whole, y0 + bevel, -0.35), (whole, y1 - bevel, 0.35), (small, y1, 1.0)]
        faces = []
        for (a, ya, la), (b, yb, lb) in zip(rows, rows[1:]):
            for k in range(n):
                j = (k + 1) % n
                lean = lambda q, l: (q[1][0] * (1 - abs(l) * 0.6), l, q[1][1] * (1 - abs(l) * 0.6))
                faces.append(([place(a[k][0], ya), place(b[k][0], yb), place(b[j][0], yb), place(a[j][0], ya)],
                              [lean(a[k], la), lean(b[k], lb), lean(b[j], lb), lean(a[j], la)], tint))
        faces.append(([place(q, y0) for q, _ in small], [(0, -1, 0)] * n, front or tint))
        faces.append(([place(q, y1) for q, _ in small][::-1], [(0, 1, 0)] * n, tint))
        for corners, normals, color in faces:
            if turned:
                corners = [(x, z, -y) for x, y, z in corners]
                normals = [(x, z, -y) for x, y, z in normals]
            c = np.array(corners)
            if np.cross(c[1] - c[0], c[2] - c[0]).dot(np.array(normals[0])) < 0:
                corners, normals = corners[::-1], normals[::-1]
            self.face(corners, normals, color, kind)

    def lens(self, at, y, lamp):
        """Bulging lens. Its UV runs from -1 to 1 over the disc."""
        x, z = at
        rows = [0, 0.34, 0.62, 0.84, 1.0]
        sides = 28

        def corner(r, t):
            q = (r * math.cos(t), r * math.sin(t))
            bulge = 0.024 * (1 - r * r)
            lean = 0.32 * r
            return (x + q[0] * LENS_R, y - bulge, z + q[1] * LENS_R), (lean * math.cos(t), -1.0, lean * math.sin(t)), q

        for a, b in zip(rows, rows[1:]):
            for k in range(sides):
                t0, t1 = 2 * math.pi * k / sides, 2 * math.pi * (k + 1) / sides
                q = [corner(b, t0), corner(b, t1), corner(a, t1), corner(a, t0)]
                q = q[:3] if a == 0 else q
                self.face([c[0] for c in q], [c[1] for c in q], (1, 1, 1), LENS, [c[2] for c in q], lamp)

    def ring(self, at, y, inner, outer, high, tint):
        """Raised rim around a lens."""
        x, z = at
        sides = 28
        profile = [(outer, 0.0, 1, 0.2), (outer - 0.004, high, 0.6, 1), (inner + 0.003, high, -0.4, 1), (inner, 0.0, -1, 0.2)]
        for (r0, h0, a0, b0), (r1, h1, a1, b1) in zip(profile, profile[1:]):
            for k in range(sides):
                t0, t1 = 2 * math.pi * k / sides, 2 * math.pi * (k + 1) / sides
                p = lambda r, h, t: (x + r * math.cos(t), y - h, z + r * math.sin(t))
                n = lambda a, b, t: (a * math.cos(t), -b, a * math.sin(t))
                self.face([p(r0, h0, t0), p(r0, h0, t1), p(r1, h1, t1), p(r1, h1, t0)],
                          [n(a0, b0, t0), n(a0, b0, t1), n(a1, b1, t1), n(a1, b1, t0)], tint, PLASTIC)

    def visor(self, at, y, radius=0.168, long=0.235, short=0.10, thick=0.004):
        """Cowl over a lens, open below, longest at the top."""
        x, z = at
        steps = 26
        first, last = math.radians(-52), math.radians(232)

        def rim(k):
            t = first + (last - first) * k / steps
            up = (math.sin(t) + 0.79) / 1.79
            return t, short + (long - short) * max(up, 0) ** 0.8

        for k in range(steps):
            (t0, l0), (t1, l1) = rim(k), rim(k + 1)
            c = lambda r, t, d: (x + r * math.cos(t), y - d, z + r * math.sin(t))
            n = lambda t, s: (s * math.cos(t), -0.05, s * math.sin(t))
            o, i = radius + thick, radius
            self.face([c(o, t0, 0), c(o, t1, 0), c(o, t1, l1), c(o, t0, l0)][::-1], [n(t0, 1), n(t1, 1), n(t1, 1), n(t0, 1)][::-1], BLACK, PLASTIC)
            self.face([c(i, t0, l0), c(i, t1, l1), c(i, t1, 0), c(i, t0, 0)][::-1], [n(t0, -1), n(t1, -1), n(t1, -1), n(t0, -1)][::-1], INNER, PLASTIC)
            self.face([c(o, t0, l0), c(o, t1, l1), c(i, t1, l1), c(i, t0, l0)][::-1], (0, -1, 0), BLACK, PLASTIC)

    def halo(self, at, y, lamp, spread=1.0):
        """A square with no size; the shader turns it to the eye and widens it."""
        p = (at[0], y, at[1])
        corners = [(-1, -1), (1, -1), (1, 1), (-1, 1)]
        self.halos.add(len(self.faces))
        self.face([p] * 4, (0, -1, 0), (spread, spread, spread), HALO, corners, lamp)

    def make(self, name, materials):
        m = bpy.data.meshes.new(name)
        m.from_pydata(self.points, [], self.faces)
        loops = np.array([l.vertex_index for l in m.loops])
        for layer, data in (("UVMap", self.uvs), ("UV2", self.kinds)):
            m.uv_layers.new(name=layer).data.foreach_set("uv", np.array(data, float)[loops].ravel())
        m.color_attributes.new("Color", "FLOAT_COLOR", "POINT").data.foreach_set("color", np.array(self.colors).ravel())
        for material in materials:
            m.materials.append(material)
        for i, p in enumerate(m.polygons):
            p.use_smooth = True
            p.material_index = int(i in self.halos)
        m.normals_split_custom_set_from_vertices(self.normals)
        o = bpy.data.objects.new(name, m)
        bpy.context.scene.collection.objects.link(o)
        return o


def head(b, x, z, y, board=True):
    """Three lamps around (x, z). `y` is the back of the housing."""
    front = y - 0.17
    if board:
        # A dark board makes the lights stand out against the sky.
        b.plate((x, z), (0.62, 3 * MODULE + 0.26), (front + 0.045, front + 0.049), 0.07, BLACK, PLASTIC, bevel=0.0015)
        # Folded rim behind it.
        for s in (-1, 1):
            b.plate((x + s * 0.296, z), (0.012, 3 * MODULE + 0.10), (front + 0.049, front + 0.075), 0.003, BLACK, bevel=0.002, steps=1)
            b.plate((x, z + s * (1.5 * MODULE + 0.116)), (0.46, 0.012), (front + 0.049, front + 0.075), 0.003, BLACK, bevel=0.002, steps=1)
    for lamp, step in ((RED, 1), (YELLOW, 0), (GREEN, -1)):
        at = (x, z + step * MODULE)
        b.plate(at, (MODULE - 0.003, MODULE - 0.003), (front, y), 0.045, BLACK, bevel=0.008)
        # Door with its hinges on the left and latches on the right.
        b.plate(at, (MODULE - 0.022, MODULE - 0.022), (front - 0.012, front), 0.050, BLACK, bevel=0.006)
        for s in (-1, 1):
            b.plate((x - MODULE / 2 - 0.004, at[1] + s * 0.10), (0.014, 0.05), (front - 0.010, front + 0.012), 0.004, BLACK, bevel=0.002, steps=2)
            b.plate((x + MODULE / 2 + 0.003, at[1] + s * 0.10), (0.016, 0.026), (front - 0.012, front + 0.012), 0.004, BOLT, PAINT, bevel=0.002, steps=2)
        b.ring(at, front - 0.012, LENS_R - 0.002, 0.166, 0.010, BLACK)
        b.lens(at, front - 0.014, lamp)
        b.visor(at, front - 0.012)
        b.halo(at, front - 0.05, lamp)


def countdown(b, x, z, y):
    front = y - 0.11
    b.plate((x, z), (0.50, 0.40), (front, y), 0.025, BLACK, bevel=0.008)
    # Hood and the glass in front of the digits.
    b.plate((x, z + 0.193), (0.49, 0.008), (front - 0.11, front + 0.01), 0.003, BLACK, bevel=0.002, steps=1)
    for s in (-1, 1):
        b.face([(x + s * 0.243, front, z + 0.19), (x + s * 0.243, front, z - 0.05), (x + s * 0.243, front - 0.105, z + 0.19)][:: s], (s, 0, 0), BLACK, PLASTIC)
        b.face([(x + s * 0.241, front, z + 0.19), (x + s * 0.241, front, z - 0.05), (x + s * 0.241, front - 0.105, z + 0.19)][:: -s], (-s, 0, 0), INNER, PLASTIC)
    w, h, f = 0.215, 0.158, front - 0.002
    b.face([(x - w, f, z - h), (x + w, f, z - h), (x + w, f, z + h), (x - w, f, z + h)], (0, -1, 0), (1, 1, 1), DISPLAY, [(-1, -1), (1, -1), (1, 1), (-1, 1)], COUNT)
    b.halo((x, z), front - 0.03, COUNT, 0.75)


def clamp(b, z, radius, reach, x=0.0):
    """Band around a pole with a bracket to the head in front of it."""
    b.tube([(x, 0, z - 0.03), (x, 0, z + 0.03)], [radius + 0.006] * 2, BOLT, ZINC, 20, (True, True))
    b.plate((x, z), (0.07, 0.045), (-reach, -radius + 0.01), 0.006, BOLT, ZINC, bevel=0.003, steps=2)
    for s in (-1, 1):
        b.tube([(x + s * (radius + 0.02), -0.035, z), (x + s * (radius + 0.02), 0.035, z)], [0.008] * 2, BOLT, ZINC, 6, (True, True))
        b.plate((x + s * (radius + 0.018), z), (0.036, 0.045), (-0.012, 0.012), 0.004, BOLT, ZINC, bevel=0.002, steps=1)


def base(b, radius, plate, sides):
    """Footing, flange with its bolts, and the door to the cables."""
    b.plate((0, 0), (plate + 0.22, plate + 0.22), (-0.07, 0.65), 0.04, CEMENT, CONCRETE, bevel=0.02, turned=True)
    b.plate((0, 0), (plate, plate), (-0.092, -0.07), 0.02, SILVER, ZINC, bevel=0.003, turned=True)
    for sx in (-1, 1):
        for sy in (-1, 1):
            x, y = sx * (plate / 2 - 0.05), sy * (plate / 2 - 0.05)
            b.tube([(x, y, 0.09), (x, y, 0.145)], [0.010] * 2, BOLT, ZINC, 8, (False, True))
            b.tube([(x, y, 0.092), (x, y, 0.112)], [0.019] * 2, BOLT, ZINC, 6, (False, True), flat=True)
            # Ribs from the flange to the pole.
            d = np.array((sx, sy)) / math.sqrt(2)
            s = np.array((-d[1], d[0])) * 0.004
            q = [(*(d * (radius - 0.01)), 0.092), (*(d * (radius + 0.075)), 0.092), (*(d * (radius - 0.01)), 0.24)]
            for k in (-1, 1):
                b.face([(p[0] + k * s[0], p[1] + k * s[1], p[2]) for p in q][::-k], (*(k * s), 0), SILVER, ZINC)
    b.plate((0, 0.62), (0.085, 0.24), (radius - 0.012, radius + 0.008), 0.02, SILVER, ZINC, bevel=0.003)
    b.tube([(0, radius + 0.004, 0.70), (0, radius + 0.014, 0.70)], [0.009] * 2, BOLT, ZINC, 6, (False, True))


def bands(b, radius_at, top, sides, flat):
    """Yellow and black up to `top`, then bare zinc."""
    z, k = 0.09, 0
    while z < top - 1e-6:
        up = min(z + 0.30, top)
        b.tube([(0, 0, z), (0, 0, up)], [radius_at(z) + 0.0012, radius_at(up) + 0.0012], (SAFETY, TAR)[k % 2], PAINT, sides, flat=flat)
        z, k = up, k + 1


def signal():
    b = Mesh()
    top = 3.62
    radius = lambda z: 0.057
    b.tube([(0, 0, 0.05), (0, 0, top)], [0.057] * 2, SILVER, ZINC, 24)
    # Rounded cap.
    b.tube([(0, 0, top - 0.03), (0, 0, top + 0.008), (0, 0, top + 0.026), (0, 0, top + 0.034)], [0.061, 0.061, 0.042, 0.004], BOLT, ZINC, 24)
    bands(b, radius, 1.89, 24, False)
    base(b, 0.057, 0.30, 24)
    z, y = 2.98, -0.115
    head(b, 0, z, y)
    for at in (z - 0.46, z + 0.46):
        clamp(b, at, 0.057, -y)
    # Cable from the pole into the housing.
    b.tube([(0.045, -0.03, z - 0.78), (0.09, -0.07, z - 0.76), (0.115, -0.13, z - 0.70), (0.10, -0.17, z - 0.60), (0.08, -0.18, z - 0.52)], [0.011] * 5, TAR, PLASTIC, 10)
    return b


def signal_arm():
    b = Mesh()
    bend, start = 1.55, ARM_HEIGHT - 1.55
    radius = lambda z: 0.115 - 0.030 * z / 6
    # Eight-sided pole that bows over into a round arm.
    b.tube([(0, 0, 0.05), (0, 0, start)], [radius(0.05), radius(start)], SILVER, ZINC, 8, flat=True)
    b.tube([(0, 0, start - 0.06), (0, 0, start + 0.10)], [radius(start) + 0.012] * 2, SILVER, ZINC, 24, (True, True))
    path = [(0, 0, start)]
    path += [(bend * (1 - math.cos(t)), 0, start + bend * math.sin(t)) for t in np.linspace(0, math.pi / 2, 15)[1:]]
    path += [(x, 0, ARM_HEIGHT) for x in (2.2, 2.8, 3.3, ARM_REACH + 0.24)]
    b.tube(path, np.linspace(0.075, 0.050, len(path)), SILVER, ZINC, 20, (False, True))
    # Brace in the bend.
    b.tube([(0.02, 0, start - 0.42), (0.55, 0, start + 0.72), (1.30, 0, ARM_HEIGHT - 0.07)], [0.021] * 3, SILVER, ZINC, 12)
    bands(b, lambda z: radius(z), 1.89, 8, True)
    base(b, 0.115, 0.42, 8)

    # Head and countdown at the end of the arm, over the middle of the lane.
    y = -0.095
    head(b, ARM_REACH, ARM_HEIGHT - 0.05, y)
    count_x = ARM_REACH - 0.60
    countdown(b, count_x, ARM_HEIGHT - 0.02, y)
    for x in (ARM_REACH - 0.10, ARM_REACH + 0.10, count_x - 0.12, count_x + 0.12):
        b.tube([(x - 0.022, 0, ARM_HEIGHT), (x + 0.022, 0, ARM_HEIGHT)], [0.062] * 2, BOLT, ZINC, 20, (True, True))
        b.plate((x, ARM_HEIGHT), (0.044, 0.09), (y - 0.005, -0.045), 0.006, BOLT, ZINC, bevel=0.003, steps=2)
    b.tube([(2.62, 0.0, ARM_HEIGHT - 0.045), (2.70, -0.02, ARM_HEIGHT - 0.16), (2.84, -0.09, ARM_HEIGHT - 0.27), (2.92, -0.14, ARM_HEIGHT - 0.215)], [0.010] * 4, TAR, PLASTIC, 10)

    # A second head at eye height, for those who stand close.
    z, near = 3.05, -0.17
    head(b, 0, z, near)
    for at in (z - 0.46, z + 0.46):
        clamp(b, at, radius(at) + 0.004, -near)
    b.tube([(0.07, -0.05, z - 0.80), (0.115, -0.11, z - 0.78), (0.13, -0.19, z - 0.70), (0.11, -0.23, z - 0.60), (0.08, -0.235, z - 0.52)], [0.011] * 5, TAR, PLASTIC, 10)
    return b


if __name__ == "__main__":
    bpy.ops.wm.read_factory_settings(use_empty=True)
    OUT.mkdir(parents=True, exist_ok=True)
    materials = [bpy.data.materials.new(n) for n in ("signal", "halo")]
    for material in materials:
        material.use_backface_culling = True
    for name, model in {"Signal": signal, "SignalArm": signal_arm}.items():
        b = model()
        # Halos have no area to look from.
        solid = Mesh()
        solid.points, solid.colors = b.points, b.colors
        solid.faces = [f for i, f in enumerate(b.faces) if i not in b.halos]
        sky_seen([solid], reach=3.0)
        o = b.make(name, materials)
        print(f"{name}: {sum(len(p.vertices) - 2 for p in o.data.polygons)} triangles")
    bpy.ops.export_scene.gltf(
        filepath=str(OUT / "signals.glb"), export_yup=True, export_normals=True,
        export_vertex_color="ACTIVE", export_materials="EXPORT", export_animations=False,
    )
