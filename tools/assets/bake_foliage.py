"""Bakes the leaf atlas for the plants: photographed twigs rendered from CC0
models, plus a coconut frond and a banana leaf drawn here.

usage: python tools/assets/bake_foliage.py   (needs the bpy module)
Writes foliage_color.webp (rgb + alpha) and foliage_normal.webp.
"""

import math
import pathlib
import tempfile

import bpy  # must come before bmesh and mathutils
import bmesh
import mathutils
import numpy as np
from PIL import Image, ImageDraw

ROOT = pathlib.Path(__file__).resolve().parents[2]
RAW = ROOT / "data/raw/assets"
OUT = ROOT / "godot/assets/plants"
CELL = 1024
rng = np.random.default_rng(3)

def twig(asset, parts, across=None):
    """Front view of a model, or of its part between two x values: colour with
    alpha, and normals."""
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.ops.import_scene.gltf(filepath=str(RAW / asset / f"{asset}.gltf"))
    kept = []
    for o in list(bpy.data.objects):
        if o.type == "MESH" and o.name in parts:
            kept.append(o)
        else:
            o.hide_render = True
    if across:
        for o in kept:
            mesh = bmesh.new()
            mesh.from_mesh(o.data)
            outside = [v for v in mesh.verts if not across[0] < (o.matrix_world @ v.co).x < across[1]]
            bmesh.ops.delete(mesh, geom=outside, context="VERTS")
            mesh.to_mesh(o.data)
            mesh.free()
        bpy.context.view_layer.update()
    corners = [o.matrix_world @ mathutils.Vector(c) for o in kept for c in (v.co for v in o.data.vertices)]
    low = [min(c[i] for c in corners) for i in range(3)]
    high = [max(c[i] for c in corners) for i in range(3)]
    middle = mathutils.Vector([(a + b) / 2 for a, b in zip(low, high)])
    scene = bpy.context.scene
    scene.render.engine = "CYCLES"
    scene.cycles.samples = 24
    scene.cycles.use_denoising = False
    scene.cycles.max_bounces = 0
    scene.render.film_transparent = True
    scene.render.resolution_x = scene.render.resolution_y = CELL
    camera = bpy.data.objects.new("camera", bpy.data.cameras.new("camera"))
    scene.collection.objects.link(camera)
    scene.camera = camera
    camera.data.type = "ORTHO"
    camera.data.ortho_scale = max(high[0] - low[0], high[2] - low[2]) * 1.02
    camera.location = middle + mathutils.Vector((0, -20, 0))
    camera.rotation_euler = (math.pi / 2, 0, 0)
    materials = {m for o in kept for m in o.data.materials}
    images = []
    for mode in ("color", "normal"):
        for material in materials:
            nodes, links = material.node_tree.nodes, material.node_tree.links
            output = next(n for n in nodes if n.type == "OUTPUT_MATERIAL")
            glow = nodes.new("ShaderNodeEmission")
            links.new(glow.outputs[0], output.inputs[0])
            if mode == "color":
                shader = next(n for n in nodes if n.type == "BSDF_PRINCIPLED")
                links.new(shader.inputs["Base Color"].links[0].from_socket, glow.inputs[0])
            else:
                geometry = nodes.new("ShaderNodeNewGeometry")
                turn = nodes.new("ShaderNodeVectorTransform")
                turn.vector_type = "NORMAL"
                turn.convert_from, turn.convert_to = "WORLD", "CAMERA"
                scale = nodes.new("ShaderNodeVectorMath")
                scale.operation = "MULTIPLY_ADD"
                scale.inputs[1].default_value = (0.5, 0.5, -0.5)
                scale.inputs[2].default_value = (0.5, 0.5, 0.5)
                links.new(geometry.outputs["Normal"], turn.inputs[0])
                links.new(turn.outputs[0], scale.inputs[0])
                links.new(scale.outputs[0], glow.inputs[0])
        scene.view_settings.view_transform = "Standard" if mode == "color" else "Raw"
        path = pathlib.Path(tempfile.mkdtemp()) / f"{mode}.png"
        scene.render.filepath = str(path)
        bpy.ops.render.render(write_still=True)
        images.append(np.asarray(Image.open(path).convert("RGBA")).astype(np.float32) / 255)
    color, normal = images
    return color, normal[..., :3]

def frond():
    """One side of a coconut frond: the rib at the bottom, leaflets pointing up."""
    w, h, k = CELL, CELL // 2, 3
    image = Image.new("RGBA", (w * k, h * k), (0, 0, 0, 0))
    draw = ImageDraw.Draw(image)
    count = 84
    order = rng.permutation(count)
    for i in order:
        t = (i + 0.5) / count
        # Longest in the middle, short at the tip.
        length = h * 0.93 * (0.55 + 0.45 * math.sin(math.pi * min(t * 1.25 + 0.12, 1))) * (1 - max(0, t - 0.7) * 1.7)
        length *= rng.uniform(0.86, 1.0)
        lean = 0.35 + 0.75 * t + rng.normal(0, 0.06)
        x0 = t * w * 0.97 + 4
        width = rng.uniform(5.0, 7.0) * (1 - 0.35 * t)
        base = np.array([0.20, 0.33, 0.075]) * rng.uniform(0.75, 1.25)
        if rng.random() < 0.06:
            base = np.array([0.45, 0.36, 0.14])
        points = []
        steps = 10
        for j in range(steps + 1):
            s = j / steps
            droop = s * s * 26
            points.append((x0 + math.sin(lean) * length * s + droop, h - 6 - math.cos(lean) * length * s))
        for side, shade in ((-1, 0.86), (1, 1.10)):
            outline = []
            for j, (x, y) in enumerate(points):
                s = j / steps
                half = width * (min(1, s * 6 + 0.35)) * (1 - s**2.5)
                outline.append((x + side * half, y + side * half * 0.35))
            color = tuple(int(255 * min(1, (c * shade) ** 0.8)) for c in base) + (255,)
            draw.polygon([(x * k, y * k) for x, y in points + outline[::-1]], fill=color)
    rib = [(0, h - 13), (w * 0.9, h - 6), (w, h), (0, h)]
    draw.polygon([(x * k, y * k) for x, y in rib], fill=(150, 152, 78, 255))
    image = image.resize((w, h), Image.LANCZOS)
    return np.asarray(image).astype(np.float32) / 255

def banana():
    """A whole banana leaf lying along x, with the wind's tears in it."""
    w, h, k = CELL, CELL // 2, 2
    y, x = np.mgrid[0 : h * k, 0 : w * k].astype(np.float32)
    u, v = x / (w * k), (y / (h * k) - 0.5) * 2
    half = 0.93 * np.clip(np.sin(np.pi * np.clip(u * 0.97 + 0.015, 0, 1)) ** 0.42, 0, 1)
    slant = u - np.abs(v) * 0.10
    veins = 0.5 + 0.5 * np.sin(slant * 2 * np.pi * 95)
    broad = np.interp(slant, np.linspace(-0.2, 1.1, 60), rng.uniform(0.80, 1.12, 60))
    shade = (0.90 + 0.13 * veins) * broad
    color = np.dstack([0.235 * shade, 0.40 * shade, 0.085 * shade]) ** 0.85
    edge = np.clip((np.abs(v) / np.maximum(half, 1e-3) - 0.90) / 0.1, 0, 1) * rng.uniform(0.7, 1)
    color = color * (1 - edge[..., None] * 0.7) + np.array([0.42, 0.34, 0.14]) * edge[..., None] * 0.7
    rib = np.clip(1.4 - np.abs(v) / (0.035 * (1.15 - u)), 0, 1)[..., None]
    color = color * (1 - rib) + np.array([0.60, 0.66, 0.33]) * rib
    alpha = (np.abs(v) < half).astype(np.float32)
    for _ in range(26):
        at, side = rng.uniform(0.08, 0.95), rng.choice([-1, 1])
        depth, gap = rng.uniform(0.15, 0.85), rng.uniform(0.002, 0.009)
        inside = 1 - depth
        reach = np.clip((v * side - inside) / depth, 0, 1)
        alpha[(np.abs(slant - at) < gap * reach) & (v * side > inside)] = 0
    image = np.dstack([color, alpha])
    image = Image.fromarray((np.clip(image, 0, 1) * 255).astype(np.uint8), "RGBA").resize((w, h), Image.LANCZOS)
    return np.asarray(image).astype(np.float32) / 255

def spread_color(image):
    """Fills the see-through parts with nearby colour, so mipmaps have no dark rims."""
    rgb, alpha = image[..., :3] * image[..., 3:], image[..., 3:]
    out, known = rgb.copy(), alpha.copy()
    for radius in (2, 6, 18, 60, 200):
        def blur(a):
            for axis in (0, 1):
                pad = [(radius + 1, radius) if i == axis else (0, 0) for i in range(3)]
                total = np.cumsum(np.pad(a, pad, mode="edge"), axis=axis, dtype=np.float64)
                size = 2 * radius + 1
                ahead = np.take(total, range(size, total.shape[axis]), axis=axis)
                behind = np.take(total, range(total.shape[axis] - size), axis=axis)
                a = ((ahead - behind) / size).astype(np.float32)
            return a

        a, c = blur(alpha), blur(rgb)
        missing = known < 0.02
        fill = np.where(a > 1e-4, c / np.maximum(a, 1e-4), 0)
        out = np.where(missing & (a > 1e-4), fill, out)
        known = np.where(missing & (a > 1e-4), 1, known)
    solid = alpha > 0.02
    out = np.where(solid, image[..., :3], out)
    return np.dstack([out, alpha])

if __name__ == "__main__":
    OUT.mkdir(parents=True, exist_ok=True)
    color = np.zeros((CELL * 2, CELL * 2, 4), np.float32)
    normal = np.full((CELL * 2, CELL * 2, 3), (0.5, 0.5, 1.0), np.float32)
    twigs = [
        ("shrub_04", {"shrub_04"}, (0.27, 0.394)),
        ("shrub_04", {"shrub_04"}, (0.397, 0.6)),
        ("pachira_aquatica_01", {"pachira_aquatica_01_leaves_d", "pachira_aquatica_01_bark_d"}, None),
    ]
    for i, (asset, parts, across) in enumerate(twigs):
        c, n = twig(asset, parts, across)
        place = np.s_[i // 2 * CELL : (i // 2 + 1) * CELL, i % 2 * CELL : (i % 2 + 1) * CELL]
        if asset == "shrub_04":
            # From a dry-climate olive to the green of wet tropics; bark stays.
            leaf = np.clip((c[..., 1:2] - c[..., :1]) * 12 + 0.6, 0, 1)
            c[..., :3] *= 1 + leaf * (np.array([0.70, 1.02, 0.50]) - 1)
        color[place], normal[place] = c, n
    half = CELL // 2
    color[CELL : CELL + half, CELL:] = banana()
    color[CELL + half :, CELL:] = frond()
    color = spread_color(color)
    normal = np.where(color[..., 3:] > 0.02, normal, (0.5, 0.5, 1.0))
    Image.fromarray((np.clip(color, 0, 1) * 255 + 0.5).astype(np.uint8), "RGBA").save(
        OUT / "foliage_color.webp", quality=88, alpha_quality=95, exact=True
    )
    Image.fromarray((np.clip(normal, 0, 1) * 255 + 0.5).astype(np.uint8), "RGB").save(
        OUT / "foliage_normal.webp", quality=85
    )
