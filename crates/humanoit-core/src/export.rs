//! Exporters: Binary glTF 2.0 (`.glb`), Wavefront `.obj`, and zero-JSON binary viewport stream (`.hbin`).

use std::fs;
use std::io;
use std::path::Path;

use crate::humanoid::CharacterAssembly;

fn pad4(v: &mut Vec<u8>, fill: u8) {
    while v.len() % 4 != 0 {
        v.push(fill);
    }
}

fn json_escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            _ => o.push(c),
        }
    }
    o
}

/// Export multi-material PBR binary glTF 2.0 (`.glb`) for Blender Cycles, Three.js, Unity & Godot.
pub fn export_glb(char_asm: &CharacterAssembly, path: &Path) -> io::Result<usize> {
    let mut bin = Vec::<u8>::with_capacity(256 * 1024);
    let mut buffer_views = Vec::<String>::new();
    let mut accessors = Vec::<String>::new();
    let mut materials = Vec::<String>::new();
    let mut meshes = Vec::<String>::new();
    let mut nodes = Vec::<String>::new();
    let mut scene_nodes = Vec::<String>::new();

    for (mi, sm) in char_asm.submeshes.iter().enumerate() {
        if sm.indices.is_empty() || sm.positions.is_empty() {
            continue;
        }
        // Compute bbox for glTF validator compliance
        let mut mn = [f32::INFINITY; 3];
        let mut mx = [f32::NEG_INFINITY; 3];
        for v in sm.positions.chunks_exact(3) {
            for k in 0..3 {
                if v[k] < mn[k] { mn[k] = v[k]; }
                if v[k] > mx[k] { mx[k] = v[k]; }
            }
        }

        // Positions
        let pos_off = bin.len();
        for &f in &sm.positions {
            bin.extend_from_slice(&f.to_le_bytes());
        }
        let pos_len = bin.len() - pos_off;
        let pos_bv = buffer_views.len();
        buffer_views.push(format!("{{\"buffer\":0,\"byteOffset\":{},\"byteLength\":{},\"target\":34962}}", pos_off, pos_len));
        let pos_acc = accessors.len();
        accessors.push(format!(
            "{{\"bufferView\":{},\"componentType\":5126,\"count\":{},\"type\":\"VEC3\",\"min\":[{:.5},{:.5},{:.5}],\"max\":[{:.5},{:.5},{:.5}]}}",
            pos_bv, sm.vertex_count(), mn[0], mn[1], mn[2], mx[0], mx[1], mx[2]
        ));

        // Normals
        let nrm_off = bin.len();
        for &f in &sm.normals {
            bin.extend_from_slice(&f.to_le_bytes());
        }
        let nrm_len = bin.len() - nrm_off;
        let nrm_bv = buffer_views.len();
        buffer_views.push(format!("{{\"buffer\":0,\"byteOffset\":{},\"byteLength\":{},\"target\":34962}}", nrm_off, nrm_len));
        let nrm_acc = accessors.len();
        accessors.push(format!(
            "{{\"bufferView\":{},\"componentType\":5126,\"count\":{},\"type\":\"VEC3\"}}",
            nrm_bv, sm.vertex_count()
        ));

        // Indices (u32)
        let idx_off = bin.len();
        for &i in &sm.indices {
            bin.extend_from_slice(&i.to_le_bytes());
        }
        let idx_len = bin.len() - idx_off;
        let idx_bv = buffer_views.len();
        buffer_views.push(format!("{{\"buffer\":0,\"byteOffset\":{},\"byteLength\":{},\"target\":34963}}", idx_off, idx_len));
        let idx_acc = accessors.len();
        accessors.push(format!(
            "{{\"bufferView\":{},\"componentType\":5125,\"count\":{},\"type\":\"SCALAR\"}}",
            idx_bv, sm.indices.len()
        ));

        // Optional per-vertex anatomical colors (COLOR_0)
        let col_acc = if sm.colors.len() == sm.positions.len() {
            let c_off = bin.len();
            for &f in &sm.colors {
                bin.extend_from_slice(&f.to_le_bytes());
            }
            let c_len = bin.len() - c_off;
            let c_bv = buffer_views.len();
            buffer_views.push(format!("{{\"buffer\":0,\"byteOffset\":{},\"byteLength\":{},\"target\":34962}}", c_off, c_len));
            let acc = accessors.len();
            accessors.push(format!(
                "{{\"bufferView\":{},\"componentType\":5126,\"count\":{},\"type\":\"VEC3\"}}",
                c_bv, sm.vertex_count()
            ));
            Some(acc)
        } else {
            None
        };

        let mat = &sm.material;
        let mat_idx = materials.len();
        materials.push(format!(
            "{{\"name\":\"{}\",\"doubleSided\":{},\"pbrMetallicRoughness\":{{\"baseColorFactor\":[{:.4},{:.4},{:.4},1.0],\"metallicFactor\":{:.3},\"roughnessFactor\":{:.3}}}}}",
            json_escape(&mat.name),
            if mat.double_sided { "true" } else { "false" },
            mat.base_color[0], mat.base_color[1], mat.base_color[2],
            mat.metallic, mat.roughness
        ));

        let attrs = if let Some(ca) = col_acc {
            format!("{{\"POSITION\":{},\"NORMAL\":{},\"COLOR_0\":{}}}", pos_acc, nrm_acc, ca)
        } else {
            format!("{{\"POSITION\":{},\"NORMAL\":{}}}", pos_acc, nrm_acc)
        };
        meshes.push(format!(
            "{{\"name\":\"{}\",\"primitives\":[{{\"attributes\":{},\"indices\":{},\"material\":{}}}]}}",
            json_escape(&sm.name), attrs, idx_acc, mat_idx
        ));
        nodes.push(format!("{{\"name\":\"{}\",\"mesh\":{}}}", json_escape(&sm.name), mi));
        scene_nodes.push(format!("{}", mi));
    }

    pad4(&mut bin, 0);
    let json = format!(
        "{{\"asset\":{{\"version\":\"2.0\",\"generator\":\"humanoit-rs 0.1.0\"}},\"scene\":0,\"scenes\":[{{\"nodes\":[{}]}}],\"nodes\":[{}],\"meshes\":[{}],\"materials\":[{}],\"accessors\":[{}],\"bufferViews\":[{}],\"buffers\":[{{\"byteLength\":{}}}]}}",
        scene_nodes.join(","), nodes.join(","), meshes.join(","),
        materials.join(","), accessors.join(","), buffer_views.join(","), bin.len()
    );
    let mut json_bytes = json.into_bytes();
    pad4(&mut json_bytes, b' ');

    let total_len = 12 + 8 + json_bytes.len() + 8 + bin.len();
    let mut out = Vec::with_capacity(total_len);
    out.extend_from_slice(&0x46546C67u32.to_le_bytes()); // "glTF"
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total_len as u32).to_le_bytes());
    out.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x4E4F534Au32.to_le_bytes()); // "JSON"
    out.extend_from_slice(&json_bytes);
    out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x004E4942u32.to_le_bytes()); // "BIN\0"
    out.extend_from_slice(&bin);

    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    fs::write(path, &out)?;
    Ok(out.len())
}

/// Export multi-group Wavefront `.obj`.
pub fn export_obj(char_asm: &CharacterAssembly, path: &Path) -> io::Result<usize> {
    let mut s = String::with_capacity(128 * 1024);
    s.push_str("# Exported by humanoit-rs 0.1.0\n");
    let mut v_base = 1usize;
    for sm in &char_asm.submeshes {
        s.push_str(&format!("o {}\n", sm.name));
        for v in sm.positions.chunks_exact(3) {
            s.push_str(&format!("v {:.5} {:.5} {:.5}\n", v[0], v[1], v[2]));
        }
        for n in sm.normals.chunks_exact(3) {
            s.push_str(&format!("vn {:.4} {:.4} {:.4}\n", n[0], n[1], n[2]));
        }
        for f in sm.indices.chunks_exact(3) {
            let (a, b, c) = (f[0] as usize + v_base, f[1] as usize + v_base, f[2] as usize + v_base);
            s.push_str(&format!("f {}//{} {}//{} {}//{}\n", a, a, b, b, c, c));
        }
        v_base += sm.vertex_count();
    }
    let bytes = s.into_bytes();
    fs::write(path, &bytes)?;
    Ok(bytes.len())
}

/// Serialize compact zero-JSON binary mesh stream (`HBIN`) for the real-time WebGL2 viewport.
/// Format:
/// - `b"HBIN"` (4)
/// - `u32` submesh_count
/// - For each submesh:
///   - `u32` name_len, name bytes (padded to 4)
///   - `[f32; 3]` base_color, `f32` metallic, `f32` roughness, `f32` subsurface, `f32` sheen
///   - `u32` num_verts, `u32` num_indices
///   - `positions` (`num_verts * 3` f32)
///   - `normals` (`num_verts * 3` f32)
///   - `indices` (`num_indices` u32)
pub fn encode_viewport_binary(char_asm: &CharacterAssembly) -> Vec<u8> {
    let mut out = Vec::with_capacity(256 * 1024);
    out.extend_from_slice(b"HBIN");
    out.extend_from_slice(&(char_asm.submeshes.len() as u32).to_le_bytes());
    for sm in &char_asm.submeshes {
        let nb = sm.name.as_bytes();
        out.extend_from_slice(&(nb.len() as u32).to_le_bytes());
        out.extend_from_slice(nb);
        pad4(&mut out, 0);
        let m = &sm.material;
        for &c in &m.base_color { out.extend_from_slice(&c.to_le_bytes()); }
        out.extend_from_slice(&m.metallic.to_le_bytes());
        out.extend_from_slice(&m.roughness.to_le_bytes());
        out.extend_from_slice(&m.subsurface.to_le_bytes());
        out.extend_from_slice(&m.sheen.to_le_bytes());
        out.extend_from_slice(&(sm.vertex_count() as u32).to_le_bytes());
        out.extend_from_slice(&(sm.indices.len() as u32).to_le_bytes());
        for &f in &sm.positions { out.extend_from_slice(&f.to_le_bytes()); }
        for &f in &sm.normals { out.extend_from_slice(&f.to_le_bytes()); }
        for &i in &sm.indices { out.extend_from_slice(&i.to_le_bytes()); }
    }
    out
}
