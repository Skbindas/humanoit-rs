pub mod math;
pub mod mhr;
pub mod humanoid;
pub mod export;
pub mod render;

pub use export::{encode_viewport_binary, export_glb, export_obj};
pub use humanoid::{build_character, build_character_from_mhr, CapsuleCollider, CharacterAssembly, CharacterParams, Joint, PbrMaterial, SubMesh};
pub use math::{apply_morph_target_f32, compute_smooth_normals, f16_to_f32, f32_to_f16, simd_backend, Mat4, Vec3};
pub use mhr::MhrPack;
pub use render::{render_mhr_pbr_png, render_scanned_head_png, render_studio_png, StudioCamera};

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;

    #[test]
    fn f16_roundtrip_and_neon_morph() {
        for v in [-0.5f32, -0.0125, 0.0, 0.005, 0.25, 1.75] {
            let h = f32_to_f16(v);
            let r = f16_to_f32(h);
            assert!((v - r).abs() < 0.002, "v={} r={}", v, r);
        }
        let mut dst = vec![1.0f32, 2.0, 3.0, 4.0, 5.0, 6.0];
        let delta = vec![0.5f32, -1.0, 2.0, 0.0, 1.0, -0.5];
        apply_morph_target_f32(&mut dst, &delta, 2.0);
        assert!((dst[0] - 2.0).abs() < 1e-5);
        assert!((dst[1] - 0.0).abs() < 1e-5);
        assert!((dst[4] - 7.0).abs() < 1e-5);
    }

    #[test]
    fn builds_all_presets_and_exports_glb() {
        for preset in ["default", "petite", "anime", "athletic"] {
            let p = CharacterParams::from_preset(preset);
            let c = build_character(&p);
            assert!(c.total_verts() > 1500, "preset {} verts={}", preset, c.total_verts());
            assert!(c.total_tris() > 2500, "preset {} tris={}", preset, c.total_tris());
            let glb = env::temp_dir().join(format!("humanoit_test_{}.glb", preset));
            let n = export_glb(&c, &glb).unwrap();
            assert!(n > 10_000);
            let _ = std::fs::remove_file(&glb);
        }
    }

    #[test]
    fn mhr_pack_roundtrip() {
        let pack = MhrPack {
            lod: 3,
            num_verts: 2,
            num_id_params: 1,
            num_expr_params: 1,
            num_joints: 127,
            base_positions: vec![0.0, 1.0, 0.0, 0.5, 1.0, 0.0],
            indices: vec![0, 1, 0],
            id_deltas: vec![vec![0.1, 0.0, 0.0, -0.1, 0.0, 0.0]],
            expr_deltas: vec![vec![0.0, 0.05, 0.0, 0.0, 0.05, 0.0]],
        };
        let path = env::temp_dir().join("humanoit_mhr_test.hmhr");
        pack.save(&path).unwrap();
        let loaded = MhrPack::load(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(loaded.num_joints, 127);
        let res = loaded.evaluate(&[1.0], &[0.5]);
        assert!((res[0] - 0.1).abs() < 0.002);
        assert!((res[1] - 1.025).abs() < 0.002);
    }
}
