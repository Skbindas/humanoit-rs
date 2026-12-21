import bpy, sys, time, json, math, os, hashlib
from pathlib import Path
from mathutils import Vector
b=Path(__file__).resolve().parent

bpy.ops.wm.read_factory_settings(use_empty=True)
s=bpy.context.scene
pref=bpy.context.preferences.addons["cycles"].preferences
pref.compute_device_type='OPTIX'
pref.refresh_devices()
for device in pref.devices:
 device.use=device.type=='OPTIX' and '3050' in device.name
devs=[a.name for a in pref.devices if a.use]
print('ACTIVE',devs,flush=True)
assert len(devs)==1
s.render.engine='CYCLES'
s.cycles.device='GPU'
s.cycles.samples=int(sys.argv[2])
s.cycles.use_denoising=True
s.cycles.use_adaptive_sampling=False
s.render.use_persistent_data=True
s.render.resolution_x=1280
s.render.resolution_y=720
s.render.resolution_percentage=100
s.view_settings.view_transform="AgX"
s.view_settings.look="AgX - Medium High Contrast"
s.world=bpy.data.worlds.new('Paper'); s.world.color=(.52,.59,.63)
def mat(n,c,metal=.15,rough=.32):
 m=bpy.data.materials.new(n); m.use_nodes=True
 bs=m.node_tree.nodes.get('Principled BSDF')
 bs.inputs['Base Color'].default_value=(*c,1)
 bs.inputs['Metallic'].default_value=metal
 bs.inputs['Roughness'].default_value=rough
 return m
def point(obj,t):obj.rotation_euler=(Vector(t)-obj.location).to_track_quat('-Z','Y').to_euler()
def lit(n,l,e,color,size):
 data=bpy.data.lights.new(n,'AREA'); data.energy=e; data.color=color; data.size=size
 obj=bpy.data.objects.new(n,data);s.collection.objects.link(obj);obj.location=l;point(obj,(0,0,1))
def camera(loc,target,width):
 data=bpy.data.cameras.new('lens'); obj=bpy.data.objects.new('camera',data);s.collection.objects.link(obj);s.camera=obj
 data.type='ORTHO';data.ortho_scale=width;obj.location=loc;point(obj,target)
def floor(z,col):
 bpy.ops.mesh.primitive_plane_add(size=200,location=(0,0,z));bpy.context.object.data.materials.append(mat('paper',col,0,.86))
def ball(pt,diam,m,rot=None):
 bpy.ops.mesh.primitive_uv_sphere_add(segments=32, ring_count=24,location=pt)
 o=bpy.context.object;o.scale=diam
 if rot is not None:o.rotation_euler=rot
 o.data.materials.append(m)
 for p in o.data.polygons:p.use_smooth=True
 return o
def limb(a,b,r,m):
 v=b-a
 return ball((a+b)*.5,(r,r,v.length*.55),m,v.to_track_quat('Z','Y').to_euler())
kind=sys.argv[1]
src=b/('athletic.glb' if kind=='humanoit' else 'motion.glb')
s.render.fps=30
bpy.ops.import_scene.gltf(filepath=str(src))
objs=list(s.objects)
if kind=='humanoit':
 for o in objs:
  if o.type!='MESH':continue
  o.rotation_mode="XYZ"
  o.rotation_euler.z=.88
  for f in o.data.polygons:f.use_smooth=True
  if 'Garment' in o.name:o.data.materials[0]=mat('Cotton',(.015,.20,.20),.01,.64)
  if 'Hair' in o.name:o.data.materials[0]=mat('Ink',(.014,.048,.066),.04,.51)
  if 'Body' in o.name:o.data.materials[0]=mat('Porcelain',(.62,.72,.78),.38,.35)
  if not 'Hair' in o.name and 'Eye' not in o.name:
   sub=o.modifiers.new('Smooth','SUBSURF');sub.render_levels=1
  dup=o.copy();dup.data=o.data.copy();s.collection.objects.link(dup)
  dup.location.x-=.92;dup.location.y+=.29;dup.rotation_euler.z=-1.05
  dup.data.materials.clear();dup.data.materials.append(mat('Study',(.052,.16,.21),.38,.35))
  if 'Body' in o.name or 'Garment' in o.name:
   dup.modifiers.clear();dup.data.materials.append(mat('Edges',(.18,.66,.66)))
   wf=dup.modifiers.new('Topology','WIREFRAME');wf.use_even_offset=False;wf.thickness=.00094;wf.use_replace=False;wf.material_offset=1
 print('objects',[(o.name,list(o.dimensions))for o in objs[:3]],flush=True)
 camera((-.46,-4,1.74),(-.46,0,1.45),1.65)
 bpy.ops.mesh.primitive_plane_add(size=50,location=(0,1.4,0),rotation=(math.pi/2,0,0));bpy.context.object.data.materials.append(mat('back',(.55,.72,.74),0,.95))
else:
 for o in objs:
  if o.type=='MESH':o.hide_render=True
 metal=mat('graphite',(.026,.047,.065),.5,.25);white=mat('ceramic',(.86,.90,.92),.2)
 blue=mat('ink',(.025,.18,.34),.4);jade=mat('jade',(.008,.33,.22),.4);red=mat('Copper',(.84,.22,.065),.5)
 for offset,f,m in [(-1.07,0,blue),(0,29,jade),(1.07,59,red)]:
  s.frame_set(f); bpy.context.view_layer.update()
  pt=[bpy.data.objects[n].matrix_world.translation.copy() for n in 'Hips Spine1 Spine2 Chest Neck Head LeftShoulder LeftArm LeftForeArm LeftHand RightShoulder RightArm RightForeArm RightHand LeftUpLeg LeftLeg LeftFoot LeftToe RightUpLeg RightLeg RightFoot RightToe'.split()]
  base=Vector((offset-pt[0].x,-pt[0].y,.07-min(p.z for p in pt)))
  p=[x+base for x in pt]
  print('height',p[5],p[16],flush=True)
  for i,j in [(7,8),(8,9),(11,12),(12,13),(14,15),(15,16),(16,17),(18,19),(19,20),(20,21),(0,3),(3,4),(3,7),(3,11),(0,14),(0,18)]:
   r=.083 if i in (14,18) else .063 if i in (7,11,15,19) else .055
   limb(p[i],p[j],r,white if i in (7,11,14,18,3) else m)
  for i in [7,8,9,11,12,13,14,15,16,18,19,20]:
   r=.054 if i not in [7,11,14,18] else .068
   ball(p[i],(r,r,r),metal if i not in [7,11,9,13] else m)
  limb(p[0],p[2],.09,metal)
  for j in (16,20):
   ball(p[j]+Vector((0,-.035,-.025)),(.068,.113,.05),m)
  ball(p[0],(.154,.095,.107),metal)
  ball(p[2],(.128,.093,.148),metal)
  ball((p[2]+p[3])*.5,(.185,.119,.184),white)
  ball(p[3]+Vector((0,-.104,0)),(.041,.018,.04),m)
  ball(p[5],(.114,.115,.14),white)
  ball(p[5]+Vector((0,-.065,.004)),(.107,.075,.066),metal)
  ball(p[5]+Vector((0,-.138,.004)),(.062,.006,.009),m)
 floor(.012,(.53,.76,.82));camera((.75,-6,2.05),(0,0,.90),3.73)
lit('Softbox',(-2,-3,4),220,(1,.93,.85),3)
lit('Fill',(3,-1,2),90,(.72,.90,1),2)
lit('Rim',(-.4,.94,3.2),190,(.80,.93,1),1.5)
times=[]
for i in range(int(sys.argv[3])):
 s.render.filepath=str(b/(kind+'.png'))
 t=time.perf_counter()
 assert 'FINISHED' in bpy.ops.render.render(write_still=True)
 times.append(round(time.perf_counter()-t,3))
 assert s.cycles.device=='GPU' and [d.name for d in pref.devices if d.use]==devs
 (b/(kind+'.json')).write_text(json.dumps(dict(devices=devs,engine=pref.compute_device_type,version=bpy.app.version_string,samples=s.cycles.samples,times=times,src=hashlib.sha256(src.read_bytes()).hexdigest()),indent=2))
print('done',times)
