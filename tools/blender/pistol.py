"""Modèle du pistolet, formes du projet : blender -b -P tools/blender/pistol.py -- assets/models/pistol.glb

Origine à la poignée, canon vers +Y de Blender, soit -Z une fois exporté.
"""

import sys

import bmesh
import bpy
from mathutils import Matrix

# (matériau, centre, taille, inclinaison autour de X)
PARTS = [
    ("gun_slide", (0, 0.055, 0.052), (0.028, 0.190, 0.030), 0.0),
    ("gun_frame", (0, 0.060, 0.030), (0.024, 0.150, 0.020), 0.0),
    ("gun_frame", (0, -0.012, -0.022), (0.027, 0.046, 0.100), -0.22),
    ("gun_frame", (0, 0.048, 0.000), (0.010, 0.050, 0.006), 0.0),
    ("gun_frame", (0, 0.071, 0.012), (0.010, 0.006, 0.026), 0.0),
    ("gun_slide", (0, 0.142, 0.071), (0.005, 0.008, 0.008), 0.0),
    ("gun_slide", (0, -0.032, 0.071), (0.018, 0.008, 0.008), 0.0),
]

bpy.ops.wm.read_factory_settings(use_empty=True)
mesh = bmesh.new()
names = sorted({part[0] for part in PARTS})
for name, center, size, tilt in PARTS:
    matrix = Matrix.Translation(center) @ Matrix.Rotation(tilt, 4, "X") @ Matrix.Diagonal((*size, 1))
    made = bmesh.ops.create_cube(mesh, size=1.0, matrix=matrix, calc_uvs=True)
    for face in {f for v in made["verts"] for f in v.link_faces}:
        face.material_index = names.index(name)
data = bpy.data.meshes.new("pistol")
mesh.to_mesh(data)
for name in names:
    data.materials.append(bpy.data.materials.new(name))
bpy.context.collection.objects.link(bpy.data.objects.new("pistol", data))
bpy.ops.export_scene.gltf(filepath=sys.argv[sys.argv.index("--") + 1], export_format="GLB", export_yup=True)
