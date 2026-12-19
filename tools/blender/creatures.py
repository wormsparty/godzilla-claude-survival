"""Construit le Noyé et le Rampant : corps Quaternius sculpté, vêtements, animations.

    blender -b -P tools/blender/creatures.py -- <base_characters> <library_1> <library_2> <assets> [drowned|crawler]

<base_characters> « Universal Base Characters[Standard] », <library_1> et <library_2> les deux
« Universal Animation Library[Standard] », décompressés. Sources et licences : assets/CREDITS.md.

Écrit models/<ennemi>.glb et data/<ennemi>.anatomy.ron : la position des membres au fil de chaque
animation, d'où la simulation tire les zones de dégâts.
"""

import math
import random
import sys
from pathlib import Path

import bmesh
import bpy
from mathutils import Matrix, Quaternion, Vector, noise

sys.path.insert(0, str(Path(__file__).resolve().parent))
import rig  # noqa: E402
from rig import Poser, SIDES, material, sample  # noqa: E402

FRONT = Vector((0, -1, 0))
# Articulations lues par la simulation, dans cet ordre. Voir `enemies/anatomy.rs`.
LANDMARKS = ["Head", "neck_01", "pelvis"] + [
    f"{bone}_{side}" for side in SIDES
    for bone in ("upperarm", "lowerarm", "hand", "thigh", "calf", "foot")
]


def bell(distance, radius):
    return math.exp(-(distance / radius) ** 2)


def smooth(low, high, value):
    t = max(0.0, min(1.0, (value - low) / (high - low)))
    return t * t * (3 - 2 * t)


def edit(shape):
    mesh = bmesh.new()
    mesh.from_mesh(shape.data)
    return mesh


def paint(shape, mesh, names, choose):
    """Un matériau par face. Vider les matériaux remet les indices à zéro : le faire d'abord."""
    shape.data.materials.clear()
    for name in names:
        shape.data.materials.append(material(name))
    for face in mesh.faces:
        face.material_index = names.index(choose(face))
        face.smooth = True


def ribbon(mesh, points, width, thickness, slot):
    """Lanière à section en losange, effilée, le long de `points`."""
    rings = []
    for rank, point in enumerate(points):
        ahead = points[min(rank + 1, len(points) - 1)] - points[max(rank - 1, 0)]
        ahead.normalize()
        across = ahead.cross(Vector((math.sin(rank * 0.7), math.cos(rank * 0.7), 0.2))).normalized()
        out = ahead.cross(across)
        taper = 1 - (rank / (len(points) - 1)) ** 2 * 0.85
        rings.append([mesh.verts.new(point + offset) for offset in (
            across * width * taper, out * thickness * taper, -across * width * taper, -out * thickness * taper)])
    for a, b in zip(rings, rings[1:]):
        for side in range(4):
            after = (side + 1) % 4
            mesh.faces.new((a[side], a[after], b[after], b[side])).material_index = slot
    for ring, flip in ((rings[0], True), (rings[-1], False)):
        mesh.faces.new(ring[::-1] if flip else ring).material_index = slot


def spike(mesh, base, direction, radius, length, slot, sides=6, hollow=None):
    """Cône, ou balane creuse si `hollow` donne le matériau du fond."""
    direction = direction.normalized()
    turn = Vector((0, 0, 1)).rotation_difference(direction)
    ring = [mesh.verts.new(base + turn @ Vector((math.cos(a) * radius, math.sin(a) * radius, 0)))
            for a in (math.tau * i / sides for i in range(sides))]
    if hollow is None:
        tip = mesh.verts.new(base + direction * length)
        for i in range(sides):
            mesh.faces.new((ring[i], ring[(i + 1) % sides], tip)).material_index = slot
        return
    rim = [mesh.verts.new(base + turn @ Vector((math.cos(a) * radius * 0.55, math.sin(a) * radius * 0.55, length)))
           for a in (math.tau * i / sides for i in range(sides))]
    pit = mesh.verts.new(base + direction * length * 0.35)
    for i in range(sides):
        after = (i + 1) % sides
        mesh.faces.new((ring[i], ring[after], rim[after], rim[i])).material_index = slot
        mesh.faces.new((rim[i], rim[after], pit)).material_index = hollow


def ball(mesh, center, radius, slot):
    made = bmesh.ops.create_uvsphere(mesh, u_segments=10, v_segments=7, radius=radius,
                                     matrix=Matrix.Translation(center))
    for face in {f for v in made["verts"] for f in v.link_faces}:
        face.material_index = slot


def piece(armature, mesh, name, materials):
    rig.cylinder_uv(mesh)
    shape = rig.new_shape(armature, mesh, name)
    for entry in materials:
        shape.data.materials.append(material(entry))
    return shape


def stick(shape, bone):
    for vertex in shape.data.vertices:
        rig.weigh(shape, vertex.index, {bone: 1})


def surface(shape, origin, direction):
    """Point de la peau touché par un rayon, et sa normale."""
    hit, place, normal, _ = shape.ray_cast(origin, direction)
    return (place, normal) if hit else None


def base(characters):
    armature, parts = rig.load(characters / "Base Characters/Godot - UE/Superhero_Male_FullBody.gltf")
    body = next(o for o in parts if o.name.startswith("SuperHero"))
    for part in parts:
        if part is not body:
            bpy.data.objects.remove(part)
    mesh = edit(body)
    # Le glTF sépare les sommets aux coutures d'UV : lisser sans les souder ouvrirait le maillage.
    bmesh.ops.remove_doubles(mesh, verts=mesh.verts, dist=1e-5)
    mesh.to_mesh(body.data)
    mesh.free()
    return armature, body


def gape(mesh, hinge, degrees, lips, reach=0.05):
    """Ouvre la mâchoire : ce qui est sous la ligne des lèvres tourne autour de la charnière."""
    axis = Quaternion((1, 0, 0), math.radians(degrees))
    for vertex in mesh.verts:
        co = vertex.co
        if co.z < lips + 0.004 and co.z > hinge.z - 0.16 and co.y < hinge.y + 0.02 and abs(co.x) < 0.09:
            amount = smooth(hinge.y + 0.02, hinge.y - reach, co.y) * smooth(hinge.z - 0.16, hinge.z - 0.09, co.z)
            amount *= smooth(lips + 0.004, lips - 0.002, co.z)
            vertex.co = co.lerp(hinge + axis @ (co - hinge), amount)


# --- Noyé -----------------------------------------------------------------------------------------

EYES = ((0.034, -0.085, 1.698), (-0.034, -0.085, 1.698))
LIPS = 1.6235


def bloat(body):
    """Muscles fondus, ventre gonflé d'eau, visage creusé et mâchoire pendante."""
    mesh = edit(body)
    rig.relax(mesh, lambda v: smooth(1.50, 1.44, v.co.z) * (0.0 if abs(v.co.x) > 0.66 else 1.0), 14)
    refine_face(mesh)
    mesh.normal_update()
    for vertex in mesh.verts:
        co, normal = vertex.co.copy(), vertex.normal.copy()
        if abs(co.x) < 0.26:
            belly = bell((co - Vector((0.02, -0.09, 1.10))).length, 0.17)
            vertex.co += Vector((co.x * 0.35, -0.075, -0.035)) * belly
            # Côtes au-dessus du ventre, d'un seul tenant avec la peau.
            ribs = smooth(1.22, 1.27, co.z) * smooth(1.43, 1.38, co.z) * smooth(0.02, 0.07, abs(co.x))
            vertex.co += normal * 0.006 * ribs * math.sin(co.z * 150)
        # Peau gonflée et irrégulière.
        vertex.co += normal * 0.006 * noise.noise(co * 9)
        if co.y < -0.02:
            vertex.co.y += 0.030 * smooth(1.25, 0.35, socket(co))
            # Arcade lourde au-dessus des orbites.
            brow = bell((Vector((abs(co.x) * 0.5, co.y, co.z)) - Vector((0.015, -0.10, 1.716))).length, 0.016)
            vertex.co.y -= 0.011 * brow
        # Joues et tempes creuses.
        cheek = bell((Vector((abs(co.x), co.y, co.z)) - Vector((0.052, -0.062, 1.645))).length, 0.024)
        vertex.co.x -= math.copysign(0.013, co.x) * cheek
        # Plus de nez qu'un reste.
        nose = bell((co - Vector((0, -0.118, 1.66))).length, 0.022)
        vertex.co.y += 0.018 * nose
    gape(mesh, Vector((0, -0.01, 1.655)), 24, LIPS)
    for vertex in mesh.verts:
        if vertex.co.y < -0.02:
            vertex.co.y += 0.035 * smooth(1.1, 0.5, mouth(vertex.co))
    mesh.to_mesh(body.data)
    mesh.free()


def refine_face(mesh):
    """Assez de faces pour que le bord des orbites et de la bouche soit courbe."""
    edges = [e for e in mesh.edges if all(v.co.y < -0.03 and 1.57 < v.co.z < 1.74 for v in e.verts)]
    bmesh.ops.subdivide_edges(mesh, edges=edges, cuts=2, use_grid_fill=True, smooth=0.6)
    bmesh.ops.triangulate(mesh, faces=[f for f in mesh.faces if len(f.verts) > 4])


def socket(co):
    """Distance à l'orbite la plus proche, 1 sur son bord : une ellipse qui tombe vers la tempe."""
    x, z = abs(co.x) - 0.034, co.z - 1.695
    return math.hypot((x + 0.1 * z) / 0.0205, (z + 0.22 * x) / 0.0140)


def mouth(co):
    """Même mesure pour la bouche, une fois la mâchoire ouverte."""
    z = co.z - 1.598
    return math.hypot(co.x / (0.0225 - 0.12 * max(0.0, -z)), z / 0.0285)


def torn(top, depth, seed):
    """Marge d'un bord déchiré : elle ne sert qu'à décaler la hauteur, voir `gown`."""
    rng = random.Random(seed)
    waves = [(rng.uniform(0.4, 1), rng.randint(2, 11), rng.uniform(0, math.tau)) for _ in range(6)]
    return lambda angle: top + depth * sum(a * math.sin(n * angle + p) for a, n, p in waves) / 3


def tear(mesh, edge, cut, seed):
    """Remonte le bas du tissu par lambeaux."""
    hem = torn(edge, cut, seed)
    for vertex in mesh.verts:
        if vertex.co.z < edge + 0.16:
            angle = math.atan2(vertex.co.x, vertex.co.y)
            share = smooth(edge + 0.16, edge, vertex.co.z)
            vertex.co.z += (hem(angle) - edge) * share


def wrinkle(mesh, amount, limit):
    """Plis verticaux du tissu mouillé."""
    mesh.normal_update()
    for vertex in mesh.verts:
        co = vertex.co
        angle = math.atan2(co.x, co.y)
        fold = math.sin(angle * 11 + 2.5 * noise.noise(Vector((co.x * 4, co.y * 4, co.z * 3))))
        vertex.co += vertex.normal * amount * fold * smooth(limit, limit - 0.35, co.z)


def hang(waist, spread):
    """Un pan de tissu suit le bassin, puis se partage entre les deux cuisses."""
    def adjust(co, total):
        if co.z >= waist:
            return None
        follow = 0.85 * min(1.0, (waist - co.z) / 0.22)
        left = max(0.0, min(1.0, 0.5 + co.x / spread))
        return {"pelvis": 1 - follow, "thigh_l": follow * left, "thigh_r": follow * (1 - left)}
    return adjust


def shirt_part(co, sleeve):
    """Manches, épaules et encolure : la peau elle-même, gonflée, devient tissu."""
    neckline = 1.492 + 0.02 * smooth(0.0, 0.08, co.y) + 0.05 * smooth(0.07, 0.12, abs(co.x))
    return abs(co.x) < sleeve and 1.375 < co.z < neckline or 0.13 < abs(co.x) < sleeve and co.z > 1.30


def drowned_body(original, armature, name, sleeve, trousers):
    """Copie du corps dont les zones couvertes deviennent du tissu."""
    body = original.copy()
    body.data = original.data.copy()
    bpy.context.collection.objects.link(body)
    mesh = edit(body)
    cuts = [((sleeve, 0, 0), (1, 0, 0)), ((-sleeve, 0, 0), (1, 0, 0))]
    if trousers:
        cuts.append(((0, 0, trousers), (0, 0, 1)))
    for point, normal in cuts:
        bmesh.ops.bisect_plane(mesh, geom=[*mesh.verts, *mesh.edges, *mesh.faces], plane_co=point, plane_no=normal)
    names = ["skin", "cloth", "trousers", "dark", "maw", "nails"]

    def choose(face):
        center = face.calc_center_median()
        if center.y < -0.02 and socket(center) < 1:
            return "dark"
        if center.y < -0.02 and mouth(center) < 1:
            return "maw"
        if shirt_part(center, sleeve):
            return "cloth"
        if trousers and trousers < center.z < 1.02 and abs(center.x) < 0.3:
            return "trousers"
        # Extrémités noircies par l'eau.
        if abs(center.x) > 0.90 or (center.z < 0.05 and center.y < -0.06):
            return "nails"
        return "skin"

    paint(body, mesh, names, choose)
    # Le tissu cache le buste : on retire la peau dessous, pour qu'elle ne le perce pas.
    hidden = [f for f in mesh.faces
              if (c := f.calc_center_median()) and abs(c.x) < 0.14 and 1.02 < c.z < 1.375]
    bmesh.ops.delete(mesh, geom=hidden, context="FACES")
    seams = [e for e in mesh.edges if len({f.material_index for f in e.link_faces}) > 1]
    soft = {1, 2}
    bmesh.ops.split_edges(mesh, edges=[e for e in seams if {f.material_index for f in e.link_faces} & soft])
    mesh.normal_update()
    offsets = {v: v.normal * 0.013 for v in mesh.verts
               if v.link_faces and v.link_faces[0].material_index in soft}
    for vertex, offset in offsets.items():
        vertex.co += offset
        if vertex.is_boundary:
            vertex.co += offset * 0.6
    mesh.to_mesh(body.data)
    mesh.free()
    body.name = name
    return body


def gown(points, body, armature, name, edge, seed):
    """Blouse de patient ou tunique de soignant, trempée, collée au ventre."""
    rings = [(z, m) for z, m in (
        (0.54, 0.075), (0.60, 0.070), (0.66, 0.064), (0.72, 0.058), (0.78, 0.050), (0.84, 0.042), (0.90, 0.034),
        (0.96, 0.026), (1.02, 0.017), (1.08, 0.011), (1.14, 0.010), (1.20, 0.012), (1.26, 0.015), (1.32, 0.014),
        (1.36, 0.006), (1.395, -0.012)) if z >= edge]
    mesh = rig.loft(points, rings, 0.215, 56)
    wrinkle(mesh, 0.010, 1.12)
    tear(mesh, edge, 0.055, seed)
    shape = piece(armature, mesh, name, ["cloth"])
    rig.follow_body(shape, body, 40, hang(0.98, 0.16))
    return shape


def growths(body, armature, name, seed):
    """Balanes agglutinées sur une épaule, le cou et la moitié du crâne."""
    rng = random.Random(seed)
    side = 1 if seed % 2 else -1
    mesh = bmesh.new()
    places = []
    for center, spread, count, size in (
        (Vector((side * 0.19, 0.02, 1.50)), 0.085, 26, 0.020),
        (Vector((side * 0.10, 0.01, 1.73)), 0.055, 17, 0.014),
        (Vector((side * 0.10, 0.10, 1.40)), 0.08, 12, 0.018),
    ):
        for _ in range(count):
            at = center + Vector([rng.gauss(0, spread * 0.6) for _ in range(3)])
            inward = Vector((0, 0.03, at.z)) - at
            found = surface(body, at - inward.normalized() * 0.2, inward.normalized())
            if not found:
                continue
            place, normal = found
            radius = size * rng.uniform(0.55, 1.25)
            if any((place - p).length < (radius + r) * 0.75 for p, r in places):
                continue
            places.append((place, radius))
            spike(mesh, place - normal * 0.004, normal + Vector([rng.gauss(0, 0.18) for _ in range(3)]),
                  radius, radius * rng.uniform(0.8, 1.5), 0, 7, hollow=1)
    shape = piece(armature, mesh, name, ["shell", "maw"])
    rig.follow_body(shape, body, 6)
    return shape


def seaweed(armature, body, name, chains, seed, bald):
    """Cheveux et algues : des mèches accrochées aux os libres, que le jeu fait pendre."""
    rng = random.Random(seed)
    made = []
    for label, (names, points, root) in chains.items():
        if bald and label in ("hair_l", "hair_r"):
            continue
        mesh = bmesh.new()
        hair = label.startswith("hair")
        for _ in range(9 if hair else 5):
            spread = 0.032 if hair else 0.026
            offset = Vector((rng.uniform(-1, 1) * spread, rng.uniform(-1, 1) * spread, 0))
            stop = rng.uniform(0.62, 1.0)
            path = []
            for step in range(9):
                at = step / 8 * stop * (len(points) - 1)
                low = min(int(at), len(points) - 2)
                path.append(points[low].lerp(points[low + 1], at - low) + offset * (0.6 + 0.5 * step / 8)
                            + Vector((noise.noise(offset * 90 + Vector((step * 0.5, 0, 0))), 0, 0)) * 0.012)
            if hair:
                # La mèche part du sommet du crâne et l'épouse avant de pendre.
                side = math.atan2(path[0].x, path[0].y) + rng.uniform(-0.45, 0.45)
                crown = []
                for tilt in (0.35, 0.75, 1.15):
                    out = Vector((math.sin(side) * math.sin(tilt), math.cos(side) * math.sin(tilt), math.cos(tilt)))
                    found = surface(body, Vector((0, 0, 1.715)) + out * 0.4, -out)
                    if found:
                        crown.append(found[0] + out * 0.007)
                path = crown + path[1:]
            ribbon(mesh, path, rng.uniform(0.008, 0.016), 0.004, 0)
        shape = piece(armature, mesh, f"{name}_{label}", ["weed"])
        rig.weigh_chain(shape, names, points, root)
        made.append(shape)
    # Calotte de cheveux plaqués sur le crâne.
    lengths = [rng.uniform(0.6, 1.0) for _ in range(46)]
    mesh = bmesh.new()
    for index in range(46):
        angle = math.tau * index / 46 + rng.uniform(-0.05, 0.05)
        if bald and rng.random() < 0.6:
            continue
        forward = max(0.0, -math.cos(angle))
        path = []
        for step in range(7):
            t = step / 6 * (1.95 - 1.15 * forward ** 0.5) * lengths[index]
            direction = Vector((math.sin(angle) * math.sin(t), math.cos(angle) * math.sin(t), math.cos(t)))
            found = surface(body, Vector((0, 0.0, 1.715)) + direction * 0.4, -direction)
            if found:
                path.append(found[0] + direction * 0.005)
        if len(path) > 2:
            ribbon(mesh, path, 0.014, 0.006, 0)
    shape = piece(armature, mesh, f"{name}_scalp", ["weed"])
    stick(shape, "Head")
    made.append(shape)
    mesh = bmesh.new()
    for eye in EYES:
        ball(mesh, Vector((eye[0] * 0.97, -0.068, eye[2] - 0.004)), 0.0050, 0)
    shape = piece(armature, mesh, f"{name}_eyes", ["eye"])
    stick(shape, "Head")
    made.append(shape)
    return made


def drowned(characters, libraries):
    armature, body = base(characters)
    body.name = "original"
    bloat(body)
    v = Vector
    chains = {}
    for label, parent, points in (
        ("hair_l", "Head", [v((0.075, 0.00, 1.74)), v((0.092, -0.01, 1.65)), v((0.098, -0.02, 1.55)), v((0.10, -0.03, 1.43))]),
        ("hair_r", "Head", [v((-0.075, -0.02, 1.74)), v((-0.092, -0.04, 1.65)), v((-0.094, -0.06, 1.56)), v((-0.09, -0.07, 1.47))]),
        ("hair_b", "Head", [v((0.0, 0.10, 1.72)), v((0.0, 0.125, 1.62)), v((0.0, 0.14, 1.50)), v((0.0, 0.15, 1.36))]),
        ("weed_s", "upperarm_r", [v((-0.22, 0.03, 1.52)), v((-0.235, 0.03, 1.36)), v((-0.24, 0.03, 1.18)), v((-0.245, 0.03, 0.98))]),
        ("weed_a", "lowerarm_l", [v((0.60, 0.07, 1.43)), v((0.60, 0.07, 1.31)), v((0.60, 0.07, 1.18)), v((0.60, 0.07, 1.03))]),
    ):
        chains[label] = (rig.add_chain(armature, label, parent, points), points, parent)
    points = [p.co.copy() for p in body.data.vertices]
    shapes = []
    for name, sleeve, trousers, edge, seed in (("patient", 0.34, None, 0.54, 3), ("orderly", 0.42, 0.17, 0.84, 8)):
        skin = drowned_body(body, armature, name, sleeve, trousers)
        shapes.append(rig.join([
            skin,
            gown(points, body, armature, f"{name}_gown", edge, seed),
            growths(body, armature, f"{name}_growths", seed),
            *seaweed(armature, body, name, chains, seed, trousers is not None),
        ], name))
    bpy.data.objects.remove(body)
    factors = {"neck_01": (1.25, 0.82), "Head": (1.04, 0.95), "spine_03": (1.0, 0.95)}
    for side in SIDES:
        factors |= {f"upperarm_{side}": (1.06, 0.84), f"lowerarm_{side}": (1.14, 0.86), f"hand_{side}": (1.1, 0.95),
                    f"thigh_{side}": (1.0, 0.9), f"calf_{side}": (1.0, 0.86)}
        for finger in ("index", "middle", "ring", "pinky", "thumb"):
            for joint in ("01", "02", "03"):
                factors[f"{finger}_{joint}_{side}"] = (1.28, 0.86)
    rig.reshape(armature, shapes, factors)
    return armature, shapes, drowned_clips(armature, libraries)


def ground(poses, poser):
    """Pose les pieds au sol : les proportions ont changé."""
    for pose in poses:
        low = min(pose[f"ball_{s}"].translation.z for s in SIDES)
        poser.shift(pose, "pelvis", (0, 0, poser.rest["ball_l"].translation.z - low))
    return poses


def claw(poser, pose, curl):
    for side, sign in (("l", 1), ("r", -1)):
        for finger in ("index", "middle", "ring", "pinky"):
            for joint in ("01", "02", "03"):
                bone = f"{finger}_{joint}_{side}"
                child = f"{finger}_0{int(joint[1]) + 1}_{side}" if joint != "03" else None
                along = (pose[child].translation if child else pose[bone] @ Vector((0, 0.03, 0))) - pose[bone].translation
                palm = (pose[f"index_01_{side}"].translation - pose[f"pinky_01_{side}"].translation)
                axis = along.cross(along.cross(palm)).normalized() if along.length > 1e-6 else None
                if axis:
                    poser.turn(pose, bone, Quaternion(palm.normalized(), math.radians(-sign * curl)))


def loop(poses):
    """La bibliothèque répète déjà la première pose à la fin d'un cycle."""
    return poses


def settle(poses, poser, until):
    """Ramène le corps couché au-dessus de l'origine : la simulation le croit là."""
    last = poses[-1]
    middle = (last["Head"].translation + (last["foot_l"].translation + last["foot_r"].translation) / 2) / 2
    for rank, pose in enumerate(poses):
        share = smooth(0, until, rank)
        poser.shift(pose, "pelvis", (-middle.x * share, -middle.y * share, 0))
    return poses


def drowned_clips(armature, libraries):
    poser = Poser(armature)
    (one, _), (two, _) = (rig.load(path) for path in libraries)
    actions = {a.name: a for a in bpy.data.actions}

    def take(source, name, first=None, last=None):
        return sample(source, poser, actions[name], first, last)

    idle = ground(take(two, "Zombie_Idle_Loop"), poser)
    walk = ground(take(two, "Zombie_Walk_Fwd_Loop"), poser)
    scratch = ground(take(two, "Zombie_Scratch"), poser)
    fall = take(one, "Death01")
    rise = take(two, "LayToIdle")

    # Les bras se lèvent bien au-dessus de la tête avant de s'abattre : l'annonce se lit de loin.
    for rank, pose in enumerate(scratch):
        raised = smooth(0, 9, rank) * smooth(17, 13, rank)
        for side, sign in (("l", 1), ("r", -1)):
            up = Vector((sign * 0.42, -0.25, 1.0)).normalized()
            now = (pose[f"hand_{side}"].translation - pose[f"upperarm_{side}"].translation).normalized()
            turn = Quaternion().slerp(now.rotation_difference(up), 0.92 * raised)
            poser.turn(pose, f"upperarm_{side}", turn)
        poser.spin(pose, "neck_01", (1, 0, 0), -18 * raised)
    for pose in idle + walk + scratch:
        # La tête relevée vers la proie : on voit le visage, et le joueur peut le viser.
        poser.spin(pose, "Head", (1, 0, 0), -14)
        poser.spin(pose, "Head", (0, 1, 0), 11)
    stunned = []
    for rank in range(24):
        # Rejeté en arrière, bras ballants, puis il vacille.
        share, sway = smooth(0, 5, rank), math.sin(rank * 0.42)
        pose = {bone: matrix.copy() for bone, matrix in idle[0].items()}
        for bone, degrees in (("spine_01", -20), ("spine_02", -22), ("spine_03", -14), ("neck_01", -8)):
            poser.spin(pose, bone, (1, 0, 0), degrees * share)
        poser.spin(pose, "spine_02", (0, 1, 0), (9 + 5 * sway) * share)
        poser.spin(pose, "neck_01", (0, 1, 0), 24 * share)
        for side, sign in (("l", 1), ("r", -1)):
            now = pose[f"lowerarm_{side}"].translation - pose[f"upperarm_{side}"].translation
            down = Vector((sign * 0.45, 0.35 + 0.1 * sway, -1))
            poser.turn(pose, f"upperarm_{side}", Quaternion().slerp(now.rotation_difference(down), share))
        stunned.append(pose)
    settle(fall, poser, 40)
    settle(rise[::-1], poser, 40)
    # Du sol vers sa garde.
    count = len(rise)
    rise = [poser.blend(pose, idle[0], smooth(count * 0.55, count - 1, rank)) for rank, pose in enumerate(rise)]
    # La chute finit couché comme le relèvement commence.
    total = len(fall)
    fall = [poser.blend(pose, rise[0], smooth(total * 0.7, total - 1, rank)) for rank, pose in enumerate(fall)]

    clips = {
        "idle": loop(idle), "walk": loop(walk), "attack": scratch, "stunned": stunned,
        "fall": fall, "rise": rise,
        "crawl": [prone(poser, rank / 40) for rank in range(41)],
        "crawl_attack": [prone(poser, 0.1, strike) for strike in
                         [smooth(0, 10, r) * smooth(16, 12, r) for r in range(11)]
                         + [1 - 2 * smooth(0, 4, r) for r in range(1, 5)]
                         + [-1 + smooth(0, 12, r) for r in range(1, 13)]],
        "crawl_fall": slump(poser),
    }
    return poser, clips


def slump(poser):
    """Mort en rampant : les bras lâchent, le buste et le visage s'écrasent au sol."""
    crawling, flat = prone(poser, 0.1), prone(poser, 0.1)
    for bone, degrees in (("spine_01", 9), ("spine_02", 11), ("spine_03", 7), ("neck_01", 16), ("Head", 12)):
        poser.spin(flat, bone, (1, 0, 0), degrees)
    poser.spin(flat, "Head", (0, 1, 0), 30)
    for side, sign in (("l", 1), ("r", -1)):
        shoulder = flat[f"upperarm_{side}"].translation
        hand = Vector((shoulder.x + sign * 0.16, shoulder.y - (0.46 if sign > 0 else 0.30), 0.05))
        poser.reach(flat, [f"{part}_{side}" for part in ("upperarm", "lowerarm", "hand")], hand, (sign, 0.2, 0.15))
        flat_hand(poser, flat, side, sign, (sign * 0.25, -1, -0.05))
    return [poser.blend(crawling, flat, smooth(0, 14, r)) for r in range(19)]


def flat_hand(poser, pose, side, sign, direction):
    """Doigts vers `direction`, paume vers le sol, pouce vers l'intérieur."""
    hand = f"hand_{side}"
    poser.point(pose, hand, f"middle_01_{side}", direction)
    axis = (pose[f"middle_01_{side}"].translation - pose[hand].translation).normalized()
    across = pose[f"index_01_{side}"].translation - pose[f"pinky_01_{side}"].translation
    wanted = Vector((-sign, 0, 0))
    across, wanted = (v - axis * v.dot(axis) for v in (across, wanted))
    angle = math.atan2(across.cross(wanted).dot(axis), across.dot(wanted))
    poser.turn(pose, hand, Quaternion(axis, angle))


def prone(poser, phase, strike=0.0):
    """À plat ventre, il se traîne par les bras ; les jambes brisées suivent."""
    pose = poser.stand()
    wave = math.sin(phase * math.tau)
    poser.spin(pose, "pelvis", (1, 0, 0), 88)
    middle = 0.35
    poser.shift(pose, "pelvis", Vector((0, middle, 0.17 + 0.015 * abs(wave))) - pose["pelvis"].translation)
    poser.spin(pose, "pelvis", (0, 0, 1), 5 * wave)
    poser.spin(pose, "spine_01", (1, 0, 0), -10)
    poser.spin(pose, "spine_02", (1, 0, 0), -12 - 10 * max(0, strike))
    poser.spin(pose, "spine_02", (0, 0, 1), -9 * wave)
    poser.spin(pose, "spine_03", (1, 0, 0), -8)
    poser.spin(pose, "neck_01", (1, 0, 0), -24)
    poser.spin(pose, "Head", (1, 0, 0), -24)
    poser.spin(pose, "Head", (0, 1, 0), 14 + 5 * wave)
    chest = pose["spine_03"].translation.y
    for side, sign in (("l", 1), ("r", -1)):
        pull = math.sin(phase * math.tau + (0 if sign > 0 else math.pi))
        lift = max(0.0, math.cos(phase * math.tau + (0 if sign > 0 else math.pi)))
        hand = Vector((sign * 0.30, chest - 0.50 + 0.20 * pull, 0.05 + 0.12 * lift))
        if sign < 0:
            hand = hand.lerp(Vector((-0.28, chest - 0.28, 0.85)), max(0, strike))
            hand = hand.lerp(Vector((-0.02, chest - 0.72, 0.10)), max(0, -strike))
        poser.reach(pose, (f"upperarm_{side}", f"lowerarm_{side}", f"hand_{side}"), hand, (sign, 0.3, 0.6))
        flat_hand(poser, pose, side, sign, (0, -1, -0.12))
        poser.point(pose, f"thigh_{side}", f"calf_{side}", (sign * 0.16, 1, -0.10 + 0.02 * wave * sign))
        poser.point(pose, f"calf_{side}", f"foot_{side}", (sign * (0.02 if sign > 0 else 0.45), 1, -0.07))
        poser.point(pose, f"foot_{side}", f"ball_{side}", (sign * 0.5, 0.75, -0.25))
    return pose


# --- Rampant --------------------------------------------------------------------------------------


def starve(body):
    """Écorché et sans yeux : peau tendue, côtes, vertèbres, gueule distendue."""
    mesh = edit(body)
    face = lambda co: smooth(-0.02, -0.06, co.y) * smooth(1.645, 1.665, co.z)
    rig.relax(mesh, lambda v: face(v.co), 40)
    rig.relax(mesh, lambda v: smooth(0.80, 0.88, v.co.z) * smooth(1.04, 0.98, v.co.z) * float(abs(v.co.x) < 0.3), 30)
    rig.relax(mesh, lambda v: 0.6 * smooth(1.05, 1.1, v.co.z) * smooth(1.5, 1.42, v.co.z) * float(abs(v.co.x) < 0.22), 8)
    mesh.normal_update()
    for vertex in mesh.verts:
        co, normal = vertex.co.copy(), vertex.normal.copy()
        if abs(co.x) < 0.2 and 1.02 < co.z < 1.47:
            flank = smooth(0.025, 0.07, abs(co.x))
            ribs = flank * smooth(1.16, 1.2, co.z) * smooth(1.46, 1.42, co.z)
            # Côtes inclinées vers l'avant.
            vertex.co += normal * 0.013 * ribs * math.sin((co.z + co.y * 0.35) * 165)
            # Ventre vide, plaqué contre la colonne.
            vertex.co.y += 0.085 * bell((co - Vector((0, -0.10, 1.10))).length, 0.11)
        # Crâne étiré vers l'arrière et vers la gueule.
        if co.z > 1.56:
            vertex.co.y += 0.35 * max(0.0, co.y - 0.02) * smooth(1.62, 1.72, co.z)
            vertex.co.y -= 0.05 * smooth(-0.03, -0.09, co.y) * smooth(1.71, 1.64, co.z)
            vertex.co.x *= 0.86
    gape(mesh, Vector((0, 0.005, 1.655)), 40, LIPS, 0.04)
    names = ["pale", "dark", "maw"]

    def choose(face):
        center = face.calc_center_median()
        heights = [v.co.z for v in face.verts]
        if center.y < -0.055 and abs(center.x) < 0.036 and center.z < 1.632 and center.z > 1.548 and (
                max(heights) - min(heights) > 0.014 or face.normal.dot(FRONT) < 0.1 and center.z > 1.57):
            return "maw"
        # Membres noircis comme trempés dans l'encre, à bord irrégulier.
        edge = 0.035 * noise.noise(center * 22)
        if abs(center.x) > 0.60 + edge or center.z < 0.30 + edge:
            return "dark"
        return "pale"

    paint(body, mesh, names, choose)
    mesh.to_mesh(body.data)
    mesh.free()


def crawler_parts(armature, body):
    """Dents, ouïes en éventail, lames sur la colonne, griffes."""
    made = []
    mesh = bmesh.new()
    hinge, turn = Vector((0, 0.005, 1.655)), Quaternion((1, 0, 0), math.radians(40))
    for rank in range(-5, 6):
        x = rank * 0.0062
        y = -0.140 + 0.9 * abs(x) ** 1.35
        spike(mesh, Vector((x, y, LIPS + 0.004)), Vector((0, -0.15, -1)), 0.0042, 0.024 + 0.010 * (rank % 2), 0, 5)
        low = hinge + turn @ (Vector((x, y + 0.004, LIPS - 0.004)) - hinge)
        spike(mesh, low, turn @ Vector((0, -0.1, 1)), 0.0040, 0.020 + 0.010 * ((rank + 1) % 2), 0, 5)
    shape = piece(armature, mesh, "teeth", ["bone"])
    stick(shape, "Head")
    made.append(shape)

    mesh = bmesh.new()
    for sign in (1, -1):
        root = Vector((sign * 0.055, 0.02, 1.665))
        tips = []
        for ray in range(5):
            angle = math.radians(-38 + 27 * ray)
            direction = Vector((sign * 0.75, 0.62 * math.cos(angle), math.sin(angle) * 0.8)).normalized()
            tips.append(root + direction * (0.15 + 0.045 * math.sin(math.pi * ray / 4)))
            ribbon(mesh, [root, root.lerp(tips[-1], 0.5) + Vector((sign * 0.012, 0, 0)), tips[-1]], 0.007, 0.007, 0)
        # Membrane tendue entre les rayons, échancrée.
        for a, b in zip(tips, tips[1:]):
            low, high = root.lerp(a, 0.82), root.lerp(b, 0.82)
            notch = (low + high) / 2 + (root - (low + high) / 2) * 0.22
            for lift in (0.0015, -0.0015):
                points = [p + Vector((lift, 0, 0)) for p in (root, low, notch, high)]
                face = mesh.faces.new([mesh.verts.new(p) for p in (points if lift > 0 else points[::-1])])
                face.material_index = 1
    shape = piece(armature, mesh, "ears", ["dark", "fin"])
    stick(shape, "Head")
    made.append(shape)

    mesh = bmesh.new()
    for rank in range(15):
        z = 1.00 + rank * 0.036
        found = surface(body, Vector((0.0, 0.5, z)), Vector((0, -1, 0)))
        if found:
            size = 0.028 + 0.052 * math.sin(math.pi * (rank + 1) / 16)
            spike(mesh, found[0] - Vector((0, 0.012, 0)), Vector((0, 1, -0.75)), 0.013, size, 0, 4)
    shape = piece(armature, mesh, "spines", ["dark"])
    rig.follow_body(shape, body, 6)
    made.append(shape)

    bones = armature.data.bones
    for side in SIDES:
        for finger in ("index", "middle", "ring", "pinky", "thumb"):
            mesh = bmesh.new()
            last, before = bones[f"{finger}_03_{side}"].head_local, bones[f"{finger}_02_{side}"].head_local
            path = (last - before).normalized()
            start = last + path * 0.012
            bend = Vector((0, 0, -1))
            ribbon(mesh, [start, start + path * 0.03 + bend * 0.004, start + path * 0.055 + bend * 0.02], 0.0075, 0.009, 0)
            shape = piece(armature, mesh, f"claw_{finger}_{side}", ["bone"])
            stick(shape, f"{finger}_03_{side}")
            made.append(shape)
    return made


def spider(poser, phase=0.0, moving=0.0, low=0.0, lunge=0.0, sway=0.0, curl=0.0, tremble=0.0):
    """À quatre pattes, coudes et genoux au-dessus du dos.

    low : tapi avant le bond. lunge : en extension. curl : recroquevillé.
    """
    pose = poser.stand()
    beat = phase * math.tau
    height = 0.34 - 0.10 * low + 0.10 * lunge - 0.10 * curl + 0.015 * moving * math.sin(2 * beat)
    poser.spin(pose, "pelvis", (1, 0, 0), 84 + 10 * low - 14 * lunge)
    poser.shift(pose, "pelvis", Vector((0, 0.34 + 0.06 * low, height)) - pose["pelvis"].translation)
    poser.spin(pose, "pelvis", (0, 0, 1), 9 * moving * math.sin(beat) + sway)
    for bone, bend in (("spine_01", 7), ("spine_02", 5), ("spine_03", -8)):
        poser.spin(pose, bone, (1, 0, 0), bend - 9 * low - 5 * lunge + 13 * curl)
        poser.spin(pose, bone, (0, 0, 1), -6 * moving * math.sin(beat) - sway * 0.4)
    poser.spin(pose, "neck_01", (1, 0, 0), -34 - 14 * low + 22 * lunge + 44 * curl)
    poser.spin(pose, "Head", (1, 0, 0), -44 - 8 * low + 14 * lunge + 44 * curl)
    poser.spin(pose, "Head", (0, 0, 1), sway * 1.6)
    poser.spin(pose, "Head", (0, 1, 0), sway * 1.1 + tremble)
    shoulders = pose["spine_03"].translation
    for side, sign in (("l", 1), ("r", -1)):
        for front in (True, False):
            # Trot : les membres en diagonale avancent ensemble.
            angle = beat + (0 if (sign > 0) == front else math.pi)
            stride, lift = math.cos(angle) * 0.21 * moving, max(0.0, -math.sin(angle)) * 0.15 * moving
            if front:
                target = Vector((sign * (0.36 + 0.10 * low), shoulders.y - 0.34 - stride, 0.055 + lift))
                target = target.lerp(Vector((sign * 0.20, shoulders.y - 0.82, 0.52)), lunge)
                target = target.lerp(Vector((sign * 0.10, shoulders.y + 0.02, height - 0.30)), curl)
                chain, pole = (f"upperarm_{side}", f"lowerarm_{side}", f"hand_{side}"), (sign * 0.75, 0.25, 1 - 1.6 * curl)
            else:
                target = Vector((sign * (0.42 + 0.06 * low), 0.50 - stride, 0.085 + lift))
                target = target.lerp(Vector((sign * 0.22, 1.02, 0.20)), lunge)
                target = target.lerp(Vector((sign * 0.13, 0.16, height - 0.34)), curl)
                chain, pole = (f"thigh_{side}", f"calf_{side}", f"foot_{side}"), (sign * 0.8, -0.35 - 0.5 * curl, 1 - 1.8 * curl)
            poser.reach(pose, chain, target, pole)
            if front:
                flat = Vector((sign * 0.35, -1, -0.18 + 0.4 * lunge - 2.5 * lift))
                flat_hand(poser, pose, side, sign, flat)
            else:
                poser.point(pose, f"foot_{side}", f"ball_{side}", (sign * 0.5, -0.8 + 1.6 * lunge, -0.32))
    return pose


def crawler(characters, libraries):
    armature, body = base(characters)
    body.name = "crawler"
    starve(body)
    shape = rig.join([body, *crawler_parts(armature, body)], "crawler")
    factors = {"neck_01": (1.5, 0.74), "Head": (1.12, 1.0), "pelvis": (1.0, 0.80), "spine_01": (1.0, 0.74),
               "spine_02": (1.0, 0.80), "spine_03": (1.0, 0.86)}
    for side in SIDES:
        factors |= {f"clavicle_{side}": (0.95, 0.8), f"upperarm_{side}": (1.22, 0.60), f"lowerarm_{side}": (1.42, 0.62),
                    f"hand_{side}": (1.35, 0.95), f"thigh_{side}": (0.95, 0.58), f"calf_{side}": (1.12, 0.60),
                    f"foot_{side}": (1.25, 0.8), f"ball_{side}": (1.3, 0.8)}
        for finger in ("index", "middle", "ring", "pinky", "thumb"):
            for joint in ("01", "02", "03"):
                factors[f"{finger}_{joint}_{side}"] = (1.15 if finger == "thumb" else 1.75, 0.82)
    rig.reshape(armature, [shape], factors)
    poser = Poser(armature)
    return armature, [shape], (poser, crawler_clips(poser))


def crawler_clips(poser):
    # Au repos, il écoute : la tête tourne par à-coups, puis se fige.
    def listen(t):
        steps = [(0.00, 0), (0.14, 24), (0.38, 24), (0.46, -8), (0.60, -8), (0.70, -26), (0.90, -26), (1.0, 0)]
        for (a, x), (b, y) in zip(steps, steps[1:]):
            if t <= b:
                return x + (y - x) * smooth(a, b, t)
        return 0

    idle = [spider(poser, low=0.12 + 0.06 * math.sin(math.tau * r / 60), sway=listen(r / 60) * 0.7) for r in range(61)]
    walk = [spider(poser, phase=r / 20, moving=1) for r in range(21)]
    attack = []
    for rank in range(64):
        t = rank / 30
        low = smooth(0, 0.25, t) * smooth(0.64, 0.58, t) + 0.6 * smooth(0.98, 1.2, t) * smooth(2.05, 1.5, t)
        lunge = smooth(0.58, 0.68, t) * smooth(1.04, 0.94, t)
        attack.append(spider(poser, low=low, lunge=lunge, tremble=3 * low * math.sin(t * 70) * float(t < 0.6)))
    stunned = [spider(poser, low=0.8 * smooth(0, 4, r), curl=0.35 * smooth(0, 4, r), sway=-20 * smooth(0, 5, r))
               for r in range(16)]
    # Mort, il bascule sur le dos et se recroqueville comme un insecte.
    fall = []
    for rank in range(22):
        t = smooth(0, 14, rank)
        pose = spider(poser, curl=smooth(4, 21, rank), low=0.3 * (1 - t))
        center = Vector((0, 0.05, 0.0))
        roll = Matrix.Rotation(math.pi * t, 4, "Y")
        for name in pose:
            pose[name] = Matrix.Translation((0, 0, 0.04 + 0.34 * t + 0.16 * math.sin(math.pi * t))) @ roll @ (
                Matrix.Translation(-center) @ pose[name])
        fall.append(pose)
    return {"idle": idle, "walk": walk, "attack": attack, "stunned": stunned, "fall": fall}


# --- Sortie ---------------------------------------------------------------------------------------


def anatomy(poser, clips):
    """Positions des repères au fil de chaque animation, face à -Z, Y en haut, en mètres."""
    lines = [
        "// Généré par tools/blender/creatures.py : ne pas modifier à la main.",
        "// Pour chaque animation, des instants répartis du début à la fin. À chaque instant :",
        f"// {', '.join(LANDMARKS)}.",
        "(clips: {",
    ]
    for name, poses in clips.items():
        count = 2 if len(poses) < 3 else max(5, min(17, len(poses) // 3))
        rows = []
        for step in range(count):
            pose = poses[round(step / (count - 1) * (len(poses) - 1))]
            places = []
            for mark in LANDMARKS:
                at = pose[mark].translation
                if mark == "Head":
                    # Centre du crâne plutôt que sa base.
                    at = pose[mark] @ (poser.rest[mark].inverted() @ (poser.rest[mark].translation + SKULL))
                places.append("({:.2f},{:.2f},{:.2f})".format(*(c + 0.0 for c in (-at.x, at.z, at.y))).replace("-0.00", "0.00"))
            rows.append(f"        ({', '.join(places)}),")
        lines += [f'    "{name}": (seconds: {(len(poses) - 1) / rig.FPS:.3f}, frames: [', *rows, "    ]),"]
    return "\n".join([*lines, "})", ""])


SKULL = Vector((0, -0.02, 0.09))


def main():
    arguments = sys.argv[sys.argv.index("--") + 1:]
    characters, first, second, assets = (Path(a) for a in arguments[:4])
    wanted = arguments[4:] or ["drowned", "crawler"]
    libraries = [first / "Unreal-Godot/UAL1_Standard.glb", second / "Unreal-Godot/UAL2_Standard.glb"]
    for name in wanted:
        bpy.ops.wm.read_factory_settings(use_empty=True)
        bpy.context.scene.render.fps = rig.FPS
        armature, shapes, (poser, clips) = {"drowned": drowned, "crawler": crawler}[name](characters, libraries)
        for other in list(bpy.data.objects):
            if other is not armature and other not in shapes:
                bpy.data.objects.remove(other)
        kept = [poser.bake(clip, poses) for clip, poses in clips.items()]
        armature.name = name
        (assets / f"data/{name}.anatomy.ron").write_text(anatomy(poser, clips))
        rig.export(assets / f"models/{name}.glb", armature, kept)


main()
