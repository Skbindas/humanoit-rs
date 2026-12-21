//! Zero-dependency stdio JSON-RPC 2.0 MCP server for AI agents
//! (Antigravity, Claude Code, OpenAI Codex, Gemini CLI, Cursor).
//!
//! v0.2.0 adds full 9-stage Humanoid Wizard MCP tools with persistent
//! `allow_once` | `always_allow` | `always_allow_all` approval gates
//! and direct `kimodo-rs` animation baking!

pub mod wizard;

use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use humanoit_cloth::simulate_pleated_skirt;
use humanoit_core::{build_character, export_glb, simd_backend, CharacterParams};
use humanoit_hair::generate_hair_strands;
use wizard::{default_state_path, esc, WizardState};

fn json_str_arg<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let needle = format!("\"{}\":", key);
    let idx = line.find(&needle)?;
    let rest = line[idx + needle.len()..].trim_start();
    if let Some(s) = rest.strip_prefix('"') {
        let mut i = 0usize;
        let b = s.as_bytes();
        while i < b.len() {
            if b[i] == b'\\' { i += 2; continue; }
            if b[i] == b'"' { return Some(&s[..i]); }
            i += 1;
        }
        None
    } else {
        None
    }
}

fn json_num_arg(line: &str, key: &str) -> Option<f32> {
    let needle = format!("\"{}\":", key);
    let idx = line.find(&needle)?;
    let rest = line[idx + needle.len()..].trim_start();
    let end = rest.find(|c: char| c == ',' || c == '}' || c.is_whitespace()).unwrap_or(rest.len());
    rest[..end].parse::<f32>().ok()
}

fn json_bool_arg(line: &str, key: &str) -> Option<bool> {
    let needle = format!("\"{}\":", key);
    let idx = line.find(&needle)?;
    let rest = line[idx + needle.len()..].trim_start();
    if rest.starts_with("true") { Some(true) }
    else if rest.starts_with("false") { Some(false) }
    else { None }
}

/// Locate sibling `kimodo-rs` executable automatically (cross-platform!).
pub fn find_kimodo_bin() -> Option<PathBuf> {
    if let Ok(env_p) = std::env::var("KIMODO_RS_BIN") {
        let p = PathBuf::from(env_p);
        if p.exists() { return Some(p); }
    }
    let names = if cfg!(windows) { ["kimodo-rs.exe", "kimodo-rs"] } else { ["kimodo-rs", "kimodo-rs.exe"] };
    let bases = [
        PathBuf::from("../kimodo-rs/target/release"),
        PathBuf::from("../../kimodo-rs/target/release"),
        PathBuf::from("kimodo-rs/target/release"),
    ];
    for base in bases {
        for n in names {
            let p = base.join(n);
            if p.exists() { return Some(p); }
        }
    }
    for n in names {
        if Command::new(n).arg("--help").output().map(|o| o.status.success()).unwrap_or(false) {
            return Some(PathBuf::from(n));
        }
    }
    None
}

/// Invoke `kimodo-rs` to auto-rig & bake an animation clip onto a character `.glb`.
pub fn run_kimodo_bake(in_glb: &str, out_glb: &str, prompt: &str) -> Result<String, String> {
    let bin = find_kimodo_bin().ok_or_else(|| {
        "kimodo-rs binary not found (build https://github.com/Skbindas/kimodo-rs or set KIMODO_RS_BIN)".to_string()
    })?;
    let out = Command::new(&bin)
        .args(["bake", "--glb", in_glb, "--prompt", prompt, "--out", out_glb, "--frames", "120", "--fps", "30"])
        .output()
        .map_err(|e| format!("failed to launch kimodo-rs: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

pub fn run_mcp_stdio() -> io::Result<()> {
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    let state_path = default_state_path();

    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let id = json_num_arg(&line, "id")
            .map(|n| (n as i64).to_string())
            .or_else(|| json_str_arg(&line, "id").map(|s| format!("\"{}\"", s)))
            .unwrap_or_else(|| "null".into());

        let method = json_str_arg(&line, "method").unwrap_or("");
        let resp = match method {
            "initialize" => format!(
                "{{\"jsonrpc\":\"2.0\",\"id\":{},\"result\":{{\"protocolVersion\":\"2024-11-05\",\"capabilities\":{{\"tools\":{{}}}},\"serverInfo\":{{\"name\":\"humanoit-rs\",\"version\":\"0.2.0\"}}}}}}",
                id
            ),
            "ping" => format!("{{\"jsonrpc\":\"2.0\",\"id\":{},\"result\":{{}}}}", id),
            "notifications/initialized" => continue,
            "tools/list" => format!(
                "{{\"jsonrpc\":\"2.0\",\"id\":{},\"result\":{{\"tools\":[\
{{\"name\":\"char_spec\",\"description\":\"List humanoit-rs v0.2.0 presets, sliders, LODs, and capabilities\",\"inputSchema\":{{\"type\":\"object\",\"properties\":{{}}}}}},\
{{\"name\":\"char_build\",\"description\":\"Build character with body/FACS/hair/XPBD skirt and export PBR .glb\",\"inputSchema\":{{\"type\":\"object\",\"properties\":{{\"preset\":{{\"type\":\"string\"}},\"out\":{{\"type\":\"string\"}},\"height\":{{\"type\":\"number\"}},\"smile\":{{\"type\":\"number\"}},\"hair_length\":{{\"type\":\"number\"}},\"lod\":{{\"type\":\"number\"}}}},\"required\":[\"out\"]}}}},\
{{\"name\":\"char_bench\",\"description\":\"Run real timing benchmark on this CPU\",\"inputSchema\":{{\"type\":\"object\",\"properties\":{{}}}}}},\
{{\"name\":\"wizard_status\",\"description\":\"Read full 9-stage Character Wizard state, Always Allow / Allow One Time flags, optional API toggles, and feedback log\",\"inputSchema\":{{\"type\":\"object\",\"properties\":{{}}}}}},\
{{\"name\":\"wizard_approve\",\"description\":\"Approve a wizard stage with mode allow_once, always_allow, always_allow_all, revoke, revoke_all, or reset\",\"inputSchema\":{{\"type\":\"object\",\"properties\":{{\"stage\":{{\"type\":\"string\"}},\"mode\":{{\"type\":\"string\"}}}},\"required\":[\"mode\"]}}}},\
{{\"name\":\"wizard_feedback\",\"description\":\"Append a feedback chat note to any wizard stage node\",\"inputSchema\":{{\"type\":\"object\",\"properties\":{{\"stage\":{{\"type\":\"string\"}},\"message\":{{\"type\":\"string\"}}}},\"required\":[\"stage\",\"message\"]}}}},\
{{\"name\":\"wizard_set_toggles\",\"description\":\"Toggle optional APIs (nano_banana, tripo_paid, gnm_head) or global always_allow_all\",\"inputSchema\":{{\"type\":\"object\",\"properties\":{{\"nano_banana\":{{\"type\":\"boolean\"}},\"tripo_paid\":{{\"type\":\"boolean\"}},\"gnm_head\":{{\"type\":\"boolean\"}},\"always_allow_all\":{{\"type\":\"boolean\"}}}}}}}},\
{{\"name\":\"wizard_animate_kimodo\",\"description\":\"Auto-rig and bake animation motion onto a character .glb via kimodo-rs\",\"inputSchema\":{{\"type\":\"object\",\"properties\":{{\"in_glb\":{{\"type\":\"string\"}},\"out_glb\":{{\"type\":\"string\"}},\"prompt\":{{\"type\":\"string\"}}}},\"required\":[\"in_glb\",\"out_glb\"]}}}}\
]}}}}",
                id
            ),
            "tools/call" => {
                let tool = json_str_arg(&line, "name").unwrap_or("");
                let (is_err, text) = match tool {
                    "char_spec" => (
                        false,
                        format!(
                            "humanoit-rs 0.2.0 [{}]\npresets: default, petite, anime, athletic\nlods: 0..3\nwizard: 9 stages with Allow One Time / Always Allow / Always Allow All\nkimodo_rs_found: {}",
                            simd_backend(),
                            find_kimodo_bin().map(|p| p.display().to_string()).unwrap_or_else(|| "none".into())
                        ),
                    ),
                    "char_build" => {
                        let preset = json_str_arg(&line, "preset").unwrap_or("default");
                        let out = json_str_arg(&line, "out").unwrap_or("character.glb");
                        let mut p = CharacterParams::from_preset(preset);
                        if let Some(h) = json_num_arg(&line, "height") { p.height = h; }
                        if let Some(sm) = json_num_arg(&line, "smile") { p.smile = sm; }
                        if let Some(hl) = json_num_arg(&line, "hair_length") { p.hair_length = hl; }
                        if let Some(lod) = json_num_arg(&line, "lod") { p.lod = (lod as u8).min(3); }
                        let t0 = Instant::now();
                        let mut asm = build_character(&p);
                        let (hair, hst) = generate_hair_strands(&asm);
                        asm.submeshes.push(hair);
                        let cinfo = if p.skirt_enabled {
                            let (sk, st) = simulate_pleated_skirt(&asm);
                            asm.submeshes.push(sk);
                            format!("skirt={}v/{}s", st.particles, st.steps)
                        } else {
                            "skirt=off".into()
                        };
                        let bytes = export_glb(&asm, Path::new(out)).unwrap_or(0);
                        let mut ws = WizardState::load_or_default(&state_path);
                        ws.last_glb = out.to_string();
                        let _ = ws.save(&state_path);
                        (
                            false,
                            format!(
                                "Exported {} ({} bytes) in {:.2} ms | {} verts, {} tris | hair={} strands | {}",
                                out, bytes, t0.elapsed().as_secs_f64() * 1000.0,
                                asm.total_verts(), asm.total_tris(), hst.strands, cinfo
                            ),
                        )
                    }
                    "char_bench" => {
                        let p = CharacterParams::from_preset("anime");
                        let t0 = Instant::now();
                        let mut asm = build_character(&p);
                        let body_ms = t0.elapsed().as_secs_f64() * 1000.0;
                        let t1 = Instant::now();
                        let (hair, _) = generate_hair_strands(&asm);
                        let hair_ms = t1.elapsed().as_secs_f64() * 1000.0;
                        let t2 = Instant::now();
                        let (skirt, _) = simulate_pleated_skirt(&asm);
                        let cloth_ms = t2.elapsed().as_secs_f64() * 1000.0;
                        asm.submeshes.push(hair);
                        asm.submeshes.push(skirt);
                        (
                            false,
                            format!(
                                "humanoit-rs bench [{}]: body={:.2}ms hair={:.2}ms xpbd_cloth={:.2}ms total_verts={} total_tris={}",
                                simd_backend(), body_ms, hair_ms, cloth_ms, asm.total_verts(), asm.total_tris()
                            ),
                        )
                    }
                    "wizard_status" => {
                        let ws = WizardState::load_or_default(&state_path);
                        (false, ws.to_json())
                    }
                    "wizard_approve" => {
                        let stage = json_str_arg(&line, "stage").unwrap_or("ideation");
                        let mode = json_str_arg(&line, "mode").unwrap_or("allow_once");
                        let mut ws = WizardState::load_or_default(&state_path);
                        match ws.apply_approval(stage, mode) {
                            Ok(msg) => {
                                let _ = ws.save(&state_path);
                                (false, format!(r#"{{"ok":true,"message":"{}","always_allow_all":{},"state":{}}}"#, esc(&msg), ws.always_allow_all, ws.to_json()))
                            }
                            Err(e) => (true, e),
                        }
                    }
                    "wizard_feedback" => {
                        let stage = json_str_arg(&line, "stage").unwrap_or("ideation");
                        let msg = json_str_arg(&line, "message").unwrap_or("");
                        let mut ws = WizardState::load_or_default(&state_path);
                        match ws.add_feedback(stage, msg) {
                            Ok(()) => {
                                let _ = ws.save(&state_path);
                                (false, format!(r#"{{"ok":true,"stage":"{}"}}"#, esc(stage)))
                            }
                            Err(e) => (true, e),
                        }
                    }
                    "wizard_set_toggles" => {
                        let mut ws = WizardState::load_or_default(&state_path);
                        if let Some(b) = json_bool_arg(&line, "nano_banana") { ws.nano_banana = b; }
                        if let Some(b) = json_bool_arg(&line, "tripo_paid") { ws.tripo_paid = b; }
                        if let Some(b) = json_bool_arg(&line, "gnm_head") { ws.gnm_head = b; }
                        if let Some(b) = json_bool_arg(&line, "always_allow_all") {
                            let _ = ws.apply_approval("ideation", if b { "always_allow_all" } else { "revoke_all" });
                        }
                        let _ = ws.save(&state_path);
                        (false, ws.to_json())
                    }
                    "wizard_animate_kimodo" => {
                        let in_g = json_str_arg(&line, "in_glb").unwrap_or("out/mhr_indian_v3.glb");
                        let out_g = json_str_arg(&line, "out_glb").unwrap_or("out/animated.glb");
                        let prompt = json_str_arg(&line, "prompt")
                            .unwrap_or("A person walks forward cautiously, stops, and turns back scared.");
                        match run_kimodo_bake(in_g, out_g, prompt) {
                            Ok(info) => {
                                let mut ws = WizardState::load_or_default(&state_path);
                                ws.last_animated_glb = out_g.to_string();
                                let _ = ws.save(&state_path);
                                (false, format!(r#"{{"ok":true,"out":"{}","detail":"{}"}}"#, esc(out_g), esc(&info)))
                            }
                            Err(e) => (true, e),
                        }
                    }
                    _ => (true, format!("Unknown tool: {}", tool)),
                };
                format!(
                    "{{\"jsonrpc\":\"2.0\",\"id\":{},\"result\":{{\"content\":[{{\"type\":\"text\",\"text\":\"{}\"}}],\"isError\":{}}}}}",
                    id, esc(&text), is_err
                )
            }
            _ => format!(
                "{{\"jsonrpc\":\"2.0\",\"id\":{},\"error\":{{\"code\":-32601,\"message\":\"Method not found\"}}}}",
                id
            ),
        };
        writeln!(stdout, "{}", resp)?;
        stdout.flush()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::wizard::{StageStatus, WizardState};

    #[test]
    fn test_allow_once_advances_single_stage_and_keeps_popups() {
        let mut ws = WizardState::default();
        assert!(ws.should_prompt_user("ideation"));
        assert!(ws.should_prompt_user("preview_assets"));
        ws.apply_approval("ideation", "allow_once").unwrap();
        assert_eq!(ws.stages[0].status, StageStatus::ApprovedOnce);
        assert!(!ws.stages[0].always_allow);
        assert_eq!(ws.stages[1].status, StageStatus::NeedsReview);
        assert!(ws.should_prompt_user("preview_assets"));
    }

    #[test]
    fn test_always_allow_stage_cascades_and_suppresses_popup() {
        let mut ws = WizardState::default();
        ws.apply_approval("preview_assets", "always_allow").unwrap();
        assert!(!ws.should_prompt_user("preview_assets"));
        assert!(ws.should_prompt_user("body"));
        // Approving ideation should auto-cascade RIGHT PAST preview_assets into body!
        ws.apply_approval("ideation", "allow_once").unwrap();
        assert_eq!(ws.stages[1].status, StageStatus::ApprovedAlways);
        assert_eq!(ws.stages[2].status, StageStatus::NeedsReview);
    }

    #[test]
    fn test_always_allow_all_and_reset() {
        let mut ws = WizardState::default();
        ws.apply_approval("ideation", "always_allow_all").unwrap();
        assert!(ws.always_allow_all);
        for s in &ws.stages {
            assert!(!ws.should_prompt_user(&s.id));
            assert_eq!(s.status, StageStatus::ApprovedAlways);
        }
        // Round-trip JSON persistence check
        let tmp = std::env::temp_dir().join("humanoit_wiz_test.json");
        ws.save(&tmp).unwrap();
        let reloaded = WizardState::load_or_default(&tmp);
        assert!(reloaded.always_allow_all);
        assert!(!reloaded.should_prompt_user("head"));
        let _ = std::fs::remove_file(&tmp);

        // Reset restores interactive prompts cleanly
        ws.apply_approval("ideation", "reset").unwrap();
        assert!(!ws.always_allow_all);
        assert!(ws.should_prompt_user("ideation"));
        assert_eq!(ws.stages[0].status, StageStatus::NeedsReview);
        assert_eq!(ws.stages[1].status, StageStatus::Locked);
    }
}
