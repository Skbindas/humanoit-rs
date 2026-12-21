//! Core 3D math, IEEE-754 half-precision (f16) decoding, and ARM NEON batch morphing.

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    pub const ZERO: Self = Self { x: 0.0, y: 0.0, z: 0.0 };
    pub const X: Self = Self { x: 1.0, y: 0.0, z: 0.0 };
    pub const Y: Self = Self { x: 0.0, y: 1.0, z: 0.0 };
    pub const Z: Self = Self { x: 0.0, y: 0.0, z: 1.0 };

    #[inline]
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }
    #[inline]
    pub fn add(self, o: Self) -> Self {
        Self::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }
    #[inline]
    pub fn sub(self, o: Self) -> Self {
        Self::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }
    #[inline]
    pub fn mul(self, s: f32) -> Self {
        Self::new(self.x * s, self.y * s, self.z * s)
    }
    #[inline]
    pub fn dot(self, o: Self) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }
    #[inline]
    pub fn cross(self, o: Self) -> Self {
        Self::new(
            self.y * o.z - self.z * o.y,
            self.z * o.x - self.x * o.z,
            self.x * o.y - self.y * o.x,
        )
    }
    #[inline]
    pub fn len_sq(self) -> f32 {
        self.dot(self)
    }
    #[inline]
    pub fn len(self) -> f32 {
        self.len_sq().sqrt()
    }
    #[inline]
    pub fn normalize(self) -> Self {
        let l = self.len();
        if l > 1e-8 { self.mul(1.0 / l) } else { Self::Y }
    }
    #[inline]
    pub fn lerp(self, o: Self, t: f32) -> Self {
        self.add(o.sub(self).mul(t))
    }
    #[inline]
    pub fn to_arr(self) -> [f32; 3] {
        [self.x, self.y, self.z]
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Mat4 {
    /// Column-major 4x4 matrix (glTF / OpenGL / WebGL convention).
    pub m: [f32; 16],
}

impl Mat4 {
    pub const IDENTITY: Self = Self {
        m: [
            1.0, 0.0, 0.0, 0.0,
            0.0, 1.0, 0.0, 0.0,
            0.0, 0.0, 1.0, 0.0,
            0.0, 0.0, 0.0, 1.0,
        ],
    };

    pub fn from_translation(t: Vec3) -> Self {
        let mut r = Self::IDENTITY;
        r.m[12] = t.x;
        r.m[13] = t.y;
        r.m[14] = t.z;
        r
    }

    pub fn from_euler_xyz(rx: f32, ry: f32, rz: f32) -> Self {
        let (sx, cx) = rx.sin_cos();
        let (sy, cy) = ry.sin_cos();
        let (sz, cz) = rz.sin_cos();
        Self {
            m: [
                cy * cz, cy * sz, -sy, 0.0,
                sx * sy * cz - cx * sz, sx * sy * sz + cx * cz, sx * cy, 0.0,
                cx * sy * cz + sx * sz, cx * sy * sz - sx * cz, cx * cy, 0.0,
                0.0, 0.0, 0.0, 1.0,
            ],
        }
    }

    pub fn mul(self, b: Self) -> Self {
        let mut out = [0.0f32; 16];
        for col in 0..4 {
            for row in 0..4 {
                let mut sum = 0.0;
                for k in 0..4 {
                    sum += self.m[k * 4 + row] * b.m[col * 4 + k];
                }
                out[col * 4 + row] = sum;
            }
        }
        Self { m: out }
    }

    #[inline]
    pub fn transform_point(self, p: Vec3) -> Vec3 {
        Vec3::new(
            self.m[0] * p.x + self.m[4] * p.y + self.m[8] * p.z + self.m[12],
            self.m[1] * p.x + self.m[5] * p.y + self.m[9] * p.z + self.m[13],
            self.m[2] * p.x + self.m[6] * p.y + self.m[10] * p.z + self.m[14],
        )
    }

    pub fn translation(self) -> Vec3 {
        Vec3::new(self.m[12], self.m[13], self.m[14])
    }
}

/// Convert IEEE-754 binary16 (half float) to f32 without external crates.
#[inline]
pub fn f16_to_f32(h: u16) -> f32 {
    let sign = ((h >> 15) as u32) << 31;
    let exp = ((h >> 10) & 0x1F) as u32;
    let mant = (h & 0x03FF) as u32;
    if exp == 0 {
        if mant == 0 {
            f32::from_bits(sign)
        } else {
            let mut m = mant;
            let mut e = -14i32;
            while (m & 0x0400) == 0 {
                m <<= 1;
                e -= 1;
            }
            m &= 0x03FF;
            let bits = sign | (((e + 127) as u32) << 23) | (m << 13);
            f32::from_bits(bits)
        }
    } else if exp == 31 {
        f32::from_bits(sign | 0x7F80_0000 | (mant << 13))
    } else {
        let bits = sign | ((exp + 112) << 23) | (mant << 13);
        f32::from_bits(bits)
    }
}

/// Encode f32 to IEEE-754 binary16 (round-toward-zero / fast pack).
#[inline]
pub fn f32_to_f16(v: f32) -> u16 {
    let bits = v.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exp = ((bits >> 23) & 0xFF) as i32 - 127 + 15;
    let mant = bits & 0x007F_FFFF;
    if exp <= 0 {
        sign
    } else if exp >= 31 {
        sign | 0x7C00
    } else {
        sign | ((exp as u16) << 10) | ((mant >> 13) as u16)
    }
}

/// Runtime SIMD backend identifier.
pub fn simd_backend() -> &'static str {
    #[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
    {
        return "ARM NEON (aarch64)";
    }
    #[cfg(not(all(target_arch = "aarch64", target_feature = "neon")))]
    {
        "Scalar portable"
    }
}

/// Apply `dst[i] += weight * delta[i]` using 4-wide ARM NEON FMA on aarch64.
#[inline]
pub fn apply_morph_target_f32(dst: &mut [f32], delta: &[f32], weight: f32) {
    if weight.abs() < 1e-6 {
        return;
    }
    let n = dst.len().min(delta.len());
    #[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
    unsafe {
        use std::arch::aarch64::{vdupq_n_f32, vld1q_f32, vmlaq_f32, vst1q_f32};
        let w = vdupq_n_f32(weight);
        let mut i = 0usize;
        while i + 4 <= n {
            let d = vld1q_f32(dst.as_ptr().add(i));
            let dl = vld1q_f32(delta.as_ptr().add(i));
            let out = vmlaq_f32(d, dl, w);
            vst1q_f32(dst.as_mut_ptr().add(i), out);
            i += 4;
        }
        while i < n {
            dst[i] += weight * delta[i];
            i += 1;
        }
        return;
    }
    #[cfg(not(all(target_arch = "aarch64", target_feature = "neon")))]
    {
        for i in 0..n {
            dst[i] += weight * delta[i];
        }
    }
}

/// Compute area-weighted smooth vertex normals for an indexed triangle mesh.
pub fn compute_smooth_normals(positions: &[f32], indices: &[u32]) -> Vec<f32> {
    let nverts = positions.len() / 3;
    let mut normals = vec![0.0f32; nverts * 3];
    for tri in indices.chunks_exact(3) {
        let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if i0 >= nverts || i1 >= nverts || i2 >= nverts {
            continue;
        }
        let p0 = Vec3::new(positions[i0 * 3], positions[i0 * 3 + 1], positions[i0 * 3 + 2]);
        let p1 = Vec3::new(positions[i1 * 3], positions[i1 * 3 + 1], positions[i1 * 3 + 2]);
        let p2 = Vec3::new(positions[i2 * 3], positions[i2 * 3 + 1], positions[i2 * 3 + 2]);
        let fnrm = p1.sub(p0).cross(p2.sub(p0));
        for idx in [i0, i1, i2] {
            normals[idx * 3] += fnrm.x;
            normals[idx * 3 + 1] += fnrm.y;
            normals[idx * 3 + 2] += fnrm.z;
        }
    }
    for i in 0..nverts {
        let v = Vec3::new(normals[i * 3], normals[i * 3 + 1], normals[i * 3 + 2]).normalize();
        normals[i * 3] = v.x;
        normals[i * 3 + 1] = v.y;
        normals[i * 3 + 2] = v.z;
    }
    normals
}

#[inline]
pub fn clampf(v: f32, lo: f32, hi: f32) -> f32 {
    if v < lo { lo } else if v > hi { hi } else { v }
}

#[inline]
pub fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = clampf((x - edge0) / (edge1 - edge0).max(1e-6), 0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
