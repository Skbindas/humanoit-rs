//! Pure-Rust strand hair & curl ribbon generator (inspired by Apache-2.0 GroomLab math).
//!
//! Generates layered scalp roots, gravity-draped spline strands with sinusoidal/helical curl,
//! head-ellipsoid collision push-out, and anisotropic-ready ribbon cards (`Hair_Strands`).

use humanoit_core::{compute_smooth_normals, CharacterAssembly, PbrMaterial, SubMesh, Vec3};
use std::f32::consts::PI;

#[derive(Clone, Debug)]
pub struct HairStats {
    pub strands: usize,
    pub verts: usize,
    pub tris: usize,
}

/// Deterministic hash for repeatable strand styling (no external rng crate).
#[inline]
fn hash01(i: usize, salt: u32) -> f32 {
    let mut x = (i as u32).wrapping_mul(0x9E37_79B9) ^ salt.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 13;
    x = x.wrapping_mul(0xC2B2_AE35);
    x ^= x >> 16;
    (x as f32) / (u32::MAX as f32)
}

/// Generate layered ribbon hair strands around the character's cranium + front bangs.
pub fn generate_hair_strands(asm: &CharacterAssembly) -> (SubMesh, HairStats) {
    let p = &asm.params;
    let hc = asm.head_center;
    let hr = asm.head_radii;
    let s = p.height / 1.68;

    let (strand_count, segs_len) = match p.lod {
        0 => (420usize, 14usize),
        1 => (320, 12),
        2 => (210, 9),
        _ => (120, 6),
    };

    let base_len = match p.hair_style.as_str() {
        "short" => p.hair_length.clamp(0.06, 0.16),
        "bob" => p.hair_length.clamp(0.18, 0.30),
        _ => p.hair_length.clamp(0.24, 0.56),
    } * s;
    let curl = p.hair_curl.clamp(0.0, 1.0);

    let mut positions = Vec::with_capacity((strand_count * (segs_len + 1) * 2 + 512) * 3);
    let mut indices = Vec::with_capacity(strand_count * segs_len * 6 + 2048);

    // Inner layered scalp cap (stops cleanly at natural hairline well ABOVE eyebrows!)
    let (cap_stacks, cap_slices) = (12usize, 28usize);
    let mut cap_rows = Vec::with_capacity(cap_stacks + 1);
    for i in 0..=cap_stacks {
        let frac = i as f32 / cap_stacks as f32;
        let mut row = Vec::with_capacity(cap_slices);
        for j in 0..cap_slices {
            let theta = 2.0 * PI * (j as f32) / (cap_slices as f32);
            let front = theta.cos().max(0.0); // 1.0 straight ahead (+Z), 0.0 sides/back
            let back = (-theta.cos()).max(0.0);
            // Natural hairline: high on forehead (0.31*PI), lower at temples & back of skull (0.58*PI)
            let max_phi = PI * (0.48 - 0.16 * front + 0.10 * back);
            let phi = frac * max_phi;
            let sy = phi.cos();
            let sr = phi.sin();
            let px = hc.x + sr * theta.sin() * hr.x * 1.045;
            let py = hc.y + sy * hr.y * 1.065;
            let pz = hc.z + sr * theta.cos() * hr.z * 1.045;
            let id = (positions.len() / 3) as u32;
            positions.extend_from_slice(&[px, py, pz]);
            row.push(id);
        }
        cap_rows.push(row);
    }
    for i in 0..cap_stacks {
        for j in 0..cap_slices {
            let j2 = (j + 1) % cap_slices;
            indices.extend_from_slice(&[cap_rows[i][j], cap_rows[i][j2], cap_rows[i + 1][j2], cap_rows[i][j], cap_rows[i + 1][j2], cap_rows[i + 1][j]]);
        }
    }

    for i in 0..strand_count {
        let r0 = hash01(i, 1);
        let r1 = hash01(i, 2);
        let r2 = hash01(i, 3);

        // Clean side-parted curtain wisps framing the temples (ZERO crossing over eyes!)
        let is_bang = i < strand_count / 8;
        let azimuth = if is_bang {
            let bt = i as f32 / (strand_count / 8).max(1) as f32;
            let side_s = if bt < 0.5 { -0.82 + bt * 0.65 } else { 0.34 + (bt - 0.5) * 1.00 };
            side_s + (r0 - 0.5) * 0.08
        } else {
            let t = (i - strand_count / 8) as f32 / (strand_count - strand_count / 8).max(1) as f32;
            0.92 + t * (2.0 * PI - 1.84) + (r0 - 0.5) * 0.14
        };

        let polar = if is_bang {
            0.22 + r1 * 0.14
        } else {
            0.08 + r1 * 0.78
        };

        let dir = Vec3::new(polar.sin() * azimuth.sin(), polar.cos(), polar.sin() * azimuth.cos());
        let root = Vec3::new(hc.x + dir.x * hr.x * 1.04, hc.y + dir.y * hr.y * 1.06, hc.z + dir.z * hr.z * 1.04);

        let outward = Vec3::new(dir.x, 0.0, dir.z);
        let out_n = if outward.len_sq() > 1e-5 { outward.normalize() } else { Vec3::Z };
        let side = Vec3::new(-out_n.z, 0.0, out_n.x);

        let len = if is_bang {
            // Stop cleanly above eye sockets, sweeping outward toward temples
            (0.052 + r2 * 0.025) * s
        } else {
            base_len * (0.80 + 0.38 * r2)
        };
        let ribbon_w0 = (if is_bang { 0.009 } else { 0.015 }) * s;

        let base_vid = (positions.len() / 3) as u32;
        let phase = r0 * 2.0 * PI;
        for k in 0..=segs_len {
            let t = k as f32 / segs_len as f32;
            let push_out = (0.010 + 0.022 * t * (1.0 - 0.35 * t)) * s;
            let wave = (t * (2.5 + curl * 4.0) + phase).sin() * curl * 0.010 * t * s;
            // Bangs sweep gently OUTWARD away from nose bridge (never crossing!)
            let sweep_out = if is_bang {
                (if azimuth < 0.0 { -1.0 } else { 1.0 }) * 0.036 * t * t * s
            } else {
                0.0
            };
            let sway = (t * 2.0 + phase).cos() * curl * 0.008 * t * s;
            let mut center = root
                .add(out_n.mul(push_out + wave))
                .add(side.mul(sway))
                .add(Vec3::new(sweep_out, -len * t * (0.86 + 0.14 * t), 0.0));

            let rel = Vec3::new(
                (center.x - hc.x) / (hr.x * 1.06),
                (center.y - hc.y) / (hr.y * 1.06),
                (center.z - hc.z) / (hr.z * 1.06),
            );
            let rl = rel.len();
            if rl < 1.0 {
                let sc = 1.0 / rl.max(1e-4);
                center = Vec3::new(
                    hc.x + rel.x * sc * hr.x * 1.06,
                    hc.y + rel.y * sc * hr.y * 1.06,
                    hc.z + rel.z * sc * hr.z * 1.06,
                );
            }

            let w = ribbon_w0 * (1.0 - t * 0.86);
            let p_l = center.sub(side.mul(w * 0.5));
            let p_r = center.add(side.mul(w * 0.5));
            positions.extend_from_slice(&[p_l.x, p_l.y, p_l.z, p_r.x, p_r.y, p_r.z]);
        }

        for k in 0..segs_len {
            let a = base_vid + (k * 2) as u32;
            let b = a + 1;
            let c = a + 2;
            let d = a + 3;
            indices.extend_from_slice(&[a, b, d, a, d, c]);
        }
    }

    let col = [
        p.hair_color[0] * 0.80 + p.hair_accent[0] * 0.20,
        p.hair_color[1] * 0.80 + p.hair_accent[1] * 0.20,
        p.hair_color[2] * 0.80 + p.hair_accent[2] * 0.20,
    ];
    let normals = compute_smooth_normals(&positions, &indices);
    let stats = HairStats {
        strands: strand_count,
        verts: positions.len() / 3,
        tris: indices.len() / 3,
    };
    let submesh = SubMesh {
        name: "Hair_Strands".into(),
        positions,
        normals,
        colors: Vec::new(),
        indices,
        material: PbrMaterial {
            name: "Hair_Anisotropic".into(),
            base_color: col,
            metallic: 0.08,
            roughness: 0.34,
            subsurface: 0.0,
            sheen: 0.65,
            double_sided: true,
        },
    };
    (submesh, stats)
}

#[cfg(test)]
mod tests {
    use super::*;
    use humanoit_core::{build_character, CharacterParams};

    #[test]
    fn hair_strands_build_without_nans() {
        let p = CharacterParams::from_preset("default");
        let asm = build_character(&p);
        let (hair, stats) = generate_hair_strands(&asm);
        assert!(stats.strands >= 50);
        assert!(hair.tri_count() >= 500);
        assert!(hair.positions.iter().all(|v| v.is_finite()));
    }
}
