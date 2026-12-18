"""Assemble Inès : corps et cheveux Quaternius, vêtements déduits du corps, animations reportées.

    blender -b -P tools/blender/ines.py -- <base_characters> <animation_library> assets/models/ines.glb

<base_characters>   dossier « Universal Base Characters[Standard] » décompressé
<animation_library> dossier « Animation Library[Standard] » décompressé
Sources et licences : assets/CREDITS.md. Les archives d'origine ne sont pas versionnées.
"""

import math
import sys
from pathlib import Path

import bmesh
import bpy
from mathutils import Matrix, Quaternion, Vector
from mathutils.kdtree import KDTree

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
    "Pistol_Shoot": "shoot",
    "Pistol_Reload": "reload",
    "Hit_Chest": "hit",
    "Death01": "death",
}

# Nom dans le corps (convention Unreal) -> nom dans la bibliothèque d'animations.
BONES = {
    "root": "root",
    "pelvis": "DEF-hips",
    "spine_01": "DEF-spine.001",
    "spine_02": "DEF-spine.002",
    "spine_03": "DEF-spine.003",
    "neck_01": "DEF-neck",
    "Head": "DEF-head",
}
for side in "lr":
    S = side.upper()
    for ours, theirs in {
        "clavicle": "shoulder", "upperarm": "upper_arm", "lowerarm": "forearm", "hand": "hand",
        "thigh": "thigh", "calf": "shin", "foot": "foot", "ball": "toe",
    }.items():
        BONES[f"{ours}_{side}"] = f"DEF-{theirs}.{S}"
    for finger in ("index", "middle", "ring", "pinky", "thumb"):
        name = finger if finger == "thumb" else f"f_{finger}"
        for joint in ("01", "02", "03"):
            BONES[f"{finger}_{joint}_{side}"] = f"DEF-{name}.{joint}.{S}"

# Dans ces cycles d'origine, le genou se déplie en une seule clé (60 degrés) : on lisse les jambes.
GAITS = {"walk": 1.0, "jog": 1.5, "sprint": 1.3}  # écart type, en clés
LEGS = ("thigh", "calf", "foot", "ball")

# Prise du pistolet, en mètres : droite, avant, haut par rapport au canon.
FINGERS = ("thumb", "index", "middle", "ring", "pinky")
RAISE = (0.0, 0.0, 0.08)
SUPPORT = (-0.025, 0.014, 0.032)
GRIP = (0.0, -0.045, -0.012)
LEVEL = []  # orientation de la main droite dans la pose de visée, canon à plat

COAT, TROUSERS, BOOTS, GLOVES, SKIN = "coat", "trousers", "boots", "gloves", "skin"
GARMENTS = [COAT, TROUSERS, BOOTS, GLOVES, SKIN]
# Coupes en pose en T, en mètres.
NECK, WAIST, BOOT_TOP, WRIST = 1.475, 0.93, 0.34, 0.60


def load(path):
    before = set(bpy.data.objects)
    bpy.ops.import_scene.gltf(filepath=str(path))
    new = [o for o in bpy.data.objects if o not in before]
    for shape in [o for o in new if o.name.startswith("Icosphere")]:
        bpy.data.objects.remove(shape)
        new.remove(shape)
    armature = next(o for o in new if o.type == "ARMATURE")
    return armature, [o for o in new if o.type == "MESH"]


def material(name):
    found = bpy.data.materials.get(name) or bpy.data.materials.new(name)
    found.use_fake_user = False
    return found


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
    data = bpy.data.meshes.new(name)
    for face in mesh.faces:
        face.smooth = True
    mesh.loops.layers.uv.new("UVMap")
    uv = mesh.loops.layers.uv.active
    for face in mesh.faces:
        for loop in face.loops:
            co = loop.vert.co
            loop[uv].uv = (math.atan2(co.x, co.y) / math.tau, co.z * 0.5)
    mesh.to_mesh(data)
    mesh.free()
    data.materials.append(material(garment_name))
    shape = bpy.data.objects.new(name, data)
    bpy.context.collection.objects.link(shape)
    shape.parent = armature
    shape.modifiers.new("Armature", "ARMATURE").object = armature

    tree = KDTree(len(body.data.vertices))
    for vertex in body.data.vertices:
        tree.insert(vertex.co, vertex.index)
    tree.balance()
    groups = {g.index: g.name for g in body.vertex_groups}
    for vertex in data.vertices:
        total = {}
        # Côté opposé inclus : le bas de la veste se tend entre les deux jambes.
        near = tree.find_n(vertex.co, reach)
        for _, index, distance in near:
            for weight in body.data.vertices[index].groups:
                bone = groups[weight.group]
                total[bone] = total.get(bone, 0) + weight.weight / (0.02 + distance)
        if name == "jacket" and vertex.co.z < WAIST:
            # Un pan de tissu suit surtout le bassin : copier les jambes dessinerait un short.
            follow = 0.7 * min(1.0, (WAIST - vertex.co.z) / 0.14)
            left = max(0.0, min(1.0, 0.5 + vertex.co.x / 0.2))
            total = {"pelvis": 1 - follow, "thigh_l": follow * left, "thigh_r": follow * (1 - left)}
        strongest = sorted(total.items(), key=lambda item: -item[1])[:4]
        whole = sum(value for _, value in strongest)
        for bone, value in strongest:
            group = shape.vertex_groups.get(bone) or shape.vertex_groups.new(name=bone)
            group.add([vertex.index], value / whole, "REPLACE")
    return shape


def loft(body, rings, limit, sides=40):
    """Tube autour du corps : à chaque hauteur, l'enveloppe convexe de la coupe plus une marge."""
    points = [v.co.copy() for v in body.data.vertices]
    mesh = bmesh.new()
    layers = []
    for height, margin in rings:
        cut = [p for p in points if abs(p.z - height) < 0.02 and abs(p.x) < limit]
        middle = Vector((0, (min(p.y for p in cut) + max(p.y for p in cut)) / 2, height))
        layer = []
        for side in range(sides):
            angle = math.tau * side / sides
            outward = Vector((math.sin(angle), math.cos(angle), 0))
            radius = max((p - middle).dot(outward) for p in cut)
            # La fonction d'appui gonfle les diagonales : on la ramène vers une ellipse.
            wide = max(abs(p.x) for p in cut)
            deep = max(abs(p.y - middle.y) for p in cut)
            ellipse = wide * deep / math.hypot(deep * math.sin(angle), wide * math.cos(angle))
            layer.append(mesh.verts.new(middle + outward * (max(ellipse, radius * 0.9) + margin)))
        layers.append(layer)
    for lower, upper in zip(layers, layers[1:]):
        for side in range(sides):
            after = (side + 1) % sides
            # Enroulement vers l'extérieur : recalc_face_normals se trompe sur un tube ouvert.
            mesh.faces.new((lower[after], lower[side], upper[side], upper[after]))
    mesh.normal_update()
    return mesh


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
    jacket = [(0.80, 0.036), (0.84, 0.035), (0.88, 0.029), (0.93, 0.017), (0.98, 0.011), (1.02, 0.006),
              (1.06, 0.011), (1.11, 0.016), (1.16, 0.018), (1.21, 0.017), (1.26, 0.014), (1.30, 0.007),
              (1.335, -0.004)]
    belt = [(0.995, 0.012), (0.998, 0.020), (1.030, 0.020), (1.033, 0.008)]
    collar = [(1.445, 0.004), (1.47, 0.012), (1.505, 0.018), (1.508, 0.008)]
    return [
        add_piece(body, armature, loft(body, jacket, 0.21), "jacket", COAT, 60),
        add_piece(body, armature, loft(body, belt, 0.21), "belt", BOOTS, 40),
        add_piece(body, armature, loft(body, collar, 0.075, 28), "collar", COAT),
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


def bend_arm(pose, side, wrist):
    """Amène un poignet à `wrist` en pliant le coude dans son plan ; la main garde son orientation."""
    names = [f"{part}_{side}" for part in ("upperarm", "lowerarm", "hand")]
    shoulder, elbow, hand = (pose[name].translation.copy() for name in names)
    upper, lower = (elbow - shoulder).length, (hand - elbow).length
    path = wrist - shoulder
    reach = min(path.length, (upper + lower) * 0.995)
    axis = path.normalized()
    bend = (elbow - shoulder) - axis * (elbow - shoulder).dot(axis)
    along = (upper ** 2 - lower ** 2 + reach ** 2) / (2 * reach)
    new_elbow = shoulder + axis * along + bend.normalized() * math.sqrt(max(0, upper ** 2 - along ** 2))
    new_hand = shoulder + axis * reach
    for name, start, before, after in ((names[0], shoulder, elbow - shoulder, new_elbow - shoulder),
                                       (names[1], new_elbow, hand - elbow, new_hand - new_elbow)):
        turn = before.rotation_difference(after).to_matrix() @ pose[name].to_3x3()
        pose[name] = Matrix.Translation(start) @ turn.to_4x4()
    move = Matrix.Translation(new_hand - hand)
    for name in pose:
        if name == names[2] or name.endswith(f"_{side}") and name.startswith(FINGERS):
            pose[name] = move @ pose[name]


def firm_grip(pose, level):
    """Remonte l'arme vers les yeux et referme la main gauche sur la droite.

    Les décalages sont dans le repère du canon : droite, avant, haut. `level` est l'orientation de
    la main droite quand le canon est à plat.
    """
    tilt = pose["hand_r"].to_3x3().normalized() @ level.inverted()

    def shift(offset):
        return tilt @ Vector((-offset[0], -offset[1], offset[2]))

    right_wrist = pose["hand_r"].translation + shift(RAISE)
    left_wrist = pose["hand_l"].translation + shift(RAISE) + shift(SUPPORT)
    bend_arm(pose, "r", right_wrist)
    bend_arm(pose, "l", left_wrist)


def retarget(source, target, action, name):
    """Copie l'orientation de chaque os dans l'espace du squelette : les deux sont en pose en T."""
    scene = bpy.context.scene
    source.animation_data.action = action
    if action.slots:
        source.animation_data.action_slot = action.slots[0]
    result = bpy.data.actions.new(name)
    result.use_fake_user = True
    target.animation_data_create().action = result

    rest = {b: (source.data.bones[BONES[b]].matrix_local, target.data.bones[b].matrix_local) for b in BONES}
    scale = rest["pelvis"][1].translation.z / rest["pelvis"][0].translation.z
    start, end = (round(f) for f in action.frame_range)
    order = [b.name for b in target.data.bones if b.name in BONES]  # parents d'abord
    rotations = {bone: [] for bone in order}
    for frame in range(start, end + 1):
        scene.frame_set(frame)
        pose = {}
        for bone in order:
            theirs, ours = rest[bone]
            current = source.pose.bones[BONES[bone]].matrix
            turn = (current.to_3x3().normalized() @ theirs.to_3x3().normalized().inverted()
                    @ ours.to_3x3().normalized())
            parent = target.data.bones[bone].parent
            if parent:
                local_rest = rest[parent.name][1].inverted() @ ours
                head = pose[parent.name] @ local_rest.translation
            else:
                local_rest, head = ours, ours.translation
            if bone == "pelvis":
                head = ours.translation + (current.translation - theirs.translation) * scale
            pose[bone] = Matrix.Translation(head) @ turn.to_4x4()
        if name.startswith("aim"):
            if name == "aim" and frame == start:
                LEVEL.append(pose["hand_r"].to_3x3().normalized())
            firm_grip(pose, LEVEL[0])
        for bone in order:
            parent = target.data.bones[bone].parent
            ours = rest[bone][1]
            local_rest = rest[parent.name][1].inverted() @ ours if parent else ours
            local = pose[bone] if not parent else pose[parent.name].inverted() @ pose[bone]
            basis = local_rest.inverted() @ local
            posed = target.pose.bones[bone]
            posed.rotation_mode = "QUATERNION"
            rotations[bone].append(basis.to_quaternion())
            if bone == "pelvis":
                posed.location = basis.translation
                posed.keyframe_insert("location", frame=frame - start)
    for bone, turns in rotations.items():
        if name in GAITS and bone.startswith(LEGS):
            turns = smooth_cycle(turns, GAITS[name])
        posed = target.pose.bones[bone]
        for index, rotation in enumerate(turns):
            if index and turns[index - 1].dot(rotation) < 0:
                rotation.negate()
            posed.rotation_quaternion = rotation
            posed.keyframe_insert("rotation_quaternion", frame=index)
    return result


def weapon_bone(armature, aim):
    """Os de l'arme, enfant de la main droite : canon vers l'avant et à plat dans la pose de visée."""
    armature.animation_data.action = aim
    bpy.context.scene.frame_set(2)
    hand = armature.pose.bones["hand_r"].matrix.copy()
    grip = (armature.pose.bones["middle_01_r"].matrix.translation
            + armature.pose.bones["index_03_r"].matrix.translation) / 2
    # L'axe Y d'un os est sa longueur : il suit le canon, Z est vers le haut.
    # Paume contre le dos de la crosse, fourche du pouce juste sous la culasse.
    grip += Vector((-GRIP[0], -GRIP[1], GRIP[2]))
    wanted = Matrix.Translation(grip) @ Matrix.Rotation(math.pi, 4, "Z")
    local = hand.inverted() @ wanted
    bpy.context.view_layer.objects.active = armature
    bpy.ops.object.mode_set(mode="EDIT")
    parent = armature.data.edit_bones["hand_r"]
    bone = armature.data.edit_bones.new("weapon")
    bone.head, bone.tail = (0, 0, 0), (0, 0.1, 0)
    bone.parent = parent
    bone.matrix = parent.matrix @ local
    bpy.ops.object.mode_set(mode="OBJECT")


def main():
    characters, library, output = (Path(a) for a in sys.argv[sys.argv.index("--") + 1:])
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.context.scene.render.fps = 30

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

    source, mannequin = load(library / "Godot/AnimationLibrary_Godot_Standard.glb")
    originals = {a.name: a for a in bpy.data.actions}
    kept = []
    for original, name in CLIPS.items():
        kept.append(retarget(source, armature, originals[original], name))
    for action in list(bpy.data.actions):
        if action not in kept:
            bpy.data.actions.remove(action)
    for leftover in [*mannequin, source]:
        bpy.data.objects.remove(leftover)
    weapon_bone(armature, bpy.data.actions["aim"])
    armature.animation_data.action = None
    for bone in armature.pose.bones:
        bone.matrix_basis = Matrix()

    # Seul le premier jeu d'UV sert aux hachures ; les couleurs de sommets ne servent à rien.
    for shape in everything:
        layers = shape.data.uv_layers
        while len(layers) > 1:
            layers.remove(layers[-1])
        if layers:
            layers[0].name = "UVMap"
        while shape.data.color_attributes:
            shape.data.color_attributes.remove(shape.data.color_attributes[0])

    armature.name = "ines"
    bpy.ops.object.select_all(action="DESELECT")
    for shape in everything:
        shape.select_set(True)
    bpy.context.view_layer.objects.active = body
    bpy.ops.object.join()
    body.name = body.data.name = "ines_body"

    output.parent.mkdir(parents=True, exist_ok=True)
    bpy.ops.export_scene.gltf(
        filepath=str(output.resolve()),
        export_format="GLB",
        export_animation_mode="ACTIONS",
        # Des clés linéaires : en courbe cubique, un quaternion qui change de signe entre deux
        # clés fait sauter l'os pendant une image.
        export_force_sampling=True,
        export_optimize_animation_size=True,
        export_image_format="NONE",
        export_yup=True,
    )
    print(f"écrit {output} : {output.stat().st_size / 1e6:.2f} Mo")


main()
