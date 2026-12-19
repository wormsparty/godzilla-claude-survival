"""Outils communs aux scripts de personnages : import, habillage, poses, animations, export."""

import math

import bmesh
import bpy
from mathutils import Matrix, Quaternion, Vector
from mathutils.kdtree import KDTree

SIDES = ("l", "r")
FPS = 30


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


def cylinder_uv(mesh, scale=0.5):
    """Hachures des personnages : elles suivent les UV, ici enroulés autour de la verticale."""
    uv = mesh.loops.layers.uv.active or mesh.loops.layers.uv.new("UVMap")
    for face in mesh.faces:
        for loop in face.loops:
            co = loop.vert.co
            loop[uv].uv = (math.atan2(co.x, co.y) / math.tau, co.z * scale)


def new_shape(armature, mesh, name):
    """Objet animé par le squelette, encore sans poids."""
    data = bpy.data.meshes.new(name)
    for face in mesh.faces:
        face.smooth = True
    mesh.to_mesh(data)
    mesh.free()
    shape = bpy.data.objects.new(name, data)
    bpy.context.collection.objects.link(shape)
    shape.parent = armature
    shape.modifiers.new("Armature", "ARMATURE").object = armature
    return shape


def weigh(shape, index, weights):
    """Au plus quatre os par sommet, de somme 1."""
    strongest = sorted(((v, k) for k, v in weights.items() if v > 0), reverse=True)[:4]
    whole = sum(value for value, _ in strongest)
    for value, bone in strongest:
        group = shape.vertex_groups.get(bone) or shape.vertex_groups.new(name=bone)
        group.add([index], value / whole, "REPLACE")


def follow_body(shape, body, reach=24, adjust=None):
    """La pièce suit les sommets du corps les plus proches. `adjust(co, poids)` peut corriger."""
    tree = KDTree(len(body.data.vertices))
    for vertex in body.data.vertices:
        tree.insert(vertex.co, vertex.index)
    tree.balance()
    groups = {g.index: g.name for g in body.vertex_groups}
    for vertex in shape.data.vertices:
        total = {}
        for _, index, distance in tree.find_n(vertex.co, reach):
            for weight in body.data.vertices[index].groups:
                bone = groups[weight.group]
                total[bone] = total.get(bone, 0) + weight.weight / (0.02 + distance)
        if adjust:
            total = adjust(vertex.co, total) or total
        weigh(shape, vertex.index, total)


def loft(points, rings, limit, sides=40, round_off=0.9):
    """Tube autour de `points` : (hauteur, marge), de bas en haut. La marge peut dépendre de l'angle."""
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
            extra = margin(angle) if callable(margin) else margin
            layer.append(mesh.verts.new(middle + outward * (max(ellipse, radius * round_off) + extra)))
        layers.append(layer)
    for lower, upper in zip(layers, layers[1:]):
        for side in range(sides):
            after = (side + 1) % sides
            # Enroulement vers l'extérieur : recalc_face_normals se trompe sur un tube ouvert.
            mesh.faces.new((lower[after], lower[side], upper[side], upper[after]))
    mesh.normal_update()
    return mesh


def relax(mesh, weight, steps):
    """Lisse les sommets : `weight(sommet)` entre 0 et 1."""
    amounts = {v: weight(v) for v in mesh.verts}
    amounts = {v: a for v, a in amounts.items() if a > 0 and not v.is_boundary}
    for _ in range(steps):
        moved = {}
        for vertex, amount in amounts.items():
            around = [e.other_vert(vertex).co for e in vertex.link_edges]
            moved[vertex] = vertex.co.lerp(sum(around, Vector()) / len(around), 0.5 * amount)
        for vertex, co in moved.items():
            vertex.co = co


def reshape(armature, shapes, factors):
    """Change les proportions : {os: (longueur, épaisseur)}. Os et sommets suivent ensemble.

    La longueur se compte vers l'os enfant, l'épaisseur en travers.
    """
    bones = armature.data.bones
    heads = {b.name: b.head_local.copy() for b in bones}
    axes = {}
    for bone in bones:
        child = next((c for c in bone.children if not c.name.startswith(("clavicle", "thigh", "thumb"))), None)
        path = (child.head_local if child else bone.tail_local) - bone.head_local
        axes[bone.name] = path.normalized() if path.length > 1e-5 else Vector((0, 0, 1))
    stretch, moved = {}, {}
    for bone in bones:
        long, thick = factors.get(bone.name, (1, 1))
        axis = axes[bone.name]
        along = Matrix([[a * b for b in axis] for a in axis])
        stretch[bone.name] = Matrix.Identity(3) * thick + along * (long - thick)
        parent = bone.parent
        if parent is None:
            moved[bone.name] = heads[bone.name]
        else:
            # Seule la longueur du parent déplace l'articulation, pas son épaisseur.
            offset = heads[bone.name] - heads[parent.name]
            long = factors.get(parent.name, (1, 1))[0]
            axis = axes[parent.name]
            offset = offset + axis * offset.dot(axis) * (long - 1)
            moved[bone.name] = moved[parent.name] + offset
    for shape in shapes:
        names = {g.index: g.name for g in shape.vertex_groups}
        for vertex in shape.data.vertices:
            total, whole = Vector(), 0
            for weight in vertex.groups:
                name = names[weight.group]
                total += (moved[name] + stretch[name] @ (vertex.co - heads[name])) * weight.weight
                whole += weight.weight
            if whole > 0:
                vertex.co = total / whole
    bpy.context.view_layer.objects.active = armature
    bpy.ops.object.mode_set(mode="EDIT")
    for bone in armature.data.edit_bones:
        bone.use_connect = False
    for bone in armature.data.edit_bones:
        shift = moved[bone.name] - heads[bone.name]
        bone.head, bone.tail = bone.head + shift, bone.tail + shift
    bpy.ops.object.mode_set(mode="OBJECT")


def add_chain(armature, prefix, parent, points):
    """Suite d'os libres, que le jeu fait pendre : `loose_<nom>_<rang>`."""
    bpy.context.view_layer.objects.active = armature
    bpy.ops.object.mode_set(mode="EDIT")
    bones = armature.data.edit_bones
    above = bones[parent]
    names = []
    for rank, (start, end) in enumerate(zip(points, points[1:])):
        bone = bones.new(f"loose_{prefix}_{rank}")
        bone.head, bone.tail, bone.parent = start, end, above
        above = bone
        names.append(bone.name)
    bpy.ops.object.mode_set(mode="OBJECT")
    return names


def weigh_chain(shape, names, points, root, blend=0.5):
    """Poids le long d'une chaîne d'os, par projection sur ses segments."""
    for vertex in shape.data.vertices:
        best = min(range(len(names)), key=lambda i: segment(vertex.co, points[i], points[i + 1])[1])
        share, _ = segment(vertex.co, points[best], points[best + 1])
        total = {names[best]: 1.0}
        if share < blend:
            above = names[best - 1] if best else root
            total = {names[best]: 0.5 + share, above: 0.5 - share}
        weigh(shape, vertex.index, total)


def segment(point, start, end):
    """Position le long du segment (0 à 1) et distance."""
    path = end - start
    share = max(0.0, min(1.0, (point - start).dot(path) / max(path.length_squared, 1e-9)))
    return share, (point - start - path * share).length


class Poser:
    """Poses en matrices dans l'espace du squelette : chaque rotation entraîne les os enfants."""

    def __init__(self, armature):
        self.armature = armature
        self.bones = [b.name for b in armature.data.bones]
        self.rest = {b.name: b.matrix_local.copy() for b in armature.data.bones}
        self.parent = {b.name: b.parent.name if b.parent else None for b in armature.data.bones}
        self.below = {b.name: [b.name, *(c.name for c in b.children_recursive)] for b in armature.data.bones}

    def stand(self):
        return {name: matrix.copy() for name, matrix in self.rest.items()}

    def turn(self, pose, bone, rotation):
        """Tourne un os et sa descendance autour de sa tête, dans les axes du monde."""
        head = pose[bone].translation.copy()
        move = Matrix.Translation(head) @ rotation.to_matrix().to_4x4() @ Matrix.Translation(-head)
        for name in self.below[bone]:
            pose[name] = move @ pose[name]

    def spin(self, pose, bone, axis, degrees):
        self.turn(pose, bone, Quaternion(Vector(axis), math.radians(degrees)))

    def shift(self, pose, bone, offset):
        for name in self.below[bone]:
            pose[name] = Matrix.Translation(Vector(offset)) @ pose[name]

    def reach(self, pose, chain, target, pole):
        """Plie deux segments pour amener le troisième os sur `target`, coude vers `pole`."""
        first, second, last = chain
        target, pole = Vector(target), Vector(pole)
        start = pose[first].translation.copy()
        upper = (pose[second].translation - start).length
        lower = (pose[last].translation - pose[second].translation).length
        path = target - start
        reach = max(abs(upper - lower) + 1e-3, min(path.length, (upper + lower) * 0.998))
        axis = path.normalized()
        side = pole - axis * pole.dot(axis)
        side = side.normalized() if side.length > 1e-4 else axis.orthogonal().normalized()
        along = (upper ** 2 - lower ** 2 + reach ** 2) / (2 * reach)
        elbow = start + axis * along + side * math.sqrt(max(0.0, upper ** 2 - along ** 2))
        self.turn(pose, first, (pose[second].translation - start).rotation_difference(elbow - start))
        end = start + axis * reach
        self.turn(pose, second, (pose[last].translation - elbow).rotation_difference(end - elbow))

    def point(self, pose, bone, child, direction):
        """Oriente un os vers une direction, mesurée jusqu'à un os enfant."""
        now = pose[child].translation - pose[bone].translation
        self.turn(pose, bone, now.rotation_difference(Vector(direction)))

    def blend(self, a, b, share):
        """Mélange deux poses par leurs rotations locales."""
        result = {}
        for name in self.bones:
            above = self.parent[name]
            locals_ = []
            for pose in (a, b):
                base = pose[above] if above else Matrix()
                locals_.append(base.inverted() @ pose[name])
            turn = locals_[0].to_quaternion().slerp(locals_[1].to_quaternion(), share)
            place = locals_[0].translation.lerp(locals_[1].translation, share)
            base = result[above] if above else Matrix()
            result[name] = base @ Matrix.Translation(place) @ turn.to_matrix().to_4x4()
        return result

    def bake(self, name, poses, moving=("pelvis",)):
        """Enregistre une animation, une pose par image."""
        action = bpy.data.actions.new(name)
        action.use_fake_user = True
        self.armature.animation_data_create().action = action
        for bone in self.bones:
            posed = self.armature.pose.bones[bone]
            posed.rotation_mode = "QUATERNION"
            above = self.parent[bone]
            rest = self.rest[above].inverted() @ self.rest[bone] if above else self.rest[bone]
            before = None
            for frame, pose in enumerate(poses):
                local = pose[above].inverted() @ pose[bone] if above else pose[bone]
                basis = rest.inverted() @ local
                turn = basis.to_quaternion()
                if before and before.dot(turn) < 0:
                    turn.negate()
                before = turn
                posed.rotation_quaternion = turn
                posed.keyframe_insert("rotation_quaternion", frame=frame)
                if bone in moving:
                    posed.location = basis.translation
                    posed.keyframe_insert("location", frame=frame)
        return action


def sample(source, poser, action, first=None, last=None):
    """Poses d'une animation de la bibliothèque, reportées os par os : les squelettes sont en T."""
    scene = bpy.context.scene
    source.animation_data_create().action = action
    if action.slots:
        source.animation_data.action_slot = action.slots[0]
    theirs = {b.name: b.matrix_local for b in source.data.bones}
    scale = poser.rest["pelvis"].translation.z / theirs["pelvis"].translation.z
    start, end = (round(f) for f in action.frame_range)
    start, end = (start if first is None else first), (end if last is None else last)
    poses = []
    for frame in range(start, end + 1):
        scene.frame_set(frame)
        pose = {}
        for bone in poser.bones:
            above = poser.parent[bone]
            ours = poser.rest[bone]
            local = poser.rest[above].inverted() @ ours if above else ours
            place = (pose[above] @ local) if above else ours.copy()
            if bone in theirs and bone in source.pose.bones:
                current = source.pose.bones[bone].matrix
                turn = (current.to_3x3().normalized() @ theirs[bone].to_3x3().normalized().inverted()
                        @ ours.to_3x3().normalized())
                head = place.translation
                if bone == "pelvis":
                    head = ours.translation + (current.translation - theirs[bone].translation) * scale
                place = Matrix.Translation(head) @ turn.to_4x4()
            pose[bone] = place
        poses.append(pose)
    return poses


def tidy_layers(shapes):
    """Un seul jeu d'UV, pour les hachures ; les couleurs de sommets ne servent à rien."""
    for shape in shapes:
        layers = shape.data.uv_layers
        while len(layers) > 1:
            layers.remove(layers[-1])
        if layers:
            layers[0].name = "UVMap"
        while shape.data.color_attributes:
            shape.data.color_attributes.remove(shape.data.color_attributes[0])


def join(shapes, name):
    tidy_layers(shapes)
    bpy.ops.object.select_all(action="DESELECT")
    for shape in shapes:
        shape.select_set(True)
    bpy.context.view_layer.objects.active = shapes[0]
    if len(shapes) > 1:
        bpy.ops.object.join()
    shapes[0].name = shapes[0].data.name = name
    return shapes[0]


def export(output, armature, kept):
    """Écrit le GLB avec les seules animations de `kept`."""
    for action in list(bpy.data.actions):
        if action not in kept:
            bpy.data.actions.remove(action)
    armature.animation_data.action = None
    for bone in armature.pose.bones:
        bone.matrix_basis = Matrix()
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
