"""Assemble Inès : corps et cheveux Quaternius, vêtements déduits du corps, animations.

    blender -b -P tools/blender/ines.py -- <base_characters> <library_1> assets/models/ines.glb

<base_characters> « Universal Base Characters[Standard] » et <library_1> « Universal Animation
Library[Standard] », décompressés. Sources et licences : assets/CREDITS.md.
Les poses du fusil et le changement d'arme sont construits ici.
"""

import math
import random
import sys
from pathlib import Path

import bmesh
import bpy
from mathutils import Matrix, Quaternion, Vector

sys.path.insert(0, str(Path(__file__).resolve().parent))
import rig  # noqa: E402
from rig import Poser, SIDES, follow_body, load, loft, material, new_shape, sample  # noqa: E402

CLIPS = {
    "Idle_Loop": "idle",
    "Walk_Loop": "walk",
    "Jog_Fwd_Loop": "jog",
    "Sprint_Loop": "sprint",
    "Roll": "dodge",
    "Pistol_Idle_Loop": "pistol_idle",
    "Pistol_Aim_Neutral": "aim",
    "Pistol_Aim_Up": "aim_up",
    "Pistol_Aim_Down": "aim_down",
    "Pistol_Reload": "reload",
    "Death01": "death",
}

# Dans ces cycles d'origine, le genou se déplie en une seule clé (60 degrés) : on lisse les jambes.
GAITS = {"walk": 1.0, "jog": 1.5, "sprint": 1.3}  # écart type, en clés
LEGS = ("thigh", "calf", "foot", "ball")

# Prise du pistolet, en mètres : droite, avant, haut par rapport au canon.
RAISE = (0.0, 0.0, 0.08)
SUPPORT = (-0.025, 0.014, 0.032)
GRIP = (0.0, -0.045, -0.012)

# Fusil, dans le repère de l'arme (droite, canon, haut) : plaque de couche, prise de la pompe.
BUTT = Vector((0, -0.33, -0.033))
PUMP = Vector((0, 0.235, 0.004))
PUMP_TRAVEL = 0.075
# Inclinaison des visées haute et basse au fusil, en degrés. Voir `SHOTGUN_PITCH` du client.
SHOTGUN_PITCH = 60

COAT, TROUSERS, BOOTS, GLOVES, SKIN = "coat", "trousers", "boots", "gloves", "skin"
GARMENTS = [COAT, TROUSERS, BOOTS, GLOVES, SKIN]
# Coupes en pose en T, en mètres.
NECK, WAIST, BOOT_TOP, WRIST = 1.475, 0.93, 0.34, 0.60




def garment(center):
    if abs(center.x) > WRIST:
        return GLOVES
    if center.z > NECK and abs(center.x) < 0.14:
        return SKIN
    if center.z < BOOT_TOP:
        return BOOTS
    return TROUSERS if center.z < WAIST else COAT


def dress(body):
    """Découpe le corps en vêtements, efface l'anatomie par lissage, puis donne de l'épaisseur."""
    mesh = bmesh.new()
    mesh.from_mesh(body.data)
    # Le glTF sépare les sommets aux coutures d'UV : lisser sans les souder ouvrirait le maillage.
    bmesh.ops.remove_doubles(mesh, verts=mesh.verts, dist=1e-5)
    for point, normal in (((0, 0, NECK), (0, 0, 1)), ((0, 0, WAIST), (0, 0, 1)), ((0, 0, BOOT_TOP), (0, 0, 1)),
                          ((WRIST, 0, 0), (1, 0, 0)), ((-WRIST, 0, 0), (1, 0, 0))):
        bmesh.ops.bisect_plane(mesh, geom=[*mesh.verts, *mesh.edges, *mesh.faces], plane_co=point, plane_no=normal)
    for face in mesh.faces:
        face.material_index = GARMENTS.index(garment(face.calc_center_median()))
        face.smooth = True
    seams = [e for e in mesh.edges if len({f.material_index for f in e.link_faces}) > 1]
    bmesh.ops.split_edges(mesh, edges=seams)

    kind = {v: GARMENTS[v.link_faces[0].material_index] for v in mesh.verts if v.link_faces}
    passes = {COAT: 16, TROUSERS: 12, BOOTS: 10}
    for step in range(max(passes.values())):
        moved = {}
        for vertex, name in kind.items():
            if step < passes.get(name, 0) and not vertex.is_boundary:
                around = [e.other_vert(vertex).co for e in vertex.link_edges]
                moved[vertex] = vertex.co.lerp(sum(around, Vector()) / len(around), 0.5)
        for vertex, co in moved.items():
            vertex.co = co

    mesh.normal_update()
    thickness = {COAT: 0.016, TROUSERS: 0.015, BOOTS: 0.02, GLOVES: 0.003, SKIN: 0.0}
    offsets = {v: v.normal * thickness[name] for v, name in kind.items()}
    for vertex, offset in offsets.items():
        vertex.co += offset

    # Avant l'écriture du maillage : vider les matériaux remet à zéro l'indice de chaque face.
    body.data.materials.clear()
    for name in GARMENTS:
        body.data.materials.append(material(name))
    mesh.to_mesh(body.data)
    mesh.free()


def add_piece(body, armature, mesh, name, garment_name, reach=24):
    """Ajoute un vêtement dont la peau suit les sommets les plus proches du corps."""
    rig.cylinder_uv(mesh)
    shape = new_shape(armature, mesh, name)
    shape.data.materials.append(material(garment_name))

    def skirt(co, _):
        if name != "jacket" or co.z >= WAIST:
            return None
        # Un pan de tissu suit surtout le bassin : copier les jambes dessinerait un short.
        follow = 0.7 * min(1.0, (WAIST - co.z) / 0.14)
        left = max(0.0, min(1.0, 0.5 + co.x / 0.2))
        return {"pelvis": 1 - follow, "thigh_l": follow * left, "thigh_r": follow * (1 - left)}

    # Côté opposé inclus : le bas de la veste se tend entre les deux jambes.
    follow_body(shape, body, reach, skirt)
    return shape


def boot(body, side):
    """Enveloppe convexe du pied : une chaussure fermée plutôt que des orteils."""
    mesh = bmesh.new()
    for vertex in body.data.vertices:
        co = vertex.co
        if co.z < 0.15 and co.x * side > 0:
            mesh.verts.new((co.x, co.y, max(co.z, -0.004)))
    hull = bmesh.ops.convex_hull(mesh, input=mesh.verts)
    bmesh.ops.delete(mesh, geom=[v for v in {*hull["geom_interior"], *hull["geom_unused"]}
                                 if isinstance(v, bmesh.types.BMVert)], context="VERTS")
    bmesh.ops.dissolve_limit(mesh, angle_limit=0.12, verts=mesh.verts, edges=mesh.edges)
    bmesh.ops.triangulate(mesh, faces=mesh.faces)
    return mesh


def holster():
    """Étui de cuisse : un volume sombre qui casse la symétrie de la silhouette."""
    mesh = bmesh.new()
    for center, size in (((-0.222, 0.03, 0.69), (0.035, 0.085, 0.17)),
                         ((-0.215, 0.03, 0.77), (0.05, 0.10, 0.02))):
        bmesh.ops.create_cube(mesh, size=1.0, matrix=Matrix.Translation(center) @ Matrix.Diagonal((*size, 1.0)))
    return mesh


def outfit(body, armature):
    points = [v.co.copy() for v in body.data.vertices]
    jacket = [(0.80, 0.036), (0.84, 0.035), (0.88, 0.029), (0.93, 0.017), (0.98, 0.011), (1.02, 0.006),
              (1.06, 0.011), (1.11, 0.016), (1.16, 0.018), (1.21, 0.017), (1.26, 0.014), (1.30, 0.007),
              (1.335, -0.004)]
    belt = [(0.995, 0.012), (0.998, 0.020), (1.030, 0.020), (1.033, 0.008)]
    collar = [(1.445, 0.004), (1.47, 0.012), (1.505, 0.018), (1.508, 0.008)]
    return [
        add_piece(body, armature, loft(points, jacket, 0.21), "jacket", COAT, 60),
        add_piece(body, armature, loft(points, belt, 0.21), "belt", BOOTS, 40),
        add_piece(body, armature, loft(points, collar, 0.075, 28), "collar", COAT),
        add_piece(body, armature, boot(body, 1), "boot_l", BOOTS, 6),
        add_piece(body, armature, boot(body, -1), "boot_r", BOOTS, 6),
        add_piece(body, armature, holster(), "holster", BOOTS),
    ]


def tuck(body):
    """Rentre le haut des cuisses, caché par la veste, pour qu'il ne la perce pas en pliant."""
    body.data.update()
    normals = [vertex.normal.copy() for vertex in body.data.vertices]
    for vertex, normal in zip(body.data.vertices, normals):
        z = vertex.co.z
        depth = min(1.0, max(0.0, (z - 0.81) / 0.04)) * min(1.0, max(0.0, (1.0 - z) / 0.03))
        vertex.co -= normal * 0.028 * depth


def smooth_cycle(rotations, deviation):
    """Moyenne gaussienne de quaternions sur une boucle, dont la dernière clé répète la première."""
    count = len(rotations) - 1
    reach = math.ceil(3 * deviation)
    result = []
    for index in range(count):
        center = rotations[index]
        total = Vector((0, 0, 0, 0))
        for step in range(-reach, reach + 1):
            near = Vector(rotations[(index + step) % count])
            sign = -1 if near.dot(Vector(center)) < 0 else 1
            total += near * sign * math.exp(-0.5 * (step / deviation) ** 2)
        result.append(Quaternion(total.normalized()))
    return [*result, result[0].copy()]


def steady_legs(poser, poses, deviation):
    """Lisse les jambes d'un cycle de marche, dans le repère de chaque os parent."""
    legs = [b for b in poser.bones if b.startswith(LEGS)]
    local = {b: [(p[poser.parent[b]].inverted() @ p[b]) for p in poses] for b in poser.bones if poser.parent[b]}
    for bone in legs:
        turns = smooth_cycle([m.to_quaternion() for m in local[bone]], deviation)
        local[bone] = [Matrix.Translation(m.translation) @ t.to_matrix().to_4x4() for m, t in zip(local[bone], turns)]
    result = []
    for rank, pose in enumerate(poses):
        made = {}
        for bone in poser.bones:
            above = poser.parent[bone]
            made[bone] = made[above] @ local[bone][rank] if above else pose[bone]
        result.append(made)
    return result


def arm(side):
    return tuple(f"{part}_{side}" for part in ("upperarm", "lowerarm", "hand"))


def hold(poser, pose, side, hand, pole=None):
    """Amène une main sur cette matrice (position et orientation) en pliant le coude."""
    chain = arm(side)
    if pole is None:
        pole = pose[chain[1]].translation - (pose[chain[0]].translation + pose[chain[2]].translation) / 2
    poser.reach(pose, chain, hand.translation, pole)
    now, wanted = pose[chain[2]].to_quaternion(), hand.to_quaternion()
    poser.turn(pose, chain[2], wanted @ now.inverted())


def firm_grip(poser, pose, level):
    """Remonte le pistolet vers les yeux et referme la main gauche sur la droite.

    Les décalages sont dans le repère du canon : droite, avant, haut. `level` est l'orientation de
    la main droite quand le canon est à plat.
    """
    tilt = pose["hand_r"].to_3x3().normalized() @ level.inverted()

    def shifted(side, *offsets):
        move = sum((tilt @ Vector((-o[0], -o[1], o[2])) for o in offsets), Vector())
        return Matrix.Translation(move) @ pose[f"hand_{side}"]

    right, left = shifted("r", RAISE), shifted("l", RAISE, SUPPORT)
    hold(poser, pose, "r", right)
    hold(poser, pose, "l", left)


def frame(origin, barrel, up):
    """Repère d'une arme : Y suit le canon, Z est le haut."""
    y = Vector(barrel).normalized()
    x = y.cross(Vector(up)).normalized()
    z = x.cross(y)
    matrix = Matrix((x, y, z)).transposed().to_4x4()
    matrix.translation = Vector(origin)
    return matrix


def extra_bones(armature, pose):
    """Os de l'arme tenue, enfant de la main droite, puis emplacements des armes rangées."""
    grip = (pose["middle_01_r"].translation + pose["index_03_r"].translation) / 2
    # Paume contre le dos de la crosse, fourche du pouce juste sous la culasse.
    grip += Vector((-GRIP[0], -GRIP[1], GRIP[2]))
    held = pose["hand_r"].inverted() @ frame(grip, (0, -1, 0), (0, 0, 1))
    rest = {b.name: b.matrix_local.copy() for b in armature.data.bones}
    places = {
        "weapon": ("hand_r", rest["hand_r"] @ held),
        # Étui de cuisse, canon vers le bas.
        "stow_pistol": ("thigh_r", frame((-0.222, 0.045, 0.775), (0, -0.06, -1), (0, 1, 0))),
        # En travers du dos, crosse au-dessus de l'épaule droite.
        "stow_shotgun": ("spine_03", frame((-0.045, 0.185, 1.335), (0.42, 0.03, -0.9), (0, 1, 0))),
    }
    bpy.context.view_layer.objects.active = armature
    bpy.ops.object.mode_set(mode="EDIT")
    for name, (parent, matrix) in places.items():
        bone = armature.data.edit_bones.new(name)
        bone.head, bone.tail = (0, 0, 0), (0, 0.1, 0)
        bone.parent = armature.data.edit_bones[parent]
        bone.matrix = matrix
    bpy.ops.object.mode_set(mode="OBJECT")


class Shotgun:
    """Poses du fusil : l'arme est placée d'abord, les mains vont la chercher."""

    def __init__(self, poser, base):
        self.poser, self.base = poser, base
        self.held = poser.rest["hand_r"].inverted() @ poser.rest["weapon"]

    def copy(self, pose):
        return {name: matrix.copy() for name, matrix in pose.items()}

    def grasp(self, pose, gun, pump=0.0, left=True):
        """Main droite à la poignée, main gauche sous la pompe."""
        hold(self.poser, pose, "r", gun @ self.held.inverted(), (-0.8, 0.25, -0.75))
        if left:
            hold(self.poser, pose, "l", self.under(pose, gun, pump), (0.55, -0.2, -1))

    def under(self, pose, gun, pump=0.0):
        """Main gauche paume vers le haut sous la pompe, doigts refermés vers la droite."""
        turn = gun.to_3x3()
        fingers = (turn @ Vector((0.80, 0.42, 0.42))).normalized()
        return self.palm(pose, gun @ (PUMP - Vector((0, pump, 0))), fingers, turn @ Vector((0, 1, 0.1)))

    def palm(self, pose, spot, fingers, across):
        """Matrice de la main gauche : creux de la paume sur `spot`, doigts et index orientés."""
        hand = pose["hand_l"]
        ahead = hand.inverted() @ pose["middle_01_l"].translation
        side = (hand.inverted() @ pose["index_01_l"].translation) - (hand.inverted() @ pose["pinky_01_l"].translation)

        def basis(y, x):
            y = y.normalized()
            x = (x - y * x.dot(y)).normalized()
            return Matrix((x, y, x.cross(y))).transposed()

        turn = basis(fingers, across) @ basis(ahead, side).inverted()
        # Le creux est un peu avant les phalanges, du côté de la paume.
        hollow = turn @ (ahead * 0.80)
        return Matrix.Translation(Vector(spot) - hollow) @ turn.to_4x4()

    def shoulder(self, pitch=0.0, kick=0.0):
        """Crosse calée au creux de l'épaule, buste effacé, joue sur la crosse."""
        poser, pose = self.poser, self.copy(self.base)
        share = 0.5 * pitch / 3
        for bone, lean in (("spine_01", 3), ("spine_02", 4), ("spine_03", 3)):
            poser.spin(pose, bone, (0, 0, 1), -8)
            poser.spin(pose, bone, (1, 0, 0), lean - share)
        angle = math.radians(pitch)
        barrel = Vector((0, -math.cos(angle), math.sin(angle)))
        up = Vector((0, math.sin(angle), math.cos(angle)))
        joint = pose["upperarm_r"].translation
        pocket = joint + Vector((0.052, 0, 0)) + barrel * 0.055 + up * 0.028
        turn = frame((0, 0, 0), barrel, up)
        gun = Matrix.Translation(pocket - turn.to_3x3() @ BUTT - barrel * kick) @ turn
        # L'épaule droite vient au contact.
        self.grasp(pose, gun)
        poser.spin(pose, "neck_01", (0, 0, 1), 14)
        poser.spin(pose, "Head", (0, 0, 1), 10)
        poser.spin(pose, "neck_01", (1, 0, 0), 8 - 0.22 * pitch)
        poser.spin(pose, "Head", (1, 0, 0), 5 - 0.22 * pitch)
        poser.spin(pose, "Head", (0, 1, 0), -13)
        return pose

    def carry(self, breath=0.0):
        """Port bas à deux mains, canon vers le sol à gauche."""
        pose = self.copy(self.base)
        self.poser.spin(pose, "spine_02", (0, 0, 1), -8)
        self.poser.spin(pose, "spine_02", (1, 0, 0), 3)
        self.poser.spin(pose, "Head", (0, 0, 1), 8)
        gun = frame((-0.130, -0.195, 1.085 + 0.006 * breath), (0.62, -0.62, -0.42), (0.15, -0.35, 1))
        self.grasp(pose, gun)
        return pose

    def tucked(self):
        """Arme ramenée contre le corps pour y glisser des cartouches, fenêtre vers le haut."""
        pose = self.copy(self.base)
        self.poser.spin(pose, "spine_03", (1, 0, 0), 6)
        self.poser.spin(pose, "neck_01", (1, 0, 0), 16)
        self.poser.spin(pose, "Head", (1, 0, 0), 14)
        gun = frame((-0.120, -0.245, 1.205), (0.45, -0.85, 0.22), (0.65, 0.1, 1))
        self.grasp(pose, gun)
        return pose, gun


def ease(t):
    t = max(0.0, min(1.0, t))
    return t * t * (3 - 2 * t)


def shotgun_clips(poser, idle, aim):
    maker = Shotgun(poser, aim)
    clips = {
        "shotgun_carry": [maker.carry(math.sin(math.tau * r / 40)) for r in range(41)],
        "shotgun_aim": [maker.shoulder()] * 2,
        "shotgun_aim_up": [maker.shoulder(SHOTGUN_PITCH)] * 2,
        "shotgun_aim_down": [maker.shoulder(-SHOTGUN_PITCH)] * 2,
    }
    # Rechargement : quatre cartouches de la ceinture au magasin, puis un coup de pompe.
    tucked, gun = maker.tucked()
    pouch = Matrix.Translation((0.13, -0.135, 1.02))
    port = gun @ Vector((0, 0.045, -0.004))
    down = maker.palm(tucked, pouch.translation, Vector((-0.3, -0.3, -1)), Vector((-0.6, -1, 0)))
    turn = gun.to_3x3()
    load_hand = maker.palm(tucked, port, turn @ Vector((0.5, 0.35, 0.8)), turn @ Vector((-0.3, 1, 0)))
    grip = maker.under(tucked, gun)
    keys = [(0.00, grip)]
    for shell in range(4):
        start = 0.10 + 0.165 * shell
        keys += [(start, down), (start + 0.085, load_hand), (start + 0.115, load_hand)]
    keys += [(0.84, grip), (0.88, maker.under(tucked, gun, PUMP_TRAVEL)), (0.93, grip), (1.0, grip)]
    frames = []
    for rank in range(61):
        t = rank / 60
        pose = maker.copy(tucked)
        after = next(i for i, key in enumerate(keys) if key[0] >= t)
        before = max(after - 1, 0)
        (a, x), (b, y) = keys[before], keys[after]
        share = ease((t - a) / (b - a)) if b > a else 1
        place = x.translation.lerp(y.translation, share) + Vector((0, -0.05, 0)) * math.sin(math.pi * share) * float(x is not y)
        hand = Matrix.Translation(place) @ x.to_quaternion().slerp(y.to_quaternion(), share).to_matrix().to_4x4()
        hold(poser, pose, "l", hand, (0.8, -0.1, -0.8))
        frames.append(pose)
    clips["shotgun_reload"] = frames

    # Coup de pompe à l'épaule, rejoué après chaque tir. Même courbe dans `pump_offset` du client.
    frames = []
    for rank in range(25):
        t = rank / 24
        pulled = ease((t - 0.32) / 0.20) * (1 - ease((t - 0.58) / 0.22))
        pose = maker.shoulder()
        weapon = pose["hand_r"] @ maker.held
        tilt = weapon @ Matrix.Rotation(math.radians(-5 * pulled), 4, "X") @ Matrix.Rotation(math.radians(4 * pulled), 4, "Y")
        maker.grasp(pose, tilt, PUMP_TRAVEL * pulled)
        frames.append(pose)
    clips["shotgun_pump"] = frames

    # Ranger une arme. Le jeu joue la même animation à l'envers pour la sortir.
    carry = clips["shotgun_carry"][0]
    frames = []
    for rank in range(19):
        t = rank / 18
        pose = poser.blend(carry, maker.copy(idle), ease(t / 0.8))
        poser.spin(pose, "spine_03", (1, 0, 0), -6 * ease(t))
        poser.spin(pose, "spine_03", (0, 0, 1), 10 * ease(t))
        start = carry["hand_r"] @ maker.held
        behind = pose["spine_03"] @ poser.rest["spine_03"].inverted() @ poser.rest["stow_shotgun"]
        over = frame((-0.30, -0.13, 1.60), (0.35, -0.15, 0.9), (0, -1, 0.1))
        place = bezier(start.translation, over.translation, behind.translation, ease(t))
        first, second = start.to_quaternion().slerp(over.to_quaternion(), ease(t * 2)), behind.to_quaternion()
        turned = first.slerp(second, ease(t * 2 - 1))
        weapon = Matrix.Translation(place) @ turned.to_matrix().to_4x4()
        hold(poser, pose, "r", weapon @ maker.held.inverted(), (-1, -0.1, 0.35 * ease(t) - 0.3))
        frames.append(pose)
    clips["stow_shotgun"] = frames
    frames = []
    for rank in range(15):
        t = rank / 14
        pose = maker.copy(idle)
        poser.spin(pose, "spine_02", (0, 1, 0), -5 * ease(t))
        poser.spin(pose, "Head", (1, 0, 0), 12 * math.sin(math.pi * t))
        start = pose["hand_r"] @ maker.held
        home = pose["thigh_r"] @ poser.rest["thigh_r"].inverted() @ poser.rest["stow_pistol"]
        above = home.translation + Vector((-0.03, 0.02, 0.17))
        place = bezier(start.translation, above, home.translation, ease(t))
        turned = start.to_quaternion().slerp(home.to_quaternion(), ease(t * 1.6))
        weapon = Matrix.Translation(place) @ turned.to_matrix().to_4x4()
        hold(poser, pose, "r", weapon @ maker.held.inverted(), (-0.6, 1, 0.1))
        frames.append(pose)
    clips["stow_pistol"] = frames
    return clips


def bezier(a, b, c, t):
    return a * (1 - t) ** 2 + b * 2 * t * (1 - t) + c * t ** 2


def main():
    characters, library, output = (Path(a) for a in sys.argv[sys.argv.index("--") + 1:])
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.context.scene.render.fps = rig.FPS

    armature, parts = load(characters / "Base Characters/Godot - UE/Superhero_Female_FullBody.gltf")
    hair_rig, hair = load(characters / "Hairstyles/Rigged to Head Bone/glTF (Godot -Unreal)/Hair_Long.gltf")
    for shape in hair:
        shape.parent = armature
        for modifier in shape.modifiers:
            if modifier.type == "ARMATURE":
                modifier.object = armature
    bpy.data.objects.remove(hair_rig)

    body = next(o for o in parts if o.name.startswith("Superhero"))
    dress(body)
    for shape in parts + hair:
        if shape is not body:
            shape.data.materials.clear()
            shape.data.materials.append(material("eyes" if shape.name.startswith("Eyes") else "hair"))
    everything = [body, *[p for p in parts if p is not body], *hair, *outfit(body, armature)]
    tuck(body)

    source, mannequin = load(library / "Unreal-Godot/UAL1_Standard.glb")
    originals = {a.name: a for a in bpy.data.actions}
    poser = Poser(armature)
    clips, level = {}, None
    for original, name in CLIPS.items():
        poses = sample(source, poser, originals[original])
        if name.startswith("aim"):
            level = level or poses[0]["hand_r"].to_3x3().normalized()
            for pose in poses:
                firm_grip(poser, pose, level)
        if name in GAITS:
            poses = steady_legs(poser, poses, GAITS[name])
        clips[name] = poses
    extra_bones(armature, clips["aim"][0])
    poser = Poser(armature)
    for poses in clips.values():
        for pose in poses:
            for bone in poser.bones:
                if bone not in pose:
                    above = poser.parent[bone]
                    pose[bone] = pose[above] @ poser.rest[above].inverted() @ poser.rest[bone]
    clips |= shotgun_clips(poser, clips["idle"][0], clips["aim"][0])
    for leftover in [*mannequin, source]:
        bpy.data.objects.remove(leftover)
    kept = [poser.bake(name, poses) for name, poses in clips.items()]
    armature.name = "ines"
    rig.join(everything, "ines_body")
    rig.export(output, armature, kept)


main()
