"""Blender (bpy) lit render of the Studio muscle meshes. Run: blender -b --python this.py -- glb bounds.json out_prefix view ppm samples
Writes <out>_<view>_beauty.png (RGBA) and <out>_<view>_id.png (flat id colours, id = index+1 in the red channel)."""
import bpy, sys, json, math, random
from mathutils import Vector, Matrix, Euler
glb, bj, out, view, ppm, samples = sys.argv[-6], sys.argv[-5], sys.argv[-4], sys.argv[-3], float(sys.argv[-2]), int(sys.argv[-1])
B = json.load(open(bj))
SKIP = {"body_context", "context_skin", "context_bone", "breathing", "hip_rotators"}
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.import_scene.gltf(filepath=glb)
for o in bpy.data.objects:
    if o.name in SKIP and o.type == 'MESH': bpy.data.objects.remove(o, do_unlink=True)
objs = sorted([o for o in bpy.data.objects if o.type == 'MESH'], key=lambda o: o.name)
random.seed(4)
def axis_of(o):
    vs = [o.matrix_world @ v.co for v in o.data.vertices]
    c = sum(vs, Vector()) / len(vs)
    import numpy as np
    A = np.array([[v.x - c.x, v.y - c.y, v.z - c.z] for v in vs]); w, vec = np.linalg.eigh(np.cov(A.T)); a = vec[:, 2]
    return Vector(a).normalized()
def make_mat(o, idx):
    m = bpy.data.materials.new(o.name); m.use_nodes = True; nt = m.node_tree; nt.nodes.clear()
    outn = nt.nodes.new("ShaderNodeOutputMaterial"); bs = nt.nodes.new("ShaderNodeBsdfPrincipled")
    tc = nt.nodes.new("ShaderNodeTexCoord")
    if o.name == "context_tendon":
        bs.inputs["Base Color"].default_value = (0.80, 0.66, 0.52, 1); bs.inputs["Roughness"].default_value = 0.42
        bs.inputs["Subsurface"].default_value = 0.05
    else:
        ax = axis_of(o); q = ax.rotation_difference(Vector((0, 0, 1))); eul = q.to_euler()
        mp = nt.nodes.new("ShaderNodeMapping"); mp.vector_type = 'POINT'; mp.inputs["Rotation"].default_value = eul
        mp.inputs["Scale"].default_value = (1, 1, 0.035)
        nt.links.new(tc.outputs["Object"], mp.inputs["Vector"])
        fine = nt.nodes.new("ShaderNodeTexNoise"); fine.inputs["Scale"].default_value = 260; fine.inputs["Detail"].default_value = 5; fine.inputs["Roughness"].default_value = 0.65; fine.inputs["Distortion"].default_value = 0.4
        coarse = nt.nodes.new("ShaderNodeTexNoise"); coarse.inputs["Scale"].default_value = 40; coarse.inputs["Detail"].default_value = 3
        nt.links.new(mp.outputs["Vector"], fine.inputs["Vector"]); nt.links.new(mp.outputs["Vector"], coarse.inputs["Vector"])
        ramp = nt.nodes.new("ShaderNodeValToRGB"); ramp.color_ramp.elements[0].color = (0.15, 0.008, 0.008, 1); ramp.color_ramp.elements[1].color = (0.44, 0.04, 0.03, 1)
        ramp.color_ramp.elements[0].position = 0.30; ramp.color_ramp.elements[1].position = 0.72
        mix = nt.nodes.new("ShaderNodeMath"); mix.operation = 'MULTIPLY_ADD'; mix.inputs[1].default_value = 0.5; 
        nt.links.new(coarse.outputs["Fac"], mix.inputs[0]); nt.links.new(fine.outputs["Fac"], mix.inputs[2])
        nt.links.new(mix.outputs["Value"], ramp.inputs["Fac"])
        tint = 0.9 + 0.2 * random.random()
        mixc = nt.nodes.new("ShaderNodeMixRGB"); mixc.blend_type = 'MULTIPLY'; mixc.inputs["Fac"].default_value = 1
        mixc.inputs["Color2"].default_value = (tint, tint * 0.95, tint * 0.95, 1)
        nt.links.new(ramp.outputs["Color"], mixc.inputs["Color1"]); nt.links.new(mixc.outputs["Color"], bs.inputs["Base Color"])
        bump = nt.nodes.new("ShaderNodeBump"); bump.inputs["Strength"].default_value = 0.55; bump.inputs["Distance"].default_value = 0.003
        nt.links.new(fine.outputs["Fac"], bump.inputs["Height"]); nt.links.new(bump.outputs["Normal"], bs.inputs["Normal"])
        bs.inputs["Roughness"].default_value = 0.34; bs.inputs["Subsurface"].default_value = 0.06
        bs.inputs["Subsurface Radius"].default_value = (1.0, 0.25, 0.15); bs.inputs["Subsurface Color"].default_value = (0.7, 0.05, 0.03, 1)
        bs.inputs["Clearcoat"].default_value = 0.35; bs.inputs["Clearcoat Roughness"].default_value = 0.25
    nt.links.new(bs.outputs["BSDF"], outn.inputs["Surface"])
    em = bpy.data.materials.new(o.name + "_id"); em.use_nodes = True; en = em.node_tree; en.nodes.clear()
    eo = en.nodes.new("ShaderNodeOutputMaterial"); ee = en.nodes.new("ShaderNodeEmission")
    ee.inputs["Color"].default_value = ((idx + 1) / 255.0, 0, 0, 1); ee.inputs["Strength"].default_value = 1
    en.links.new(ee.outputs["Emission"], eo.inputs["Surface"])
    return m, em
print('STAGE objs',len(objs),flush=True)
mats = {}
for i, o in enumerate(objs):
    bpy.context.view_layer.objects.active = o
    for p in o.data.polygons: p.use_smooth = True
    sub = o.modifiers.new("sub", 'SUBSURF'); sub.levels = int(__import__('os').environ.get('SUBD','1')); sub.render_levels = sub.levels
    if sub.levels > 0: bpy.ops.object.modifier_apply(modifier='sub'); print('APPLIED', o.name, len(o.data.polygons), flush=True)
    m, em = make_mat(o, i); mats[o.name] = (m, em)
    o.data.materials.clear(); o.data.materials.append(m)
print('STAGE mats',flush=True)
sc = bpy.context.scene
import mathutils
bb = [o.matrix_world @ Vector(c) for o in objs if o.name != 'context_tendon' for c in o.bound_box]
m_ = 0.06
x0, x1 = min(v.x for v in bb) - m_, max(v.x for v in bb) + m_
y0, y1 = min(v.z for v in bb) - m_, max(v.z for v in bb) + m_
print('BBOX', x0, x1, y0, y1, flush=True)
json.dump(dict(x0=x0, x1=x1, z0=y0, z1=y1, ppm=ppm, view=view, names=[o.name for o in objs]), open(f"{out}_{view}_meta.json", "w"))
W = int((x1 - x0) * ppm); H = int((y1 - y0) * ppm)
sc.render.resolution_x, sc.render.resolution_y, sc.render.resolution_percentage = W, H, 100
cam = bpy.data.cameras.new("c"); cam.type = 'ORTHO'; cam.ortho_scale = max(x1 - x0, y1 - y0); cam.clip_start = 0.1; cam.clip_end = 50
co = bpy.data.objects.new("c", cam); sc.collection.objects.link(co); sc.camera = co
cx, cz = (x0 + x1) / 2, (y0 + y1) / 2
# glTF import maps (x, y, z) -> blender (x, -z, y): front (+z) is blender -Y
if view == "front": co.location = (cx, -8, cz); co.rotation_euler = (math.pi / 2, 0, 0); sgn = -1
else: co.location = (-cx, 8, cz); co.rotation_euler = (math.pi / 2, 0, math.pi); sgn = 1
def light(name, loc, energy, size, color=(1, 1, 1)):
    l = bpy.data.lights.new(name, 'AREA'); l.energy = energy; l.size = size; l.color = color
    lo = bpy.data.objects.new(name, l); sc.collection.objects.link(lo); lo.location = loc
    d = Vector((0, 0, cz)) - Vector(loc); lo.rotation_euler = d.to_track_quat('-Z', 'Y').to_euler()
fy = -sgn * 0 + (-1.0 if view == "front" else 1.0)
light("key", (-1.4, 2.2 * fy, cz + 1.6), 200, 2.5, (1.0, 0.93, 0.85))
light("fill", (1.8, 2.0 * fy, cz + 0.2), 55, 3.0, (0.85, 0.9, 1.0))
light("rim", (0.0, -2.0 * fy, cz + 1.2), 70, 2.0)
w = bpy.data.worlds.new("w"); w.use_nodes = True; w.node_tree.nodes["Background"].inputs[0].default_value = (0.55, 0.52, 0.5, 1); w.node_tree.nodes["Background"].inputs[1].default_value = 0.22; sc.world = w
sc.render.engine = 'CYCLES'; sc.cycles.device = 'CPU'; sc.cycles.samples = samples; sc.cycles.use_denoising = bool(int(__import__('os').environ.get('DN','1')))
sc.cycles.denoiser = 'OPENIMAGEDENOISE'; sc.render.film_transparent = True
sc.view_settings.view_transform = 'Standard'; sc.view_settings.exposure = 0.0
sc.render.image_settings.file_format = 'PNG'; sc.render.image_settings.color_mode = 'RGBA'; sc.render.image_settings.color_depth = '8'
sc.render.threads = 2
print('STAGE render',flush=True)
sc.render.filepath = f"{out}_{view}_beauty.png"; bpy.ops.render.render(write_still=True)
# id pass
for o in objs: o.data.materials.clear(); o.data.materials.append(mats[o.name][1])
sc.cycles.samples = 1; sc.cycles.use_denoising = False; sc.cycles.filter_width = 0.01 if hasattr(sc.cycles, 'filter_width') else 1.5
sc.render.filepath = f"{out}_{view}_id.png"; bpy.ops.render.render(write_still=True)
print("DONE", W, H, [o.name for o in objs])
