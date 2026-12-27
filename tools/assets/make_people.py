"""Builds the people of the game from the CC0 base mesh and assets of MakeHuman.

python -I make_people.py --assets SYSTEM_ASSETS --mpfb MPFB/src/mpfb/data

Only data is read from both folders; no code of them is run or copied. The
rest pose of the result is the person at the wheel, and every bone has the
axes of the car, so a hand can follow the wheel with plain rotations.
"""

import argparse
import gzip
import json
import struct
import tomllib
from concurrent.futures import ThreadPoolExecutor
from copy import copy
from pathlib import Path

import bpy
import numpy as np
from PIL import Image, ImageDraw
from scipy import ndimage, sparse
from scipy.optimize import minimize
from scipy.spatial import cKDTree
from scipy.spatial.transform import Rotation, Slerp

HERE = Path(__file__).resolve().parent
GODOT = HERE.parents[1] / "godot"
BODY_VERTICES = 13380
SIDES = ("L", "R")
# Small bones that never move on their own go into the one above them.
KEPT = ["root", *(f"spine0{i}" for i in range(5, 0, -1)), "neck01", "neck02", "head"]
for side in SIDES:
    KEPT += [
        f"{name}.{side}"
        for name in ["clavicle", "shoulder01", "upperarm01", "upperarm02", "lowerarm01"]
        + ["lowerarm02", "wrist", "upperleg01", "upperleg02", "lowerleg01", "foot"]
        + [f"finger{f}-{j}" for f in range(1, 6) for j in range(1, 4)]
    ]


def unit(v):
    return v / np.linalg.norm(v, axis=-1, keepdims=True)


def turn(axis, degrees):
    return Rotation.from_rotvec(np.asarray(axis, float) * np.radians(degrees)).as_matrix()


def to_car(v):
    """Decimetres with the face to +Z, to metres with the face to -Z."""
    return np.asarray(v, float) * [-0.1, 0.1, -0.1]


# ---------------------------------------------------------------- reading


def read_obj(path):
    points, uvs, faces = [], [], []
    group = "body"
    for line in open(path, encoding="utf-8"):
        word, *rest = line.split() or [""]
        if word == "v":
            points.append([float(x) for x in rest[:3]])
        elif word == "vt":
            uvs.append([float(x) for x in rest[:2]])
        elif word == "g":
            group = rest[0]
        elif word == "f" and not group.startswith(("joint", "helper")):
            corner = [[int(x) - 1 for x in c.split("/")[:2]] for c in rest]
            for i in range(1, len(corner) - 1):
                faces.append([corner[0], corner[i], corner[i + 1]])
    faces = np.array(faces)
    return np.array(points), np.array(uvs), faces[:, :, 0], faces[:, :, 1]


def read_target(path, count):
    moved = np.zeros((count, 3))
    with gzip.open(path, "rt") as lines:
        for line in lines:
            if line.strip() and line[0] != "#":
                i, *d = line.split()
                moved[int(i)] = [float(x) for x in d]
    return moved


class Worn:
    """Something fitted to the base mesh."""

    def __init__(self, folder, name, base, weights):
        root = folder / name
        self.points, self.uvs, self.faces, self.uv_faces = read_obj(next(root.glob("*.obj")))
        scale, index, share, away, hidden = np.ones(3), [], [], [], []
        mode = None
        for line in open(next(root.glob("*.mhclo")), encoding="utf-8"):
            word = line.split()
            if not word or line[0] == "#":
                continue
            if word[0].endswith("_scale"):
                a, b, size = int(word[1]), int(word[2]), float(word[3])
                axis = "xyz".index(word[0][0])
                scale[axis] = abs(base[a, axis] - base[b, axis]) / size
            elif word[0] in ("verts", "delete_verts"):
                mode = word[0]
            elif mode == "verts" and word[0][0].isdigit():
                n = [float(x) for x in word]
                if len(n) == 1:
                    n = [n[0]] * 3 + [1, 0, 0, 0, 0, 0]
                index.append(n[:3])
                share.append(n[3:6])
                away.append(n[6:9])
            elif mode == "delete_verts":
                line = line.replace(" - ", "-")
                for part in line.split():
                    a, _, b = part.partition("-")
                    hidden += range(int(a), int(b or a) + 1)
        index = np.array(index, int)
        share = np.array(share)
        self.points = np.einsum("ij,ijk->ik", share, base[index]) + np.array(away) * scale
        w = np.einsum("ij,ijk->ik", np.clip(share, 0, None), weights[index])
        self.weights = w / w.sum(1, keepdims=True)
        self.hidden = np.array(hidden, int)


# ------------------------------------------------------------------ shape


def shape_of(who, data):
    points, uvs, faces, uv_faces = read_obj(data / "3dobjs/base.obj")
    count = len(points)
    folder = data / "targets"
    ages = {"young": 1 - who["old"], "old": who["old"]}

    def split(value, low, high):
        a = abs(value - 0.5) * 2
        return {"average": 1 - a, high if value > 0.5 else low: a}

    macro = folder / "macrodetails"
    for age, a in ages.items():
        for race, r in who["races"].items():
            points += a * r * read_target(macro / f"{race}-{who['sex']}-{age}.target.gz", count)
        for muscle, m in split(who["muscle"], "min", "max").items():
            for weight, w in split(who["weight"], "min", "max").items():
                share = a * m * w
                if share < 1e-4:
                    continue
                name = f"{who['sex']}-{age}-{muscle}muscle-{weight}weight"
                points += share * read_target(macro / f"universal-{name}.target.gz", count)
                tall = who["height"]
                end = "maxheight" if tall > 0 else "minheight"
                file = macro / "height" / f"{name}-{end}.target.gz"
                points += share * abs(tall) * read_target(file, count)
    for name, share in who["shape"].items():
        points += share * read_target(folder / f"{name}.target.gz", count)
    return points, uvs, faces, uv_faces


class Bones:
    def __init__(self, data, points):
        rig = json.loads((data / "rigs/standard/rig.default.json").read_text())
        groups = json.loads((data / "mesh_metadata/basemesh_vertex_groups.json").read_text())

        def place(end):
            if end["strategy"] == "CUBE":
                spans = groups[end["cube_name"]]
                i = np.concatenate([np.arange(a, b + 1) for a, b in spans])
            elif end["strategy"] == "MEAN":
                i = end["vertex_indices"]
            else:
                i = [end["vertex_index"]]
            return to_car(points[i].mean(0))

        self.names, self.parent, head, tail = [], [], [], []
        above = {name: bone["parent"] for name, bone in rig.items()}
        for name in KEPT:
            up = above[name]
            while up and up not in KEPT:
                up = above[up]
            self.names.append(name)
            self.parent.append(self.names.index(up) if up else -1)
            head.append(place(rig[name]["head"]))
            tail.append(place(rig[name]["tail"]))
        self.head, self.tail = np.array(head), np.array(tail)
        table = json.loads((data / "rigs/standard/weights.default.json").read_text())["weights"]
        self.weights = np.zeros((len(points), len(KEPT)))
        for name, pairs in table.items():
            if not pairs:
                continue
            while name not in KEPT:
                name = above[name]
            i, w = np.array(pairs).T
            np.add.at(self.weights[:, self.names.index(name)], i.astype(int), w)
        self.weights /= np.maximum(self.weights.sum(1, keepdims=True), 1e-9)
        self.turned = {}
        self.at = np.zeros(3)

    def index(self, name):
        return self.names.index(name)

    def solve(self):
        """Rotation and position of the head of every bone."""
        r = np.zeros((len(self.names), 3, 3))
        p = np.zeros((len(self.names), 3))
        for i, name in enumerate(self.names):
            up = self.parent[i]
            r[i] = self.turned.get(name, r[up] if up >= 0 else np.eye(3))
            p[i] = p[up] + r[up] @ (self.head[i] - self.head[up]) if up >= 0 else self.at
        return r, p

    def tip(self, name, r, p):
        i = self.index(name)
        return p[i] + r[i] @ (self.tail[i] - self.head[i])

    def bend(self, points, weights):
        r, p = self.solve()
        moved = np.einsum("bij,nbj->nbi", r, points[:, None] - self.head[None]) + p
        return np.einsum("nb,nbi->ni", weights, moved)


# ------------------------------------------------------------------- pose


def reach(bones, upper, lower, end, goal, swing, hint):
    """Two joints that bring the end to the goal. Returns their rotations."""
    r, p = bones.solve()
    a, b, c = (bones.head[bones.index(n)] for n in (upper, lower, end))
    start = p[bones.index(upper)]
    long, short = np.linalg.norm(b - a), np.linalg.norm(c - b)
    way = goal - start
    far = np.linalg.norm(way)
    limit = (long + short) * 0.995
    if far > limit:
        print(f"  {end} is {far - limit:.3f} m out of reach")
        way *= limit / far
        far = limit
    way = way / far
    side = unit(hint - way * (hint @ way))
    side = turn(way, swing) @ side
    x = (far**2 + long**2 - short**2) / (2 * far)
    joint = start + way * x + side * np.sqrt(max(long**2 - x**2, 0))
    goal = start + way * far

    def aim(rest, aimed, rest_side, aimed_side):
        def frame(f, s):
            f = unit(f)
            s = unit(s - f * (s @ f))
            return np.stack([f, s, np.cross(f, s)], 1)

        return frame(aimed, aimed_side) @ frame(rest, rest_side).T

    # The joint bends in the plane it bends in when standing, or outwards.
    rest_side = b - (a + (c - a) * ((b - a) @ (c - a)) / ((c - a) @ (c - a)))
    if np.linalg.norm(rest_side) < 0.004:
        rest_side = np.array([0.0, 0.0, 1.0]) if "arm" in upper else np.array([0.0, 0, -1.0])
    one = aim(b - a, joint - start, rest_side, side)
    two = aim(c - b, goal - joint, rest_side, side)
    return one, two


def half(a, b, share):
    pair = Rotation.from_matrix(np.stack([a, b]))
    return Slerp([0, 1], pair)(share).as_matrix()


def read_part(path, name):
    """Points of one part of a car, in the car."""
    data = path.read_bytes()
    size = struct.unpack("<I", data[12:16])[0]
    g, blob = json.loads(data[20 : 20 + size]), data[28 + size :]
    node = next(n for n in g["nodes"] if n.get("name") == name)
    found = []
    for primitive in g["meshes"][node["mesh"]]["primitives"]:
        a = g["accessors"][primitive["attributes"]["POSITION"]]
        v = g["bufferViews"][a["bufferView"]]
        start = v.get("byteOffset", 0) + a.get("byteOffset", 0)
        stride = (v.get("byteStride", 12), 4)
        found.append(np.ndarray((a["count"], 3), "f4", blob, start, stride))
    return np.concatenate(found) + node.get("translation", [0, 0, 0])


class Cabin:
    """What a driver touches in a car, measured in its model."""

    def __init__(self, car):
        folder = GODOT / "assets/cars" / car
        fit = tomllib.loads((folder / "fit.toml").read_text())
        self.eyes, self.middle = np.array(fit["eyes"]), np.array(fit["steering_wheel"])
        ring = read_part(folder / "model.glb", "SteeringWheel")
        # At the top, away from the spokes and the thick parts for the thumbs.
        far = np.hypot(ring[:, 0], ring[:, 1])
        top = (np.abs(ring[:, 0]) < 0.4 * ring[:, 1]) & (far > 0.14)
        ring, far = ring[top], far[top]
        self.tube = float(np.ptp(ring[far > far.max() - 0.03][:, 2]) / 2)
        self.rim = float(far.max() - self.tube)
        # The carpet is one thickness everywhere, so its underside will do.
        inside = read_part(folder / "model.glb", "Cabin")
        self.floor = float(inside[:, 1].min())
        self.inside = np.concatenate([inside, read_part(folder / "model.glb", "Lining")])

        self.lever = self.find_lever()

    def find_lever(self):
        """The gear lever between the seats, as cabinkit.py builds it: from the
        middle of the car, at one place from the eyes."""
        start = np.array([0, self.eyes[1] - 0.79, self.eyes[2] - 0.16])
        p = self.inside - start
        near = (np.abs(p[:, 0]) < 0.05) & (p[:, 2] > -0.42) & (p[:, 2] < -0.16) & (p[:, 1] < 0.6)
        top = p[near][:, 1].max()
        if top > 0.42:
            kind, pivot, knob, wide = "manual", (0, 0.062, -0.235), (0, 0.480, -0.335), 0.07
        elif top > 0.335:
            kind, pivot, knob, wide = "manual", (0, 0.158, -0.235), (0, 0.326, -0.247), 0.07
        else:
            kind, pivot, knob, wide = "automatic", (0.006, 0.158, -0.205), (0.006, 0.290, -0.213), 0.04
        pivot, knob = np.array(pivot), np.array(knob)
        low = np.minimum(pivot, knob) - [wide, 0, 0.075]
        high = np.maximum(pivot, knob) + [wide, 0.09, 0.075]
        low[1] += 0.0125
        return {
            "kind": kind, "pivot": pivot + start, "knob": knob + start,
            "low": low + start, "high": high + start,
        }

    def over_head(self, hair):
        """Room above the hair, metres. Less than none if it is in the roof."""
        top = hair[:, 1].max()
        above = self.inside[self.inside[:, 1] > top - 0.25]
        crown = hair[hair[:, 1] > top - 0.10]
        near = cKDTree(above[:, [0, 2]]).query_ball_point(crown[:, [0, 2]], 0.05)
        room = [above[i, 1].min() - at[1] for i, at in zip(near, crown) if i]
        return min(room, default=1.0)


class Wheel:
    def __init__(self, cabin):
        self.middle = cabin.middle
        self.basis = turn([1, 0, 0], np.degrees(-0.42))
        # A little thicker than it is, for the soft skin.
        self.rim, self.tube = cabin.rim + 0.001, cabin.tube + 0.0045
        self.normal = self.basis[:, 2]
        self.curl = (88, 88, 88)

    def away(self, points):
        """Distance to the line in the middle of the tube of the rim."""
        q = (points - self.middle) @ self.basis
        return np.hypot(np.hypot(q[..., 0], q[..., 1]) - self.rim, q[..., 2])


def grip(bones, wheel, side, pose, fingers=True):
    sign = -1.0 if side == "L" else 1.0
    above = np.radians(pose["hands"][side == "R"])
    out = wheel.basis @ [sign * np.cos(above), np.sin(above), 0]
    along = wheel.basis @ [-sign * np.sin(above), np.cos(above), 0]
    middle = wheel.middle + out * wheel.rim
    tilt = np.radians(pose["palm"][side == "R"])
    palm = -(np.cos(tilt) * out + np.sin(tilt) * wheel.normal)
    along = turn(palm, -sign * pose["slant"][side == "R"]) @ along
    thumb = middle + along * 0.072 + wheel.normal * 0.027 - out * 0.012
    swing = sign * pose["elbows_out"][side == "R"]
    hold(bones, wheel, side, middle, along, palm, thumb, swing, pose["loose"][side == "R"], fingers)


class Knob:
    """Of a gear lever: what a hand can close around."""

    def __init__(self, middle):
        self.middle, self.tube = middle, 0.0265
        # A finger that misses the knob does not close any further, degrees.
        self.curl = (34, 46, 26)

    def away(self, points):
        return np.linalg.norm(points - self.middle, axis=-1)


def take_lever(bones, pose, lever):
    """The left hand on the gear lever. The body leans over if it is far."""
    before, knob = dict(bones.turned), Knob(lever["knob"])
    waist = bones.index("spine05")
    above = lambda i: i == waist or (bones.parent[i] >= 0 and above(bones.parent[i]))
    moving = [n for i, n in enumerate(bones.names) if above(i) and n not in ("neck02", "head")]
    for lean in np.arange(0, 38, 1.5):
        sway = turn(unit(np.array([-0.45, -0.5, 1.0])), lean)
        bones.turned = before | {n: sway @ before[n] for n in moving if n in before}
        _, p = bones.solve()
        way = knob.middle - p[bones.index("upperarm01.L")]
        # First gear is the farthest.
        high = (lever["knob"] - lever["pivot"])[1] * (lever["kind"] == "manual")
        first = np.array([-pose["throw"][0], 0, -pose["throw"][1]]) * high
        # The hand lies in line with the lower arm, a little lower.
        for _ in range(6):
            flat = unit(way * [1, 0, 1])
            pitch = np.degrees(np.arcsin(unit(way)[1])) - pose["lever_pitch"]
            pitch = np.radians(np.clip(pitch, -40, 8))
            ahead = flat * np.cos(pitch) + np.array([0, np.sin(pitch), 0])
            along = np.cross(flat, [0, 1, 0])
            palm = turn(ahead, pose["lever_roll"]) @ np.cross(ahead, along)
            along = np.cross(palm, ahead)
            thumb = knob.middle + along * (knob.tube + 0.011) + ahead * 0.018 + palm * 0.004
            grasp = along, palm, thumb, pose["lever_swing"], pose["lever_loose"]
            hold(bones, knob, "L", knob.middle, *grasp, False)
            _, p = bones.solve()
            way = p[bones.index("wrist.L")] - p[bones.index("lowerarm01.L")]
        wide = hold(bones, knob, "L", knob.middle + first, *grasp, False)
        if wide <= pose["lever_elbow"]:
            break
    wide = hold(bones, knob, "L", knob.middle, *grasp)
    print(f"  {lever['kind']} lever: leans {lean:.0f} degrees, elbow {wide:.0f}")
    turned, places = bones.solve()
    bones.turned = before
    return sway, turned, places


def hold(bones, thing, side, middle, along, palm, thumb_at, swing, loose, fingers=True):
    """Closes a hand around a thing at `middle`, with the palm that way and
    `along` from the little finger to the first. Returns the angle of the elbow."""
    sign = -1.0 if side == "L" else 1.0
    ahead = np.cross(along, palm) * -sign

    def rest(name):
        return bones.head[bones.index(f"{name}.{side}")]

    f = unit(rest("finger3-1") - rest("wrist"))
    s = rest("finger2-1") - rest("finger5-1")
    s = unit(s - f * (s @ f))
    n = np.cross(f, s) * -sign
    hand = np.stack([ahead, along, palm], 1) @ np.stack([f, s, n], 1).T
    long = np.linalg.norm(rest("finger3-1") - rest("wrist"))
    wrist = middle - ahead * long * 0.86 - palm * (thing.tube + 0.0165)

    arm = [f"{b}.{side}" for b in ("upperarm01", "upperarm02", "lowerarm01", "lowerarm02")]
    # The elbow hangs down and a little out.
    one, two = reach(
        bones, arm[0], arm[2], f"wrist.{side}", wrist,
        swing, np.array([0.0, -1.0, 0.25]),
    )
    bones.turned[arm[0]] = one
    bones.turned[arm[1]] = one
    _, p = bones.solve()
    a, b = (p[bones.index(f"{x}.{side}")] for x in ("upperarm01", "lowerarm01"))
    wide = np.degrees(np.arccos(unit(a - b) @ unit(wrist - b)))
    # Out of reach is worse than straight.
    wide += 1000 * max(np.linalg.norm(wrist - b) - np.linalg.norm(rest("wrist") - rest("lowerarm01")) - 0.002, 0)
    # Half of the turn of the hand happens in the lower arm.
    line = unit(two @ (rest("wrist") - rest("lowerarm01")))
    spin = Rotation.from_matrix(hand @ two.T).as_rotvec()
    twist = turn(line, np.degrees(spin @ line))
    bones.turned[arm[2]] = half(np.eye(3), twist, 0.35) @ two
    bones.turned[arm[3]] = half(np.eye(3), twist, 0.80) @ two
    bones.turned[f"wrist.{side}"] = hand
    if not fingers:
        return wide
    bend = Rotation.from_matrix(hand @ (twist @ two).T).magnitude()
    print(f"  wrist {side} bends {np.degrees(bend):.0f} degrees")

    # They start out straight, not from what they held before.
    for name in [n for n in bones.turned if n.startswith("finger") and n.endswith(side)]:
        del bones.turned[name]
    thick = {2: 0.0088, 3: 0.0090, 4: 0.0086, 5: 0.0076}
    share = np.linspace(0.15, 1, 8)[:, None]
    for (finger, radius), slack in zip(thick.items(), loose):
        for joint in range(1, 4):
            name = f"finger{finger}-{joint}.{side}"
            r, p = bones.solve()
            i = bones.index(name)
            rest_way = unit(bones.tail[i] - bones.head[i])
            hinge = unit(np.cross(rest_way, n))
            hinge = r[i] @ hinge
            best = r[i]
            for angle in np.arange(-15 if joint == 1 else 0, thing.curl[joint - 1], 1.0):
                new = turn(hinge, angle) @ r[i]
                line = p[i] + share * (new @ (bones.tail[i] - bones.head[i]))
                room = radius * (1.0 - 0.08 * joint) + slack * joint / 2
                if thing.away(line).min() < thing.tube + room:
                    break
                best = new
            bones.turned[name] = best

    # The thumb lies along the near side of the rim.
    names = [f"finger1-{j}.{side}" for j in range(1, 4)]
    r, _ = bones.solve()
    base = r[bones.index(names[0])]
    way = unit(bones.tail[bones.index(names[1])] - bones.head[bones.index(names[1])])
    hinge = unit(np.cross(way, n))

    def pose_thumb(x):
        first = Rotation.from_rotvec(x[:3]).as_matrix() @ base
        second = first @ turn(hinge, np.degrees(x[3]))
        third = second @ turn(hinge, np.degrees(x[4]))
        for name, matrix in zip(names, (first, second, third)):
            bones.turned[name] = matrix

    def cost(x):
        pose_thumb(x)
        r, p = bones.solve()
        total = 0.45 * (x[:3] @ x[:3]) + 0.6 * (x[3:] @ x[3:])
        total += 5 * np.clip(-x[3:], 0, None).sum() + 5 * np.clip(x[3:] - 0.45, 0, None).sum()
        for name, room in zip(names, (0.013, 0.0105, 0.0095)):
            i = bones.index(name)
            line = p[i] + share * (r[i] @ (bones.tail[i] - bones.head[i]))
            gap = (thing.away(line) - thing.tube - room) / 0.01
            total += 8 * (np.clip(-gap, 0, None) ** 2).sum()
            if name != names[0]:
                total += 0.4 * (np.clip(gap, 0, None) ** 2).mean()
        end = bones.tip(names[2], r, p)
        return total + 0.5 * np.sum(((end - thumb_at) / 0.02) ** 2)

    found = minimize(cost, np.zeros(5), method="Powell", options={"maxiter": 40})
    pose_thumb(found.x)
    print(f"  thumb {side} {found.x.round(2).tolist()} costs {found.fun:.2f}")
    return wide


def sit(bones, points, pose, cabin, home, down=0.0, knees=(0.0, 0.0), fingers=True):
    """Puts the person in a car. The pose is written for the car `home`, and
    all cars have the seat and the pedals in the same place from the eyes.
    `down` lowers the seat, and `knees` moves the left and the right one apart,
    in degrees."""
    bones.turned = {}
    wheel = Wheel(cabin)
    for name, degrees in pose["lean"].items():
        if name in bones.names:
            bones.turned[name] = turn([1, 0, 0], degrees)
    aside, over = pose["look"]
    for name, share in (("neck01", 0.3), ("neck02", 0.6), ("head", 1.0)):
        twist = turn([0, 1, 0], -aside * share) @ turn([0, 0, 1], -over * share)
        bones.turned[name] = twist @ bones.turned[name]
    bones.at = cabin.eyes + pose["hips"] - [0, down, 0]
    for side, foot, pitch in zip(SIDES, pose["feet"], pose["pitch"]):
        moved = cabin.eyes - home.eyes
        goal = np.array(foot) + [cabin.eyes[0], cabin.floor - home.floor, moved[2]]
        one, two = reach(
            bones, f"upperleg01.{side}", f"lowerleg01.{side}", f"foot.{side}", goal,
            -knees[0] if side == "L" else knees[1], np.array([-0.12 if side == "L" else 0.10, 1.0, -0.2]),
        )
        bones.turned[f"upperleg01.{side}"] = one
        bones.turned[f"upperleg02.{side}"] = one
        bones.turned[f"lowerleg01.{side}"] = two
        toe = turn([0, 1, 0], 8 if side == "L" else -6)
        bones.turned[f"foot.{side}"] = toe @ turn([1, 0, 0], pitch)
    for side, sign in zip(SIDES, (-1, 1)):
        ahead = turn([0, 1, 0], sign * pose["shoulders_forward"])
        r, _ = bones.solve()
        bones.turned[f"clavicle.{side}"] = ahead @ r[bones.index(f"clavicle.{side}")]
        grip(bones, wheel, side, pose, fingers)
    return wheel


def smoother(faces, count):
    pairs = np.concatenate([faces[:, [0, 1]], faces[:, [1, 2]], faces[:, [2, 0]]])
    pairs = np.concatenate([pairs, pairs[:, ::-1]])
    near = sparse.coo_matrix((np.ones(len(pairs)), pairs.T), (count, count)).tocsr()
    near.data[:] = 1
    return sparse.diags(1 / np.maximum(near.sum(1).A1, 1)) @ near


def normals_of(points, faces):
    a, b, c = (points[faces[:, i]] for i in range(3))
    flat = np.cross(b - a, c - a)
    out = np.zeros_like(points)
    for i in range(3):
        np.add.at(out, faces[:, i], flat)
    return unit(out + 1e-12)


def frames_of(points, faces):
    """A frame on every vertex, from its normal and one of its edges."""
    n = normals_of(points, faces)
    other = np.zeros(len(points), int)
    other[faces.ravel()] = np.roll(faces, -1, 1).ravel()
    e = points[other] - points
    e = unit(e - n * np.einsum("ij,ij->i", e, n)[:, None] + 1e-12)
    return np.stack([n, e, np.cross(n, e)], 2)


def bend_soft(bones, points, weights, faces, rounds):
    """Bends and gives folds back their volume: delta mush."""
    bent = bones.bend(points, weights)
    if not rounds:
        return bent
    near = smoother(faces, len(points))

    def calm(p):
        for _ in range(rounds):
            p = 0.5 * p + 0.5 * (near @ p)
        return p

    before, after = calm(points), calm(bent)
    detail = np.einsum("nji,nj->ni", frames_of(before, faces), points - before)
    return after + np.einsum("nij,nj->ni", frames_of(after, faces), detail)


def elbows(bones, wheel, side, angles):
    """How far the elbow opens with the hand turned so far around the wheel."""
    _, p = bones.solve()
    a, b, c = (p[bones.index(f"{n}.{side}")] for n in ("upperarm01", "lowerarm01", "wrist"))
    long, short = np.linalg.norm(b - a), np.linalg.norm(c - b)
    held = [turn(wheel.normal, x) @ (c - wheel.middle) + wheel.middle for x in angles]
    far = np.linalg.norm(np.array(held) - a, axis=1)
    cosine = (long**2 + short**2 - far**2) / (2 * long * short)
    return np.degrees(np.arccos(np.clip(cosine, -1, 1)))


def over_legs(bones, wheel, points, weights):
    """Room between the trousers and the lower half of the rim, metres, on the
    left and on the right."""
    legs = [i for i, b in enumerate(bones.names) if "leg" in b or b in ("root", "spine05")]
    mine = weights[:, legs].sum(1) > 0.7
    cloth = bones.bend(points[mine], weights[mine])
    found = []
    for angles in ((200, 270), (270, 341)):
        thigh = cloth[(cloth[:, 0] < wheel.middle[0]) == (angles[0] < 270)]
        near = cKDTree(thigh[:, [0, 2]])
        a = np.radians(np.arange(*angles, 4))[:, None]
        ring = np.cos(a) * wheel.basis[:, 0] + np.sin(a) * wheel.basis[:, 1]
        room = [
            at[1] - wheel.tube - thigh[i, 1].max()
            for at in wheel.middle + wheel.rim * ring
            if (i := near.query_ball_point(at[[0, 2]], 0.03))
        ]
        found.append(min(room, default=1.0))
    return found


def beside_seat(cabin, boxes):
    """What is around the legs: the cabin without the seat of the driver."""
    p = cabin.inside
    seat = [((p > low - 0.02) & (p < high + 0.02)).all(1) for low, high in boxes.reshape(-1, 2, 3)]
    return p[~np.any(seat, axis=0)]


def beside_legs(bones, walls, side):
    """Room between a leg and the console, dashboard and door, metres."""
    _, p = bones.solve()
    hip, knee, foot = (p[bones.index(f"{n}.{side}")] for n in ("upperleg01", "lowerleg01", "foot"))
    room = []
    for a, b, thick in ((hip + (knee - hip) * 0.4, knee, 0.068), (knee, knee + (foot - knee) * 0.75, 0.052)):
        share = np.clip((walls - a) @ (b - a) / ((b - a) @ (b - a)), 0, 1)[:, None]
        room.append(np.linalg.norm(walls - a - share * (b - a), axis=1).min() - thick)
    return min(room)


def fit_in(bones, points, pose, cabin, home, cloth, weights, hair):
    """Sits as at home, with the seat lower and the knees apart if the wheel is
    low. Takes the smallest change that leaves room."""
    limits = pose["elsewhere"]
    head = cabin.over_head(hair + cabin.eyes - home.eyes)
    least = np.ceil(max(limits["head"] - head, 0) * 100) / 100
    downs = np.arange(least, max(limits["down"], least) + 1e-6, 0.01)
    apart = np.arange(0, limits["knees"] + 1e-6, 3.0)
    walls = beside_seat(cabin, np.array(pose["seat_boxes"]) + cabin.eyes - home.eyes)
    tries = [(d, k, q) for d in downs for k in apart for q in apart]
    effort = lambda t: (t[0] / limits["down"]) ** 2 + (t[1] ** 2 + t[2] ** 2) / 2 / limits["knees"] ** 2
    tries.sort(key=effort)
    best = None
    for down in downs:
        if best and best[0][0] == 0 and (down / limits["down"]) ** 2 > best[0][1]:
            break
        # The knees do not matter to each other, so each side is looked at alone.
        found = []
        for knee in apart:
            wheel = sit(bones, points, pose, cabin, home, down, (knee, knee), fingers=False)
            rim = over_legs(bones, wheel, cloth, weights)
            found.append([(rim[i], beside_legs(bones, walls, side)) for i, side in enumerate(SIDES)])
        wide = max(elbows(bones, wheel, side, [0])[0] for side in SIDES)
        for t in tries:
            if t[0] != down:
                continue
            sides = [found[int(round(k / 3))][i] for i, k in enumerate(t[1:])]
            rim, wall = min(x[0] for x in sides), min(x[1] for x in sides)
            short = max(limits["room"] - rim, 0) * 10 + max(limits["wall"] - wall, 0) * 10
            short += max(wide - limits["elbow"], 0) / 20
            key = round(short, 6), effort(t)
            if best is None or key < best[0]:
                best = key, down, t[1:], rim, wall
    _, down, knees, room, wall = best
    wheel = sit(bones, points, pose, cabin, home, down, knees)
    follow = []
    for side, (low, high) in zip(SIDES, pose["follow"]):
        angles = np.arange(low, high + 1)
        bent = elbows(bones, wheel, side, angles) <= limits["reach"]
        # Always enough to hold on through a bend.
        bent |= np.abs(angles) <= 25
        far = angles[bent]
        follow.append([float(far.min()), float(far.max())])
    wide = [elbows(bones, wheel, side, [0])[0] for side in SIDES]
    print(f"  room over the head {(head + down) * 100:.1f} cm")
    print(f"  seat {down * 100:.0f} cm lower, knees {knees[0]:.0f} and {knees[1]:.0f} degrees, rim {room * 100:.1f} cm and walls {wall * 100:.1f} cm away, elbows {np.round(wide)}, follow {follow}")
    return down, follow


def draw_near(bones, points, pose, home):
    """Moves the seat to where the arms of this person are bent as they should."""
    hips, forward = np.array(pose["hips"]), pose["seat_forward"]
    for near in np.arange(-0.06, 0.20, 0.01):
        pose["hips"], pose["seat_forward"] = hips - [0, 0, near], round(float(forward + near), 3)
        wheel = sit(bones, points, pose, home, home, fingers=False)
        wide = max(elbows(bones, wheel, side, [0])[0] for side in SIDES)
        if wide < pose["elbow"]:
            break
    print(f"  seat {near * 100:.0f} cm nearer than that of the first driver, elbows {wide:.0f}")


def press(points, pose, sink):
    """The seat does not give way as much as the person does."""
    points = points.copy()
    move = pose["seat_forward"]
    for line, axis in ((pose["cushion"], 1), (pose["backrest"], 2)):
        (z0, y0), (z1, y1) = line
        z0, z1 = z0 - move, z1 - move
        if axis == 1:
            level = y0 + (points[:, 2] - z0) * (y1 - y0) / (z1 - z0) - sink
            deep = np.where((points[:, 2] > z0) & (points[:, 2] < z1 + 0.05), level - points[:, 1], 0)
            points[:, 1] += np.clip(deep, 0, 0.06)
        else:
            level = z0 + (points[:, 1] - y0) * (z1 - z0) / (y1 - y0) + sink
            points[:, 2] -= np.clip(points[:, 2] - level, 0, 0.06)
    return points


def tuck(skin, standing, cloth, cloth_standing, faces, room=0.006, end=0.035):
    """Skin that was under the cloth while standing stays under it."""
    away, near = cKDTree(cloth_standing).query(standing)
    n = normals_of(cloth_standing, faces)[near]
    under = np.einsum("ij,ij->i", standing - cloth_standing[near], n) < 0.002
    under &= away < 0.09
    # Not at the hem, where the arm comes out: cloth goes on around it there.
    once = np.sort(np.concatenate([faces[:, [0, 1]], faces[:, [1, 2]], faces[:, [2, 0]]]), 1)
    pairs, times = np.unique(once, axis=0, return_counts=True)
    hem = cloth_standing[np.unique(pairs[times == 1])]
    n = normals_of(cloth, faces)
    skin = skin.copy()
    tree = cKDTree(cloth)
    for _ in range(3):
        away, near = tree.query(skin, 6)
        high = np.einsum("nki,nki->nk", skin[:, None] - cloth[near], n[near])
        high = np.where(away < 0.05, high, -1).max(1)
        push = np.where(under & (high > -room), high + room, 0)
        skin -= n[near[:, 0]] * push[:, None]
    from_hem, _ = cKDTree(hem).query(standing)
    return skin, under & (from_hem > end)


# --------------------------------------------------------------- pictures


def linear(c):
    c = np.asarray(c, float) / 255
    return np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)


def display(c):
    c = np.clip(c, 0, 1)
    return np.where(c <= 0.0031308, c * 12.92, 1.055 * c ** (1 / 2.4) - 0.055) * 255


def picture(path, mode="RGB", size=None):
    image = Image.open(path).convert(mode)
    if size:
        image = image.resize((size, size), Image.LANCZOS)
    return np.asarray(image, float)


def save(array, path, quality=88):
    path.parent.mkdir(parents=True, exist_ok=True)
    image = Image.fromarray(np.clip(np.round(array), 0, 255).astype(np.uint8))
    image.save(path, quality=quality, method=6, exact=True)
    print(f"  {path.name} {image.size[0]}x{image.size[1]} {path.stat().st_size / 1e6:.2f} MB")


def bumps(height, strength):
    dy, dx = np.gradient(height)
    n = unit(np.stack([-dx * strength, dy * strength, np.ones_like(height)], 2))
    return n * 127.5 + 127.5


def covered(uvs, uv_faces, size):
    """Which pixels a set of triangles uses."""
    image = Image.new("L", (size, size))
    draw = ImageDraw.Draw(image)
    for t in uv_faces:
        draw.polygon([(u * size, (1 - v) * size) for u, v in uvs[t]], fill=255)
    return np.asarray(image) > 0


def paint_skin(who, assets, out, face_at, brows, sheet, roots):
    source = next((assets / "skins" / who["wear"]["skin"]).glob("*diffuse*.png"))
    color = linear(picture(source))
    # The dark skin has short hair painted on; its darkness is the mask here.
    source = assets / "skins/middleage_african_male/middleage_darkskinned_male_diffuse.png"
    grown = ndimage.gaussian_filter(picture(source, "L"), 1.2)
    rows, columns = face_at
    window = np.zeros(grown.shape, bool)
    window[rows, columns] = True
    window = ndimage.binary_dilation(window, iterations=8)
    grown = np.clip((62 - grown) / 34, 0, 1) * window
    face = color[rows, columns][grown[rows, columns] < 0.05]
    mean = np.median(face, axis=0)
    want = linear(who["colors"]["skin"])
    ratio = want / mean
    light = color.mean(2, keepdims=True) / mean.mean()
    # The hands of the source are lighter than its face.
    color = color * ratio * np.clip(light, 0.05, 2) ** 0.25
    grey = display(color).mean(2)
    fine = grey - ndimage.gaussian_filter(grey, 5)
    hair = linear(who["colors"]["hair"]) * 1.2
    grown = np.maximum(grown * who["colors"].get("stubble", 1.0), roots * 0.85)[..., None] * 0.92
    color = color * (1 - grown) + hair * grown
    ink, shade = brows
    color = color * (1 - ink) + shade * ink
    # Nothing of the sheet outside the body is kept, such as the stamp of its maker.
    color = np.where(sheet[..., None], color, linear(who["colors"]["skin"]))
    save(display(color), out / "skin_color.webp", 90)
    rng = np.random.default_rng(7)
    pores = ndimage.gaussian_filter(rng.standard_normal(grey.shape), 0.9, mode="wrap")
    pores = np.minimum(pores / pores.std(), 0.4)
    # Lips and the lines of the face shine a little more than the rest.
    rough = 0.60 - np.clip(fine, -12, 12) / 12 * 0.08
    rough = np.where(grown[..., 0] > 0.3, 0.85, rough)
    save(np.dstack([rough * 255] * 3), out / "skin_rough.webp", 80)
    height = np.clip(ndimage.gaussian_filter(fine, 0.8), -10, 10) * 0.7 + pores * 0.35
    save(bumps(height, 0.05), out / "skin_normal.webp", 90)


def print_hairline(hair, file, skin, uvs, faces, uv_faces, size=2048):
    """How much of the skin is close under the hair: the roots of its edge."""
    steps = 20
    i, j = np.mgrid[0:steps, 0:steps]
    keep = i + j < steps
    grid = np.stack([i[keep], j[keep], steps - i[keep] - j[keep]], 1) / steps
    # Only where the picture of the hair is not clear.
    solid = picture(file, "RGBA", 1024)[..., 3] > 128
    u, v = np.einsum("gi,tij->tgj", grid[::3], hair.uvs[hair.uv_faces]).reshape(-1, 2).T
    seen = solid[np.clip((1 - v) * 1024, 0, 1023).astype(int), np.clip(u * 1024, 0, 1023).astype(int)]
    strands = np.einsum("gi,tij->tgj", grid[::3], to_car(hair.points)[hair.faces])
    tree = cKDTree(strands.reshape(-1, 3)[seen])
    at = np.einsum("gi,tij->tgj", grid, skin[faces]).reshape(-1, 3)
    uv = np.einsum("gi,tij->tgj", grid, uvs[uv_faces]).reshape(-1, 2)
    away, _ = tree.query(at, distance_upper_bound=0.05)
    x = np.clip(uv[:, 0] * size, 0, size - 1).astype(int)
    y = np.clip((1 - uv[:, 1]) * size, 0, size - 1).astype(int)
    total, count = np.zeros((size, size)), np.zeros((size, size))
    np.add.at(total, (y, x), np.minimum(away, 0.05))
    np.add.at(count, (y, x), 1)
    count = ndimage.gaussian_filter(count, 2)
    away = np.where(count > 1e-3, ndimage.gaussian_filter(total, 2) / np.maximum(count, 1e-3), 1)
    rng = np.random.default_rng(5)
    # Short strokes that run from the hair to the face, which is along x.
    noise = ndimage.gaussian_filter(rng.standard_normal((size, size)), (0.7, 3.0))
    edge = 0.0050 + 0.0018 * noise / noise.std()
    return np.clip((edge - away) / 0.004, 0, 1)


def print_brows(who, worn, file, points, skin, uvs, faces, uv_faces, size=2048):
    """The brows as part of the picture of the skin."""
    middle = cKDTree(skin[faces].mean(1))
    _, near = middle.query(points)
    a, b, c = (skin[faces[near, i]] for i in range(3))
    # Where each corner of the brows lies on the triangle under it.
    e, f, g = b - a, c - a, points - a
    ee, ef, ff = (np.einsum("ij,ij->i", *p) for p in ((e, e), (e, f), (f, f)))
    eg, fg = np.einsum("ij,ij->i", e, g), np.einsum("ij,ij->i", f, g)
    under = ee * ff - ef * ef
    v, w = (ff * eg - ef * fg) / under, (ee * fg - ef * eg) / under
    share = np.stack([1 - v - w, v, w], 1)
    on_skin = np.einsum("ni,nij->nj", share, uvs[uv_faces[near]])
    ink = picture(file, "RGBA")
    steps = 48
    i, j = np.mgrid[0:steps, 0:steps]
    keep = i + j < steps
    grid = np.stack([i[keep], j[keep], steps - i[keep] - j[keep]], 1) / steps
    from_uv = np.einsum("gi,tij->tgj", grid, worn.uvs[worn.uv_faces]).reshape(-1, 2)
    to_uv = np.einsum("gi,tij->tgj", grid, on_skin[worn.faces]).reshape(-1, 2)

    def pixel(uv, wide, high):
        x = np.clip(uv[:, 0] * wide, 0, wide - 1).astype(int)
        y = np.clip((1 - uv[:, 1]) * high, 0, high - 1).astype(int)
        return y, x

    alpha = ink[..., 3][pixel(from_uv, *ink.shape[1::-1])] / 255
    total, count = np.zeros((size, size)), np.zeros((size, size))
    at = pixel(to_uv, size, size)
    np.add.at(total, at, alpha)
    np.add.at(count, at, 1)
    solid = ndimage.gaussian_filter(total, 0.6) / np.maximum(ndimage.gaussian_filter(count, 0.6), 0.05)
    return (np.clip(solid * 1.6, 0, 1) ** 0.7)[..., None] * 0.92, linear(who["colors"].get("brows", who["colors"]["hair"])) * 1.3


def kawung(size, tile):
    """Our own drawing of the old kawung pattern: four petals around a point."""
    y, x = np.mgrid[0:size, 0:size] / tile
    x, y = (x + y) / 2, (x - y) / 2
    x, y = x % 1, y % 1
    corners = np.sort([np.hypot(x - i, y - j) for i in (0, 1) for j in (0, 1)], axis=0)
    petal = np.clip((0.665 - corners[1]) * tile / 3, 0, 1)
    # A line along each petal, and a dot where four of them meet.
    vein = np.minimum(np.minimum(x, 1 - x), np.minimum(y, 1 - y)) < 0.022
    vein &= (np.abs(corners[0] - 0.5) < 0.0) | (corners[0] > 0.30)
    dot = np.clip((0.07 - np.hypot(x - 0.5, y - 0.5)) * tile / 3, 0, 1)
    return np.maximum(petal * ~vein, dot)


def paint_clothes(who, folder, out, shirt):
    color = picture(next(folder.glob("*_diffuse.png")), size=2048)
    shade = picture(next(folder.glob("*_ao.png")), "L", 2048)[..., None] / 255
    denim = linear(color)
    grey = denim.mean(2, keepdims=True)
    middle = np.median(grey[~shirt])
    rng = np.random.default_rng(3)
    weave = ndimage.gaussian_filter(rng.standard_normal(shirt.shape), 0.7)
    weave = 1 + 0.05 * (weave / weave.std())[..., None]
    trousers = linear(who["colors"]["trousers"]) * np.clip(grey / middle, 0.3, 1.9) ** 0.55
    # The print on the chest is left out: only the plain colour is used.
    cloth = linear(who["colors"]["shirt"]) * np.where(shirt[..., None], 1, 0)
    if "batik" in who["colors"]:
        print_on = kawung(shirt.shape[0], who["colors"]["tile"])[..., None]
        cloth = cloth * (1 - print_on) + linear(who["colors"]["batik"]) * print_on
    mixed = np.where(shirt[..., None], cloth, trousers) * weave * (0.35 + 0.65 * shade)
    save(display(mixed), out / "clothes_color.webp", 86)
    n = picture(next(folder.glob("*_normal.png")), size=2048)
    save(n, out / "clothes_normal.webp", 88)


def paint_alpha(source, tint, out, size, solid_share=1.0):
    p = picture(source, "RGBA", size)
    grey = p[..., :3].mean(2)
    solid = p[..., 3] > 20
    grey = grey / max(np.median(grey[solid]), 1)
    rgb = linear(tint) * np.clip(grey, 0.35, 3.0)[..., None]
    save(np.dstack([display(rgb), p[..., 3] * solid_share]), out, 88)


# ------------------------------------------------------------------- file


class Surface:
    def __init__(self, material, points, normals, uvs, faces, uv_faces, weights):
        key = np.stack([faces.ravel(), uv_faces.ravel()], 1)
        corner, index = np.unique(key, axis=0, return_inverse=True)
        self.material = material
        self.colors = None
        self.points, self.normals = points[corner[:, 0]], normals[corner[:, 0]]
        self.uvs = uvs[corner[:, 1]] * [1, -1] + [0, 1]
        self.faces = index.reshape(-1, 3)
        w = weights[corner[:, 0]]
        self.joints = np.argsort(-w, 1, kind="stable")[:, :4]
        w = np.take_along_axis(w, self.joints, 1)
        self.joints[w < 1e-4] = 0
        w[w < 1e-4] = 0
        self.weights = w / w.sum(1, keepdims=True)


def thin(surface, share):
    """Fewer triangles; bones and normals come from the nearest old corner."""
    mesh = bpy.data.meshes.new("thin")
    spots, same = np.unique(surface.points.round(6), axis=0, return_inverse=True)
    corners = same.ravel()[surface.faces]
    whole = (corners[:, 0] != corners[:, 1]) & (corners[:, 1] != corners[:, 2])
    whole &= corners[:, 0] != corners[:, 2]
    mesh.from_pydata(spots.tolist(), [], corners[whole].tolist())
    layer = mesh.uv_layers.new(name="uv")
    layer.data.foreach_set("uv", surface.uvs[surface.faces[whole]].astype("f4").ravel())
    item = bpy.data.objects.new("thin", mesh)
    bpy.context.scene.collection.objects.link(item)
    less = item.modifiers.new("less", "DECIMATE")
    less.ratio = share
    less.use_collapse_triangulate = True
    done = item.evaluated_get(bpy.context.evaluated_depsgraph_get()).to_mesh()
    points = np.array([v.co for v in done.vertices])
    faces = np.array([list(p.vertices) for p in done.polygons])
    uvs = np.empty(len(done.loops) * 2)
    done.uv_layers[0].data.foreach_get("uv", uvs)
    key = np.column_stack([faces.ravel(), uvs.reshape(-1, 2).round(5)])
    key, index = np.unique(key, axis=0, return_inverse=True)
    old, old_normals = surface.points, surface.normals
    surface.points, surface.uvs = points[key[:, 0].astype(int)], key[:, 1:]
    _, near = cKDTree(old).query(surface.points)
    surface.normals = old_normals[near]
    surface.joints, surface.weights = surface.joints[near], surface.weights[near]
    surface.faces = index.reshape(-1, 3)
    bpy.data.objects.remove(item)
    return surface


def write_seats(path, bones, points, pose, home, cloth, weights, hair):
    """How the person sits in every car: turns of the bones from the model."""
    rest, _ = bones.solve()
    rows = ["# Written by tools/assets/make_people.py; do not edit."]
    for car in sorted(p.parent.name for p in (GODOT / "assets/cars").glob("*/fit.toml")):
        fit = tomllib.loads((GODOT / "assets/cars" / car / "fit.toml").read_text())
        if "steering_wheel" not in fit:
            continue
        print(f" {car}")
        cabin = Cabin(car)
        down, follow = fit_in(bones, points, pose, cabin, home, cloth, weights, hair)
        turned, places = bones.solve()
        seat = np.array(pose["seat_boxes"]) + cabin.eyes - home.eyes
        rows += [
            "", f"[{car}]", f"hips = {places[0].round(4).tolist()}",
            f"slide = {[0.0, round(0.0 - float(down), 4), -pose['seat_forward']]}",
            f"seat = {seat.round(4).tolist()}", f"follow = {follow}", f"[{car}.turns]",
        ]
        def write(turned, chosen):
            for i, bone in enumerate(bones.names):
                change = Rotation.from_matrix(turned[i] @ rest[i].T)
                if chosen(bone) and change.magnitude() > 1e-3:
                    q = change.as_quat(canonical=True).round(4).tolist()
                    rows.append(f"{bone.replace('.', '_')} = {q}")

        write(turned, lambda bone: True)
        lever = cabin.lever
        sway, turned, held = take_lever(bones, pose, lever)
        lean = Rotation.from_matrix(sway).as_quat(canonical=True).round(4).tolist()
        rows += [f"[{car}.lever]", f"manual = {str(lever['kind'] == 'manual').lower()}"]
        rows += [f"{k} = {lever[k].round(4).tolist()}" for k in ("pivot", "knob", "low", "high")]
        wrist = held[bones.index("wrist.L")] - places[0]
        elbow = held[bones.index("lowerarm01.L")] - places[0]
        rows += [f"sway = {lean}", f"elbow = {elbow.round(4).tolist()}", f"wrist = {wrist.round(4).tolist()}"]
        moved = [cabin.eyes[0], cabin.floor - home.floor, cabin.eyes[2] - home.eyes[2]]
        clutch = np.array(pose["clutch"]) + moved
        rows += [f"clutch = {(clutch - places[0]).round(4).tolist()}", f"[{car}.lever.turns]"]
        write(turned, lambda bone: bone.startswith(("wrist", "finger")) and bone.endswith("L"))
    path.write_text("\n".join(rows) + "\n")


def write_glb(path, meshes, bones, heads):
    blob, views, accessors, materials = b"", [], [], []

    def add(array, kind, target=None):
        nonlocal blob
        code = {np.dtype("f4"): 5126, np.dtype("u2"): 5123, np.dtype("u1"): 5121}[array.dtype]
        data = array.tobytes()
        view = {"buffer": 0, "byteOffset": len(blob), "byteLength": len(data)}
        if target:
            view["target"] = target
        views.append(view)
        blob += data + b"\0" * (-len(data) % 4)
        entry = {"bufferView": len(views) - 1, "componentType": code, "type": kind}
        entry["count"] = array.size if kind == "SCALAR" else len(array)
        if kind == "VEC3":
            entry["min"], entry["max"] = array.min(0).tolist(), array.max(0).tolist()
        accessors.append(entry)
        return len(accessors) - 1

    nodes = []
    for i, name in enumerate(bones.names):
        up = bones.parent[i]
        at = heads[i] - (heads[up] if up >= 0 else 0)
        nodes.append({"name": name.replace(".", "_"), "translation": at.tolist()})
        children = [j for j, q in enumerate(bones.parent) if q == i]
        if children:
            nodes[-1]["children"] = children
    inverse = np.tile(np.eye(4, dtype="f4"), (len(heads), 1, 1))
    inverse[:, 3, :3] = -heads
    skin = {"joints": list(range(len(nodes))), "inverseBindMatrices": add(inverse, "MAT4")}
    skin["skeleton"] = 0
    roots, listed = [0], []
    for name, surfaces in meshes.items():
        primitives = []
        for s in surfaces:
            materials.append({"name": s.material})
            attributes = {
                "POSITION": add(s.points.astype("f4"), "VEC3", 34962),
                "NORMAL": add(s.normals.astype("f4"), "VEC3", 34962),
                "TEXCOORD_0": add(s.uvs.astype("f4"), "VEC2", 34962),
                "JOINTS_0": add(s.joints.astype("u1"), "VEC4", 34962),
                "WEIGHTS_0": add(s.weights.astype("f4"), "VEC4", 34962),
            }
            if s.colors is not None:
                attributes["COLOR_0"] = add(s.colors.astype("f4"), "VEC4", 34962)
            index = add(s.faces.astype("u2").ravel(), "SCALAR", 34963)
            primitives.append(
                {"attributes": attributes, "indices": index, "material": len(materials) - 1}
            )
        listed.append({"name": name, "primitives": primitives})
        nodes.append({"name": name, "mesh": len(listed) - 1, "skin": 0})
        roots.append(len(nodes) - 1)
    document = {
        "asset": {"version": "2.0", "generator": "tools/assets/make_people.py"},
        "scene": 0, "scenes": [{"nodes": roots}], "nodes": nodes, "meshes": listed,
        "skins": [skin], "materials": materials, "accessors": accessors,
        "bufferViews": views, "buffers": [{"byteLength": len(blob)}],
    }
    text = json.dumps(document, separators=(",", ":")).encode()
    text += b" " * (-len(text) % 4)
    size = 12 + 8 + len(text) + 8 + len(blob)
    with open(path, "wb") as f:
        f.write(struct.pack("<III", 0x46546C67, 2, size))
        f.write(struct.pack("<II", len(text), 0x4E4F534A) + text)
        f.write(struct.pack("<II", len(blob), 0x004E4942) + blob)


def own_hands(bones, skin, shown, bent, faces, weights, origin, pose):
    """The hands and a little of the arms, for the view of the driver."""
    _, p = bones.solve()
    full, gone = pose["seen"]
    surfaces = []
    for side in SIDES:
        wrist, elbow = (p[bones.index(f"{n}.{side}")] for n in ("wrist", "lowerarm01"))
        back = unit(elbow - wrist)
        own = [i for i, b in enumerate(bones.names) if b.endswith(side) and b[:3] in ("fin", "wri", "low")]
        own = [i for i in own if "leg" not in bones.names[i]]
        near = (weights[:, own].sum(1) > 0.5) & ((bent - wrist) @ back < gone)
        part = thin(skin(shown & near[faces].any(1), "hands"), pose["keep"]["hands"])
        behind = (part.points + origin - wrist) @ back
        clear = np.clip((gone - behind) / (gone - full), 0, 1)
        clear = clear * clear * (3 - 2 * clear)
        part.colors = np.column_stack([np.ones((len(clear), 3)), clear])
        fades = clear[part.faces].min(1) < 1
        # Only the arm is clear: fingers in front of each other need the depth.
        for material, mine in (("hands", ~fades), ("wrists", fades)):
            piece = copy(part)
            piece.material, piece.faces = material, part.faces[mine]
            surfaces.append(piece)
    return surfaces


def make(name, who, assets, data, out, pictures):
    print(name)
    points, uvs, faces, uv_faces = shape_of(who, data)
    bones = Bones(data, points)
    tall = np.ptp(points[:BODY_VERTICES, 1]) / 10
    print(f"  {tall:.3f} m tall")
    pose = who["pose"]
    home = Cabin(pose["car"])
    if who["moves_seat"]:
        draw_near(bones, points, pose, home)
    sit(bones, points, pose, home, home)
    wear = who["wear"]
    worn = {
        kind: Worn(assets / folder, item, points, bones.weights)
        for kind, folder, item in (
            ("clothes", "clothes", wear["clothes"]), ("shoes", "clothes", wear["shoes"]),
            ("hair", "hair", wear["hair"]), ("brows", "eyebrows", wear["brows"]),
            ("lashes", "eyelashes", wear["lashes"]), ("eyes", "eyes", "high-poly"),
        )
    }
    _, heads = bones.solve()
    origin = heads[0].copy()
    base = to_car(points)

    # Skin: what the clothes hide is left out, and so is the inside of the mouth.
    body = faces.max(1) < BODY_VERTICES
    faces, uv_faces = faces[body], uv_faces[body]
    bent = bend_soft(bones, base[:BODY_VERTICES], bones.weights[:BODY_VERTICES], faces, 4)
    # Hands keep their exact shape.
    hands = np.zeros(BODY_VERTICES)
    for i, bone in enumerate(bones.names):
        if bone.startswith(("finger", "wrist")):
            hands += bones.weights[:BODY_VERTICES, i]
    stiff = np.clip(hands, 0, 1)[:, None]
    plain = bones.bend(base[:BODY_VERTICES], bones.weights[:BODY_VERTICES])
    bent = bent * (1 - stiff) + plain * stiff
    clothes = worn["clothes"]
    clothes_at = to_car(clothes.points)
    clothes_bent = bend_soft(bones, clothes_at, clothes.weights, clothes.faces, 10)
    clothes_bent = press(clothes_bent, pose, 0.012)
    skin_normals = normals_of(bent, faces)
    bent, tucked = tuck(bent, base[:BODY_VERTICES], clothes_bent, clothes_at, clothes.faces, *who.get("tuck", ()))
    hidden = np.zeros(BODY_VERTICES, bool)
    for part in ("clothes", "shoes"):
        i = worn[part].hidden
        hidden[i[i < BODY_VERTICES]] = True
    shown = ~hidden[faces].all(1) & ~tucked[faces].all(1)
    up = bones.weights[:BODY_VERTICES]
    top = up[:, [bones.index("head"), bones.index("neck02")]].sum(1)
    is_head = top[faces].mean(1) > 0.5

    def skin(mask, material="skin"):
        f, t = faces[mask], uv_faces[mask]
        return Surface(material, bent - origin, skin_normals, uvs, f, t, up)

    def dress(kind, material, mask=None):
        w = worn[kind]
        p = clothes_bent if kind == "clothes" else bones.bend(to_car(w.points), w.weights)
        n = normals_of(p, w.faces)
        f, t = w.faces, w.uv_faces
        if mask is not None:
            f, t = f[mask], t[mask]
        return Surface(material, p - origin, n, w.uvs, f, t, w.weights)

    eyes = worn["eyes"]
    clear = (eyes.uvs[eyes.uv_faces] > [0.85, -1]).all((1, 2))
    clear &= (eyes.uvs[eyes.uv_faces][:, :, 1] < 0.15).all(1)
    # The clear shell in front of the eyes would only mirror the sky. Their back
    # is inside the head, and the socks in the trousers.
    middle = np.where(eyes.points[:, :1] > 0, 1, -1)
    deep = np.zeros(len(eyes.points))
    for one in (-1, 1):
        i = middle[:, 0] == one
        deep[i] = eyes.points[i, 2] - eyes.points[i, 2].mean()
    front = deep[eyes.faces].max(1) > 0.0
    shoes = worn["shoes"]
    low = shoes.points[shoes.faces][:, :, 1].min(1) < shoes.points[:, 1].min() + 1.15
    keep = pose["keep"]
    meshes = {
        "Head": [
            thin(skin(shown & is_head), keep["head"]),
            dress("eyes", "eye", ~clear & front),
            dress("lashes", "lashes"), dress("hair", "hair"),
        ],
        "Body": [
            thin(skin(shown & ~is_head), keep["arms"]), dress("clothes", "clothes"),
            thin(dress("shoes", "shoes", low), keep["shoes"]),
        ],
    }
    meshes["Hands"] = own_hands(bones, skin, shown, bent, faces, up, origin, pose)
    out.mkdir(parents=True, exist_ok=True)
    write_glb(out / "model.glb", meshes, bones, heads - origin)
    hair = bones.bend(to_car(worn["hair"].points), worn["hair"].weights)
    write_seats(
        out / "seats.toml", bones, points, pose, home, clothes_at, clothes.weights, hair
    )
    total = 0
    for part, surfaces in meshes.items():
        for s in surfaces:
            total += len(s.faces) if part != "Hands" else 0
            print(f"  {part} {s.material}: {len(s.faces)} triangles")
    print(f"  {total} triangles, {(out / 'model.glb').stat().st_size / 1e6:.2f} MB")
    if not pictures:
        return
    face = np.nonzero(covered(uvs, uv_faces[shown & is_head], 2048))
    brows = worn["brows"]
    file = next((assets / "eyebrows" / wear["brows"]).glob("*.png"))
    head = is_head & shown
    ink = print_brows(
        who, brows, file, to_car(brows.points), base[:BODY_VERTICES], uvs, faces[head], uv_faces[head]
    )
    skull = is_head & shown
    hair = next((assets / "hair" / wear["hair"]).glob("*diffuse.png"))
    roots = print_hairline(
        worn["hair"], hair, base[:BODY_VERTICES], uvs, faces[skull], uv_faces[skull]
    )
    sheet = ndimage.binary_dilation(covered(uvs, uv_faces, 2048), iterations=6)
    # The shirt is the upper part of the sheet.
    legs = [i for i, b in enumerate(bones.names) if "leg" in b or "foot" in b or b in ("root", "spine05")]
    is_shirt = clothes.weights[:, legs].sum(1)[clothes.faces].mean(1) < 0.5
    shirt = shirt_sheet(clothes, is_shirt)
    colors = who["colors"]
    lashes = next((assets / "eyelashes" / wear["lashes"]).glob("*.png"))
    with ThreadPoolExecutor(4) as pool:
        jobs = [
            pool.submit(paint_skin, who, assets, out, face, ink, sheet, roots),
            pool.submit(paint_clothes, who, assets / "clothes" / wear["clothes"], out, shirt),
            pool.submit(paint_alpha, hair, colors["hair"], out / "hair.webp", 1024),
            pool.submit(paint_alpha, lashes, [12, 10, 9], out / "lashes.webp", 512, 0.5),
            pool.submit(paint_eye, assets, out),
        ]
        for job in jobs:
            job.result()
    shoes = next((assets / "clothes" / wear["shoes"]).glob("*diffuse.png"))
    save(picture(shoes, size=512), out / "shoes.webp", 85)


def paint_eye(assets, out):
    eye = linear(picture(assets / "eyes/materials/brown_eye.png", size=1024))
    red = np.clip((eye[..., 0] / (eye[..., 2] + 0.02) - 1.6) / 1.2, 0, 1)[..., None]
    iris = eye.mean(2, keepdims=True) * [1.3, 0.62, 0.30]
    white = eye * [0.56, 0.50, 0.44]
    save(display(white * (1 - red) + iris * red), out / "eye.webp", 90)


def shirt_sheet(worn, is_shirt):
    shirt = covered(worn.uvs, worn.uv_faces[is_shirt], 2048)
    legs = covered(worn.uvs, worn.uv_faces[~is_shirt], 2048)
    return ndimage.distance_transform_edt(~shirt) < ndimage.distance_transform_edt(~legs)


def main():
    options = argparse.ArgumentParser(description=__doc__)
    options.add_argument("--assets", type=Path, required=True)
    options.add_argument("--mpfb", type=Path, required=True)
    options.add_argument("--out", type=Path, default=GODOT / "assets/people")
    options.add_argument("--only", nargs="*", help="names of people")
    options.add_argument("--no-pictures", action="store_true")
    args = options.parse_args()
    people = tomllib.loads((HERE / "people.toml").read_text())
    first = people["driver"]
    for name, who in people.items():
        if args.only and name not in args.only:
            continue
        # The others say only how they differ from the first.
        whole = first | who
        whole["moves_seat"] = who is not first
        for part in ("wear", "colors", "pose"):
            whole[part] = first[part] | who.get(part, {})
        make(name, whole, args.assets, args.mpfb, args.out / name, not args.no_pictures)


if __name__ == "__main__":
    main()
