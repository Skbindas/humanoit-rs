"""
1-Click Blender Cycles Final-Frame Studio Render Bridge for humanoit-rs v0.2.
Supports:
  - Exported multi-material PBR .glb (Meta MHR + fitted garments + strand hair)
  - Optional 2K skin PBR texture maps (--albedo, --normal, --spec)
  - AgX color management, Principled SSS Skin, Anisotropic Hair, Fabric Sheen, 3-point softbox lighting
  - Local Blender 4.x / 5.0 Headless OR Google Colab GPU (T4 / L4)

Usage:
  blender --background --python blender_cycles_render.py -- \\
    --glb character.glb --albedo albedo.png --normal normal.png --out render.png --samples 128 --gpu
"""
import argparse, os, sys
import bpy
from mathutils import Vector

def parse_args():
    argv = sys.argv
    argv = argv[argv.index("--") + 1:] if "--" in argv else []
    ap = argparse.ArgumentParser()
    ap.add_argument("--glb", default="CHARACTER_GLB_DEFAULT")
    ap.add_argument("--albedo", default="")
    ap.add_argument("--normal", default="")
    ap.add_argument("--spec", default="")
    ap.add_argument("--out", default="character_cycles.png")
    ap.add_argument("--samples", type=int, default=128)
    ap.add_argument("--width", type=int, default=1280)
    ap.add_argument("--height", type=int, default=1600)
    ap.add_argument("--cam", choices=["body", "face"], default="body")
    ap.add_argument("--gpu", action="store_true")
    return ap.parse_args(argv)

def setup_cycles(scene, args):
    scene.render.engine = "CYCLES"
    scene.cycles.samples = args.samples
    scene.cycles.use_denoising = True
    scene.render.resolution_x = args.width
    scene.render.resolution_y = args.height
    scene.render.image_settings.file_format = "PNG"
    scene.render.filepath = os.path.abspath(args.out)
    items = [i.identifier for i in scene.view_settings.bl_rna.properties["view_transform"].enum_items]
    scene.view_settings.view_transform = "AgX" if "AgX" in items else "Filmic"
    if args.gpu:
        prefs = bpy.context.preferences.addons["cycles"].preferences
        for dev in ("OPTIX", "CUDA", "METAL", "HIP"):
            try:
                prefs.compute_device_type = dev
                prefs.get_devices()
                if any(d.type == dev for d in prefs.devices):
                    scene.cycles.device = "GPU"
                    for d in prefs.devices:
                        d.use = True
                    break
            except Exception:
                pass

def wire_skin_textures(mat, args):
    nt = mat.node_tree
    bsdf = nt.nodes.get("Principled BSDF")
    if not bsdf:
        return
    if args.albedo and os.path.exists(args.albedo):
        tex = nt.nodes.new("ShaderNodeTexImage")
        tex.image = bpy.data.images.load(os.path.abspath(args.albedo))
        nt.links.new(tex.outputs["Color"], bsdf.inputs["Base Color"])
    if args.normal and os.path.exists(args.normal):
        ntex = nt.nodes.new("ShaderNodeTexImage")
        ntex.image = bpy.data.images.load(os.path.abspath(args.normal))
        ntex.image.colorspace_settings.name = "Non-Color"
        nmap = nt.nodes.new("ShaderNodeNormalMap")
        nmap.inputs["Strength"].default_value = 0.55
        nt.links.new(ntex.outputs["Color"], nmap.inputs["Color"])
        nt.links.new(nmap.outputs["Normal"], bsdf.inputs["Normal"])
    if args.spec and os.path.exists(args.spec):
        stex = nt.nodes.new("ShaderNodeTexImage")
        stex.image = bpy.data.images.load(os.path.abspath(args.spec))
        stex.image.colorspace_settings.name = "Non-Color"
        inv = nt.nodes.new("ShaderNodeMapRange")
        inv.inputs["From Min"].default_value = 0.0
        inv.inputs["From Max"].default_value = 1.0
        inv.inputs["To Min"].default_value = 0.65
        inv.inputs["To Max"].default_value = 0.16
        nt.links.new(stex.outputs["Color"], inv.inputs["Value"])
        nt.links.new(inv.outputs["Result"], bsdf.inputs["Roughness"])

def upgrade_materials(args):
    for mat in bpy.data.materials:
        if not mat.use_nodes:
            continue
        bsdf = mat.node_tree.nodes.get("Principled BSDF")
        if not bsdf:
            continue
        name = mat.name.lower()
        if "skin" in name:
            wire_skin_textures(mat, args)
            if "Subsurface Weight" in bsdf.inputs:
                bsdf.inputs["Subsurface Weight"].default_value = 0.35
            if "Subsurface Scale" in bsdf.inputs:
                bsdf.inputs["Subsurface Scale"].default_value = 0.015
            bsdf.inputs["Roughness"].default_value = 0.42
        elif "hair" in name:
            if "Anisotropic" in bsdf.inputs:
                bsdf.inputs["Anisotropic"].default_value = 0.70
            if "Sheen Weight" in bsdf.inputs:
                bsdf.inputs["Sheen Weight"].default_value = 0.50
            bsdf.inputs["Roughness"].default_value = 0.30
        elif "fabric" in name:
            if "Sheen Weight" in bsdf.inputs:
                bsdf.inputs["Sheen Weight"].default_value = 0.55
            bsdf.inputs["Roughness"].default_value = 0.88
        elif "eye" in name:
            bsdf.inputs["Roughness"].default_value = 0.04
            if "Coat Weight" in bsdf.inputs:
                bsdf.inputs["Coat Weight"].default_value = 1.0

def add_light(name, ltype, loc, target, energy, color, size=1.4):
    ld = bpy.data.lights.new(name, type=ltype)
    ld.energy = energy
    ld.color = color
    if ltype == "AREA":
        ld.size = size
    obj = bpy.data.objects.new(name, ld)
    bpy.context.collection.objects.link(obj)
    obj.location = loc
    obj.rotation_euler = (Vector(target) - obj.location).to_track_quat("-Z", "Y").to_euler()

def main():
    args = parse_args()
    bpy.ops.wm.read_factory_settings(use_empty=True)
    scene = bpy.context.scene
    setup_cycles(scene, args)

    bpy.ops.import_scene.gltf(filepath=os.path.abspath(args.glb))
    upgrade_materials(args)

    # Dark studio cyclorama backdrop for cinematic contrast
    world = bpy.data.worlds.new("Studio")
    scene.world = world
    world.use_nodes = True
    bg = world.node_tree.nodes.get("Background")
    bg.inputs["Color"].default_value = (0.04, 0.045, 0.06, 1.0)
    bg.inputs["Strength"].default_value = 0.5

    bpy.ops.mesh.primitive_plane_add(size=10.0, location=(0, 0, 0))
    floor = bpy.context.active_object
    fmat = bpy.data.materials.new("Studio_Floor")
    fmat.use_nodes = True
    fbsdf = fmat.node_tree.nodes.get("Principled BSDF")
    fbsdf.inputs["Base Color"].default_value = (0.10, 0.11, 0.13, 1.0)
    fbsdf.inputs["Roughness"].default_value = 0.65
    floor.data.materials.append(fmat)

    add_light("Key", "AREA", (2.0, -2.5, 2.3), (0, 0, 1.05), 160, (1.0, 0.94, 0.86), 1.5)
    add_light("Fill", "AREA", (-2.6, -1.8, 1.5), (0, 0, 1.0), 48, (0.76, 0.86, 1.0), 2.2)
    add_light("Rim", "AREA", (-0.6, 2.5, 2.2), (0, 0, 1.15), 140, (0.90, 0.96, 1.0), 1.3)

    cd = bpy.data.cameras.new("Cam")
    cd.lens = 65 if args.cam == "face" else 50
    cam = bpy.data.objects.new("Cam", cd)
    scene.collection.objects.link(cam)
    if args.cam == "face":
        cam.location = (0.10, -0.58, 1.63)
        tgt = Vector((0, 0.04, 1.60))
    else:
        cam.location = (0.48, -2.85, 1.08)
        tgt = Vector((0, 0, 0.88))
    cam.rotation_euler = (tgt - cam.location).to_track_quat("-Z", "Y").to_euler()
    scene.camera = cam

    bpy.ops.render.render(write_still=True)
    print(f"Rendered Cycles studio frame -> {os.path.abspath(args.out)}")

if __name__ == "__main__":
    main()
