"""Small toolbox for modelling smooth shapes as signed distance functions.

A shape is a function of an (n, 3) array of points that is negative inside.
Meshes get their normals from the function itself, so reflections run cleanly
over curved panels even after the mesh has been thinned out.
"""

import bpy
import numpy as np
from skimage.measure import marching_cubes


def smooth_max(a, b, r):
    """Intersection with an edge rounded over about r metres."""
    h = np.clip(0.5 - 0.5 * (b - a) / r, 0, 1)
    return b + (a - b) * h + r * h * (1 - h)


def smooth_min(a, b, r):
    return -smooth_max(-a, -b, r)


def smooth_all(parts, r):
    out = parts[0]
    for p in parts[1:]:
        out = smooth_max(out, p, r)
    return out


def box(center, half, r=0.01, turn=None):
    """Rounded box. `turn` is a rotation about the x axis in radians."""
    center, half = np.array(center, float), np.array(half, float)

    def f(p):
        q = p - center
        if turn:
            c, s = np.cos(turn), np.sin(turn)
            q = np.stack([q[:, 0], c * q[:, 1] + s * q[:, 2], -s * q[:, 1] + c * q[:, 2]], 1)
        d = np.abs(q) - (half - r)
        return np.linalg.norm(np.maximum(d, 0), axis=1) + np.minimum(d.max(1), 0) - r

    return f


def capsule(a, b, ra, rb=None):
    a, b = np.array(a, float), np.array(b, float)
    rb = ra if rb is None else rb

    def f(p):
        t = np.clip((p - a) @ (b - a) / ((b - a) @ (b - a)), 0, 1)
        return np.linalg.norm(p - a - t[:, None] * (b - a), axis=1) - (ra + (rb - ra) * t)

    return f


def cylinder(center, axis, radius, half, r=0.004):
    center = np.array(center, float)
    others = [i for i in range(3) if i != axis]

    def f(p):
        q = p - center
        d = np.stack([np.linalg.norm(q[:, others], axis=1) - radius + r, np.abs(q[:, axis]) - half + r], 1)
        return np.linalg.norm(np.maximum(d, 0), axis=1) + np.minimum(d.max(1), 0) - r

    return f


def torus(center, axis, radius, tube):
    center = np.array(center, float)
    others = [i for i in range(3) if i != axis]

    def f(p):
        q = p - center
        return np.hypot(np.linalg.norm(q[:, others], axis=1) - radius, q[:, axis]) - tube

    return f


def union(*shapes, r=0.0):
    def f(p):
        out = shapes[0](p)
        for s in shapes[1:]:
            out = smooth_min(out, s(p), r) if r else np.minimum(out, s(p))
        return out

    return f


def minus(shape, *holes, r=0.01):
    def f(p):
        out = shape(p)
        for h in holes:
            out = smooth_max(out, -h(p), r)
        return out

    return f


def gradient(f, p, step=0.002):
    g = np.stack([f(p + d) - f(p - d) for d in np.eye(3) * step], 1)
    return g / np.maximum(np.linalg.norm(g, axis=1, keepdims=True), 1e-9)


def near_surface(f, axes, shape, cell, step=5):
    """Values of f on a grid. Blocks far from the surface get one value."""
    middles = [a[::step] + (step - 1) / 2 * cell for a in axes]
    blocks = np.stack(np.meshgrid(*middles, indexing="ij"), -1).reshape(-1, 3)
    coarse = np.concatenate([f(part) for part in np.array_split(blocks, len(blocks) // 200000 + 1)])
    # Shapes may be up to twice as steep as a true distance.
    near = np.abs(coarse) < 2.0 * np.sqrt(3) * step / 2 * cell
    grid = [len(m) for m in middles]
    spread = lambda a: a.reshape(grid).repeat(step, 0).repeat(step, 1).repeat(step, 2)[: shape[0], : shape[1], : shape[2]]
    values = spread(coarse.astype(np.float32)).copy()
    at = np.argwhere(spread(near))
    for part in np.array_split(at, len(at) // 200000 + 1):
        points = np.stack([axes[i][part[:, i]] for i in range(3)], 1)
        values[tuple(part.T)] = f(points)
    return values


def mesh(f, low, high, cell, triangles=None, inwards=False):
    """Points, triangles and normals of the surface f = 0."""
    axes = [np.arange(a, b + cell, cell) for a, b in zip(low, high)]
    shape = [len(a) for a in axes]
    values = near_surface(f, axes, shape, cell)
    points, faces, _, _ = marching_cubes(values, 0.0, spacing=(cell,) * 3)
    points = points + np.array(low, float)
    if triangles and len(faces) > triangles:
        points, faces = thin_out(points, faces, triangles)
    # Pull the points back onto the true surface.
    for _ in range(3):
        points = points - gradient(f, points) * f(points)[:, None].clip(-cell / 2, cell / 2)
    normals = gradient(f, points)
    across = np.cross(points[faces[:, 1]] - points[faces[:, 0]], points[faces[:, 2]] - points[faces[:, 0]])
    flipped = (across * normals[faces].mean(1)).sum(1) < 0
    faces[flipped] = faces[flipped][:, ::-1]
    if inwards:
        faces, normals = faces[:, ::-1], -normals
    return points, faces, normals


def thin_out(points, faces, triangles):
    m = bpy.data.meshes.new("thin")
    m.from_pydata(points.tolist(), [], faces.tolist())
    o = bpy.data.objects.new("thin", m)
    bpy.context.scene.collection.objects.link(o)
    modifier = o.modifiers.new("thin", "DECIMATE")
    modifier.ratio = triangles / len(faces)
    done = o.evaluated_get(bpy.context.evaluated_depsgraph_get()).to_mesh()
    done.calc_loop_triangles()
    points = np.empty(len(done.vertices) * 3)
    done.vertices.foreach_get("co", points)
    faces = np.empty(len(done.loop_triangles) * 3, np.int64)
    done.loop_triangles.foreach_get("vertices", faces)
    bpy.data.objects.remove(o)
    return points.reshape(-1, 3), faces.reshape(-1, 3)
