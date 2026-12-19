"""Modèles des armes, formes du projet : blender -b -P tools/blender/guns.py -- assets/models

Origine à la poignée, canon vers +Y de Blender, soit -Z une fois exporté.
"""

import math
import sys
from pathlib import Path

import bmesh
import bpy
from mathutils import Matrix, Vector

# Boîte : (objet, matériau, centre, taille, inclinaison autour de X)
# Tube : (objet, matériau, centre, (rayon, longueur), None)
# Profil : (objet, matériau, épaisseur, contour (y, z), "profile")
PISTOL = [
    ("pistol", "gun_slide", (0, 0.055, 0.052), (0.028, 0.190, 0.030), 0.0),
    ("pistol", "gun_frame", (0, 0.060, 0.030), (0.024, 0.150, 0.020), 0.0),
    ("pistol", "gun_frame", (0, -0.012, -0.022), (0.027, 0.046, 0.100), -0.22),
    ("pistol", "gun_frame", (0, 0.048, 0.000), (0.010, 0.050, 0.006), 0.0),
    ("pistol", "gun_frame", (0, 0.071, 0.012), (0.010, 0.006, 0.026), 0.0),
    ("pistol", "gun_slide", (0, 0.142, 0.071), (0.005, 0.008, 0.008), 0.0),
    ("pistol", "gun_slide", (0, -0.032, 0.071), (0.018, 0.008, 0.008), 0.0),
]
SHOTGUN = [
    # Canon et tube magasin.
    ("shotgun", "gun_slide", (0, 0.325, 0.056), (0.0125, 0.50), None),
    ("shotgun", "gun_frame", (0, 0.275, 0.028), (0.0115, 0.38), None),
    ("shotgun", "gun_slide", (0, 0.440, 0.042), (0.030, 0.016, 0.050), 0.0),
    ("shotgun", "gun_slide", (0, 0.565, 0.074), (0.005, 0.008, 0.012), 0.0),
    # Boîtier, fenêtre d'éjection, pontet, détente.
    ("shotgun", "gun_frame", 0.036, [(-0.085, 0.030), (-0.060, 0.072), (0.095, 0.072), (0.095, 0.012),
                                     (-0.030, 0.008)], "profile"),
    ("shotgun", "gun_slide", (-0.0185, 0.040, 0.052), (0.004, 0.070, 0.020), 0.0),
    ("shotgun", "gun_frame", (0, 0.030, -0.018), (0.009, 0.062, 0.005), 0.0),
    ("shotgun", "gun_frame", (0, 0.060, -0.004), (0.009, 0.005, 0.030), 0.0),
    ("shotgun", "gun_slide", (0, 0.034, -0.004), (0.006, 0.006, 0.024), 0.3),
    # Crosse d'un seul tenant avec la poignée, et plaque de couche.
    ("shotgun", "gun_stock", 0.034, [(0.005, 0.014), (-0.070, 0.044), (-0.120, 0.040), (-0.315, 0.026), (-0.315, -0.092),
                                     (-0.150, -0.030), (-0.060, -0.052), (-0.030, -0.050)], "profile"),
    ("shotgun", "gun_frame", (0, -0.322, -0.033), (0.037, 0.016, 0.122), 0.0),
    # Pompe, animée par le jeu.
    ("pump", "gun_stock", (0, 0.245, 0.028), (0.024, 0.150), None),
    ("pump", "gun_frame", (0, 0.200, 0.028), (0.0255, 0.012), None),
    ("pump", "gun_frame", (0, 0.245, 0.028), (0.0255, 0.012), None),
    ("pump", "gun_frame", (0, 0.290, 0.028), (0.0255, 0.012), None),
]


def profile(mesh, width, outline):
    """Contour extrudé, aux arêtes adoucies."""
    sides = [[mesh.verts.new((x, y, z)) for y, z in outline] for x in (-width / 2, width / 2)]
    faces = [mesh.faces.new(sides[0]), mesh.faces.new(sides[1][::-1])]
    count = len(outline)
    for i in range(count):
        j = (i + 1) % count
        faces.append(mesh.faces.new((sides[0][j], sides[0][i], sides[1][i], sides[1][j])))
    bmesh.ops.recalc_face_normals(mesh, faces=faces)
    made = bmesh.ops.bevel(mesh, geom=list({e for f in faces for e in f.edges}), offset=0.005, segments=1,
                           affect="EDGES")
    return {f for f in mesh.faces if f.is_valid and (f in faces or f in made["faces"])}


def build(parts, output):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    for owner in dict.fromkeys(part[0] for part in parts):
        mesh = bmesh.new()
        mesh.loops.layers.uv.new("UVMap")
        names = sorted({part[1] for part in parts if part[0] == owner})
        for _, name, center, size, tilt in (part for part in parts if part[0] == owner):
            if tilt == "profile":
                faces = profile(mesh, center, size)
            elif tilt is None:
                matrix = Matrix.Translation(center) @ Matrix.Rotation(math.pi / 2, 4, "X")
                made = bmesh.ops.create_cone(mesh, cap_ends=True, segments=12, radius1=size[0], radius2=size[0],
                                             depth=size[1], matrix=matrix)
                faces = {f for v in made["verts"] for f in v.link_faces}
            else:
                matrix = Matrix.Translation(center) @ Matrix.Rotation(tilt, 4, "X") @ Matrix.Diagonal((*size, 1))
                made = bmesh.ops.create_cube(mesh, size=1.0, matrix=matrix)
                faces = {f for v in made["verts"] for f in v.link_faces}
            for face in faces:
                face.material_index = names.index(name)
        uv = mesh.loops.layers.uv.active
        for face in mesh.faces:
            # Projection par boîte : les hachures gardent la même taille sur toutes les pièces.
            axis = max(range(3), key=lambda i: abs(face.normal[i]))
            for loop in face.loops:
                co = [c for i, c in enumerate(loop.vert.co) if i != axis]
                loop[uv].uv = Vector(co) * 2
        data = bpy.data.meshes.new(owner)
        mesh.to_mesh(data)
        mesh.free()
        for name in names:
            data.materials.append(bpy.data.materials.get(name) or bpy.data.materials.new(name))
        bpy.context.collection.objects.link(bpy.data.objects.new(owner, data))
    bpy.ops.export_scene.gltf(filepath=str(output), export_format="GLB", export_yup=True)


folder = Path(sys.argv[sys.argv.index("--") + 1])
build(PISTOL, folder / "pistol.glb")
build(SHOTGUN, folder / "shotgun.glb")
