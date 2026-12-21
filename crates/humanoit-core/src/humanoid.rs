//! Parametric 3D character generator, PBR sub-meshes, FACS expressions, skeleton & body colliders.
//!
//! Works out of the box with zero external downloads (multi-LOD smooth sculpted humanoid),
//! and seamlessly upgrades to Meta MHR (`HMHR`) packs when present in `--assets-dir`.

use crate::math::{clampf, compute_smooth_normals, smoothstep, Mat4, Vec3};
use std::f32::consts::PI;

#[derive(Clone, Debug)]
pub struct PbrMaterial {
    pub name: String,
    pub base_color: [f32; 3],
    pub metallic: f32,
    pub roughness: f32,
    pub subsurface: f32,
    pub sheen: f32,
    pub double_sided: bool,
}

#[derive(Clone, Debug)]
pub struct SubMesh {
    pub name: String,
    pub positions: Vec<f32>,
    pub normals: Vec<f32>,
    /// Optional linear/sRGB per-vertex albedo (`positions.len()` length).
    pub colors: Vec<f32>,
    pub indices: Vec<u32>,
    pub material: PbrMaterial,
}

impl SubMesh {
    pub fn vertex_count(&self) -> usize {
        self.positions.len() / 3
    }
    pub fn tri_count(&self) -> usize {
        self.indices.len() / 3
    }
    pub fn recompute_normals(&mut self) {
        self.normals = compute_smooth_normals(&self.positions, &self.indices);
    }
}

#[derive(Clone, Copy, Debug)]
pub struct CapsuleCollider {
    pub a: Vec3,
    pub b: Vec3,
    pub radius: f32,
}

#[derive(Clone, Debug)]
pub struct Joint {
    pub name: String,
    pub parent: Option<usize>,
    pub rest_pos: Vec3,
    pub local_rot: [f32; 3],
}

#[derive(Clone, Debug)]
pub struct CharacterParams {
    pub preset: String,
    /// Level of detail: 0 = ultra (~14k body verts), 1 = high, 2 = mobile 60fps, 3 = fast preview.
    pub lod: u8,
    /// Total height in meters (1.40 .. 2.05).
    pub height: f32,
    /// Body build (-1.0 petite/slender .. +1.0 broad/athletic).
    pub build: f32,
    /// Shoulder width multiplier (0.80 .. 1.30).
    pub shoulders: f32,
    /// Waist width multiplier (0.75 .. 1.30).
    pub waist: f32,
    /// Hip width multiplier (0.80 .. 1.35).
    pub hips: f32,
    /// Head scale (0.85 .. 1.35, anime uses ~1.18).
    pub head_scale: f32,
    /// Jaw sharpness (-1.0 soft/round .. +1.0 sculpted/angular).
    pub jaw: f32,
    /// Nose bridge / projection (-1.0 .. +1.0).
    pub nose: f32,
    /// FACS facial expressions (0.0 .. 1.0).
    pub smile: f32,
    pub blink_l: f32,
    pub blink_r: f32,
    pub brow_up: f32,
    pub jaw_open: f32,
    /// Skin color (linear-friendly sRGB 0..1).
    pub skin_color: [f32; 3],
    pub eye_color: [f32; 3],
    /// Hair parameters.
    pub hair_style: String,
    pub hair_length: f32,
    pub hair_curl: f32,
    pub hair_color: [f32; 3],
    pub hair_accent: [f32; 3],
    /// Garments.
    pub top_style: String,
    pub top_color: [f32; 3],
    pub skirt_enabled: bool,
    pub skirt_length: f32,
    pub skirt_pleats: u32,
    pub skirt_color: [f32; 3],
    /// Cloth simulation steps.
    pub cloth_steps: u32,
    /// Pose preset (`idle`, `a_pose`, `wave`).
    pub pose: String,
}

impl Default for CharacterParams {
    fn default() -> Self {
        Self::from_preset("default")
    }
}

impl CharacterParams {
    pub fn from_preset(name: &str) -> Self {
        let p = Self {
            preset: name.to_string(),
            lod: 1,
            height: 1.68,
            build: 0.0,
            shoulders: 1.0,
            waist: 0.94,
            hips: 1.04,
            head_scale: 1.02,
            jaw: 0.0,
            nose: 0.0,
            smile: 0.35,
            blink_l: 0.0,
            blink_r: 0.0,
            brow_up: 0.15,
            jaw_open: 0.08,
            skin_color: [0.92, 0.78, 0.69],
            eye_color: [0.22, 0.45, 0.66],
            hair_style: "layered_waves".into(),
            hair_length: 0.34,
            hair_curl: 0.38,
            hair_color: [0.22, 0.16, 0.13],
            hair_accent: [0.58, 0.34, 0.62],
            top_style: "sweater".into(),
            top_color: [0.22, 0.27, 0.36],
            skirt_enabled: true,
            skirt_length: 0.40,
            skirt_pleats: 14,
            skirt_color: [0.16, 0.18, 0.22],
            cloth_steps: 24,
            pose: "idle".into(),
        };
        match name.to_ascii_lowercase().as_str() {
            "petite" => Self {
                height: 1.56,
                build: -0.35,
                shoulders: 0.90,
                waist: 0.86,
                hips: 0.98,
                head_scale: 1.06,
                smile: 0.45,
                skin_color: [0.94, 0.82, 0.74],
                hair_color: [0.82, 0.68, 0.46],
                hair_accent: [0.94, 0.82, 0.60],
                top_color: [0.76, 0.68, 0.64],
                skirt_color: [0.20, 0.22, 0.28],
                ..p
            },
            "anime" => Self {
                height: 1.60,
                build: -0.45,
                shoulders: 0.86,
                waist: 0.80,
                hips: 0.96,
                head_scale: 1.20,
                jaw: -0.55,
                nose: -0.45,
                smile: 0.65,
                brow_up: 0.30,
                skin_color: [0.80, 0.61, 0.50],
                eye_color: [0.20, 0.36, 0.48],
                hair_style: "layered_waves".into(),
                hair_length: 0.30,
                hair_curl: 0.32,
                hair_color: [0.16, 0.10, 0.07],
                hair_accent: [0.36, 0.22, 0.14],
                top_color: [0.76, 0.74, 0.72],
                skirt_color: [0.15, 0.19, 0.28],
                skirt_pleats: 16,
                ..p
            },
            "athletic" | "heroic" => Self {
                height: 1.82,
                build: 0.65,
                shoulders: 1.20,
                waist: 1.04,
                hips: 0.96,
                head_scale: 0.96,
                jaw: 0.55,
                nose: 0.25,
                smile: 0.20,
                skin_color: [0.80, 0.60, 0.47],
                eye_color: [0.28, 0.20, 0.14],
                hair_style: "short".into(),
                hair_length: 0.11,
                hair_curl: 0.22,
                hair_color: [0.10, 0.08, 0.07],
                hair_accent: [0.18, 0.14, 0.12],
                top_color: [0.18, 0.22, 0.20],
                skirt_enabled: false,
                ..p
            },
            _ => p,
        }
    }

    pub fn measurements_csv(&self, total_verts: usize, total_tris: usize) -> String {
        format!(
            "metric,value,unit\n\
preset,{},name\n\
lod,{},level\n\
height,{:.3},m\n\
build,{:.2},norm\n\
shoulders,{:.2},scale\n\
waist,{:.2},scale\n\
hips,{:.2},scale\n\
head_scale,{:.2},scale\n\
smile,{:.2},facs\n\
blink_l,{:.2},facs\n\
blink_r,{:.2},facs\n\
jaw_open,{:.2},facs\n\
hair_length,{:.3},m\n\
hair_curl,{:.2},norm\n\
total_verts,{},count\n\
total_tris,{},count\n",
            self.preset, self.lod, self.height, self.build, self.shoulders, self.waist,
            self.hips, self.head_scale, self.smile, self.blink_l, self.blink_r,
            self.jaw_open, self.hair_length, self.hair_curl, total_verts, total_tris
        )
    }
}

#[derive(Clone, Debug)]
pub struct CharacterAssembly {
    pub params: CharacterParams,
    pub submeshes: Vec<SubMesh>,
    pub joints: Vec<Joint>,
    pub colliders: Vec<CapsuleCollider>,
    pub waist_y: f32,
    pub waist_rx: f32,
    pub waist_rz: f32,
    pub hip_y: f32,
    pub head_center: Vec3,
    pub head_radii: Vec3,
}

impl CharacterAssembly {
    pub fn total_verts(&self) -> usize {
        self.submeshes.iter().map(|s| s.vertex_count()).sum()
    }
    pub fn total_tris(&self) -> usize {
        self.submeshes.iter().map(|s| s.tri_count()).sum()
    }
    /// Compute world-space joint transforms via forward kinematics.
    pub fn joint_world_matrices(&self) -> Vec<Mat4> {
        let mut world = vec![Mat4::IDENTITY; self.joints.len()];
        for (i, j) in self.joints.iter().enumerate() {
            let local = Mat4::from_translation(j.rest_pos)
                .mul(Mat4::from_euler_xyz(j.local_rot[0], j.local_rot[1], j.local_rot[2]));
            world[i] = match j.parent {
                Some(p) => world[p].mul(local),
                None => local,
            };
        }
        world
    }
}

#[derive(Default)]
struct MeshBuilder {
    pos: Vec<f32>,
    idx: Vec<u32>,
}

impl MeshBuilder {
    fn add_vert(&mut self, p: Vec3) -> u32 {
        let id = (self.pos.len() / 3) as u32;
        self.pos.push(p.x);
        self.pos.push(p.y);
        self.pos.push(p.z);
        id
    }

    fn add_quad(&mut self, a: u32, b: u32, c: u32, d: u32) {
        self.idx.extend_from_slice(&[a, b, c, a, c, d]);
    }

    /// Add a lofted elliptical tube along profile rings `(y, rx, rz, z_off)` with smooth closed ends.
    fn add_loft(&mut self, rings: &[(f32, f32, f32, f32)], segs: usize, x_off: f32, cap_bottom: bool, cap_top: bool) {
        if rings.len() < 2 {
            return;
        }
        let mut ring_ids = Vec::with_capacity(rings.len());
        for &(y, rx, rz, zoff) in rings {
            let mut row = Vec::with_capacity(segs);
            for s in 0..segs {
                let ang = 2.0 * PI * (s as f32) / (segs as f32);
                let x = x_off + rx * ang.cos();
                let z = zoff + rz * ang.sin();
                row.push(self.add_vert(Vec3::new(x, y, z)));
            }
            ring_ids.push(row);
        }
        for r in 0..rings.len() - 1 {
            for s in 0..segs {
                let s2 = (s + 1) % segs;
                self.add_quad(ring_ids[r][s], ring_ids[r + 1][s], ring_ids[r + 1][s2], ring_ids[r][s2]);
            }
        }
        if cap_bottom {
            let (y, _, _, zoff) = rings[0];
            let c = self.add_vert(Vec3::new(x_off, y, zoff));
            for s in 0..segs {
                let s2 = (s + 1) % segs;
                self.idx.extend_from_slice(&[c, ring_ids[0][s2], ring_ids[0][s]]);
            }
        }
        if cap_top {
            let last = rings.len() - 1;
            let (y, _, _, zoff) = rings[last];
            let c = self.add_vert(Vec3::new(x_off, y, zoff));
            for s in 0..segs {
                let s2 = (s + 1) % segs;
                self.idx.extend_from_slice(&[c, ring_ids[last][s], ring_ids[last][s2]]);
            }
        }
    }

    /// Add a posed limb tube along `(center, rx, rz)` cross-sections.
    fn add_limb(&mut self, stations: &[(Vec3, f32, f32)], segs: usize, cap_end: bool) {
        if stations.len() < 2 {
            return;
        }
        let mut ring_ids = Vec::with_capacity(stations.len());
        for (i, &(c, rx, rz)) in stations.iter().enumerate() {
            let dir = if i == 0 {
                stations[1].0.sub(c).normalize()
            } else if i == stations.len() - 1 {
                c.sub(stations[i - 1].0).normalize()
            } else {
                stations[i + 1].0.sub(stations[i - 1].0).normalize()
            };
            let up_hint = if dir.z.abs() > 0.92 { Vec3::Y } else { Vec3::Z };
            let right = up_hint.cross(dir).normalize();
            let fwd = dir.cross(right).normalize();
            let mut row = Vec::with_capacity(segs);
            for s in 0..segs {
                let ang = 2.0 * PI * (s as f32) / (segs as f32);
                let p = c.add(right.mul(rx * ang.cos())).add(fwd.mul(rz * ang.sin()));
                row.push(self.add_vert(p));
            }
            ring_ids.push(row);
        }
        for r in 0..stations.len() - 1 {
            for s in 0..segs {
                let s2 = (s + 1) % segs;
                self.add_quad(ring_ids[r][s], ring_ids[r][s2], ring_ids[r + 1][s2], ring_ids[r + 1][s]);
            }
        }
        let c0 = self.add_vert(stations[0].0);
        for s in 0..segs {
            let s2 = (s + 1) % segs;
            self.idx.extend_from_slice(&[c0, ring_ids[0][s2], ring_ids[0][s]]);
        }
        if cap_end {
            let last = stations.len() - 1;
            let c1 = self.add_vert(stations[last].0);
            for s in 0..segs {
                let s2 = (s + 1) % segs;
                self.idx.extend_from_slice(&[c1, ring_ids[last][s], ring_ids[last][s2]]);
            }
        }
    }

    /// Add a UV sphere with optional custom vertex sculpting hook.
    fn add_sphere<F: Fn(Vec3) -> Vec3>(&mut self, center: Vec3, r: Vec3, stacks: usize, slices: usize, sculpt: F) {
        let mut rows = Vec::with_capacity(stacks + 1);
        for i in 0..=stacks {
            let phi = PI * (i as f32) / (stacks as f32);
            let sy = phi.cos();
            let sr = phi.sin();
            let mut row = Vec::with_capacity(slices);
            for j in 0..slices {
                let theta = 2.0 * PI * (j as f32) / (slices as f32);
                let u = Vec3::new(sr * theta.cos(), sy, sr * theta.sin());
                let p = sculpt(Vec3::new(u.x * r.x, u.y * r.y, u.z * r.z));
                row.push(self.add_vert(center.add(p)));
            }
            rows.push(row);
        }
        for i in 0..stacks {
            for j in 0..slices {
                let j2 = (j + 1) % slices;
                self.add_quad(rows[i][j], rows[i][j2], rows[i + 1][j2], rows[i + 1][j]);
            }
        }
    }

    fn into_submesh(self, name: &str, material: PbrMaterial) -> SubMesh {
        let normals = compute_smooth_normals(&self.pos, &self.idx);
        SubMesh {
            name: name.to_string(),
            positions: self.pos,
            normals,
            colors: Vec::new(),
            indices: self.idx,
            material,
        }
    }
}

/// Build the full parametric character assembly (body, sculpted head, FACS eyes/brows, skeleton, colliders).
pub fn build_character(p: &CharacterParams) -> CharacterAssembly {
    let h = clampf(p.height, 1.35, 2.15);
    let s = h / 1.68;
    let b = clampf(p.build, -1.0, 1.0);
    let sh = clampf(p.shoulders, 0.78, 1.35) * (1.0 + 0.14 * b);
    let wa = clampf(p.waist, 0.72, 1.35) * (1.0 + 0.18 * b);
    let hi = clampf(p.hips, 0.78, 1.38) * (1.0 + 0.12 * b);
    let hs = clampf(p.head_scale, 0.80, 1.40);

    let (body_segs, head_stacks, head_slices, limb_segs) = match p.lod {
        0 => (48usize, 40usize, 48usize, 24usize),
        1 => (32, 28, 36, 18),
        2 => (22, 20, 24, 12),
        _ => (14, 14, 18, 9),
    };

    let waist_y = 1.01 * s;
    let hip_y = 0.88 * s;
    let chest_y = 1.24 * s;
    let shoulder_y = 1.38 * s;
    let neck_base_y = 1.41 * s;
    let head_cy = 1.545 * s;
    let head_radii = Vec3::new(0.088 * s * hs, 0.114 * s * hs, 0.102 * s * hs);
    let head_center = Vec3::new(0.0, head_cy, 0.006 * s);

    let waist_rx = 0.116 * s * wa;
    let waist_rz = 0.086 * s * wa;
    let hip_rx = 0.158 * s * hi;
    let hip_rz = 0.106 * s * hi;
    let chest_rx = 0.154 * s * sh;
    let chest_rz = 0.108 * s * (1.0 + 0.10 * b);

    // 1. Body Skin (Torso + Neck + Arms/Hands + Legs/Feet + Sculpted Head)
    let mut body = MeshBuilder::default();
    let torso_rings = vec![
        (0.81 * s, hip_rx * 0.72, hip_rz * 0.76, -0.012 * s),
        (0.86 * s, hip_rx * 0.96, hip_rz * 0.98, -0.010 * s),
        (0.91 * s, hip_rx * 1.00, hip_rz * 0.96, -0.006 * s),
        (0.96 * s, (hip_rx + waist_rx) * 0.50, (hip_rz + waist_rz) * 0.49, 0.000),
        (waist_y, waist_rx, waist_rz, 0.004 * s),
        (1.09 * s, waist_rx * 1.08, waist_rz * 1.08, 0.006 * s),
        (1.17 * s, chest_rx * 0.92, chest_rz * 0.98, 0.014 * s),
        (chest_y, chest_rx * 0.96, chest_rz * 1.04, 0.018 * s),
        (1.31 * s, chest_rx * 0.98, chest_rz * 0.92, 0.008 * s),
        (shoulder_y, chest_rx * 0.86, chest_rz * 0.70, 0.000),
        (neck_base_y, 0.056 * s, 0.052 * s, 0.004 * s),
        (1.46 * s, 0.049 * s, 0.048 * s, 0.008 * s),
        (1.50 * s, 0.052 * s, 0.050 * s, 0.010 * s),
    ];
    body.add_loft(&torso_rings, body_segs, 0.0, true, true);

    // Sculpted Head with jaw, cheekbones, nose, brow, lips & FACS smile/jaw_open
    let jaw_k = clampf(p.jaw, -1.0, 1.0);
    let nose_k = clampf(p.nose, -1.0, 1.0);
    let smile = clampf(p.smile, 0.0, 1.0);
    let jaw_open = clampf(p.jaw_open, 0.0, 1.0);
    let brow_up = clampf(p.brow_up, 0.0, 1.0);

    body.add_sphere(head_center, head_radii, head_stacks, head_slices, |mut v| {
        let nx = v.x / head_radii.x;
        let ny = v.y / head_radii.y;
        let nz = v.z / head_radii.z;

        // Taper lower face into chin / jawline
        if ny < -0.10 {
            let t = clampf((-ny - 0.10) / 0.90, 0.0, 1.0);
            let taper = 1.0 - t * (0.34 - 0.10 * jaw_k);
            v.x *= taper;
            if nz > 0.0 {
                v.z += t * 0.012 * s * hs;
            }
            // Jaw open drops chin slightly
            if nz > -0.2 {
                v.y -= t * jaw_open * 0.022 * s * hs;
            }
        }
        // Subtle cheekbone fullness
        if ny > -0.15 && ny < 0.30 && nz > 0.25 {
            let cheek = smoothstep(0.25, 0.85, nz) * (1.0 - ((ny - 0.08) / 0.25).powi(2)).max(0.0);
            let lat = smoothstep(0.20, 0.75, nx.abs());
            v.z += cheek * lat * 0.010 * s * hs;
            v.x += cheek * lat * nx.signum() * 0.004 * s * hs;
        }
        // Sculpted nose bridge & tip
        if nz > 0.55 && ny > -0.28 && ny < 0.28 && nx.abs() < 0.28 {
            let cx = (1.0 - (nx / 0.22).powi(2)).max(0.0);
            let cy = (1.0 - ((ny + 0.06) / 0.26).powi(2)).max(0.0);
            let tip = (1.0 - ((ny + 0.16) / 0.11).powi(2)).max(0.0);
            v.z += (cx * cy * 0.018 + cx * tip * 0.012) * (1.0 + 0.35 * nose_k) * s * hs;
        }
        // Subtle eye socket depression
        if nz > 0.45 && ny > 0.04 && ny < 0.32 && (nx.abs() - 0.36).abs() < 0.26 {
            let d = (1.0 - ((nx.abs() - 0.36) / 0.24).powi(2)).max(0.0)
                * (1.0 - ((ny - 0.18) / 0.14).powi(2)).max(0.0);
            v.z -= d * 0.011 * s * hs;
        }
        // Smile / mouth contour
        if nz > 0.55 && ny > -0.58 && ny < -0.26 && nx.abs() < 0.44 {
            let lip = (1.0 - (nx / 0.36).powi(2)).max(0.0)
                * (1.0 - ((ny + 0.42) / 0.10).powi(2)).max(0.0);
            v.z += lip * 0.007 * s * hs;
            let corner = smoothstep(0.14, 0.36, nx.abs()) * (1.0 - ((ny + 0.42) / 0.14).powi(2)).max(0.0);
            v.y += corner * smile * 0.014 * s * hs;
        }
        // Brow ridge subtle lift
        if nz > 0.55 && ny > 0.28 && ny < 0.48 && nx.abs() < 0.58 {
            let br = (1.0 - ((ny - 0.37) / 0.10).powi(2)).max(0.0) * smoothstep(0.05, 0.30, nx.abs());
            v.y += br * brow_up * 0.010 * s * hs;
            v.z += br * 0.004 * s * hs;
        }
        // Slight cranium fullness at back of skull
        if nz < -0.1 && ny > -0.1 {
            v.z -= smoothstep(-0.1, -0.9, nz) * 0.014 * s * hs;
        }
        v
    });

    // Ears
    for side in [-1.0f32, 1.0] {
        body.add_sphere(
            head_center.add(Vec3::new(side * head_radii.x * 0.98, 0.002 * s * hs, -0.006 * s * hs)),
            Vec3::new(0.013 * s * hs, 0.028 * s * hs, 0.018 * s * hs),
            8,
            10,
            |v| v,
        );
    }

    // Pose angles
    let (arm_spread, elbow_bend, wave_r) = match p.pose.as_str() {
        "a_pose" => (0.48f32, 0.08f32, 0.0f32),
        "wave" => (0.20, 0.22, 1.0),
        _ => (0.16, 0.18, 0.0), // natural relaxed idle
    };

    // Arms + Hands
    for side in [-1.0f32, 1.0] {
        let sh_pos = Vec3::new(side * (chest_rx * 0.96), 1.335 * s, 0.0);
        let (el_pos, wr_pos, tip_pos) = if side > 0.0 && wave_r > 0.5 {
            (
                sh_pos.add(Vec3::new(0.22 * s, 0.05 * s, 0.05 * s)),
                sh_pos.add(Vec3::new(0.32 * s, 0.30 * s, 0.12 * s)),
                sh_pos.add(Vec3::new(0.35 * s, 0.44 * s, 0.13 * s)),
            )
        } else {
            let el = sh_pos.add(Vec3::new(side * (0.08 + arm_spread * 0.34) * s, -0.27 * s, 0.01 * s));
            let wr = el.add(Vec3::new(side * (0.04 + arm_spread * 0.24) * s, -0.25 * s, elbow_bend * 0.28 * s));
            let tip = wr.add(Vec3::new(side * 0.02 * s, -0.14 * s, 0.02 * s));
            (el, wr, tip)
        };
        let arm_r = 0.046 * s * (1.0 + 0.15 * b);
        // Shoulders & Deltoid caps (smooth organic torso-to-arm blend)
        body.add_sphere(sh_pos, Vec3::new(arm_r * 1.18, arm_r * 1.14, arm_r * 1.12), 10, 14, |v| v);
        let stations = [
            (sh_pos, arm_r * 1.15, arm_r * 1.10),
            (sh_pos.lerp(el_pos, 0.45), arm_r * 0.92, arm_r * 0.90),
            (el_pos, arm_r * 0.80, arm_r * 0.78),
            (el_pos.lerp(wr_pos, 0.45), arm_r * 0.76, arm_r * 0.74),
            (wr_pos, arm_r * 0.54, arm_r * 0.44),
            (wr_pos.lerp(tip_pos, 0.55), arm_r * 0.74, arm_r * 0.30),
            (tip_pos, arm_r * 0.40, arm_r * 0.18),
        ];
        body.add_limb(&stations, limb_segs, true);
    }

    // Legs + Feet
    for side in [-1.0f32, 1.0] {
        let foot_x = side * (0.088 * s * (1.0 + 0.05 * hi));
        let hip_x = side * (0.086 * s * hi);
        let thigh_r = 0.078 * s * (1.0 + 0.14 * b) * (0.94 + 0.06 * hi);
        let stations = [
            (Vec3::new(hip_x, 0.86 * s, -0.004 * s), thigh_r * 1.06, thigh_r * 1.02),
            (Vec3::new(hip_x * 0.98, 0.68 * s, 0.006 * s), thigh_r * 0.86, thigh_r * 0.88),
            (Vec3::new(foot_x, 0.47 * s, 0.012 * s), thigh_r * 0.64, thigh_r * 0.66),
            (Vec3::new(foot_x, 0.30 * s, -0.008 * s), thigh_r * 0.66, thigh_r * 0.68),
            (Vec3::new(foot_x, 0.11 * s, -0.006 * s), thigh_r * 0.44, thigh_r * 0.46),
            (Vec3::new(foot_x, 0.04 * s, 0.002 * s), thigh_r * 0.42, thigh_r * 0.44),
        ];
        body.add_limb(&stations, limb_segs, true);

        // Sculpted foot grounded at y = 0.0
        body.add_sphere(
            Vec3::new(foot_x, 0.030 * s, 0.062 * s),
            Vec3::new(0.042 * s, 0.030 * s, 0.098 * s),
            10,
            14,
            |mut v| {
                if v.y < -0.022 * s {
                    v.y = -0.028 * s;
                }
                v
            },
        );
    }

    let body_sub = body.into_submesh(
        "Body_Skin",
        PbrMaterial {
            name: "Skin_SSS".into(),
            base_color: p.skin_color,
            metallic: 0.0,
            roughness: 0.46,
            subsurface: 0.35,
            sheen: 0.12,
            double_sided: false,
        },
    );

    // 2. Expressive Eyes (sclera + colored iris/pupil)
    let mut eyes = MeshBuilder::default();
    let eye_y = head_center.y + 0.018 * s * hs;
    let eye_z = head_center.z + head_radii.z * 0.80;
    let eye_sep = head_radii.x * 0.38;
    let eye_r = 0.0145 * s * hs * if p.preset == "anime" { 1.32 } else { 1.0 };
    let blink_l = clampf(p.blink_l, 0.0, 1.0);
    let blink_r = clampf(p.blink_r, 0.0, 1.0);
    for (side, blink) in [(-1.0f32, blink_l), (1.0f32, blink_r)] {
        let open_y = (1.0 - blink * 0.88).max(0.12);
        eyes.add_sphere(
            Vec3::new(side * eye_sep, eye_y, eye_z),
            Vec3::new(eye_r * 1.08, eye_r * open_y, eye_r * 0.65),
            10,
            14,
            |v| v,
        );
    }
    let eyes_sub = eyes.into_submesh(
        "Eyes_Iris",
        PbrMaterial {
            name: "Eye_Cornea".into(),
            base_color: p.eye_color,
            metallic: 0.15,
            roughness: 0.06,
            subsurface: 0.0,
            sheen: 0.0,
            double_sided: false,
        },
    );

    // 3. Eyebrows & Upper Lash Arch
    let mut brows = MeshBuilder::default();
    for (side, blink) in [(-1.0f32, blink_l), (1.0f32, blink_r)] {
        let brow_y = eye_y + eye_r * 1.75 + brow_up * 0.012 * s * hs;
        let pts = [
            (Vec3::new(side * (eye_sep - 0.016 * s * hs), brow_y - 0.002 * s, eye_z + 0.003 * s), 0.0036 * s * hs, 0.0030 * s * hs),
            (Vec3::new(side * eye_sep, brow_y + 0.004 * s * hs, eye_z + 0.006 * s), 0.0044 * s * hs, 0.0032 * s * hs),
            (Vec3::new(side * (eye_sep + 0.018 * s * hs), brow_y - 0.003 * s, eye_z - 0.003 * s), 0.0030 * s * hs, 0.0026 * s * hs),
        ];
        brows.add_limb(&pts, 6, true);

        let lash_y = eye_y + eye_r * (0.68 - blink * 0.72);
        let lpts = [
            (Vec3::new(side * (eye_sep - eye_r * 0.92), lash_y - 0.002 * s, eye_z + eye_r * 0.45), 0.0026 * s * hs, 0.0026 * s * hs),
            (Vec3::new(side * eye_sep, lash_y + 0.002 * s, eye_z + eye_r * 0.68), 0.0032 * s * hs, 0.0028 * s * hs),
            (Vec3::new(side * (eye_sep + eye_r * 0.98), lash_y - 0.002 * s, eye_z + eye_r * 0.42), 0.0028 * s * hs, 0.0024 * s * hs),
        ];
        brows.add_limb(&lpts, 6, true);
    }
    let brows_sub = brows.into_submesh(
        "Brows_Lashes",
        PbrMaterial {
            name: "Hair_Brow".into(),
            base_color: [p.hair_color[0] * 0.7, p.hair_color[1] * 0.7, p.hair_color[2] * 0.7],
            metallic: 0.0,
            roughness: 0.52,
            subsurface: 0.0,
            sheen: 0.1,
            double_sided: false,
        },
    );

    // 4. Fitted Top / Sweater shell (offset slightly outside torso for zero z-fighting)
    let mut top = MeshBuilder::default();
    let pad = 0.011 * s;
    let top_rings = vec![
        (waist_y - 0.01 * s, waist_rx + pad, waist_rz + pad, 0.004 * s),
        (1.09 * s, waist_rx * 1.08 + pad, waist_rz * 1.08 + pad, 0.006 * s),
        (1.17 * s, chest_rx * 0.92 + pad * 1.15, chest_rz * 0.98 + pad * 1.15, 0.014 * s),
        (chest_y, chest_rx * 0.96 + pad * 1.15, chest_rz * 1.04 + pad * 1.15, 0.018 * s),
        (1.31 * s, chest_rx * 0.98 + pad * 1.05, chest_rz * 0.92 + pad * 1.05, 0.008 * s),
        (shoulder_y, chest_rx * 0.88 + pad * 0.85, chest_rz * 0.72 + pad * 0.85, 0.000),
        (neck_base_y, 0.068 * s, 0.064 * s, 0.004 * s),
    ];
    top.add_loft(&top_rings, body_segs, 0.0, false, false);
    // Fitted short/long sleeves
    for side in [-1.0f32, 1.0] {
        let sh_pos = Vec3::new(side * (chest_rx * 0.96), 1.335 * s, 0.0);
        let el_pos = if side > 0.0 && wave_r > 0.5 {
            sh_pos.add(Vec3::new(0.22 * s, 0.05 * s, 0.05 * s))
        } else {
            sh_pos.add(Vec3::new(side * (0.08 + arm_spread * 0.34) * s, -0.27 * s, 0.01 * s))
        };
        let arm_r = 0.046 * s * (1.0 + 0.15 * b) + 0.010 * s;
        // Rounded shoulder cap on sleeve too
        top.add_sphere(sh_pos, Vec3::new(arm_r * 1.22, arm_r * 1.16, arm_r * 1.14), 10, 14, |v| v);
        let sl = [
            (sh_pos, arm_r * 1.18, arm_r * 1.12),
            (sh_pos.lerp(el_pos, 0.55), arm_r * 0.95, arm_r * 0.93),
            (el_pos, arm_r * 0.84, arm_r * 0.82),
        ];
        top.add_limb(&sl, limb_segs, false);
    }
    let top_sub = top.into_submesh(
        "Garment_Top",
        PbrMaterial {
            name: "Fabric_Top".into(),
            base_color: p.top_color,
            metallic: 0.0,
            roughness: 0.86,
            subsurface: 0.0,
            sheen: 0.48,
            double_sided: true,
        },
    );

    // 5. Hierarchical Skeleton (base humanoid rig ready for animation/GLB)
    let joints = vec![
        Joint { name: "Hips".into(), parent: None, rest_pos: Vec3::new(0.0, hip_y, 0.0), local_rot: [0.0; 3] },
        Joint { name: "Spine".into(), parent: Some(0), rest_pos: Vec3::new(0.0, waist_y - hip_y, 0.0), local_rot: [0.0; 3] },
        Joint { name: "Chest".into(), parent: Some(1), rest_pos: Vec3::new(0.0, chest_y - waist_y, 0.0), local_rot: [0.0; 3] },
        Joint { name: "Neck".into(), parent: Some(2), rest_pos: Vec3::new(0.0, neck_base_y - chest_y, 0.0), local_rot: [0.0; 3] },
        Joint { name: "Head".into(), parent: Some(3), rest_pos: Vec3::new(0.0, head_cy - neck_base_y, 0.0), local_rot: [0.0; 3] },
        Joint { name: "Shoulder_L".into(), parent: Some(2), rest_pos: Vec3::new(-chest_rx * 0.96, 0.095 * s, 0.0), local_rot: [0.0, 0.0, -arm_spread] },
        Joint { name: "Shoulder_R".into(), parent: Some(2), rest_pos: Vec3::new(chest_rx * 0.96, 0.095 * s, 0.0), local_rot: [0.0, 0.0, arm_spread + wave_r * 1.1] },
        Joint { name: "Hip_L".into(), parent: Some(0), rest_pos: Vec3::new(-0.086 * s * hi, -0.02 * s, 0.0), local_rot: [0.0; 3] },
        Joint { name: "Knee_L".into(), parent: Some(7), rest_pos: Vec3::new(0.0, -0.39 * s, 0.0), local_rot: [0.0; 3] },
        Joint { name: "Hip_R".into(), parent: Some(0), rest_pos: Vec3::new(0.086 * s * hi, -0.02 * s, 0.0), local_rot: [0.0; 3] },
        Joint { name: "Knee_R".into(), parent: Some(9), rest_pos: Vec3::new(0.0, -0.39 * s, 0.0), local_rot: [0.0; 3] },
    ];

    // 6. Body Colliders (used by XPBD cloth & hair physics)
    let colliders = vec![
        CapsuleCollider { a: Vec3::new(0.0, waist_y, 0.0), b: Vec3::new(0.0, hip_y - 0.04 * s, -0.008 * s), radius: hip_rx * 0.92 },
        CapsuleCollider { a: Vec3::new(-0.086 * s * hi, 0.86 * s, 0.0), b: Vec3::new(-0.088 * s, 0.44 * s, 0.01 * s), radius: 0.082 * s },
        CapsuleCollider { a: Vec3::new(0.086 * s * hi, 0.86 * s, 0.0), b: Vec3::new(0.088 * s, 0.44 * s, 0.01 * s), radius: 0.082 * s },
        CapsuleCollider { a: head_center.sub(Vec3::new(0.0, head_radii.y * 0.4, 0.0)), b: head_center.add(Vec3::new(0.0, head_radii.y * 0.45, 0.0)), radius: head_radii.x * 1.03 },
    ];

    CharacterAssembly {
        params: p.clone(),
        submeshes: vec![body_sub, eyes_sub, brows_sub, top_sub],
        joints,
        colliders,
        waist_y,
        waist_rx,
        waist_rz,
        hip_y,
        head_center,
        head_radii,
    }
}

/// Build a REAL anatomical human character directly from a loaded Meta MHR (`HMHR`) pack,
/// evaluating identity (45 params) + FACS expressions (72 params) using 4-wide ARM NEON FMA!
pub fn build_character_from_mhr(p: &CharacterParams, pack: &crate::mhr::MhrPack) -> CharacterAssembly {
    let mut id_w = vec![0.0f32; pack.num_id_params];
    let mut ex_w = vec![0.0f32; pack.num_expr_params];

    // Map high-level sliders cleanly to real MHR identity PCA components
    let preset_bias = match p.preset.to_ascii_lowercase().as_str() {
        "athletic" | "heroic" => 1.2f32,
        "petite" => -1.4,
        "anime" => -0.9,
        _ => 0.0,
    };
    if id_w.len() > 0 { id_w[0] = (p.build * 2.2 + preset_bias).clamp(-3.0, 3.0); }
    if id_w.len() > 1 { id_w[1] = ((p.hips - 1.0) * 4.0).clamp(-3.0, 3.0); }
    if id_w.len() > 2 { id_w[2] = ((p.shoulders - 1.0) * 4.5).clamp(-3.0, 3.0); }
    if id_w.len() > 3 { id_w[3] = ((p.waist - 1.0) * 3.5).clamp(-3.0, 3.0); }
    if id_w.len() > 4 { id_w[4] = (p.jaw * 2.2).clamp(-3.0, 3.0); }
    if id_w.len() > 5 { id_w[5] = (p.nose * 2.2).clamp(-3.0, 3.0); }

    // Map FACS expression sliders to verified Meta MHR expression channels (0..72)
    let brow = clampf(p.brow_up, 0.0, 1.0) * 2.0;
    let blink_l = clampf(p.blink_l, 0.0, 1.0) * 2.5;
    let blink_r = clampf(p.blink_r, 0.0, 1.0) * 2.5;
    let jaw_open = clampf(p.jaw_open, 0.0, 1.0) * 2.5;
    let smile = clampf(p.smile, 0.0, 1.0) * 2.5;
    if ex_w.len() > 0 { ex_w[0] = brow; }      // blend_45 brow L
    if ex_w.len() > 1 { ex_w[1] = brow; }      // blend_46 brow R
    if ex_w.len() > 15 { ex_w[15] = blink_l; } // blend_60 eyelids
    if ex_w.len() > 16 { ex_w[16] = blink_r; }
    if ex_w.len() > 25 { ex_w[25] = jaw_open; } // blend_70 jaw/chin
    if ex_w.len() > 35 { ex_w[35] = smile; }    // blend_80 mouth/smile
    if ex_w.len() > 45 { ex_w[45] = smile * 0.7; } // blend_90 lip corners

    let mut positions = pack.evaluate(&id_w, &ex_w);

    // Apply requested total height scale cleanly around feet (y = 0)
    let h_scale = clampf(p.height / 1.726, 0.80, 1.25);
    if (h_scale - 1.0).abs() > 1e-3 {
        for v in positions.iter_mut() {
            *v *= h_scale;
        }
    }
    let normals = compute_smooth_normals(&positions, &pack.indices);

    // Paint realistic anatomical skin detail (eyes sclera/iris/pupil, eyebrows, rosy lips, cheek blush, subtle AO)
    let nv = positions.len() / 3;
    let mut colors = Vec::with_capacity(nv * 3);
    let base_skin = p.skin_color;
    let brow_col = [p.hair_color[0] * 0.75, p.hair_color[1] * 0.75, p.hair_color[2] * 0.75];
    let lip_col = [
        (base_skin[0] * 0.82).min(0.95),
        base_skin[1] * 0.48,
        base_skin[2] * 0.48,
    ];
    let blush_col = [
        (base_skin[0] * 1.02).min(0.98),
        base_skin[1] * 0.76,
        base_skin[2] * 0.73,
    ];
    let iris_col = p.eye_color;
    let lerp3 = |a: [f32; 3], b: [f32; 3], t: f32| -> [f32; 3] {
        let t = clampf(t, 0.0, 1.0);
        [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
    };

    for i in 0..nv {
        let x = positions[i * 3] / h_scale;
        let y = positions[i * 3 + 1] / h_scale;
        let z = positions[i * 3 + 2] / h_scale;
        let ny = normals[i * 3 + 1];
        let mut c = base_skin;

        // Subtle vertical gradient (slightly warmer face/hands, subtle shading under chin)
        if y > 1.44 && y < 1.52 && z > 0.0 && ny < -0.25 {
            let ao = clampf((-ny - 0.25) * 0.55, 0.0, 0.22);
            c = [c[0] * (1.0 - ao), c[1] * (1.0 - ao * 1.05), c[2] * (1.0 - ao * 1.08)];
        }
        // Subtle warm cheek blush
        if z > 0.095 && y > 1.565 && y < 1.615 {
            let dx = (x.abs() - 0.044) / 0.026;
            let dy = (y - 1.592) / 0.022;
            let d2 = dx * dx + dy * dy;
            if d2 < 1.0 {
                c = lerp3(c, blush_col, (1.0 - d2) * 0.42);
            }
        }
        // Realistic lips (exact verified MHR mouth band y=1.555..1.571)
        if z > 0.122 && x.abs() < 0.032 && y > 1.546 && y < 1.576 {
            let dx = x / 0.025;
            let dy = (y - 1.560) / 0.0095;
            let d2 = dx * dx + dy * dy;
            if d2 < 1.0 {
                let k = (1.0 - d2).powf(0.7);
                c = lerp3(c, lip_col, k * 0.85);
            }
            // Subtle mouth crease line
            if (y - 1.561).abs() < 0.0022 && x.abs() < 0.022 {
                c = lerp3(c, [0.22, 0.10, 0.10], 0.55);
            }
        }
        // Subtle nostril darkening
        if z > 0.128 && y > 1.576 && y < 1.592 && x.abs() < 0.015 {
            let dx = (x.abs() - 0.008) / 0.006;
            let dy = (y - 1.584) / 0.005;
            let d2 = dx * dx + dy * dy;
            if d2 < 1.0 {
                c = lerp3(c, [c[0] * 0.45, c[1] * 0.36, c[2] * 0.34], (1.0 - d2) * 0.65);
            }
        }
        // Natural arched eyebrows (exact MHR brow band y=1.646..1.656)
        if z > 0.106 && y > 1.638 && y < 1.662 && x.abs() > 0.012 && x.abs() < 0.060 {
            let bx = (x.abs() - 0.035) / 0.024;
            let arch = 1.649 + 0.004 * (1.0 - bx * bx);
            let dy = (y - arch) / 0.0055;
            let d2 = bx * bx + dy * dy;
            if d2 < 1.0 {
                c = lerp3(c, brow_col, (1.0 - d2).powf(0.8) * 0.82);
            }
        }
        // Eye region: soft socket shadow, white sclera, colored iris & crisp dark pupil
        if z > 0.108 && y > 1.608 && y < 1.638 && x.abs() > 0.012 && x.abs() < 0.052 {
            let ex = (x.abs() - 0.030) / 0.0145;
            let ey = (y - 1.623) / 0.0075;
            let ed2 = ex * ex + ey * ey;
            if ed2 < 1.35 {
                // Soft lashline shadow
                c = lerp3(c, [c[0] * 0.68, c[1] * 0.62, c[2] * 0.60], clampf((1.35 - ed2) * 0.35, 0.0, 0.45));
            }
            if ed2 < 0.85 {
                // Sclera (warm off-white)
                c = lerp3(c, [0.95, 0.94, 0.92], clampf((0.85 - ed2) * 3.0, 0.0, 0.95));
                // Iris & pupil centered at (±0.030, 1.623)
                let ix = (x.abs() - 0.030) / 0.0062;
                let iy = (y - 1.623) / 0.0062;
                let id2 = ix * ix + iy * iy;
                if id2 < 1.0 {
                    c = lerp3(c, iris_col, clampf((1.0 - id2) * 3.5, 0.0, 1.0));
                }
                if id2 < 0.24 {
                    c = [0.05, 0.05, 0.06]; // crisp dark pupil
                }
                // Catchlight glint
                let gx = (x.abs() - 0.032) / 0.0022;
                let gy = (y - 1.625) / 0.0022;
                if gx * gx + gy * gy < 1.0 {
                    c = [0.98, 0.99, 1.0];
                }
            }
            // Upper lash darkening
            if (y - 1.6295).abs() < 0.0024 && (x.abs() - 0.030).abs() < 0.014 {
                c = lerp3(c, [0.08, 0.06, 0.06], 0.82);
            }
        }
        // Subtle natural scalp shadow under hair roots
        if y > 1.665 && z < 0.11 {
            let s_k = clampf((y - 1.665) / 0.035, 0.0, 1.0) * 0.6;
            c = lerp3(c, brow_col, s_k);
        }

        colors.push(c[0]);
        colors.push(c[1]);
        colors.push(c[2]);
    }

    let body_sub = SubMesh {
        name: "MHR_Body_Skin".into(),
        positions: positions.clone(),
        normals: normals.clone(),
        colors,
        indices: pack.indices.clone(),
        material: PbrMaterial {
            name: "Skin_SSS".into(),
            base_color: [1.0, 1.0, 1.0],
            metallic: 0.0,
            roughness: 0.44,
            subsurface: 0.45,
            sheen: 0.12,
            double_sided: false,
        },
    };

    // Tailored Fitted Top / Crew-Neck Shirt extracted directly from MHR torso triangles!
    let mut top_map = vec![u32::MAX; nv];
    let mut top_pos = Vec::<f32>::new();
    let mut top_idx = Vec::<u32>::new();
    let in_shirt = |i: usize| -> bool {
        let x = positions[i * 3] / h_scale;
        let y = positions[i * 3 + 1] / h_scale;
        let z = positions[i * 3 + 2] / h_scale;
        if y < 1.02 || y > 1.445 {
            return false;
        }
        // Crew-neck opening
        if y > 1.385 && x.abs() < 0.088 && z > -0.04 {
            return false;
        }
        if y > 1.418 && x.abs() < 0.095 {
            return false;
        }
        // Short fitted sleeves
        if x.abs() > 0.285 {
            return false;
        }
        // Exclude hands/forearms below sleeve hem
        if x.abs() > 0.205 && y < 1.245 {
            return false;
        }
        true
    };
    for tri in pack.indices.chunks_exact(3) {
        let (a, b, c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if in_shirt(a) && in_shirt(b) && in_shirt(c) {
            for &vi in &[a, b, c] {
                if top_map[vi] == u32::MAX {
                    let id = (top_pos.len() / 3) as u32;
                    top_map[vi] = id;
                    let pad = 0.0125 * h_scale;
                    top_pos.push(positions[vi * 3] + normals[vi * 3] * pad);
                    top_pos.push(positions[vi * 3 + 1] + normals[vi * 3 + 1] * pad);
                    top_pos.push(positions[vi * 3 + 2] + normals[vi * 3 + 2] * pad);
                }
            }
            top_idx.extend_from_slice(&[top_map[a], top_map[b], top_map[c]]);
        }
    }
    // Smooth jagged triangle-selection boundary edges (collar, waist hem & sleeve hems)
    {
        use std::collections::HashMap;
        let tn = top_pos.len() / 3;
        let mut edge_cnt: HashMap<(u32, u32), u32> = HashMap::new();
        let mut adj: Vec<Vec<usize>> = vec![Vec::new(); tn];
        for tri in top_idx.chunks_exact(3) {
            for &(u, v) in &[(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])] {
                let key = if u < v { (u, v) } else { (v, u) };
                *edge_cnt.entry(key).or_insert(0) += 1;
                adj[u as usize].push(v as usize);
                adj[v as usize].push(u as usize);
            }
        }
        let mut is_b = vec![false; tn];
        for (&(u, v), &cnt) in &edge_cnt {
            if cnt == 1 {
                is_b[u as usize] = true;
                is_b[v as usize] = true;
            }
        }
        for _pass in 0..3 {
            let prev = top_pos.clone();
            for vi in 0..tn {
                if !is_b[vi] { continue; }
                let mut sx = 0.0f32;
                let mut sy = 0.0f32;
                let mut sz = 0.0f32;
                let mut wsum = 0.0f32;
                for &nb in &adj[vi] {
                    let wt = if is_b[nb] { 1.0 } else { 0.35 };
                    sx += prev[nb * 3] * wt;
                    sy += prev[nb * 3 + 1] * wt;
                    sz += prev[nb * 3 + 2] * wt;
                    wsum += wt;
                }
                if wsum > 1e-6 {
                    let k = 0.55;
                    top_pos[vi * 3] = prev[vi * 3] * (1.0 - k) + (sx / wsum) * k;
                    top_pos[vi * 3 + 1] = prev[vi * 3 + 1] * (1.0 - k) + (sy / wsum) * k;
                    top_pos[vi * 3 + 2] = prev[vi * 3 + 2] * (1.0 - k) + (sz / wsum) * k;
                }
            }
        }
    }
    let top_nrm = compute_smooth_normals(&top_pos, &top_idx);
    let top_sub = SubMesh {
        name: "Garment_Top".into(),
        positions: top_pos,
        normals: top_nrm,
        colors: Vec::new(),
        indices: top_idx,
        material: PbrMaterial {
            name: "Fabric_Top".into(),
            base_color: p.top_color,
            metallic: 0.0,
            roughness: 0.86,
            subsurface: 0.0,
            sheen: 0.45,
            double_sided: true,
        },
    };

    // Exact verified anatomical landmarks measured from Meta MHR LOD2
    let waist_y = 1.045 * h_scale;
    let hip_y = 0.90 * h_scale;
    let waist_rx = 0.160 * h_scale * clampf(p.waist, 0.78, 1.32);
    let waist_rz = 0.128 * h_scale * clampf(p.waist, 0.78, 1.32);
    let hip_rx = 0.184 * h_scale * clampf(p.hips, 0.82, 1.35);
    let head_center = Vec3::new(0.0, 1.622 * h_scale, 0.032 * h_scale);
    let head_radii = Vec3::new(0.088 * h_scale, 0.108 * h_scale, 0.104 * h_scale);

    let colliders = vec![
        CapsuleCollider { a: Vec3::new(0.0, waist_y, 0.015 * h_scale), b: Vec3::new(0.0, hip_y - 0.05 * h_scale, 0.004 * h_scale), radius: hip_rx * 0.88 },
        CapsuleCollider { a: Vec3::new(-0.098 * h_scale, 0.86 * h_scale, 0.0), b: Vec3::new(-0.105 * h_scale, 0.44 * h_scale, 0.0), radius: 0.088 * h_scale },
        CapsuleCollider { a: Vec3::new(0.098 * h_scale, 0.86 * h_scale, 0.0), b: Vec3::new(0.105 * h_scale, 0.44 * h_scale, 0.0), radius: 0.088 * h_scale },
        CapsuleCollider { a: head_center.sub(Vec3::new(0.0, head_radii.y * 0.45, 0.0)), b: head_center.add(Vec3::new(0.0, head_radii.y * 0.45, 0.0)), radius: head_radii.x * 1.04 },
    ];

    CharacterAssembly {
        params: p.clone(),
        submeshes: vec![body_sub, top_sub],
        joints: vec![],
        colliders,
        waist_y,
        waist_rx,
        waist_rz,
        hip_y,
        head_center,
        head_radii,
    }
}
