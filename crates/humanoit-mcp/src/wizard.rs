//! Humanoit v2.0 — 9-Stage Node-Based Character Wizard Engine
//! with Persistent Approval Gates (`ask` | `allow_once` | `always_allow` | `always_allow_all`),
//! Per-Stage Feedback Chat, Optional API Toggles, and `kimodo-rs` Animation Integration.

use std::fs;
use std::path::{Path, PathBuf};

pub const STAGE_COUNT: usize = 9;

pub const STAGE_IDS: [&str; STAGE_COUNT] = [
    "ideation",
    "preview_assets",
    "body",
    "head",
    "hair",
    "clothing",
    "final_fitting",
    "animation",
    "export",
];

pub const STAGE_TITLES: [&str; STAGE_COUNT] = [
    "Ideation",
    "Preview Assets (10 Views)",
    "Body (Meta MHR)",
    "Head & Face",
    "Hair Strands",
    "Clothing & Cloth",
    "Final Fitting",
    "Animation (kimodo-rs)",
    "Export Final .GLB",
];

pub const STAGE_DESCS: [&str; STAGE_COUNT] = [
    "Upload 1-3 reference photos or prompt notes describing proportions, face, hair, and outfit.",
    "Verify 10 turnaround views (Body F/S/B, Dressed F/S/B, Bald Head F/S, With Hair F/S).",
    "Configure Meta MHR v1.2.2 height, build, shoulders, waist, hips, and CC0 skin tone.",
    "Tune facial structure & expressions. Optional paid Tripo or future Google GNM Head toggle.",
    "Generate local strand/ribbon hair with bangs, curls, length, and color tint.",
    "Fit garments (top, bottom, shoes, XPBD pleated skirt) and PBR fabric roughness.",
    "Check silhouette, foot grounding (Z/Y=0), collisions, and multi-angle lighting.",
    "Auto-rig & bake motion via kimodo-rs (walk, run, wave, scared_turn, or .npz clip).",
    "Export rigged + animated PBR .glb bundle ready for Blender, Remotion Three.js, or Unity.",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StageStatus {
    Locked,
    NeedsReview,
    ApprovedOnce,
    ApprovedAlways,
}

impl StageStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            StageStatus::Locked => "locked",
            StageStatus::NeedsReview => "needs_review",
            StageStatus::ApprovedOnce => "approved_once",
            StageStatus::ApprovedAlways => "approved_always",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s {
            "needs_review" => StageStatus::NeedsReview,
            "approved_once" => StageStatus::ApprovedOnce,
            "approved_always" => StageStatus::ApprovedAlways,
            _ => StageStatus::Locked,
        }
    }

    pub fn is_approved(self) -> bool {
        matches!(self, StageStatus::ApprovedOnce | StageStatus::ApprovedAlways)
    }
}

#[derive(Debug, Clone)]
pub struct StageState {
    pub id: String,
    pub status: StageStatus,
    pub always_allow: bool,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct WizardState {
    pub project_name: String,
    pub prompt: String,
    pub motion_prompt: String,
    pub always_allow_all: bool,
    pub nano_banana: bool,
    pub tripo_paid: bool,
    pub gnm_head: bool,
    pub last_glb: String,
    pub last_animated_glb: String,
    pub stages: Vec<StageState>,
}

impl Default for WizardState {
    fn default() -> Self {
        let mut stages = Vec::with_capacity(STAGE_COUNT);
        for (i, id) in STAGE_IDS.iter().enumerate() {
            stages.push(StageState {
                id: (*id).to_string(),
                status: if i == 0 {
                    StageStatus::NeedsReview
                } else {
                    StageStatus::Locked
                },
                always_allow: false,
                notes: Vec::new(),
            });
        }
        Self {
            project_name: "Untitled Character".to_string(),
            prompt: "Realistic 22yo Indian protagonist in indigo kurta and crimson scarf".to_string(),
            motion_prompt: "A person walks forward cautiously, stops, and turns back scared.".to_string(),
            always_allow_all: false,
            nano_banana: false,
            tripo_paid: false,
            gnm_head: false,
            last_glb: String::new(),
            last_animated_glb: String::new(),
            stages,
        }
    }
}

pub fn default_state_path() -> PathBuf {
    PathBuf::from("wizard_state.json")
}

pub fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => {}
            c => o.push(c),
        }
    }
    o
}

impl WizardState {
    pub fn load_or_default(path: &Path) -> Self {
        if let Ok(txt) = fs::read_to_string(path) {
            if let Ok(st) = Self::from_json(&txt) {
                return st;
            }
        }
        Self::default()
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(p) = path.parent() {
            if !p.as_os_str().is_empty() {
                let _ = fs::create_dir_all(p);
            }
        }
        fs::write(path, self.to_json()).map_err(|e| format!("save wizard_state: {e}"))
    }

    /// Apply approval action (`allow_once`, `always_allow`, `always_allow_all`, `revoke`, `reset`).
    /// Auto-cascades through any subsequent stages that already have `always_allow` enabled!
    pub fn apply_approval(&mut self, stage_id: &str, mode: &str) -> Result<String, String> {
        match mode {
            "reset" => {
                self.always_allow_all = false;
                for (i, s) in self.stages.iter_mut().enumerate() {
                    s.always_allow = false;
                    s.status = if i == 0 {
                        StageStatus::NeedsReview
                    } else {
                        StageStatus::Locked
                    };
                }
                return Ok("All approvals reset. Interactive gates re-enabled.".to_string());
            }
            "always_allow_all" => {
                self.always_allow_all = true;
                for s in &mut self.stages {
                    s.always_allow = true;
                    s.status = StageStatus::ApprovedAlways;
                }
                return Ok("Always Allow All enabled: all 9 stages auto-approved with zero popups.".to_string());
            }
            "revoke_all" => {
                self.always_allow_all = false;
                for (i, s) in self.stages.iter_mut().enumerate() {
                    s.always_allow = false;
                    if !s.status.is_approved() {
                        s.status = if i == 0 { StageStatus::NeedsReview } else { StageStatus::Locked };
                    } else {
                        s.status = StageStatus::ApprovedOnce;
                    }
                }
                return Ok("Global Always Allow turned OFF. Future stage changes will ask again.".to_string());
            }
            _ => {}
        }

        let idx = self
            .stages
            .iter()
            .position(|s| s.id == stage_id)
            .ok_or_else(|| format!("unknown stage '{stage_id}'"))?;

        match mode {
            "allow_once" => {
                self.stages[idx].status = StageStatus::ApprovedOnce;
            }
            "always_allow" => {
                self.stages[idx].always_allow = true;
                self.stages[idx].status = StageStatus::ApprovedAlways;
            }
            "revoke" => {
                self.stages[idx].always_allow = false;
                self.stages[idx].status = StageStatus::NeedsReview;
                self.always_allow_all = false;
                return Ok(format!("Stage '{stage_id}' revoked back to needs_review."));
            }
            other => return Err(format!("unknown approval mode '{other}'")),
        }

        // Advance next locked stage — and auto-skip any stage marked `always_allow`!
        let mut cur = idx + 1;
        while cur < self.stages.len() {
            if self.always_allow_all || self.stages[cur].always_allow {
                self.stages[cur].status = StageStatus::ApprovedAlways;
                cur += 1;
            } else {
                if self.stages[cur].status == StageStatus::Locked {
                    self.stages[cur].status = StageStatus::NeedsReview;
                }
                break;
            }
        }
        Ok(format!(
            "Stage '{stage_id}' updated ({mode}). Active next: {}",
            if cur < self.stages.len() {
                self.stages[cur].id.as_str()
            } else {
                "all_complete"
            }
        ))
    }

    pub fn add_feedback(&mut self, stage_id: &str, message: &str) -> Result<(), String> {
        let s = self
            .stages
            .iter_mut()
            .find(|s| s.id == stage_id)
            .ok_or_else(|| format!("unknown stage '{stage_id}'"))?;
        let trimmed = message.trim();
        if !trimmed.is_empty() {
            s.notes.push(trimmed.to_string());
            // Keep notes concise
            if s.notes.len() > 20 {
                s.notes.remove(0);
            }
        }
        Ok(())
    }

    /// Returns whether the wizard should show an approval popup for `stage_id`.
    pub fn should_prompt_user(&self, stage_id: &str) -> bool {
        if self.always_allow_all {
            return false;
        }
        if let Some(s) = self.stages.iter().find(|s| s.id == stage_id) {
            return !s.always_allow;
        }
        true
    }

    pub fn llm_instructions(&self) -> String {
        let next = self
            .stages
            .iter()
            .find(|s| !s.status.is_approved())
            .map(|s| s.id.as_str())
            .unwrap_or("export");
        format!(
            "Humanoit-rs v0.2.0 Wizard Handoff\n\
Project: {}\n\
Prompt: {}\n\
Motion Prompt: {}\n\
Approval Policy: always_allow_all={}\n\
Optional APIs: nano_banana={}, tripo_paid={}, gnm_head={}\n\
Current Stage: {}\n\n\
MCP Workflow:\n\
1. Call `wizard_status` to inspect all 9 stages & existing feedback.\n\
2. Build/update character via `char_build`.\n\
3. If `always_allow_all` is false and the stage has `always_allow: false`, ask user for approval (Allow Once / Always Allow).\n\
4. Call `wizard_approve` with mode `allow_once` or `always_allow`.\n\
5. At stage `animation`, call `wizard_animate_kimodo` to auto-rig & bake motion via kimodo-rs.\n\
6. Finish at stage `export` with final verified `.glb`.",
            self.project_name,
            self.prompt,
            self.motion_prompt,
            self.always_allow_all,
            self.nano_banana,
            self.tripo_paid,
            self.gnm_head,
            next
        )
    }

    pub fn to_json(&self) -> String {
        let mut sj = Vec::with_capacity(self.stages.len());
        for (i, s) in self.stages.iter().enumerate() {
            let notes_j = s
                .notes
                .iter()
                .map(|n| format!("\"{}\"", esc(n)))
                .collect::<Vec<_>>()
                .join(",");
            sj.push(format!(
                r#"{{"index":{},"id":"{}","title":"{}","description":"{}","status":"{}","always_allow":{},"needs_popup":{},"notes":[{}]}}"#,
                i,
                esc(&s.id),
                esc(STAGE_TITLES[i]),
                esc(STAGE_DESCS[i]),
                s.status.as_str(),
                s.always_allow,
                self.should_prompt_user(&s.id),
                notes_j
            ));
        }
        format!(
            r#"{{"version":"0.2.0","project_name":"{}","prompt":"{}","motion_prompt":"{}","always_allow_all":{},"nano_banana":{},"tripo_paid":{},"gnm_head":{},"last_glb":"{}","last_animated_glb":"{}","stages":[{}]}}"#,
            esc(&self.project_name),
            esc(&self.prompt),
            esc(&self.motion_prompt),
            self.always_allow_all,
            self.nano_banana,
            self.tripo_paid,
            self.gnm_head,
            esc(&self.last_glb),
            esc(&self.last_animated_glb),
            sj.join(",")
        )
    }

    fn from_json(txt: &str) -> Result<Self, String> {
        let mut st = Self::default();
        if let Some(v) = extract_str(txt, "project_name") { st.project_name = v; }
        if let Some(v) = extract_str(txt, "prompt") { st.prompt = v; }
        if let Some(v) = extract_str(txt, "motion_prompt") { st.motion_prompt = v; }
        if let Some(v) = extract_str(txt, "last_glb") { st.last_glb = v; }
        if let Some(v) = extract_str(txt, "last_animated_glb") { st.last_animated_glb = v; }
        if let Some(b) = extract_bool(txt, "always_allow_all") { st.always_allow_all = b; }
        if let Some(b) = extract_bool(txt, "nano_banana") { st.nano_banana = b; }
        if let Some(b) = extract_bool(txt, "tripo_paid") { st.tripo_paid = b; }
        if let Some(b) = extract_bool(txt, "gnm_head") { st.gnm_head = b; }

        if let Some(sp) = txt.find("\"stages\"") {
            let mut cursor = sp;
            for stage in &mut st.stages {
                let needle = format!("\"id\":\"{}\"", stage.id);
                if let Some(rel) = txt[cursor..].find(&needle) {
                    let obj_start = cursor + rel;
                    let obj_end = txt[obj_start..].find('}').map(|e| obj_start + e + 1).unwrap_or(txt.len());
                    let seg = &txt[obj_start..obj_end];
                    if let Some(sv) = extract_str(seg, "status") {
                        stage.status = StageStatus::from_str(&sv);
                    }
                    if let Some(ab) = extract_bool(seg, "always_allow") {
                        stage.always_allow = ab;
                    }
                    stage.notes = extract_str_array(seg, "notes");
                    cursor = obj_start + 4;
                }
            }
        }
        Ok(st)
    }
}

fn extract_str(src: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\":\"");
    let pos = src.find(&needle)? + needle.len();
    let bytes = src.as_bytes();
    let mut out = String::new();
    let mut i = pos;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'\\' && i + 1 < bytes.len() {
            match bytes[i + 1] {
                b'"' => out.push('"'),
                b'\\' => out.push('\\'),
                b'n' => out.push('\n'),
                b'r' => out.push('\r'),
                b't' => out.push('\t'),
                other => out.push(other as char),
            }
            i += 2;
        } else if b == b'"' {
            return Some(out);
        } else {
            // Preserve UTF-8 cleanly
            let rest = &src[i..];
            let ch = rest.chars().next()?;
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    None
}

fn extract_bool(src: &str, key: &str) -> Option<bool> {
    let needle = format!("\"{key}\":");
    let pos = src.find(&needle)? + needle.len();
    let rest = src[pos..].trim_start();
    if rest.starts_with("true") { Some(true) }
    else if rest.starts_with("false") { Some(false) }
    else { None }
}

fn extract_str_array(src: &str, key: &str) -> Vec<String> {
    let needle = format!("\"{key}\":[");
    let Some(pos) = src.find(&needle) else { return Vec::new(); };
    let start = pos + needle.len();
    let Some(end_rel) = src[start..].find(']') else { return Vec::new(); };
    let body = &src[start..start + end_rel];
    let mut items = Vec::new();
    let mut in_str = false;
    let mut esc = false;
    let mut cur = String::new();
    for ch in body.chars() {
        if in_str {
            if esc { cur.push(ch); esc = false; }
            else if ch == '\\' { esc = true; }
            else if ch == '"' { items.push(std::mem::take(&mut cur)); in_str = false; }
            else { cur.push(ch); }
        } else if ch == '"' {
            in_str = true;
        }
    }
    items
}
