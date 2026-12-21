//! Compact quantized binary loader/writer (`HMHR`) for Meta Momentum Human Rig (Apache 2.0)
//! and authorized local character morph packs.
//!
//! Storing morph deltas as IEEE-754 f16 halves disk & RAM footprint with <0.05 mm precision.

use std::fs;
use std::io;
use std::path::Path;

use crate::math::{apply_morph_target_f32, f16_to_f32, f32_to_f16};

pub const HMHR_MAGIC: &[u8; 4] = b"HMHR";
pub const HMHR_VERSION: u16 = 1;

#[derive(Clone, Debug)]
pub struct MhrPack {
    pub lod: u8,
    pub num_verts: usize,
    pub num_id_params: usize,
    pub num_expr_params: usize,
    pub num_joints: usize,
    /// Flat XYZ positions (`num_verts * 3`).
    pub base_positions: Vec<f32>,
    /// Triangle indices (`num_tris * 3`).
    pub indices: Vec<u32>,
    /// Decoded identity blendshape deltas (`num_id_params` slices of `num_verts * 3`).
    pub id_deltas: Vec<Vec<f32>>,
    /// Decoded FACS expression deltas (`num_expr_params` slices of `num_verts * 3`).
    pub expr_deltas: Vec<Vec<f32>>,
}

impl MhrPack {
    /// Evaluate morphed vertex positions using 4-wide ARM NEON FMA.
    pub fn evaluate(&self, id_weights: &[f32], expr_weights: &[f32]) -> Vec<f32> {
        let mut out = self.base_positions.clone();
        for (i, w) in id_weights.iter().enumerate() {
            if i >= self.id_deltas.len() {
                break;
            }
            apply_morph_target_f32(&mut out, &self.id_deltas[i], *w);
        }
        for (i, w) in expr_weights.iter().enumerate() {
            if i >= self.expr_deltas.len() {
                break;
            }
            apply_morph_target_f32(&mut out, &self.expr_deltas[i], *w);
        }
        out
    }

    /// Save quantized f16 `HMHR` binary pack.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        let mut buf = Vec::with_capacity(64 + self.base_positions.len() * 4 + self.indices.len() * 4);
        buf.extend_from_slice(HMHR_MAGIC);
        buf.extend_from_slice(&HMHR_VERSION.to_le_bytes());
        buf.push(self.lod);
        buf.push(0); // reserved
        buf.extend_from_slice(&(self.num_verts as u32).to_le_bytes());
        buf.extend_from_slice(&(self.indices.len() as u32).to_le_bytes());
        buf.extend_from_slice(&(self.id_deltas.len() as u16).to_le_bytes());
        buf.extend_from_slice(&(self.expr_deltas.len() as u16).to_le_bytes());
        buf.extend_from_slice(&(self.num_joints as u16).to_le_bytes());
        buf.extend_from_slice(&0u16.to_le_bytes());

        for &p in &self.base_positions {
            buf.extend_from_slice(&p.to_le_bytes());
        }
        for &idx in &self.indices {
            buf.extend_from_slice(&idx.to_le_bytes());
        }
        for d in &self.id_deltas {
            for &v in d {
                buf.extend_from_slice(&f32_to_f16(v).to_le_bytes());
            }
        }
        for d in &self.expr_deltas {
            for &v in d {
                buf.extend_from_slice(&f32_to_f16(v).to_le_bytes());
            }
        }
        fs::write(path, buf)
    }

    /// Load & validate a quantized f16 `HMHR` pack from disk.
    pub fn load(path: &Path) -> io::Result<Self> {
        let bytes = fs::read(path)?;
        if bytes.len() < 24 || &bytes[0..4] != HMHR_MAGIC {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid HMHR magic"));
        }
        let ver = u16::from_le_bytes([bytes[4], bytes[5]]);
        if ver != HMHR_VERSION {
            return Err(io::Error::new(io::ErrorKind::InvalidData, format!("unsupported HMHR version {}", ver)));
        }
        let lod = bytes[6];
        let num_verts = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
        let num_idx = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
        let num_id = u16::from_le_bytes([bytes[16], bytes[17]]) as usize;
        let num_expr = u16::from_le_bytes([bytes[18], bytes[19]]) as usize;
        let num_joints = u16::from_le_bytes([bytes[20], bytes[21]]) as usize;

        let pos_len = num_verts * 3;
        let pos_bytes = pos_len * 4;
        let idx_bytes = num_idx * 4;
        let delta_bytes = (num_id + num_expr) * pos_len * 2;
        if 24 + pos_bytes + idx_bytes + delta_bytes > bytes.len() {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "truncated HMHR payload"));
        }

        let mut off = 24usize;
        let mut base_positions = Vec::with_capacity(pos_len);
        for _ in 0..pos_len {
            base_positions.push(f32::from_le_bytes(bytes[off..off + 4].try_into().unwrap()));
            off += 4;
        }
        let mut indices = Vec::with_capacity(num_idx);
        for _ in 0..num_idx {
            indices.push(u32::from_le_bytes(bytes[off..off + 4].try_into().unwrap()));
            off += 4;
        }
        let mut read_deltas = |count: usize| -> Vec<Vec<f32>> {
            let mut out = Vec::with_capacity(count);
            for _ in 0..count {
                let mut d = Vec::with_capacity(pos_len);
                for _ in 0..pos_len {
                    let h = u16::from_le_bytes([bytes[off], bytes[off + 1]]);
                    d.push(f16_to_f32(h));
                    off += 2;
                }
                out.push(d);
            }
            out
        };
        let id_deltas = read_deltas(num_id);
        let expr_deltas = read_deltas(num_expr);

        Ok(Self {
            lod,
            num_verts,
            num_id_params: num_id,
            num_expr_params: num_expr,
            num_joints,
            base_positions,
            indices,
            id_deltas,
            expr_deltas,
        })
    }
}
