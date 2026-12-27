"""Models the tropical plants and bakes how they look from afar.

usage: python tools/assets/make_plants.py   (needs the bpy module)
Writes plants.glb (one mesh per plant, 1 unit = 1 m), and views_color.webp and
views_normal.webp with 8 side views of each plant for far away.

Vertex colour: r = how much sky a leaf sees, g = how far wind moves it,
b = random phase of the flutter.
"""

import math
import pathlib
import sys
import tempfile

import bpy
import numpy as np
from PIL import Image

sys.path.insert(0, str(pathlib.Path(__file__).parent))
from bake_foliage import OUT, spread_color

VIEWS = 8
VIEW_SIZE = 256
# Atlas cells: x, y, width, height from the top left, in shares of the picture.
TWIGS = [(0, 0, 0.5, 0.5), (0.5, 0, 0.5, 0.5)]
BUSH = (0, 0.5, 0.5, 0.5)
BANANA = (0.5, 0.5, 0.5, 0.25)
FROND = (0.5, 0.75, 0.5, 0.25)
UP = np.array([0, 0, 1.0])


def unit(v):
    return v / max(np.linalg.norm(v), 1e-9)


class Plant:
    """Triangles of two materials: bark (0) and leaves (1). z is up here."""

    def __init__(self, seed):
        self.rng = np.random.default_rng(seed)
        self.points, self.normals, self.uvs, self.colors = [], [], [], []
        self.faces, self.materials = [], []

    def vertex(self, p, n, uv, color):
        self.points.append(tuple(p))
        self.normals.append(tuple(unit(np.asarray(n))))
        self.uvs.append(uv)
        self.colors.append((*color, 1.0))
        return len(self.points) - 1

    def face(self, corners, material):
        self.faces.append(corners)
        self.materials.append(material)

    def tube(self, path, radii, sides, sway, shade=1.0, tile=1.0):
        """Bark. UV: around in repeats, along in metres."""
        path = np.asarray(path, float)
        around = max(1, round(radii[0] * 2 * math.pi / tile))
        rings, along = [], 0.0
        side = unit(np.cross(unit(path[1] - path[0]), (0.31, 0.95, 0.05)))
        for i, p in enumerate(path):
            ahead = unit(path[min(i + 1, len(path) - 1)] - path[max(i - 1, 0)])
            side = unit(side - ahead * side.dot(ahead))
            other = np.cross(ahead, side)
            if i:
                along += np.linalg.norm(p - path[i - 1])
            ring = []
            for j in range(sides + 1):
                a = 2 * math.pi * j / sides
                n = side * math.cos(a) + other * math.sin(a)
                s = sway[i] if hasattr(sway, "__len__") else sway
                ring.append(self.vertex(p + n * radii[i], n, (j / sides * around, along / tile), (shade, s, 0)))
            rings.append(ring)
        for a, b in zip(rings, rings[1:]):
            for j in range(sides):
                self.face((a[j], a[j + 1], b[j + 1], b[j]), 0)

    def strip(self, rows, cell, sway, shade, phase, normals=None):
        """Leaf surface. rows[i][j] = (point, u, v) inside an atlas cell."""
        x, y, w, h = cell
        points = np.array([[p for p, _, _ in row] for row in rows])
        index = []
        for i, row in enumerate(rows):
            line = []
            for j, (p, u, v) in enumerate(row):
                i0, i1 = max(i - 1, 0), min(i + 1, len(rows) - 1)
                j0, j1 = max(j - 1, 0), min(j + 1, len(row) - 1)
                n = np.cross(points[i1, j] - points[i0, j], points[i, j1] - points[i, j0])
                if n[2] < 0:
                    n = -n
                if normals is not None:
                    n = normals(p, unit(n))
                uv = (x + w * (0.004 + 0.992 * u), 1 - (y + h * (0.006 + 0.988 * v)))
                line.append(self.vertex(p, n, uv, (shade(p), sway(p), phase)))
            index.append(line)
        for a, b in zip(index, index[1:]):
            for j in range(len(a) - 1):
                self.face((a[j], a[j + 1], b[j + 1], b[j]), 1)

    def mesh(self, name, materials):
        m = bpy.data.meshes.new(name)
        m.from_pydata(self.points, [], self.faces)
        layer = m.uv_layers.new(name="UVMap")
        loops = np.array([l.vertex_index for l in m.loops])
        layer.data.foreach_set("uv", np.array(self.uvs)[loops].ravel())
        color = m.color_attributes.new("Color", "FLOAT_COLOR", "POINT")
        color.data.foreach_set("color", np.array(self.colors).ravel())
        for material in materials:
            m.materials.append(material)
        m.polygons.foreach_set("material_index", self.materials)
        m.polygons.foreach_set("use_smooth", [True] * len(self.faces))
        m.normals_split_custom_set_from_vertices(self.normals)
        o = bpy.data.objects.new(name, m)
        bpy.context.scene.collection.objects.link(o)
        return o


def curve(start, heading, pitch, length, steps, droop):
    """Points along an arc that starts upwards at `pitch` and bends down."""
    p, out = np.array(start, float), []
    flat = np.array([math.cos(heading), math.sin(heading), 0])
    for i in range(steps + 1):
        out.append((p.copy(), pitch, flat))
        p = p + (flat * math.cos(pitch) + UP * math.sin(pitch)) * length / steps
        pitch -= droop / steps * (0.5 + 1.0 * i / steps)
    return out


def palm(seed, height=14.0, lean=1.8, fronds=30, size=4.6, radius=0.17, nuts=True):
    b = Plant(seed)
    rng = b.rng
    steps = 14
    path = [np.array([lean * (t := i / steps) ** 1.7, 0.25 * math.sin(t * 5), height * t - 0.4]) for i in range(steps + 1)]
    radii = [radius * (1.0 - 0.38 * i / steps) + 0.16 * math.exp(-i * 1.1) for i in range(steps + 1)]
    b.tube(path, radii, 9, [0.25 * (i / steps) ** 2 for i in range(steps + 1)], tile=0.55)
    top = path[-1] + UP * 0.1
    for i in range(fronds):
        age = (i + 0.5) / fronds
        heading = i * 2.39996 + rng.normal(0, 0.12)
        pitch = 1.42 - 2.05 * age + rng.normal(0, 0.06)
        length = size * (0.72 + 0.28 * math.sin(math.pi * min(1, age * 1.3))) * rng.uniform(0.92, 1.05)
        line = curve(top, heading, pitch, length, 8, 0.95 + 0.45 * age + rng.normal(0, 0.1))
        phase = rng.random()
        across = np.array([-math.sin(heading), math.cos(heading), 0])
        dry = 0.55 if age > 0.93 else 1.0
        for side in (-1, 1):
            rows = []
            for k, (p, a, flat) in enumerate(line):
                t = k / 8
                normal = UP * math.cos(a) - flat * math.sin(a)
                # Leaflets hang more on older fronds and towards the tip.
                hang = 0.15 + 0.85 * age + 0.25 * t
                out = across * side * math.cos(hang) - normal * math.sin(hang)
                far = across * side * math.cos(hang + 0.5) - normal * math.sin(hang + 0.5)
                wide = size * 0.19
                u = 0.0 + t
                rows.append([(p, u, 0.985), (p + out * wide * 0.55, u, 0.45), (p + out * wide * 0.55 + far * wide * 0.5, u, 0.0)])
            b.strip(
                rows,
                FROND,
                lambda p: 0.25 + 0.55 * min(1, np.linalg.norm(p - top) / size),
                lambda p, age=age: (0.55 + 0.45 * min(1, np.linalg.norm(p - top) / 1.6)) * (1.0 - 0.25 * age) * dry,
                phase,
            )
    if nuts:
        for i in range(9):
            a = i * 2.4
            c = top + np.array([math.cos(a) * 0.30, math.sin(a) * 0.30, -0.42 - 0.12 * (i % 3)])
            profile = [(-0.15, 0.02), (-0.09, 0.105), (0.03, 0.12), (0.13, 0.06), (0.16, 0.01)]
            b.tube([c + UP * z for z, _ in profile], [r for _, r in profile], 6, 0.25, shade=0.75)
    return b


def banana(seed):
    b = Plant(seed)
    rng = b.rng
    for stem in range(4):
        a = stem * 1.9 + rng.normal(0, 0.3)
        big = [1.0, 0.8, 0.62, 0.45][stem]
        foot = np.array([math.cos(a), math.sin(a), 0]) * (0.25 + 0.55 * (stem > 0)) - UP * 0.15
        height = 2.5 * big
        tilt = np.array([math.cos(a), math.sin(a), 0]) * 0.25 * big
        path = [foot + (UP * height + tilt) * t for t in (0, 0.25, 0.5, 0.75, 1)]
        b.tube(path, [0.13 * big, 0.12 * big, 0.105 * big, 0.09 * big, 0.06 * big], 8, 0.1, shade=0.6, tile=0.6)
        top = path[-1]
        count = 9 if stem < 2 else 6
        for i in range(count):
            age = (i + 0.5) / count
            heading = i * 2.39996 + rng.normal(0, 0.2)
            length = rng.uniform(2.1, 2.7) * big
            stalk = curve(top - UP * 0.1, heading, 1.45 - 1.0 * age, 0.45 * big, 3, 0.1)
            b.tube([p for p, _, _ in stalk], [0.035 * big, 0.03 * big, 0.025 * big, 0.022 * big], 5, 0.2, shade=0.95)
            end, pitch, _ = stalk[-1]
            line = curve(end, heading, pitch, length, 8, 1.1 + 0.9 * age + rng.normal(0, 0.15))
            across = np.array([-math.sin(heading), math.cos(heading), 0])
            fold = 0.45 - 0.75 * age
            twist = rng.normal(0, 0.25)
            rows = []
            for k, (p, a2, flat) in enumerate(line):
                normal = UP * math.cos(a2) - flat * math.sin(a2)
                row = []
                for v in (0.0, 0.25, 0.5, 0.75, 1.0):
                    s = (v - 0.5) * 2
                    raised = fold * abs(s) - 0.25 * s * s + twist * s * k / 8
                    row.append((p + across * s * 0.34 * big + normal * raised * 0.30 * big, k / 8, v))
                rows.append(row)
            b.strip(
                rows,
                BANANA,
                lambda p, top=top, l=length: 0.1 + 0.5 * min(1, np.linalg.norm(p - top) / l),
                lambda p, top=top, age=age: (0.65 + 0.35 * min(1, np.linalg.norm(p - top) / 1.0)) * (1 - 0.25 * age),
                rng.random(),
            )
    return b


def tree(seed, height, crown, trunk, clumps, cards, card, flat=1.0, radius=0.28, cells=TWIGS):
    """Broadleaf tree. Leaf clumps fill the outside of an ellipsoid crown; limbs
    lead to every clump. crown = (radius, half height); trunk = bare part."""
    b = Plant(seed)
    rng = b.rng
    middle = np.array([rng.normal(0, 0.3), rng.normal(0, 0.3), height - crown[1]])
    fork = np.array([middle[0] * 0.5, middle[1] * 0.5, trunk])
    steps = 8
    path, radii = [], []
    bend = rng.normal(0, 0.12, 2)
    for i in range(steps + 1):
        t = i / steps
        p = np.array([fork[0] * t, fork[1] * t, fork[2] * t - 0.4 * (1 - t)])
        p[:2] += bend * math.sin(t * math.pi) * 1.4
        path.append(p)
        radii.append(radius * (1 - 0.35 * t) + radius * 1.1 * math.exp(-t * 11))
    b.tube(path, radii, 10, 0.02, tile=1.0)
    size = np.array([crown[0], crown[0], crown[1]])
    centers = []
    for i in range(clumps):
        z = 1 - 1.62 * (i + 0.5) / clumps
        a = i * 2.39996 + rng.normal(0, 0.25)
        r = math.sqrt(max(0, 1 - z * z))
        d = np.array([r * math.cos(a), r * math.sin(a), z * flat])
        centers.append(middle + d * size * rng.uniform(0.62, 0.84))
    clump_size = 0.40 * min(crown) + 0.14 * max(crown)
    limbs = []
    for c in centers:
        base = fork + (path[-2] - fork) * rng.uniform(0, 1.2)
        if len(limbs) >= 5:
            near = min(limbs, key=lambda l: np.linalg.norm(l[1] - c))
            base = near[0] + (near[1] - near[0]) * 0.5 + UP * np.linalg.norm(near[1] - near[0]) * 0.05
            thick = radius * 0.20
        else:
            limbs.append((base, c))
            thick = radius * 0.42
        pull = (base + c) / 2 + UP * np.linalg.norm(c - base) * 0.10 + rng.normal(0, 0.15, 3)
        points = [base * (1 - t) ** 2 + pull * 2 * t * (1 - t) + c * t * t for t in np.linspace(0, 1, 6)]
        b.tube(points, [thick * (1 - 0.85 * t) for t in np.linspace(0, 1, 6)], 5, [0.02 + 0.2 * t for t in np.linspace(0, 1, 6)], shade=0.75)
    lowest = min(c[2] for c in centers) - clump_size

    def round_normal(p, n):
        """Mostly away from the crown's middle, for soft light on the whole tree."""
        away = unit((p - middle) / size)
        return away * 0.75 + n * (0.35 if n.dot(away) > 0 else -0.35) + UP * 0.15

    def light(p):
        depth = np.linalg.norm((p - middle) / (size * 1.05))
        low = (p[2] - lowest) / max(height - lowest, 1)
        return float(np.clip(0.22 + 0.62 * depth**2.2, 0, 0.95) * (0.62 + 0.38 * np.clip(low, 0, 1)) + 0.05)

    for i in range(cards):
        c = centers[i % clumps]
        d = unit(rng.normal(0, 1, 3))
        at = c + d * clump_size * rng.uniform(0.35, 1.0) * np.array([1, 1, 0.75])
        # A twig grows outwards from the clump and a little up.
        grow = unit(d + unit((at - middle) / size) * 0.7 + UP * 0.35 + rng.normal(0, 0.25, 3))
        across = unit(np.cross(grow, rng.normal(0, 1, 3)))
        s = card * rng.uniform(0.8, 1.25)
        root = at - grow * s * 0.45
        face = np.cross(across, grow)
        rows = []
        for t in (0.0, 0.5, 1.0):
            row = []
            for v in (-0.5, 0.0, 0.5):
                p = root + grow * s * t + across * s * v - face * s * (0.32 * v * v + 0.16 * t * t)
                row.append((p, v + 0.5, 1 - t))
            rows.append(row)
        b.strip(rows, cells[rng.integers(len(cells))], lambda p: 0.30, light, rng.random(), round_normal)
    return b


def bush(seed):
    b = Plant(seed)
    rng = b.rng
    for i in range(26):
        a = i * 2.39996
        r = 0.75 * math.sqrt((i + 0.5) / 26)
        foot = np.array([r * math.cos(a), r * math.sin(a), -0.08])
        grow = unit(np.array([math.cos(a) * r * 0.9, math.sin(a) * r * 0.9, 1.0]) + rng.normal(0, 0.12, 3))
        across = unit(np.cross(grow, rng.normal(0, 1, 3)))
        face = np.cross(across, grow)
        s = rng.uniform(0.75, 1.15) * (1.1 - 0.3 * r)
        cell = BUSH if i % 3 else TWIGS[i % 2]
        rows = []
        for t in (0.0, 0.5, 1.0):
            rows.append([(foot + grow * s * t + across * s * v - face * s * 0.25 * (v * v + t * t), v + 0.5, 1 - t) for v in (-0.5, 0.0, 0.5)])
        b.strip(
            rows, cell, lambda p: 0.25 * p[2], lambda p: 0.30 + 0.6 * min(1, p[2]), rng.random(),
            lambda p, n: UP * 0.8 + p * 0.6 + n * (0.3 if n[2] > 0 else -0.3),
        )
    return b


PLANTS = {
    "coconut": lambda: palm(1),
    "coconut_young": lambda: palm(2, height=7.5, lean=0.9, fronds=24, size=4.2, radius=0.19),
    "banana": lambda: banana(4),
    "tree_round": lambda: tree(5, 9.0, (4.0, 3.3), 2.4, 18, 560, 1.75, radius=0.24),
    "tree_wide": lambda: tree(6, 11.0, (6.6, 2.6), 4.0, 24, 680, 2.1, flat=0.8, radius=0.38),
    "tree_tall": lambda: tree(7, 19.0, (4.3, 4.6), 10.0, 20, 620, 2.0, radius=0.34),
    "bush": lambda: bush(8),
}


def leaf_material():
    m = bpy.data.materials.new("leaf")
    m.use_nodes = True
    return m


def bake_views(objects):
    """Colour and normal pictures of every plant from 8 sides."""
    scene = bpy.context.scene
    scene.render.engine = "CYCLES"
    scene.cycles.samples = 12
    scene.cycles.use_denoising = False
    scene.cycles.max_bounces = 0
    scene.cycles.transparent_max_bounces = 48
    scene.render.film_transparent = True
    scene.render.resolution_x = VIEW_SIZE * VIEWS
    scene.render.resolution_y = VIEW_SIZE
    raw = pathlib.Path(__file__).resolve().parents[2] / "data/raw/assets"

    def picture(path, space):
        image = bpy.data.images.load(str(path))
        image.colorspace_settings.name = space
        return image

    pictures = {
        "leaf": (picture(OUT / "foliage_color.webp", "sRGB"), None),
        "bark": (picture(raw / "bark_brown_02/diffuse.jpg", "sRGB"), None),
        "palm": (picture(raw / "palm_tree_bark/diffuse.jpg", "sRGB"), None),
    }

    def shader(kind, mode):
        m = bpy.data.materials.new(f"{kind}_{mode}")
        m.use_nodes = True
        nodes, links = m.node_tree.nodes, m.node_tree.links
        nodes.clear()
        out = nodes.new("ShaderNodeOutputMaterial")
        glow = nodes.new("ShaderNodeEmission")
        texture = nodes.new("ShaderNodeTexImage")
        texture.image = pictures[kind][0]
        if mode == "color":
            shade = nodes.new("ShaderNodeVertexColor")
            shade.layer_name = "Color"
            split = nodes.new("ShaderNodeSeparateColor")
            links.new(shade.outputs[0], split.inputs[0])
            times = nodes.new("ShaderNodeVectorMath")
            times.operation = "SCALE"
            links.new(texture.outputs[0], times.inputs[0])
            links.new(split.outputs[0], times.inputs["Scale"])
            links.new(times.outputs[0], glow.inputs[0])
        else:
            geometry = nodes.new("ShaderNodeNewGeometry")
            back = nodes.new("ShaderNodeVectorMath")
            back.operation = "SCALE"
            flip = nodes.new("ShaderNodeMath")
            flip.operation = "MULTIPLY_ADD"
            flip.inputs[1].default_value, flip.inputs[2].default_value = -2, 1
            links.new(geometry.outputs["Backfacing"], flip.inputs[0])
            links.new(geometry.outputs["Normal"], back.inputs[0])
            links.new(flip.outputs[0], back.inputs["Scale"])
            turn = nodes.new("ShaderNodeVectorTransform")
            turn.vector_type, turn.convert_from, turn.convert_to = "NORMAL", "WORLD", "CAMERA"
            scale = nodes.new("ShaderNodeVectorMath")
            scale.operation = "MULTIPLY_ADD"
            scale.inputs[1].default_value, scale.inputs[2].default_value = (0.5, 0.5, -0.5), (0.5, 0.5, 0.5)
            links.new(back.outputs[0], turn.inputs[0])
            links.new(turn.outputs[0], scale.inputs[0])
            links.new(scale.outputs[0], glow.inputs[0])
        if kind == "leaf":
            clear = nodes.new("ShaderNodeBsdfTransparent")
            mix = nodes.new("ShaderNodeMixShader")
            links.new(texture.outputs[1], mix.inputs[0])
            links.new(clear.outputs[0], mix.inputs[1])
            links.new(glow.outputs[0], mix.inputs[2])
            links.new(mix.outputs[0], out.inputs[0])
        else:
            links.new(glow.outputs[0], out.inputs[0])
        return m

    camera = bpy.data.objects.new("camera", bpy.data.cameras.new("camera"))
    scene.collection.objects.link(camera)
    scene.camera = camera
    camera.data.type = "ORTHO"
    camera.data.clip_end = 2000
    boxes, result = {}, {}
    for o in objects:
        o.hide_render = True
    for mode in ("color", "normal"):
        scene.view_settings.view_transform = "Standard" if mode == "color" else "Raw"
        rows = []
        shaders = {kind: shader(kind, mode) for kind in pictures}
        for o in objects:
            points = np.array([v.co for v in o.data.vertices])
            half = float(np.hypot(points[:, 0], points[:, 1]).max())
            low, high = float(min(points[:, 2].min(), 0)), float(points[:, 2].max())
            size = max(2 * half, high - low) * 1.01
            boxes[o.name] = (size, low)
            copies = []
            for i in range(VIEWS):
                c = o.copy()
                c.data = o.data.copy()
                palm_like = o.name.startswith(("coconut", "banana"))
                c.data.materials[0] = shaders["palm" if palm_like else "bark"]
                c.data.materials[1] = shaders["leaf"]
                c.hide_render = False
                # View i looks from the direction i/8 of a turn, clockwise from north.
                c.rotation_euler = (0, 0, math.pi + 2 * math.pi * i / VIEWS)
                c.location = ((i - (VIEWS - 1) / 2) * size, 0, 0)
                scene.collection.objects.link(c)
                copies.append(c)
            camera.data.ortho_scale = size * VIEWS
            camera.location = (0, -500, low + size / 2)
            camera.rotation_euler = (math.pi / 2, 0, 0)
            path = pathlib.Path(tempfile.mkdtemp()) / "view.png"
            scene.render.filepath = str(path)
            bpy.ops.render.render(write_still=True)
            rows.append(np.asarray(Image.open(path).convert("RGBA")).astype(np.float32) / 255)
            for c in copies:
                bpy.data.objects.remove(c)
        rows += [np.zeros_like(rows[0])] * (8 - len(rows))
        result[mode] = np.vstack(rows)
    return result, boxes


if __name__ == "__main__":
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bark, leaf = bpy.data.materials.new("bark"), bpy.data.materials.new("leaf")
    objects = [make().mesh(name, (bark, leaf)) for name, make in PLANTS.items()]
    views, boxes = bake_views(objects)
    color = spread_color(views["color"])
    normal = np.where(views["color"][..., 3:] > 0.02, views["normal"][..., :3], (0.5, 0.5, 1.0))
    normal = spread_color(np.dstack([normal, views["color"][..., 3]]))[..., :3]
    Image.fromarray((np.clip(color, 0, 1) * 255 + 0.5).astype(np.uint8), "RGBA").save(
        OUT / "views_color.webp", quality=90, alpha_quality=95, exact=True
    )
    Image.fromarray((np.clip(normal, 0, 1) * 255 + 0.5).astype(np.uint8), "RGB").save(OUT / "views_normal.webp", quality=88)
    for o in bpy.data.objects:
        o.select_set(o in objects)
    bpy.ops.export_scene.gltf(
        filepath=str(OUT / "plants.glb"), use_selection=True, export_yup=True, export_normals=True,
        export_vertex_color="ACTIVE", export_materials="EXPORT", export_animations=False,
    )
    for o in objects:
        triangles = sum(len(p.vertices) - 2 for p in o.data.polygons)
        size, low = boxes[o.name]
        print(f"{o.name}: {triangles} triangles, view {size:.3f} m, bottom {low:.3f} m")
