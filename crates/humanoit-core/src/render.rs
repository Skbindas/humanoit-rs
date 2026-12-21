//! Pure-Rust smooth per-pixel z-buffer studio renderer with 2x SSAA anti-aliasing.
//!
//! Interpolates barycentric vertex normals & anatomical vertex colors (eyes, iris, pupil,
//! brows, rosy lips, cheek blush, AO), applies subsurface wrap skin shading, glossy cornea
//! highlights, fabric sheen, anisotropic hair highlight, soft contact shadow, and ACES tone map.

use std::fs::File;
use std::io::{self, Write};
use std::path::Path;

use crate::humanoid::CharacterAssembly;
use crate::math::{clampf, Mat4, Vec3};

fn crc32(data: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for &b in data {
        c ^= b as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 };
        }
    }
    !c
}

fn adler32(data: &[u8]) -> u32 {
    let (mut s1, mut s2) = (1u32, 0u32);
    for &b in data {
        s1 = (s1 + b as u32) % 65521;
        s2 = (s2 + s1) % 65521;
    }
    (s2 << 16) | s1
}

fn write_chunk(out: &mut Vec<u8>, tag: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(tag);
    out.extend_from_slice(data);
    let mut crc_in = Vec::with_capacity(4 + data.len());
    crc_in.extend_from_slice(tag);
    crc_in.extend_from_slice(data);
    out.extend_from_slice(&crc32(&crc_in).to_be_bytes());
}

fn write_png(path: &Path, w: usize, h: usize, rgb: &[u8]) -> io::Result<()> {
    let mut raw = Vec::with_capacity(h * (1 + w * 3));
    for y in 0..h {
        raw.push(0);
        raw.extend_from_slice(&rgb[y * w * 3..(y + 1) * w * 3]);
    }
    // Uncompressed zlib stored blocks (zero deps, instant write)
    let mut z = Vec::with_capacity(raw.len() + 64);
    z.push(0x78);
    z.push(0x01);
    let mut pos = 0usize;
    while pos < raw.len() {
        let len = (raw.len() - pos).min(65535);
        let last = if pos + len >= raw.len() { 1u8 } else { 0u8 };
        z.push(last);
        z.extend_from_slice(&(len as u16).to_le_bytes());
        z.extend_from_slice(&(!(len as u16)).to_le_bytes());
        z.extend_from_slice(&raw[pos..pos + len]);
        pos += len;
    }
    z.extend_from_slice(&adler32(&raw).to_be_bytes());

    let mut png = Vec::with_capacity(z.len() + 128);
    png.extend_from_slice(b"\x89PNG\r\n\x1a\n");
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&(w as u32).to_be_bytes());
    ihdr.extend_from_slice(&(h as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    write_chunk(&mut png, b"IHDR", &ihdr);
    write_chunk(&mut png, b"IDAT", &z);
    write_chunk(&mut png, b"IEND", &[]);
    let mut f = File::create(path)?;
    f.write_all(&png)
}

#[derive(Clone, Copy)]
pub struct StudioCamera {
    pub eye: Vec3,
    pub target: Vec3,
    pub fov_deg: f32,
}

impl StudioCamera {
    pub fn full_body(height: f32) -> Self {
        let s = height / 1.726;
        Self {
            eye: Vec3::new(0.46 * s, 1.06 * s, 2.85 * s),
            target: Vec3::new(0.0, 0.87 * s, 0.0),
            fov_deg: 38.0,
        }
    }
    pub fn portrait(height: f32) -> Self {
        let s = height / 1.726;
        Self {
            eye: Vec3::new(0.11 * s, 1.63 * s, 0.54 * s),
            target: Vec3::new(0.0, 1.605 * s, 0.04 * s),
            fov_deg: 34.0,
        }
    }
}

fn look_at(eye: Vec3, target: Vec3) -> Mat4 {
    let f = target.sub(eye).normalize();
    let r = f.cross(Vec3::Y).normalize();
    let u = r.cross(f);
    Mat4 {
        m: [
            r.x, u.x, -f.x, 0.0,
            r.y, u.y, -f.y, 0.0,
            r.z, u.z, -f.z, 0.0,
            -r.dot(eye), -u.dot(eye), f.dot(eye), 1.0,
        ],
    }
}

#[inline]
fn srgb_to_lin(v: f32) -> f32 {
    v.clamp(0.0, 1.0).powf(2.2)
}

#[inline]
fn lin_to_srgb_u8(v: f32) -> u8 {
    // Filmic ACES-inspired soft curve + sRGB gamma
    let x = v.max(0.0);
    let mapped = ((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14)).clamp(0.0, 1.0);
    let s = if mapped <= 0.0031308 { 12.92 * mapped } else { 1.055 * mapped.powf(1.0 / 2.4) - 0.055 };
    (s.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

#[inline]
fn edge(ax: f32, ay: f32, bx: f32, by: f32, px: f32, py: f32) -> f32 {
    (px - ax) * (by - ay) - (py - ay) * (bx - ax)
}

/// Render silky-smooth per-pixel studio PNG with 2x supersampled anti-aliasing.
pub fn render_studio_png(asm: &CharacterAssembly, cam: StudioCamera, out_w: usize, out_h: usize, path: &Path) -> io::Result<()> {
    let ss = 2usize;
    let w = out_w * ss;
    let h = out_h * ss;
    let npix = w * h;

    // Studio cyclorama backdrop (warm soft neutral photography gradient + soft contact shadow under feet)
    let mut color_buf = vec![[0.0f32; 3]; npix];
    let mut zbuf = vec![f32::INFINITY; npix];

    let view = look_at(cam.eye, cam.target);
    let aspect = w as f32 / h as f32;
    let f = 1.0 / (cam.fov_deg.to_radians() * 0.5).tan();
    let is_portrait = cam.eye.sub(cam.target).len() < 1.2;

    for y in 0..h {
        let vy = y as f32 / h as f32;
        let grad = 1.0 - vy * 0.24;
        for x in 0..w {
            let vx = (x as f32 / w as f32 - 0.5) * 2.0;
            let vignette = 1.0 - clampf((vx * vx + (vy - 0.42).powi(2)) * 0.22, 0.0, 0.24);
            let b = grad * vignette;
            let idx = y * w + x;
            // Subtle warm studio neutral grey-beige backdrop
            color_buf[idx] = [0.76 * b, 0.78 * b, 0.82 * b];
        }
    }

    // Add soft studio floor disc with gentle contact shadow for full-body renders
    let floor_shadow = |fx: f32, fz: f32| -> f32 {
        let d_foot = (fx * fx * 0.75 + fz * fz * 1.1).sqrt();
        let d_l = ((fx + 0.105).powi(2) + (fz - 0.02).powi(2)).sqrt();
        let d_r = ((fx - 0.105).powi(2) + (fz - 0.02).powi(2)).sqrt();
        let s1 = 1.0 - 0.48 * (-d_foot * d_foot * 12.0).exp();
        let s2 = 1.0 - 0.34 * (-d_l * d_l * 75.0).exp();
        let s3 = 1.0 - 0.34 * (-d_r * d_r * 75.0).exp();
        s1 * s2 * s3
    };

    let proj = |p: Vec3| -> Option<(f32, f32, f32)> {
        let vp = view.transform_point(p);
        let cz = -vp.z;
        if cz <= 0.04 {
            return None;
        }
        let sx = (vp.x * f / (aspect * cz) * 0.5 + 0.5) * w as f32;
        let sy = (0.5 - vp.y * f / cz * 0.5) * h as f32;
        Some((sx, sy, cz))
    };

    if !is_portrait {
        // Draw soft circular pedestal floor at y = 0
        let segs = 72usize;
        let rad = 0.72f32;
        let center_p = proj(Vec3::new(0.0, 0.0, 0.0));
        if let Some(pc) = center_p {
            for s in 0..segs {
                let a0 = (s as f32 / segs as f32) * std::f32::consts::TAU;
                let a1 = ((s + 1) as f32 / segs as f32) * std::f32::consts::TAU;
                let p1 = Vec3::new(rad * a0.cos(), 0.0, rad * a0.sin());
                let p2 = Vec3::new(rad * a1.cos(), 0.0, rad * a1.sin());
                let (Some(q1), Some(q2)) = (proj(p1), proj(p2)) else { continue; };
                let x0 = pc.0.min(q1.0).min(q2.0).floor().max(0.0) as usize;
                let x1 = pc.0.max(q1.0).max(q2.0).ceil().min((w - 1) as f32) as usize;
                let y0 = pc.1.min(q1.1).min(q2.1).floor().max(0.0) as usize;
                let y1 = pc.1.max(q1.1).max(q2.1).ceil().min((h - 1) as f32) as usize;
                let area = edge(pc.0, pc.1, q1.0, q1.1, q2.0, q2.1);
                if area.abs() < 1e-4 { continue; }
                let inv_a = 1.0 / area;
                for py in y0..=y1 {
                    let pf_y = py as f32 + 0.5;
                    for px in x0..=x1 {
                        let pf_x = px as f32 + 0.5;
                        let w0 = edge(q1.0, q1.1, q2.0, q2.1, pf_x, pf_y) * inv_a;
                        let w1 = edge(q2.0, q2.1, pc.0, pc.1, pf_x, pf_y) * inv_a;
                        let w2 = 1.0 - w0 - w1;
                        if w0 >= 0.0 && w1 >= 0.0 && w2 >= 0.0 {
                            let inv_z = w0 / pc.2 + w1 / q1.2 + w2 / q2.2;
                            let z = 1.0 / inv_z;
                            let idx = py * w + px;
                            if z < zbuf[idx] {
                                zbuf[idx] = z;
                                let wx = (w1 * p1.x / q1.2 + w2 * p2.x / q2.2) * z;
                                let wz = (w1 * p1.z / q1.2 + w2 * p2.z / q2.2) * z;
                                let rf = ((wx * wx + wz * wz).sqrt() / rad).clamp(0.0, 1.0);
                                let sh = floor_shadow(wx, wz) * (1.0 - rf * rf * 0.14);
                                color_buf[idx] = [0.76 * sh, 0.78 * sh, 0.81 * sh];
                            }
                        }
                    }
                }
            }
        }
    }

    // Studio 3-point softbox lights (balanced exposure — zero blown-out highlights!)
    let l_key = Vec3::new(1.9, 2.2, 2.4).normalize();
    let l_fill = Vec3::new(-2.4, 1.0, 1.6).normalize();
    let l_rim = Vec3::new(0.4, 1.8, -2.8).normalize();
    let key_col = [1.08f32, 0.99, 0.90];
    let fill_col = [0.28f32, 0.34, 0.44];
    let rim_col = [0.68f32, 0.76, 0.94];

    for sm in &asm.submeshes {
        let mat = &sm.material;
        let has_vcol = sm.colors.len() == sm.positions.len();
        let is_hair = sm.name.to_ascii_lowercase().contains("hair");
        let is_skin = mat.subsurface > 0.15;
        let base_lin = [srgb_to_lin(mat.base_color[0]), srgb_to_lin(mat.base_color[1]), srgb_to_lin(mat.base_color[2])];

        for tri in sm.indices.chunks_exact(3) {
            let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
            let p0 = Vec3::new(sm.positions[i0 * 3], sm.positions[i0 * 3 + 1], sm.positions[i0 * 3 + 2]);
            let p1 = Vec3::new(sm.positions[i1 * 3], sm.positions[i1 * 3 + 1], sm.positions[i1 * 3 + 2]);
            let p2 = Vec3::new(sm.positions[i2 * 3], sm.positions[i2 * 3 + 1], sm.positions[i2 * 3 + 2]);
            let (Some(q0), Some(q1), Some(q2)) = (proj(p0), proj(p1), proj(p2)) else { continue; };

            let area = edge(q0.0, q0.1, q1.0, q1.1, q2.0, q2.1);
            if area.abs() < 1e-4 { continue; }
            let inv_a = 1.0 / area;
            let x0 = q0.0.min(q1.0).min(q2.0).floor().max(0.0) as usize;
            let x1 = q0.0.max(q1.0).max(q2.0).ceil().min((w - 1) as f32) as usize;
            let y0 = q0.1.min(q1.1).min(q2.1).floor().max(0.0) as usize;
            let y1 = q0.1.max(q1.1).max(q2.1).ceil().min((h - 1) as f32) as usize;
            if x0 > x1 || y0 > y1 { continue; }

            let n0 = Vec3::new(sm.normals[i0 * 3], sm.normals[i0 * 3 + 1], sm.normals[i0 * 3 + 2]);
            let n1 = Vec3::new(sm.normals[i1 * 3], sm.normals[i1 * 3 + 1], sm.normals[i1 * 3 + 2]);
            let n2 = Vec3::new(sm.normals[i2 * 3], sm.normals[i2 * 3 + 1], sm.normals[i2 * 3 + 2]);

            let (c0, c1, c2) = if has_vcol {
                (
                    [srgb_to_lin(sm.colors[i0 * 3]), srgb_to_lin(sm.colors[i0 * 3 + 1]), srgb_to_lin(sm.colors[i0 * 3 + 2])],
                    [srgb_to_lin(sm.colors[i1 * 3]), srgb_to_lin(sm.colors[i1 * 3 + 1]), srgb_to_lin(sm.colors[i1 * 3 + 2])],
                    [srgb_to_lin(sm.colors[i2 * 3]), srgb_to_lin(sm.colors[i2 * 3 + 1]), srgb_to_lin(sm.colors[i2 * 3 + 2])],
                )
            } else {
                (base_lin, base_lin, base_lin)
            };

            let iz0 = 1.0 / q0.2;
            let iz1 = 1.0 / q1.2;
            let iz2 = 1.0 / q2.2;

            for py in y0..=y1 {
                let pf_y = py as f32 + 0.5;
                for px in x0..=x1 {
                    let pf_x = px as f32 + 0.5;
                    let a0 = edge(q1.0, q1.1, q2.0, q2.1, pf_x, pf_y) * inv_a;
                    let a1 = edge(q2.0, q2.1, q0.0, q0.1, pf_x, pf_y) * inv_a;
                    let a2 = 1.0 - a0 - a1;
                    if a0 < 0.0 || a1 < 0.0 || a2 < 0.0 {
                        continue;
                    }
                    let inv_z = a0 * iz0 + a1 * iz1 + a2 * iz2;
                    let z = 1.0 / inv_z;
                    let idx = py * w + px;
                    if z >= zbuf[idx] {
                        continue;
                    }
                    zbuf[idx] = z;

                    // Perspective-correct interpolation of world pos, smooth normal & vertex albedo
                    let b0 = a0 * iz0 * z;
                    let b1 = a1 * iz1 * z;
                    let b2 = a2 * iz2 * z;

                    let wp = Vec3::new(
                        b0 * p0.x + b1 * p1.x + b2 * p2.x,
                        b0 * p0.y + b1 * p1.y + b2 * p2.y,
                        b0 * p0.z + b1 * p1.z + b2 * p2.z,
                    );
                    let mut n = Vec3::new(
                        b0 * n0.x + b1 * n1.x + b2 * n2.x,
                        b0 * n0.y + b1 * n1.y + b2 * n2.y,
                        b0 * n0.z + b1 * n1.z + b2 * n2.z,
                    ).normalize();
                    let vdir = cam.eye.sub(wp).normalize();
                    if n.dot(vdir) < 0.0 {
                        n = n.mul(-1.0);
                    }

                    let alb = [
                        b0 * c0[0] + b1 * c1[0] + b2 * c2[0],
                        b0 * c0[1] + b1 * c1[1] + b2 * c2[1],
                        b0 * c0[2] + b1 * c1[2] + b2 * c2[2],
                    ];

                    // Subtle studio hemisphere ambient
                    let hf = n.y * 0.5 + 0.5;
                    let amb = [0.16 + 0.16 * hf, 0.17 + 0.17 * hf, 0.21 + 0.20 * hf];

                    let ndl_k = n.dot(l_key);
                    let diff_k = ndl_k.max(0.0);
                    let diff_f = n.dot(l_fill).max(0.0);
                    let ndv = n.dot(vdir).max(0.0);
                    let rim = (1.0 - ndv).powf(3.0) * (n.dot(l_rim) * 0.5 + 0.5).max(0.0);

                    // Skin warm subsurface wrap scattering
                    let (mut r_l, mut g_l, mut b_l) = (
                        amb[0] + fill_col[0] * diff_f,
                        amb[1] + fill_col[1] * diff_f,
                        amb[2] + fill_col[2] * diff_f,
                    );
                    if is_skin {
                        let wrap = ((ndl_k + 0.36) / 1.36).max(0.0);
                        let sss = (1.0 - diff_k) * wrap * 0.55;
                        r_l += key_col[0] * (diff_k * 0.90 + sss * 1.15);
                        g_l += key_col[1] * (diff_k * 0.90 + sss * 0.42);
                        b_l += key_col[2] * (diff_k * 0.90 + sss * 0.28);
                    } else {
                        r_l += key_col[0] * diff_k;
                        g_l += key_col[1] * diff_k;
                        b_l += key_col[2] * diff_k;
                    }

                    // Specular / anisotropic hair sheen / fabric grazing sheen
                    let half_k = l_key.add(vdir).normalize();
                    let ndh = n.dot(half_k).max(0.0);
                    let spec_pow = if is_hair { 42.0 } else if is_skin { 38.0 } else { 14.0 };
                    let spec_amp = if is_hair { 0.34 } else if is_skin { 0.22 } else { 0.05 };
                    let spec = ndh.powf(spec_pow) * spec_amp;
                    let sheen = (1.0 - ndv).powf(2.4) * mat.sheen * 0.22;

                    // Subtle glossy catchlight on eyeballs
                    let eye_spec = if is_skin && alb[0] > 0.72 && alb[1] > 0.72 && alb[2] > 0.72 {
                        ndh.powf(110.0) * 1.4
                    } else {
                        0.0
                    };

                    let mut cr = alb[0] * r_l + (if is_hair { alb[0] * 1.8 + 0.14 } else { 1.0 }) * spec + sheen * (0.4 + alb[0] * 0.6) + rim_col[0] * rim * 0.28 + eye_spec;
                    let mut cg = alb[1] * g_l + (if is_hair { alb[1] * 1.7 + 0.12 } else { 1.0 }) * spec + sheen * (0.4 + alb[1] * 0.6) + rim_col[1] * rim * 0.28 + eye_spec;
                    let mut cb = alb[2] * b_l + (if is_hair { alb[2] * 1.5 + 0.10 } else { 1.0 }) * spec + sheen * (0.4 + alb[2] * 0.6) + rim_col[2] * rim * 0.28 + eye_spec;

                    // Slight micro-grain skin breakup to avoid sterile CG look
                    if is_skin {
                        let micro = ((wp.x * 320.0).sin() * (wp.y * 290.0).cos() * (wp.z * 310.0).sin()) * 0.012;
                        cr += micro; cg += micro * 0.9; cb += micro * 0.8;
                    }
                    color_buf[idx] = [cr, cg, cb];
                }
            }
        }
    }

    // 2x2 Box downsample for silky-smooth anti-aliased edges
    let mut rgb = vec![0u8; out_w * out_h * 3];
    for y in 0..out_h {
        for x in 0..out_w {
            let mut sum = [0.0f32; 3];
            for dy in 0..ss {
                for dx in 0..ss {
                    let c = color_buf[(y * ss + dy) * w + (x * ss + dx)];
                    sum[0] += c[0];
                    sum[1] += c[1];
                    sum[2] += c[2];
                }
            }
            let inv = 0.25f32;
            let o = (y * out_w + x) * 3;
            rgb[o] = lin_to_srgb_u8(sum[0] * inv);
            rgb[o + 1] = lin_to_srgb_u8(sum[1] * inv);
            rgb[o + 2] = lin_to_srgb_u8(sum[2] * inv);
        }
    }
    write_png(path, out_w, out_h, &rgb)
}

/// Simple zero-dep raw RGB texture (`w: u32, h: u32, rgb bytes`).
pub struct RawTex {
    pub w: usize,
    pub h: usize,
    pub rgb: Vec<u8>,
}

impl RawTex {
    pub fn load(path: &Path) -> io::Result<Self> {
        let data = std::fs::read(path)?;
        if data.len() < 8 {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "short texture"));
        }
        let w = u32::from_le_bytes(data[0..4].try_into().unwrap()) as usize;
        let h = u32::from_le_bytes(data[4..8].try_into().unwrap()) as usize;
        if data.len() < 8 + w * h * 3 {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "truncated texture"));
        }
        Ok(Self { w, h, rgb: data[8..8 + w * h * 3].to_vec() })
    }

    #[inline]
    pub fn sample_bilinear(&self, u: f32, v: f32) -> [f32; 3] {
        // glTF V=0 is top-left in JPEG image buffers when exported with smoothUV
        let fu = u.clamp(0.0, 0.9999) * (self.w - 1) as f32;
        let fv = (1.0 - v).clamp(0.0, 0.9999) * (self.h - 1) as f32;
        let x0 = fu as usize;
        let y0 = fv as usize;
        let x1 = (x0 + 1).min(self.w - 1);
        let y1 = (y0 + 1).min(self.h - 1);
        let tx = fu - x0 as f32;
        let ty = fv - y0 as f32;
        let px = |x: usize, y: usize| -> [f32; 3] {
            let i = (y * self.w + x) * 3;
            [self.rgb[i] as f32 / 255.0, self.rgb[i + 1] as f32 / 255.0, self.rgb[i + 2] as f32 / 255.0]
        };
        let c00 = px(x0, y0);
        let c10 = px(x1, y0);
        let c01 = px(x0, y1);
        let c11 = px(x1, y1);
        let mut out = [0.0f32; 3];
        for k in 0..3 {
            let top = c00[k] * (1.0 - tx) + c10[k] * tx;
            let bot = c01[k] * (1.0 - tx) + c11[k] * tx;
            out[k] = top * (1.0 - ty) + bot * ty;
        }
        out
    }
}

/// Render a UV-mapped, tangent-space normal-mapped, specular-mapped 3D scanned human head (`HUV1`)
/// with warm subsurface skin scattering, studio 3-point softbox lighting, and 2x SSAA.
pub fn render_scanned_head_png(scan_dir: &Path, out_w: usize, out_h: usize, yaw_deg: f32, out_path: &Path) -> io::Result<()> {
    let raw = std::fs::read(scan_dir.join("head.huv"))?;
    if raw.len() < 12 || &raw[0..4] != b"HUV1" {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid HUV1 mesh"));
    }
    let nv = u32::from_le_bytes(raw[4..8].try_into().unwrap()) as usize;
    let ni = u32::from_le_bytes(raw[8..12].try_into().unwrap()) as usize;
    let mut off = 12usize;
    let mut read_f32s = |count: usize| -> Vec<f32> {
        let mut v = Vec::with_capacity(count);
        for _ in 0..count {
            v.push(f32::from_le_bytes(raw[off..off + 4].try_into().unwrap()));
            off += 4;
        }
        v
    };
    let mut pos = read_f32s(nv * 3);
    let mut nrm = read_f32s(nv * 3);
    let uvs = read_f32s(nv * 2);
    let mut idx = Vec::with_capacity(ni);
    for _ in 0..ni {
        idx.push(u32::from_le_bytes(raw[off..off + 4].try_into().unwrap()));
        off += 4;
    }

    // Apply optional portrait yaw rotation around Y axis
    let (sy, cy) = yaw_deg.to_radians().sin_cos();
    for i in 0..nv {
        let (x, z) = (pos[i * 3], pos[i * 3 + 2]);
        pos[i * 3] = x * cy + z * sy;
        pos[i * 3 + 2] = -x * sy + z * cy;
        let (nx, nz) = (nrm[i * 3], nrm[i * 3 + 2]);
        nrm[i * 3] = nx * cy + nz * sy;
        nrm[i * 3 + 2] = -nx * sy + nz * cy;
    }

    // Compute per-vertex tangents from UV gradients for accurate normal mapping
    let mut tang = vec![0.0f32; nv * 3];
    for tri in idx.chunks_exact(3) {
        let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        let p0 = Vec3::new(pos[i0 * 3], pos[i0 * 3 + 1], pos[i0 * 3 + 2]);
        let p1 = Vec3::new(pos[i1 * 3], pos[i1 * 3 + 1], pos[i1 * 3 + 2]);
        let p2 = Vec3::new(pos[i2 * 3], pos[i2 * 3 + 1], pos[i2 * 3 + 2]);
        let e1 = p1.sub(p0);
        let e2 = p2.sub(p0);
        let du1 = uvs[i1 * 2] - uvs[i0 * 2];
        let dv1 = uvs[i1 * 2 + 1] - uvs[i0 * 2 + 1];
        let du2 = uvs[i2 * 2] - uvs[i0 * 2];
        let dv2 = uvs[i2 * 2 + 1] - uvs[i0 * 2 + 1];
        let det = du1 * dv2 - du2 * dv1;
        if det.abs() < 1e-8 { continue; }
        let inv = 1.0 / det;
        let t = e1.mul(dv2 * inv).sub(e2.mul(dv1 * inv));
        for vi in [i0, i1, i2] {
            tang[vi * 3] += t.x;
            tang[vi * 3 + 1] += t.y;
            tang[vi * 3 + 2] += t.z;
        }
    }

    let albedo_tex = RawTex::load(&scan_dir.join("albedo.rgb"))?;
    let normal_tex = RawTex::load(&scan_dir.join("normal.rgb"))?;
    let spec_tex = RawTex::load(&scan_dir.join("spec.rgb"))?;

    let ss = 2usize;
    let w = out_w * ss;
    let h = out_h * ss;
    let mut color_buf = vec![[0.0f32; 3]; w * h];
    let mut zbuf = vec![f32::INFINITY; w * h];

    // Dark luxury studio portrait backdrop (makes warm SSS skin + rim light pop like a photo!)
    for y in 0..h {
        let vy = y as f32 / h as f32;
        for x in 0..w {
            let vx = (x as f32 / w as f32 - 0.5) * 2.0;
            let glow = (-((vx * 0.9).powi(2) + (vy - 0.38).powi(2) * 1.4) * 1.6).exp();
            color_buf[y * w + x] = [0.025 + 0.055 * glow, 0.028 + 0.062 * glow, 0.036 + 0.075 * glow];
        }
    }

    let eye = Vec3::new(0.0, 0.35, 10.6);
    let target = Vec3::new(0.0, 0.12, 0.0);
    let view = look_at(eye, target);
    let aspect = w as f32 / h as f32;
    let f = 1.0 / (36.0f32.to_radians() * 0.5).tan();

    let proj = |p: Vec3| -> Option<(f32, f32, f32)> {
        let vp = view.transform_point(p);
        let cz = -vp.z;
        if cz <= 0.1 { return None; }
        Some(((vp.x * f / (aspect * cz) * 0.5 + 0.5) * w as f32, (0.5 - vp.y * f / cz * 0.5) * h as f32, cz))
    };

    // Cinematic portrait 3-point softbox lighting
    let l_key = Vec3::new(2.2, 2.0, 2.4).normalize();
    let l_fill = Vec3::new(-2.8, 0.6, 1.8).normalize();
    let l_rim = Vec3::new(-0.9, 1.6, -2.5).normalize();
    let key_col = [1.38f32, 1.24, 1.10];
    let fill_col = [0.20f32, 0.26, 0.38];
    let rim_col = [0.85f32, 0.94, 1.15];

    for tri in idx.chunks_exact(3) {
        let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        let p0 = Vec3::new(pos[i0 * 3], pos[i0 * 3 + 1], pos[i0 * 3 + 2]);
        let p1 = Vec3::new(pos[i1 * 3], pos[i1 * 3 + 1], pos[i1 * 3 + 2]);
        let p2 = Vec3::new(pos[i2 * 3], pos[i2 * 3 + 1], pos[i2 * 3 + 2]);
        let (Some(q0), Some(q1), Some(q2)) = (proj(p0), proj(p1), proj(p2)) else { continue; };

        let area = edge(q0.0, q0.1, q1.0, q1.1, q2.0, q2.1);
        if area.abs() < 1e-4 { continue; }
        let inv_a = 1.0 / area;
        let x0 = q0.0.min(q1.0).min(q2.0).floor().max(0.0) as usize;
        let x1 = q0.0.max(q1.0).max(q2.0).ceil().min((w - 1) as f32) as usize;
        let y0 = q0.1.min(q1.1).min(q2.1).floor().max(0.0) as usize;
        let y1 = q0.1.max(q1.1).max(q2.1).ceil().min((h - 1) as f32) as usize;
        if x0 > x1 || y0 > y1 { continue; }

        let n0 = Vec3::new(nrm[i0 * 3], nrm[i0 * 3 + 1], nrm[i0 * 3 + 2]);
        let n1 = Vec3::new(nrm[i1 * 3], nrm[i1 * 3 + 1], nrm[i1 * 3 + 2]);
        let n2 = Vec3::new(nrm[i2 * 3], nrm[i2 * 3 + 1], nrm[i2 * 3 + 2]);
        let t0 = Vec3::new(tang[i0 * 3], tang[i0 * 3 + 1], tang[i0 * 3 + 2]);
        let t1 = Vec3::new(tang[i1 * 3], tang[i1 * 3 + 1], tang[i1 * 3 + 2]);
        let t2 = Vec3::new(tang[i2 * 3], tang[i2 * 3 + 1], tang[i2 * 3 + 2]);
        let (u0, v0) = (uvs[i0 * 2], uvs[i0 * 2 + 1]);
        let (u1, v1) = (uvs[i1 * 2], uvs[i1 * 2 + 1]);
        let (u2, v2) = (uvs[i2 * 2], uvs[i2 * 2 + 1]);

        let (iz0, iz1, iz2) = (1.0 / q0.2, 1.0 / q1.2, 1.0 / q2.2);
        for py in y0..=y1 {
            let pf_y = py as f32 + 0.5;
            for px in x0..=x1 {
                let pf_x = px as f32 + 0.5;
                let a0 = edge(q1.0, q1.1, q2.0, q2.1, pf_x, pf_y) * inv_a;
                let a1 = edge(q2.0, q2.1, q0.0, q0.1, pf_x, pf_y) * inv_a;
                let a2 = 1.0 - a0 - a1;
                if a0 < 0.0 || a1 < 0.0 || a2 < 0.0 { continue; }
                let z = 1.0 / (a0 * iz0 + a1 * iz1 + a2 * iz2);
                let idx_p = py * w + px;
                if z >= zbuf[idx_p] { continue; }
                zbuf[idx_p] = z;

                let (b0, b1, b2) = (a0 * iz0 * z, a1 * iz1 * z, a2 * iz2 * z);
                let u = b0 * u0 + b1 * u1 + b2 * u2;
                let v = b0 * v0 + b1 * v1 + b2 * v2;

                let wp = Vec3::new(b0 * p0.x + b1 * p1.x + b2 * p2.x, b0 * p0.y + b1 * p1.y + b2 * p2.y, b0 * p0.z + b1 * p1.z + b2 * p2.z);
                let n_geom = Vec3::new(b0 * n0.x + b1 * n1.x + b2 * n2.x, b0 * n0.y + b1 * n1.y + b2 * n2.y, b0 * n0.z + b1 * n1.z + b2 * n2.z).normalize();
                let t_raw = Vec3::new(b0 * t0.x + b1 * t1.x + b2 * t2.x, b0 * t0.y + b1 * t1.y + b2 * t2.y, b0 * t0.z + b1 * t1.z + b2 * t2.z);
                let t_ortho = t_raw.sub(n_geom.mul(n_geom.dot(t_raw))).normalize();
                let b_vec = n_geom.cross(t_ortho).normalize();

                // Sample 1024x1024 tangent-space skin pore normal map & transform to world space
                let ns = normal_tex.sample_bilinear(u, v);
                let nt = Vec3::new((ns[0] * 2.0 - 1.0) * 1.10, -(ns[1] * 2.0 - 1.0) * 1.10, (ns[2] * 2.0 - 1.0).max(0.1)).normalize();
                let n = t_ortho.mul(nt.x).add(b_vec.mul(nt.y)).add(n_geom.mul(nt.z)).normalize();

                // Sample 1024x1024 real scanned albedo & specular/skin-oil maps
                let ac = albedo_tex.sample_bilinear(u, v);
                let alb = [srgb_to_lin(ac[0]), srgb_to_lin(ac[1]), srgb_to_lin(ac[2])];
                let sp = spec_tex.sample_bilinear(u, v)[0];
                let rough = (0.68 - sp * 0.44).clamp(0.18, 0.72);

                let vdir = eye.sub(wp).normalize();
                let ndl_k = n.dot(l_key);
                let ndl_geom = n_geom.dot(l_key);
                let diff_k = ndl_k.max(0.0);
                // Dual-frequency subsurface scattering (smooth geometric wrap = realistic skin translucency!)
                let wrap_r = ((ndl_geom + 0.52) / 1.52).max(0.0);
                let wrap_g = ((ndl_geom + 0.24) / 1.24).max(0.0);
                let wrap_b = ((ndl_geom + 0.10) / 1.10).max(0.0);
                let sss_r = diff_k * 0.60 + wrap_r * 0.46;
                let sss_g = diff_k * 0.68 + wrap_g * 0.34;
                let sss_b = diff_k * 0.76 + wrap_b * 0.24;

                let diff_f = n.dot(l_fill).max(0.0);
                let ndv = n.dot(vdir).max(0.0);
                let fresnel = 0.03 + 0.97 * (1.0 - ndv).powf(5.0);
                let rim = (1.0 - ndv).powf(3.2) * (n_geom.dot(l_rim) * 0.5 + 0.5).max(0.0);

                // Dual-lobe specular (broad skin oil + tight wet pore glint)
                let hk = l_key.add(vdir).normalize();
                let ndh = n.dot(hk).max(0.0);
                let spec_broad = ndh.powf(18.0 + (1.0 - rough) * 28.0) * (0.14 + sp * 0.26);
                let spec_tight = ndh.powf(90.0 + (1.0 - rough) * 140.0) * (0.18 + sp * 0.55) * fresnel * 3.2;
                let spec = spec_broad + spec_tight;

                let amb = [0.06, 0.065, 0.08];
                let r_l = amb[0] + key_col[0] * sss_r + fill_col[0] * diff_f;
                let g_l = amb[1] + key_col[1] * sss_g + fill_col[1] * diff_f;
                let b_l = amb[2] + key_col[2] * sss_b + fill_col[2] * diff_f;

                color_buf[idx_p] = [
                    alb[0] * r_l + key_col[0] * spec * 0.65 + rim_col[0] * rim * 0.36,
                    alb[1] * g_l + key_col[1] * spec * 0.62 + rim_col[1] * rim * 0.36,
                    alb[2] * b_l + key_col[2] * spec * 0.58 + rim_col[2] * rim * 0.36,
                ];
            }
        }
    }

    let mut rgb = vec![0u8; out_w * out_h * 3];
    for y in 0..out_h {
        for x in 0..out_w {
            let mut sum = [0.0f32; 3];
            for dy in 0..ss {
                for dx in 0..ss {
                    let c = color_buf[(y * ss + dy) * w + (x * ss + dx)];
                    sum[0] += c[0]; sum[1] += c[1]; sum[2] += c[2];
                }
            }
            let o = (y * out_w + x) * 3;
            rgb[o] = lin_to_srgb_u8(sum[0] * 0.25);
            rgb[o + 1] = lin_to_srgb_u8(sum[1] * 0.25);
            rgb[o + 2] = lin_to_srgb_u8(sum[2] * 0.25);
        }
    }
    write_png(out_path, out_w, out_h, &rgb)
}

/// Render full-body or close-up portrait of **Meta MHR** using the **2K UV PBR atlas**
/// (`albedo.rgb` + real `micro-normal.bin` pores + `spec.rgb` oil/cornea + dual-frequency SSS)
/// composited in the same z-buffer with fitted garments (`Garment_Top`, `Garment_Skirt`) and hair!
pub fn render_mhr_pbr_png(
    pbr_dir: &Path,
    asm: &CharacterAssembly,
    cam: StudioCamera,
    out_w: usize,
    out_h: usize,
    out_path: &Path,
) -> io::Result<()> {
    let raw = std::fs::read(pbr_dir.join("head.huv"))?;
    if raw.len() < 12 || &raw[0..4] != b"HUV1" {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid MHR HUV1 mesh"));
    }
    let nv = u32::from_le_bytes(raw[4..8].try_into().unwrap()) as usize;
    let ni = u32::from_le_bytes(raw[8..12].try_into().unwrap()) as usize;
    let mut off = 12usize;
    let mut read_f32s = |count: usize| -> Vec<f32> {
        let mut v = Vec::with_capacity(count);
        for _ in 0..count {
            v.push(f32::from_le_bytes(raw[off..off + 4].try_into().unwrap()));
            off += 4;
        }
        v
    };
    let pos = read_f32s(nv * 3);
    let nrm = read_f32s(nv * 3);
    let uvs = read_f32s(nv * 2);
    let mut idx = Vec::with_capacity(ni);
    for _ in 0..ni {
        idx.push(u32::from_le_bytes(raw[off..off + 4].try_into().unwrap()));
        off += 4;
    }

    // Per-vertex tangents from UV gradients
    let mut tang = vec![0.0f32; nv * 3];
    for tri in idx.chunks_exact(3) {
        let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        let p0 = Vec3::new(pos[i0 * 3], pos[i0 * 3 + 1], pos[i0 * 3 + 2]);
        let p1 = Vec3::new(pos[i1 * 3], pos[i1 * 3 + 1], pos[i1 * 3 + 2]);
        let p2 = Vec3::new(pos[i2 * 3], pos[i2 * 3 + 1], pos[i2 * 3 + 2]);
        let e1 = p1.sub(p0);
        let e2 = p2.sub(p0);
        let du1 = uvs[i1 * 2] - uvs[i0 * 2];
        let dv1 = uvs[i1 * 2 + 1] - uvs[i0 * 2 + 1];
        let du2 = uvs[i2 * 2] - uvs[i0 * 2];
        let dv2 = uvs[i2 * 2 + 1] - uvs[i0 * 2 + 1];
        let det = du1 * dv2 - du2 * dv1;
        if det.abs() < 1e-8 { continue; }
        let inv = 1.0 / det;
        let t = e1.mul(dv2 * inv).sub(e2.mul(dv1 * inv));
        for vi in [i0, i1, i2] {
            tang[vi * 3] += t.x;
            tang[vi * 3 + 1] += t.y;
            tang[vi * 3 + 2] += t.z;
        }
    }

    let albedo_tex = RawTex::load(&pbr_dir.join("albedo.rgb"))?;
    let normal_tex = RawTex::load(&pbr_dir.join("normal.rgb"))?;
    let spec_tex = RawTex::load(&pbr_dir.join("spec.rgb"))?;

    let ss = 2usize;
    let w = out_w * ss;
    let h = out_h * ss;
    let mut color_buf = vec![[0.0f32; 3]; w * h];
    let mut zbuf = vec![f32::INFINITY; w * h];

    let is_portrait = cam.eye.sub(cam.target).len() < 1.2;
    for y in 0..h {
        let vy = y as f32 / h as f32;
        for x in 0..w {
            let vx = (x as f32 / w as f32 - 0.5) * 2.0;
            let glow = (-((vx * 0.9).powi(2) + (vy - 0.36).powi(2) * 1.4) * 1.4).exp();
            color_buf[y * w + x] = [0.032 + 0.068 * glow, 0.035 + 0.074 * glow, 0.044 + 0.088 * glow];
        }
    }

    let view = look_at(cam.eye, cam.target);
    let aspect = w as f32 / h as f32;
    let f = 1.0 / (cam.fov_deg.to_radians() * 0.5).tan();
    let proj = |p: Vec3| -> Option<(f32, f32, f32)> {
        let vp = view.transform_point(p);
        let cz = -vp.z;
        if cz <= 0.04 { return None; }
        Some(((vp.x * f / (aspect * cz) * 0.5 + 0.5) * w as f32, (0.5 - vp.y * f / cz * 0.5) * h as f32, cz))
    };

    // Soft dark-studio pedestal floor under feet for full-body renders
    if !is_portrait {
        let segs = 72usize;
        let rad = 0.72f32;
        if let Some(pc) = proj(Vec3::new(0.0, 0.0, 0.0)) {
            for s in 0..segs {
                let a0 = (s as f32 / segs as f32) * std::f32::consts::TAU;
                let a1 = ((s + 1) as f32 / segs as f32) * std::f32::consts::TAU;
                let p1 = Vec3::new(rad * a0.cos(), 0.0, rad * a0.sin());
                let p2 = Vec3::new(rad * a1.cos(), 0.0, rad * a1.sin());
                let (Some(q1), Some(q2)) = (proj(p1), proj(p2)) else { continue; };
                let area = edge(pc.0, pc.1, q1.0, q1.1, q2.0, q2.1);
                if area.abs() < 1e-4 { continue; }
                let inv_a = 1.0 / area;
                let x0 = pc.0.min(q1.0).min(q2.0).floor().max(0.0) as usize;
                let x1 = pc.0.max(q1.0).max(q2.0).ceil().min((w - 1) as f32) as usize;
                let y0 = pc.1.min(q1.1).min(q2.1).floor().max(0.0) as usize;
                let y1 = pc.1.max(q1.1).max(q2.1).ceil().min((h - 1) as f32) as usize;
                for py in y0..=y1 {
                    let pf_y = py as f32 + 0.5;
                    for px in x0..=x1 {
                        let pf_x = px as f32 + 0.5;
                        let w0 = edge(q1.0, q1.1, q2.0, q2.1, pf_x, pf_y) * inv_a;
                        let w1 = edge(q2.0, q2.1, pc.0, pc.1, pf_x, pf_y) * inv_a;
                        let w2 = 1.0 - w0 - w1;
                        if w0 >= 0.0 && w1 >= 0.0 && w2 >= 0.0 {
                            let z = 1.0 / (w0 / pc.2 + w1 / q1.2 + w2 / q2.2);
                            let idx_p = py * w + px;
                            if z < zbuf[idx_p] {
                                zbuf[idx_p] = z;
                                let wx = (w1 * p1.x / q1.2 + w2 * p2.x / q2.2) * z;
                                let wz = (w1 * p1.z / q1.2 + w2 * p2.z / q2.2) * z;
                                let d = (wx * wx + wz * wz).sqrt();
                                let ao = 1.0 - 0.55 * (-d * d * 9.0).exp();
                                color_buf[idx_p] = [0.095 * ao, 0.102 * ao, 0.118 * ao];
                            }
                        }
                    }
                }
            }
        }
    }

    let l_key = Vec3::new(2.0, 2.2, 2.6).normalize();
    let l_fill = Vec3::new(-2.6, 0.9, 1.8).normalize();
    let l_rim = Vec3::new(-0.8, 1.8, -2.6).normalize();
    let key_col = [1.42f32, 1.30, 1.18];
    let fill_col = [0.24f32, 0.30, 0.42];
    let rim_col = [0.85f32, 0.94, 1.16];

    // Pass 1: Textured 2K MHR PBR body + eyes + brows + lips + real skin pores
    for tri in idx.chunks_exact(3) {
        let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        let p0 = Vec3::new(pos[i0 * 3], pos[i0 * 3 + 1], pos[i0 * 3 + 2]);
        let p1 = Vec3::new(pos[i1 * 3], pos[i1 * 3 + 1], pos[i1 * 3 + 2]);
        let p2 = Vec3::new(pos[i2 * 3], pos[i2 * 3 + 1], pos[i2 * 3 + 2]);
        let (Some(q0), Some(q1), Some(q2)) = (proj(p0), proj(p1), proj(p2)) else { continue; };
        let area = edge(q0.0, q0.1, q1.0, q1.1, q2.0, q2.1);
        if area.abs() < 1e-4 { continue; }
        let inv_a = 1.0 / area;
        let x0 = q0.0.min(q1.0).min(q2.0).floor().max(0.0) as usize;
        let x1 = q0.0.max(q1.0).max(q2.0).ceil().min((w - 1) as f32) as usize;
        let y0 = q0.1.min(q1.1).min(q2.1).floor().max(0.0) as usize;
        let y1 = q0.1.max(q1.1).max(q2.1).ceil().min((h - 1) as f32) as usize;
        if x0 > x1 || y0 > y1 { continue; }

        let n0 = Vec3::new(nrm[i0 * 3], nrm[i0 * 3 + 1], nrm[i0 * 3 + 2]);
        let n1 = Vec3::new(nrm[i1 * 3], nrm[i1 * 3 + 1], nrm[i1 * 3 + 2]);
        let n2 = Vec3::new(nrm[i2 * 3], nrm[i2 * 3 + 1], nrm[i2 * 3 + 2]);
        let t0 = Vec3::new(tang[i0 * 3], tang[i0 * 3 + 1], tang[i0 * 3 + 2]);
        let t1 = Vec3::new(tang[i1 * 3], tang[i1 * 3 + 1], tang[i1 * 3 + 2]);
        let t2 = Vec3::new(tang[i2 * 3], tang[i2 * 3 + 1], tang[i2 * 3 + 2]);
        let (u0, v0) = (uvs[i0 * 2], uvs[i0 * 2 + 1]);
        let (u1, v1) = (uvs[i1 * 2], uvs[i1 * 2 + 1]);
        let (u2, v2) = (uvs[i2 * 2], uvs[i2 * 2 + 1]);
        let (iz0, iz1, iz2) = (1.0 / q0.2, 1.0 / q1.2, 1.0 / q2.2);

        for py in y0..=y1 {
            let pf_y = py as f32 + 0.5;
            for px in x0..=x1 {
                let pf_x = px as f32 + 0.5;
                let a0 = edge(q1.0, q1.1, q2.0, q2.1, pf_x, pf_y) * inv_a;
                let a1 = edge(q2.0, q2.1, q0.0, q0.1, pf_x, pf_y) * inv_a;
                let a2 = 1.0 - a0 - a1;
                if a0 < 0.0 || a1 < 0.0 || a2 < 0.0 { continue; }
                let z = 1.0 / (a0 * iz0 + a1 * iz1 + a2 * iz2);
                let idx_p = py * w + px;
                if z >= zbuf[idx_p] { continue; }
                zbuf[idx_p] = z;

                let (b0, b1, b2) = (a0 * iz0 * z, a1 * iz1 * z, a2 * iz2 * z);
                let u = b0 * u0 + b1 * u1 + b2 * u2;
                let v = b0 * v0 + b1 * v1 + b2 * v2;

                let wp = Vec3::new(b0 * p0.x + b1 * p1.x + b2 * p2.x, b0 * p0.y + b1 * p1.y + b2 * p2.y, b0 * p0.z + b1 * p1.z + b2 * p2.z);
                let n_geom = Vec3::new(b0 * n0.x + b1 * n1.x + b2 * n2.x, b0 * n0.y + b1 * n1.y + b2 * n2.y, b0 * n0.z + b1 * n1.z + b2 * n2.z).normalize();
                let t_raw = Vec3::new(b0 * t0.x + b1 * t1.x + b2 * t2.x, b0 * t0.y + b1 * t1.y + b2 * t2.y, b0 * t0.z + b1 * t1.z + b2 * t2.z);
                let t_ortho = t_raw.sub(n_geom.mul(n_geom.dot(t_raw))).normalize();
                let b_vec = n_geom.cross(t_ortho).normalize();

                let ns = normal_tex.sample_bilinear(u, v);
                let nt = Vec3::new((ns[0] * 2.0 - 1.0) * 0.28, -(ns[1] * 2.0 - 1.0) * 0.28, (ns[2] * 2.0 - 1.0).max(0.45)).normalize();
                let n = t_ortho.mul(nt.x).add(b_vec.mul(nt.y)).add(n_geom.mul(nt.z)).normalize();

                let ac = albedo_tex.sample_bilinear(u, v);
                let alb = [srgb_to_lin(ac[0]), srgb_to_lin(ac[1]), srgb_to_lin(ac[2])];
                let sp = spec_tex.sample_bilinear(u, v)[0];
                let rough = (0.64 - sp * 0.42).clamp(0.10, 0.70);

                let vdir = cam.eye.sub(wp).normalize();
                let ndl_k = n.dot(l_key);
                let ndl_geom = n_geom.dot(l_key);
                let diff_k = ndl_k.max(0.0);
                let wrap_r = ((ndl_geom + 0.50) / 1.50).max(0.0);
                let wrap_g = ((ndl_geom + 0.24) / 1.24).max(0.0);
                let wrap_b = ((ndl_geom + 0.10) / 1.10).max(0.0);
                let sss_r = diff_k * 0.60 + wrap_r * 0.46;
                let sss_g = diff_k * 0.68 + wrap_g * 0.34;
                let sss_b = diff_k * 0.76 + wrap_b * 0.24;

                let diff_f = n.dot(l_fill).max(0.0);
                let ndv = n.dot(vdir).max(0.0);
                let fresnel = 0.03 + 0.97 * (1.0 - ndv).powf(5.0);
                let rim = (1.0 - ndv).powf(3.2) * (n_geom.dot(l_rim) * 0.5 + 0.5).max(0.0);

                let hk = l_key.add(vdir).normalize();
                let ndh = n.dot(hk).max(0.0);
                let spec_broad = ndh.powf(18.0 + (1.0 - rough) * 32.0) * (0.12 + sp * 0.24);
                let spec_tight = ndh.powf(95.0 + (1.0 - rough) * 140.0) * (0.16 + sp * 0.58) * fresnel * 3.0;
                let spec = spec_broad + spec_tight;

                let amb = [0.07, 0.075, 0.095];
                let r_l = amb[0] + key_col[0] * sss_r + fill_col[0] * diff_f;
                let g_l = amb[1] + key_col[1] * sss_g + fill_col[1] * diff_f;
                let b_l = amb[2] + key_col[2] * sss_b + fill_col[2] * diff_f;
                color_buf[idx_p] = [
                    alb[0] * r_l + key_col[0] * spec * 0.62 + rim_col[0] * rim * 0.34,
                    alb[1] * g_l + key_col[1] * spec * 0.60 + rim_col[1] * rim * 0.34,
                    alb[2] * b_l + key_col[2] * spec * 0.56 + rim_col[2] * rim * 0.34,
                ];
            }
        }
    }

    // Pass 2: Composite garments (`Garment_Top`, `Garment_Skirt`) & hair (`Hair_Strands`) in same z-buffer!
    // Hair renders with soft feathered strand-alpha blending so hairline edges look silky & wispy!
    for sm in &asm.submeshes {
        if sm.name.contains("Body") { continue; }
        let mat = &sm.material;
        let is_hair = sm.name.to_ascii_lowercase().contains("hair");
        let base_lin = [srgb_to_lin(mat.base_color[0]), srgb_to_lin(mat.base_color[1]), srgb_to_lin(mat.base_color[2])];
        let hc_y = asm.head_center.y;
        let hr_y = asm.head_radii.y;
        for tri in sm.indices.chunks_exact(3) {
            let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
            let p0 = Vec3::new(sm.positions[i0 * 3], sm.positions[i0 * 3 + 1], sm.positions[i0 * 3 + 2]);
            let p1 = Vec3::new(sm.positions[i1 * 3], sm.positions[i1 * 3 + 1], sm.positions[i1 * 3 + 2]);
            let p2 = Vec3::new(sm.positions[i2 * 3], sm.positions[i2 * 3 + 1], sm.positions[i2 * 3 + 2]);
            let (Some(q0), Some(q1), Some(q2)) = (proj(p0), proj(p1), proj(p2)) else { continue; };
            let area = edge(q0.0, q0.1, q1.0, q1.1, q2.0, q2.1);
            if area.abs() < 1e-4 { continue; }
            let inv_a = 1.0 / area;
            let x0 = q0.0.min(q1.0).min(q2.0).floor().max(0.0) as usize;
            let x1 = q0.0.max(q1.0).max(q2.0).ceil().min((w - 1) as f32) as usize;
            let y0 = q0.1.min(q1.1).min(q2.1).floor().max(0.0) as usize;
            let y1 = q0.1.max(q1.1).max(q2.1).ceil().min((h - 1) as f32) as usize;
            if x0 > x1 || y0 > y1 { continue; }
            let n0 = Vec3::new(sm.normals[i0 * 3], sm.normals[i0 * 3 + 1], sm.normals[i0 * 3 + 2]);
            let n1 = Vec3::new(sm.normals[i1 * 3], sm.normals[i1 * 3 + 1], sm.normals[i1 * 3 + 2]);
            let n2 = Vec3::new(sm.normals[i2 * 3], sm.normals[i2 * 3 + 1], sm.normals[i2 * 3 + 2]);
            let (iz0, iz1, iz2) = (1.0 / q0.2, 1.0 / q1.2, 1.0 / q2.2);
            for py in y0..=y1 {
                let pf_y = py as f32 + 0.5;
                for px in x0..=x1 {
                    let pf_x = px as f32 + 0.5;
                    let a0 = edge(q1.0, q1.1, q2.0, q2.1, pf_x, pf_y) * inv_a;
                    let a1 = edge(q2.0, q2.1, q0.0, q0.1, pf_x, pf_y) * inv_a;
                    let a2 = 1.0 - a0 - a1;
                    if a0 < 0.0 || a1 < 0.0 || a2 < 0.0 { continue; }
                    let z = 1.0 / (a0 * iz0 + a1 * iz1 + a2 * iz2);
                    let idx_p = py * w + px;
                    if z >= zbuf[idx_p] { continue; }
                    let (b0, b1, b2) = (a0 * iz0 * z, a1 * iz1 * z, a2 * iz2 * z);
                    let wp = Vec3::new(b0 * p0.x + b1 * p1.x + b2 * p2.x, b0 * p0.y + b1 * p1.y + b2 * p2.y, b0 * p0.z + b1 * p1.z + b2 * p2.z);

                    // Clean smooth hairline fade (zero zebra stripes!)
                    let hair_alpha = if is_hair && wp.z > asm.head_center.z + 0.052 && wp.y > hc_y + hr_y * 0.35 {
                        let t = ((wp.y - (hc_y + hr_y * 0.42)) / (hr_y * 0.22)).clamp(0.0, 1.0);
                        t * t * (3.0 - 2.0 * t)
                    } else {
                        1.0
                    };
                    if hair_alpha < 0.04 { continue; }
                    if hair_alpha > 0.65 { zbuf[idx_p] = z; }

                    let mut n = Vec3::new(b0 * n0.x + b1 * n1.x + b2 * n2.x, b0 * n0.y + b1 * n1.y + b2 * n2.y, b0 * n0.z + b1 * n1.z + b2 * n2.z).normalize();
                    let vdir = cam.eye.sub(wp).normalize();
                    if n.dot(vdir) < 0.0 { n = n.mul(-1.0); }
                    let diff_k = n.dot(l_key).max(0.0);
                    let diff_f = n.dot(l_fill).max(0.0);
                    let ndv = n.dot(vdir).max(0.0);
                    let rim = (1.0 - ndv).powf(3.0) * (n.dot(l_rim) * 0.5 + 0.5).max(0.0);
                    let hk = l_key.add(vdir).normalize();
                    let ndh = n.dot(hk).max(0.0);
                    let spec = ndh.powf(if is_hair { 48.0 } else { 14.0 }) * (if is_hair { 0.34 } else { 0.04 });
                    let sheen = (1.0 - ndv).powf(2.4) * mat.sheen * 0.24;
                    let fiber = if is_hair {
                        0.93 + 0.07 * (wp.x * 1800.0 + wp.z * 900.0 + (wp.y * 24.0).sin() * 1.6).sin()
                    } else {
                        1.0 + ((wp.x * 460.0).sin() * (wp.y * 460.0).cos()) * 0.03
                    };
                    let alb = [
                        (base_lin[0] * fiber).max(0.0),
                        (base_lin[1] * fiber).max(0.0),
                        (base_lin[2] * fiber).max(0.0),
                    ];
                    let r_l = 0.08 + key_col[0] * diff_k + fill_col[0] * diff_f;
                    let g_l = 0.085 + key_col[1] * diff_k + fill_col[1] * diff_f;
                    let b_l = 0.10 + key_col[2] * diff_k + fill_col[2] * diff_f;
                    let cr = alb[0] * r_l + (if is_hair { alb[0] * 1.9 + 0.14 } else { 0.9 }) * spec + sheen * (0.35 + alb[0] * 0.65) + rim_col[0] * rim * 0.30;
                    let cg = alb[1] * g_l + (if is_hair { alb[1] * 1.7 + 0.12 } else { 0.9 }) * spec + sheen * (0.35 + alb[1] * 0.65) + rim_col[1] * rim * 0.30;
                    let cb = alb[2] * b_l + (if is_hair { alb[2] * 1.5 + 0.10 } else { 0.9 }) * spec + sheen * (0.35 + alb[2] * 0.65) + rim_col[2] * rim * 0.30;
                    if hair_alpha < 0.99 {
                        let dst = color_buf[idx_p];
                        color_buf[idx_p] = [
                            dst[0] * (1.0 - hair_alpha) + cr * hair_alpha,
                            dst[1] * (1.0 - hair_alpha) + cg * hair_alpha,
                            dst[2] * (1.0 - hair_alpha) + cb * hair_alpha,
                        ];
                    } else {
                        color_buf[idx_p] = [cr, cg, cb];
                    }
                }
            }
        }
    }

    let mut rgb = vec![0u8; out_w * out_h * 3];
    for y in 0..out_h {
        for x in 0..out_w {
            let mut sum = [0.0f32; 3];
            for dy in 0..ss {
                for dx in 0..ss {
                    let c = color_buf[(y * ss + dy) * w + (x * ss + dx)];
                    sum[0] += c[0]; sum[1] += c[1]; sum[2] += c[2];
                }
            }
            let o = (y * out_w + x) * 3;
            rgb[o] = lin_to_srgb_u8(sum[0] * 0.25);
            rgb[o + 1] = lin_to_srgb_u8(sum[1] * 0.25);
            rgb[o + 2] = lin_to_srgb_u8(sum[2] * 0.25);
        }
    }
    write_png(out_path, out_w, out_h, &rgb)
}
