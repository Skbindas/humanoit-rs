//! humanoit-rs CLI: Pure-Rust 3D character engine, XPBD cloth, strand hair,
//! zero-Node localhost HTTP server, MCP server & Blender Cycles / Colab GPU render bridge.

use std::env;
use std::fs;
use std::io::{self, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Instant;

use humanoit_cloth::simulate_pleated_skirt;
use humanoit_core::{
    build_character, build_character_from_mhr, encode_viewport_binary, export_glb, export_obj,
    render_mhr_pbr_png, render_scanned_head_png, render_studio_png, simd_backend,
    CharacterAssembly, CharacterParams, MhrPack, StudioCamera,
};
use humanoit_hair::generate_hair_strands;
use humanoit_mcp::wizard::{default_state_path, esc, WizardState};
use humanoit_mcp::{run_kimodo_bake, run_mcp_stdio};

const INDEX_HTML: &str = include_str!("../../../web/index.html");
const WIZARD_HTML: &str = include_str!("../../../web/wizard.html");
const CYCLES_TEMPLATE: &str = include_str!("../../../bridges/blender_cycles_render.py");

fn url_decode(s: &str) -> String {
    let mut out = Vec::with_capacity(s.len());
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        } else if b[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn qval(query: &str, key: &str) -> Option<String> {
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == key {
                return Some(url_decode(v));
            }
        }
    }
    None
}

fn print_help() {
    println!(
        r#"humanoit 0.1.0 — Pure-Rust 3D character, XPBD cloth, strand hair & MCP engine ({})

USAGE:
  humanoit build   [--preset default|petite|anime|athletic] [--lod 0..3] [--pose idle|a_pose|wave]
                   [--height M] [--build -1..1] [--smile 0..1] [--jaw-open 0..1]
                   [--hair-style layered_waves|bob|short] [--hair-length M] [--hair-curl 0..1]
                   [--skirt 0|1] [--skirt-pleats N] [--cloth-steps N]
                   [--out char.glb] [--obj char.obj] [--csv measures.csv]
  humanoit serve   [--port 8787] [--preset anime]
  humanoit wizard  [status|approve|feedback|instructions|reset] [--stage ID] [--mode allow_once|always_allow|always_allow_all|revoke|reset] [--msg TEXT]
  humanoit bench   [--lod 0..3]
  humanoit render  [--preset anime|default|petite|athletic] [--cam body|face] [--width W] [--height H] --out shot.png
  humanoit mcp
  humanoit cycles-bridge [--glb char.glb] [--out render_char.py]
  humanoit inspect-mhr <file.hmhr>
  humanoit --version
"#,
        simd_backend()
    );
}

fn try_load_default_mhr() -> Option<MhrPack> {
    for cand in [
        "assets/mhr_lod2.hmhr",
        "assets/mhr_lod1.hmhr",
        "assets/mhr_lod3.hmhr",
    ] {
        let p = Path::new(cand);
        if p.exists() {
            if let Ok(pack) = MhrPack::load(p) {
                return Some(pack);
            }
        }
    }
    None
}

fn assemble(p: &CharacterParams, mhr: Option<&MhrPack>) -> (CharacterAssembly, usize, usize, f64, f64, f64) {
    let t0 = Instant::now();
    let mut asm = if let Some(pack) = mhr {
        build_character_from_mhr(p, pack)
    } else {
        build_character(p)
    };
    let body_ms = t0.elapsed().as_secs_f64() * 1000.0;

    let t1 = Instant::now();
    let (hair, hst) = generate_hair_strands(&asm);
    let hair_ms = t1.elapsed().as_secs_f64() * 1000.0;
    asm.submeshes.push(hair);

    let (cloth_ms, cloth_parts) = if p.skirt_enabled {
        let t2 = Instant::now();
        let (skirt, cst) = simulate_pleated_skirt(&asm);
        let ms = t2.elapsed().as_secs_f64() * 1000.0;
        asm.submeshes.push(skirt);
        (ms, cst.particles)
    } else {
        (0.0, 0)
    };
    (asm, hst.strands, cloth_parts, body_ms, hair_ms, cloth_ms)
}

fn apply_kv(p: &mut CharacterParams, k: &str, v: &str) {
    let f = || v.parse::<f32>().ok();
    match k {
        "preset" => *p = CharacterParams::from_preset(v),
        "lod" => { if let Ok(n) = v.parse::<u8>() { p.lod = n.min(3); } }
        "pose" => p.pose = v.to_string(),
        "height" => { if let Some(x) = f() { p.height = x.clamp(1.35, 2.15); } }
        "build" => { if let Some(x) = f() { p.build = x.clamp(-1.0, 1.0); } }
        "shoulders" => { if let Some(x) = f() { p.shoulders = x.clamp(0.78, 1.35); } }
        "waist" => { if let Some(x) = f() { p.waist = x.clamp(0.72, 1.35); } }
        "hips" => { if let Some(x) = f() { p.hips = x.clamp(0.78, 1.38); } }
        "head_scale" | "head-scale" => { if let Some(x) = f() { p.head_scale = x.clamp(0.80, 1.40); } }
        "jaw" => { if let Some(x) = f() { p.jaw = x.clamp(-1.0, 1.0); } }
        "nose" => { if let Some(x) = f() { p.nose = x.clamp(-1.0, 1.0); } }
        "smile" => { if let Some(x) = f() { p.smile = x.clamp(0.0, 1.0); } }
        "blink_l" | "blink" => {
            if let Some(x) = f() {
                p.blink_l = x.clamp(0.0, 1.0);
                if k == "blink" { p.blink_r = x.clamp(0.0, 1.0); }
            }
        }
        "blink_r" => { if let Some(x) = f() { p.blink_r = x.clamp(0.0, 1.0); } }
        "brow_up" | "brow-up" => { if let Some(x) = f() { p.brow_up = x.clamp(0.0, 1.0); } }
        "jaw_open" | "jaw-open" => { if let Some(x) = f() { p.jaw_open = x.clamp(0.0, 1.0); } }
        "hair_style" | "hair-style" => p.hair_style = v.to_string(),
        "hair_length" | "hair-length" => { if let Some(x) = f() { p.hair_length = x.clamp(0.06, 0.62); } }
        "hair_curl" | "hair-curl" => { if let Some(x) = f() { p.hair_curl = x.clamp(0.0, 1.0); } }
        "skirt" => p.skirt_enabled = v != "0" && v != "false",
        "skirt_length" | "skirt-length" => { if let Some(x) = f() { p.skirt_length = x.clamp(0.18, 0.78); } }
        "skirt_pleats" | "skirt-pleats" => { if let Ok(n) = v.parse::<u32>() { p.skirt_pleats = n.clamp(4, 32); } }
        "cloth_steps" | "cloth-steps" => { if let Ok(n) = v.parse::<u32>() { p.cloth_steps = n.min(80); } }
        "hair_hex" => { if let Some(c) = parse_hex(v) { p.hair_color = c; } }
        "skin_hex" => { if let Some(c) = parse_hex(v) { p.skin_color = c; } }
        "top_hex" => { if let Some(c) = parse_hex(v) { p.top_color = c; } }
        "skirt_hex" => { if let Some(c) = parse_hex(v) { p.skirt_color = c; } }
        _ => {}
    }
}

fn parse_hex(s: &str) -> Option<[f32; 3]> {
    let h = s.trim_start_matches('#').trim_start_matches("%23");
    if h.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&h[0..2], 16).ok()? as f32 / 255.0;
    let g = u8::from_str_radix(&h[2..4], 16).ok()? as f32 / 255.0;
    let b = u8::from_str_radix(&h[4..6], 16).ok()? as f32 / 255.0;
    Some([r, g, b])
}

fn params_from_query(base: &CharacterParams, query: &str) -> CharacterParams {
    let mut p = base.clone();
    // Apply preset first if present so subsequent sliders override it cleanly
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == "preset" {
                p = CharacterParams::from_preset(v);
            }
        }
    }
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k != "preset" {
                apply_kv(&mut p, k, v);
            }
        }
    }
    p
}

fn write_http(mut stream: TcpStream, status: &str, ctype: &str, extra_headers: &str, body: &[u8]) {
    let header = format!(
        "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\n{}Connection: close\r\n\r\n",
        status, ctype, body.len(), extra_headers
    );
    let _ = stream.write_all(header.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
}

fn handle_client(mut stream: TcpStream, base: &CharacterParams, mhr: Option<&MhrPack>) {
    let _ = stream.set_nodelay(true);
    let mut buf = [0u8; 4096];
    let n = match stream.read(&mut buf) {
        Ok(n) if n > 0 => n,
        _ => return,
    };
    let req = String::from_utf8_lossy(&buf[..n]);
    let first = req.lines().next().unwrap_or("");
    let target = first.split_whitespace().nth(1).unwrap_or("/");
    let (path, query) = target.split_once('?').unwrap_or((target, ""));

    match path {
        "/" | "/index.html" => {
            write_http(stream, "200 OK", "text/html; charset=utf-8", "", INDEX_HTML.as_bytes());
        }
        "/wizard" | "/wizard/" => {
            write_http(stream, "200 OK", "text/html; charset=utf-8", "", WIZARD_HTML.as_bytes());
        }
        "/api/wizard/state" => {
            let ws = WizardState::load_or_default(&default_state_path());
            write_http(stream, "200 OK", "application/json", "", ws.to_json().as_bytes());
        }
        "/api/wizard/approve" => {
            let stage = qval(query, "stage").unwrap_or_else(|| "ideation".into());
            let mode = qval(query, "mode").unwrap_or_else(|| "allow_once".into());
            let sp = default_state_path();
            let mut ws = WizardState::load_or_default(&sp);
            match ws.apply_approval(&stage, &mode) {
                Ok(msg) => {
                    let _ = ws.save(&sp);
                    let body = format!(r#"{{"ok":true,"message":"{}","always_allow_all":{}}}"#, esc(&msg), ws.always_allow_all);
                    write_http(stream, "200 OK", "application/json", "", body.as_bytes());
                }
                Err(e) => {
                    let body = format!(r#"{{"ok":false,"error":"{}"}}"#, esc(&e));
                    write_http(stream, "400 Bad Request", "application/json", "", body.as_bytes());
                }
            }
        }
        "/api/wizard/feedback" => {
            let stage = qval(query, "stage").unwrap_or_else(|| "ideation".into());
            let msg = qval(query, "msg").unwrap_or_default();
            let sp = default_state_path();
            let mut ws = WizardState::load_or_default(&sp);
            let _ = ws.add_feedback(&stage, &msg);
            let _ = ws.save(&sp);
            write_http(stream, "200 OK", "application/json", "", b"{\"ok\":true}");
        }
        "/api/wizard/toggle" => {
            let key = qval(query, "key").unwrap_or_default();
            let val = qval(query, "val").unwrap_or_default();
            let on = val == "1" || val == "true";
            let sp = default_state_path();
            let mut ws = WizardState::load_or_default(&sp);
            match key.as_str() {
                "nano_banana" => ws.nano_banana = on,
                "tripo_paid" => ws.tripo_paid = on,
                "gnm_head" => ws.gnm_head = on,
                "always_allow_all" => {
                    let _ = ws.apply_approval("ideation", if on { "always_allow_all" } else { "revoke_all" });
                }
                _ => {}
            }
            let _ = ws.save(&sp);
            write_http(stream, "200 OK", "application/json", "", ws.to_json().as_bytes());
        }
        "/api/wizard/reset" => {
            let sp = default_state_path();
            let mut ws = WizardState::load_or_default(&sp);
            let msg = ws.apply_approval("ideation", "reset").unwrap_or_default();
            let _ = ws.save(&sp);
            let body = format!(r#"{{"ok":true,"message":"{}"}}"#, esc(&msg));
            write_http(stream, "200 OK", "application/json", "", body.as_bytes());
        }
        "/api/wizard/llm-instructions" => {
            let ws = WizardState::load_or_default(&default_state_path());
            write_http(stream, "200 OK", "text/plain; charset=utf-8", "", ws.llm_instructions().as_bytes());
        }
        "/api/wizard/animate" => {
            let sp = default_state_path();
            let mut ws = WizardState::load_or_default(&sp);
            let in_g = if !ws.last_glb.is_empty() && Path::new(&ws.last_glb).exists() {
                ws.last_glb.clone()
            } else if Path::new("out/mhr_indian_v3.glb").exists() {
                "out/mhr_indian_v3.glb".to_string()
            } else {
                "out/character.glb".to_string()
            };
            let out_g = "out/wizard_animated.glb".to_string();
            match run_kimodo_bake(&in_g, &out_g, &ws.motion_prompt) {
                Ok(info) => {
                    ws.last_animated_glb = out_g.clone();
                    let _ = ws.save(&sp);
                    let body = format!(r#"{{"ok":true,"out":"{}","detail":"{}"}}"#, esc(&out_g), esc(&info));
                    write_http(stream, "200 OK", "application/json", "", body.as_bytes());
                }
                Err(e) => {
                    let body = format!(r#"{{"ok":false,"error":"{}"}}"#, esc(&e));
                    write_http(stream, "200 OK", "application/json", "", body.as_bytes());
                }
            }
        }
        "/api/mesh.bin" => {
            let p = params_from_query(base, query);
            let (asm, strands, cloth_pts, body_ms, hair_ms, cloth_ms) = assemble(&p, mhr);
            let bin = encode_viewport_binary(&asm);
            let hdr = format!(
                "X-Verts: {}\r\nX-Tris: {}\r\nX-Strands: {}\r\nX-Cloth-Particles: {}\r\nX-Backend: {}\r\nX-Timing-Ms: {:.2},{:.2},{:.2}\r\n",
                asm.total_verts(), asm.total_tris(), strands, cloth_pts,
                if mhr.is_some() { "META-MHR-LOD2" } else { "PROCEDURAL" },
                body_ms, hair_ms, cloth_ms
            );
            write_http(stream, "200 OK", "application/octet-stream", &hdr, &bin);
        }
        "/api/export.glb" => {
            let p = params_from_query(base, query);
            let (asm, _, _, _, _, _) = assemble(&p, mhr);
            let tmp = env::temp_dir().join("humanoit_dl.glb");
            match export_glb(&asm, &tmp).and_then(|_| fs::read(&tmp)) {
                Ok(data) => {
                    let _ = fs::remove_file(&tmp);
                    write_http(
                        stream,
                        "200 OK",
                        "model/gltf-binary",
                        "Content-Disposition: attachment; filename=\"character.glb\"\r\n",
                        &data,
                    );
                }
                Err(e) => write_http(stream, "500 Internal Server Error", "text/plain", "", e.to_string().as_bytes()),
            }
        }
        "/api/cycles.py" => {
            write_http(
                stream,
                "200 OK",
                "text/x-python; charset=utf-8",
                "Content-Disposition: attachment; filename=\"blender_cycles_render.py\"\r\n",
                CYCLES_TEMPLATE.as_bytes(),
            );
        }
        "/api/health" => {
            let msg = format!("{{\"ok\":true,\"version\":\"0.2.0\",\"simd\":\"{}\",\"wizard\":true,\"mcp_tools\":8}}", simd_backend());
            write_http(stream, "200 OK", "application/json", "", msg.as_bytes());
        }
        _ => write_http(stream, "404 Not Found", "text/plain", "", b"Not Found"),
    }
}

fn main() -> io::Result<()> {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        print_help();
        return Ok(());
    }
    match args[1].as_str() {
        "--version" | "-V" => println!("humanoit 0.1.0 ({})", simd_backend()),
        "--help" | "-h" | "help" => print_help(),
        "spec" => {
            println!("humanoit-rs 0.2.0 [{}]", simd_backend());
            println!("wizard: 9-stage node graph (/wizard) with Allow One Time / Always Allow / Always Allow All");
            println!("mcp: 8 native stdio JSON-RPC 2.0 tools + kimodo-rs animation bridge");
            println!("presets: default, petite, anime, athletic");
            println!("lods: 0 (ultra) | 1 (high) | 2 (mobile 60fps) | 3 (fast preview)");
            println!("poses: idle, a_pose, wave");
            println!("hair_styles: layered_waves, bob, short");
            println!("formats: .glb (PBR multi-material), .obj, .csv, .hbin (live stream), .hmhr (f16 MHR pack)");
        }
        "wizard" => {
            let sub = args.get(2).map(|s| s.as_str()).unwrap_or("status");
            let sp = default_state_path();
            let mut ws = WizardState::load_or_default(&sp);
            let mut stage = "ideation".to_string();
            let mut mode = "allow_once".to_string();
            let mut msg = String::new();
            let mut i = 3;
            while i < args.len() {
                if let Some(v) = args.get(i + 1) {
                    match args[i].as_str() {
                        "--stage" => stage = v.clone(),
                        "--mode" => mode = v.clone(),
                        "--msg" => msg = v.clone(),
                        _ => {}
                    }
                    i += 2;
                } else {
                    i += 1;
                }
            }
            match sub {
                "status" => println!("{}", ws.to_json()),
                "approve" => match ws.apply_approval(&stage, &mode) {
                    Ok(m) => { let _ = ws.save(&sp); println!("{m}"); }
                    Err(e) => eprintln!("error: {e}"),
                },
                "feedback" => match ws.add_feedback(&stage, &msg) {
                    Ok(()) => { let _ = ws.save(&sp); println!("Feedback saved to '{stage}'."); }
                    Err(e) => eprintln!("error: {e}"),
                },
                "instructions" => println!("{}", ws.llm_instructions()),
                "reset" => {
                    let m = ws.apply_approval("ideation", "reset").unwrap_or_default();
                    let _ = ws.save(&sp);
                    println!("{m}");
                }
                other => eprintln!("unknown wizard subcommand '{other}' (status|approve|feedback|instructions|reset)"),
            }
        }
        "render" => {
            let mut p = CharacterParams::from_preset("anime");
            let mut cam_mode = "body".to_string();
            let mut w = 960usize;
            let mut h = 1200usize;
            let mut out = PathBuf::from("render.png");
            let mut i = 2;
            while i < args.len() {
                if let Some(val) = args.get(i + 1) {
                    match args[i].as_str() {
                        "--cam" => cam_mode = val.clone(),
                        "--width" => w = val.parse().unwrap_or(960),
                        "--height" => h = val.parse().unwrap_or(1200),
                        "--out" => out = PathBuf::from(val),
                        f if f.starts_with("--") => apply_kv(&mut p, &f[2..], val),
                        _ => {}
                    }
                    i += 2;
                } else {
                    i += 1;
                }
            }
            let mhr = try_load_default_mhr();
            let (asm, _, _, _, _, _) = assemble(&p, mhr.as_ref());
            let cam = if cam_mode == "face" { StudioCamera::portrait(p.height) } else { StudioCamera::full_body(p.height) };
            let t0 = Instant::now();
            render_studio_png(&asm, cam, w, h, &out)?;
            println!(
                "rendered {}x{} (2x SSAA, {}) in {:.1} ms -> {}",
                w, h, if mhr.is_some() { "META-MHR" } else { "procedural" },
                t0.elapsed().as_secs_f64() * 1000.0, out.display()
            );
        }
        "render-scan" => {
            let mut dir = PathBuf::from("assets/lps");
            let mut out = PathBuf::from("scan_portrait.png");
            let mut w = 960usize;
            let mut h = 1120usize;
            let mut yaw = 18.0f32;
            let mut i = 2;
            while i < args.len() {
                if let Some(val) = args.get(i + 1) {
                    match args[i].as_str() {
                        "--dir" => dir = PathBuf::from(val),
                        "--out" => out = PathBuf::from(val),
                        "--width" => w = val.parse().unwrap_or(960),
                        "--height" => h = val.parse().unwrap_or(1120),
                        "--yaw" => yaw = val.parse().unwrap_or(18.0),
                        _ => {}
                    }
                    i += 2;
                } else { i += 1; }
            }
            let t0 = Instant::now();
            render_scanned_head_png(&dir, w, h, yaw, &out)?;
            println!("rendered photoreal scan {}x{} (2x SSAA, 1K TBN+SSS+spec) in {:.1} ms -> {}", w, h, t0.elapsed().as_secs_f64() * 1000.0, out.display());
        }
        "render-mhr" => {
            let mut p = CharacterParams::from_preset("default");
            p.height = 1.726;
            p.build = 0.0;
            p.shoulders = 1.0;
            p.waist = 1.08;
            p.hips = 1.12;
            p.hair_style = "layered_waves".into();
            p.hair_length = 0.30;
            p.hair_curl = 0.28;
            p.hair_color = [0.14, 0.09, 0.06];
            p.hair_accent = [0.34, 0.20, 0.12];
            p.top_color = [0.80, 0.78, 0.76];
            p.skirt_color = [0.14, 0.18, 0.27];
            p.lod = 0;
            let mut pbr_dir = PathBuf::from("assets/mhr_pbr");
            let mut cam_mode = "body".to_string();
            let mut w = 960usize;
            let mut h = 1200usize;
            let mut out = PathBuf::from("mhr_pbr.png");
            let mut i = 2;
            while i < args.len() {
                if let Some(val) = args.get(i + 1) {
                    match args[i].as_str() {
                        "--dir" => pbr_dir = PathBuf::from(val),
                        "--cam" => cam_mode = val.clone(),
                        "--width" => w = val.parse().unwrap_or(960),
                        "--height" => h = val.parse().unwrap_or(1200),
                        "--out" => out = PathBuf::from(val),
                        f if f.starts_with("--") => apply_kv(&mut p, &f[2..], val),
                        _ => {}
                    }
                    i += 2;
                } else { i += 1; }
            }
            let mhr = try_load_default_mhr();
            let (asm, _, _, _, _, _) = assemble(&p, mhr.as_ref());
            let cam = if cam_mode == "face" { StudioCamera::portrait(1.726) } else { StudioCamera::full_body(1.726) };
            let t0 = Instant::now();
            render_mhr_pbr_png(&pbr_dir, &asm, cam, w, h, &out)?;
            println!("rendered MHR-PBR {}x{} (2x SSAA, 2K albedo+micro-normal+spec+SSS) in {:.1} ms -> {}", w, h, t0.elapsed().as_secs_f64() * 1000.0, out.display());
        }
        "mcp" => run_mcp_stdio()?,
        "build" => {
            let mut p = CharacterParams::default();
            let mut out_glb: Option<PathBuf> = None;
            let mut out_obj: Option<PathBuf> = None;
            let mut out_csv: Option<PathBuf> = None;
            let mut i = 2;
            while i < args.len() {
                let flag = args[i].as_str();
                if let Some(val) = args.get(i + 1) {
                    match flag {
                        "--out" => out_glb = Some(PathBuf::from(val)),
                        "--obj" => out_obj = Some(PathBuf::from(val)),
                        "--csv" => out_csv = Some(PathBuf::from(val)),
                        f if f.starts_with("--") => apply_kv(&mut p, &f[2..], val),
                        _ => {}
                    }
                    i += 2;
                } else {
                    i += 1;
                }
            }
            let mhr = try_load_default_mhr();
            let (asm, strands, cloth_pts, body_ms, hair_ms, cloth_ms) = assemble(&p, mhr.as_ref());
            let mut msg = format!(
                "built '{}' [{}] (LOD {}, pose={}, {} verts, {} tris, {} hair strands, {} cloth pts) in {:.2} ms [body={:.2} hair={:.2} xpbd={:.2}]",
                p.preset, if mhr.is_some() { "META-MHR" } else { "procedural" },
                p.lod, p.pose, asm.total_verts(), asm.total_tris(), strands, cloth_pts,
                body_ms + hair_ms + cloth_ms, body_ms, hair_ms, cloth_ms
            );
            if let Some(path) = out_glb {
                let t = Instant::now();
                let bytes = export_glb(&asm, &path)?;
                msg.push_str(&format!("\n  glb: {} ({} bytes, {:.2} ms)", path.display(), bytes, t.elapsed().as_secs_f64() * 1000.0));
            }
            if let Some(path) = out_obj {
                let bytes = export_obj(&asm, &path)?;
                msg.push_str(&format!("\n  obj: {} ({} bytes)", path.display(), bytes));
            }
            if let Some(path) = out_csv {
                let csv = p.measurements_csv(asm.total_verts(), asm.total_tris());
                fs::write(&path, csv)?;
                msg.push_str(&format!("\n  csv: {}", path.display()));
            }
            println!("{}", msg);
        }
        "bench" => {
            println!("humanoit-rs 0.1.0 bench [{}] (median of 5 runs):", simd_backend());
            let mhr = try_load_default_mhr();
            for lod in [3u8, 2, 1, 0] {
                let mut p = CharacterParams::from_preset("anime");
                p.lod = lod;
                let (mut bms, mut hms, mut cms, mut gms) = (vec![], vec![], vec![], vec![]);
                let (mut verts, mut tris, mut strands, mut cpts) = (0usize, 0usize, 0usize, 0usize);
                let tmp = env::temp_dir().join(format!("h_bench_l{}.glb", lod));
                for _ in 0..5 {
                    let (asm, st, cp, bm, hm, cm) = assemble(&p, mhr.as_ref());
                    verts = asm.total_verts();
                    tris = asm.total_tris();
                    strands = st;
                    cpts = cp;
                    let tg = Instant::now();
                    let _ = export_glb(&asm, &tmp)?;
                    let gm = tg.elapsed().as_secs_f64() * 1000.0;
                    bms.push(bm); hms.push(hm); cms.push(cm); gms.push(gm);
                }
                let _ = fs::remove_file(&tmp);
                bms.sort_by(|a, b| a.partial_cmp(b).unwrap());
                hms.sort_by(|a, b| a.partial_cmp(b).unwrap());
                cms.sort_by(|a, b| a.partial_cmp(b).unwrap());
                gms.sort_by(|a, b| a.partial_cmp(b).unwrap());
                let total = bms[2] + hms[2] + cms[2];
                println!(
                    "  LOD {}: {:5}v {:6}t | hair={:3}s cloth={:4}p | body={:5.2}ms hair={:4.2}ms xpbd={:5.2}ms | total={:5.2}ms | glb={:4.2}ms",
                    lod, verts, tris, strands, cpts, bms[2], hms[2], cms[2], total, gms[2]
                );
            }
            // Benchmark NEON f16 morphing on a 73,000-vertex MHR-LOD0-scale mesh!
            let nverts = 73_000usize;
            let base = vec![0.0f32; nverts * 3];
            let delta = vec![0.001f32; nverts * 3];
            let mut mtimes = Vec::new();
            for _ in 0..5 {
                let mut dst = base.clone();
                let t = Instant::now();
                for _ in 0..10 {
                    humanoit_core::apply_morph_target_f32(&mut dst, &delta, 0.45);
                }
                mtimes.push(t.elapsed().as_secs_f64() * 1000.0);
            }
            mtimes.sort_by(|a, b| a.partial_cmp(b).unwrap());
            println!("  MHR LOD0 NEON morph (73k verts x 10 blendshapes): {:.2} ms", mtimes[2]);
        }
        "serve" => {
            let mut port = 8787u16;
            let mut base = CharacterParams::from_preset("anime");
            let mut i = 2;
            while i < args.len() {
                if let Some(v) = args.get(i + 1) {
                    match args[i].as_str() {
                        "--port" => port = v.parse().unwrap_or(8787),
                        "--preset" => base = CharacterParams::from_preset(v),
                        _ => {}
                    }
                    i += 2;
                } else {
                    i += 1;
                }
            }
            let addr = format!("127.0.0.1:{}", port);
            let mhr = try_load_default_mhr();
            if let Some(ref pack) = mhr {
                println!("loaded real Meta MHR pack: LOD {} ({} verts, {} tris, {} id + {} FACS shapes)", pack.lod, pack.num_verts, pack.indices.len() / 3, pack.num_id_params, pack.num_expr_params);
            }
            let listener = TcpListener::bind(&addr)?;
            println!("humanoit-rs local editor live at http://{}/", addr);
            println!("  (zero Node.js, zero Companion — streaming binary HBIN over localhost)");
            for stream in listener.incoming().flatten() {
                handle_client(stream, &base, mhr.as_ref());
            }
        }
        "cycles-bridge" => {
            let mut glb = "character.glb".to_string();
            let mut out = PathBuf::from("render_character_cycles.py");
            let mut i = 2;
            while i < args.len() {
                if let Some(v) = args.get(i + 1) {
                    match args[i].as_str() {
                        "--glb" => glb = v.clone(),
                        "--out" => out = PathBuf::from(v),
                        _ => {}
                    }
                    i += 2;
                } else {
                    i += 1;
                }
            }
            let script = CYCLES_TEMPLATE.replace("CHARACTER_GLB_DEFAULT", &glb);
            fs::write(&out, script)?;
            println!("wrote Blender Cycles render bridge -> {}", out.display());
            println!("run with: blender --background --python {} -- --glb {} --out render.png --samples 64", out.display(), glb);
        }
        "inspect-mhr" => {
            if let Some(p) = args.get(2) {
                let pack = MhrPack::load(Path::new(p))?;
                println!(
                    "HMHR {}: LOD={} verts={} tris={} id_params={} expr_params={} joints={}",
                    p, pack.lod, pack.num_verts, pack.indices.len() / 3,
                    pack.num_id_params, pack.num_expr_params, pack.num_joints
                );
            } else {
                eprintln!("usage: humanoit inspect-mhr <file.hmhr>");
            }
        }
        _ => print_help(),
    }
    Ok(())
}
