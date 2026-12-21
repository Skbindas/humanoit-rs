# `humanoit-rs` v0.2.0 — Pure-Rust 3D Character Engine, 9-Stage Node Wizard & MCP Server

Zero-Node, zero-Python, pure-Rust 3D character studio built for **Android ARM64, Windows, Linux, and macOS** — upgraded with a **Humanoit v1.2-inspired 9-Stage Node Wizard**, persistent **`Allow One Time` / `Always Allow` / `Always Allow All`** approval gates, **native 8-tool MCP server**, and direct **[`kimodo-rs`](https://github.com/Skbindas/kimodo-rs) auto-rig & animation baking**.

## RTX 3050 laptop benchmark · 21 December 2026

Blender Cycles rendered the exported athletic character in 34.127 s at 1280 × 720, 24 samples, with the RTX 3050 Laptop GPU selected as the only OptiX device. This is one cold render under shared load.

![humanoit-rs rendered example](docs/rtx3050/preview.png)

[Method and raw measurements](docs/rtx3050/README.md) · [Build instructions and tutorials](https://elnavix.online/products/rust/humanoit-rs/)

## What's New in `v0.2.0`
- **9-Stage Offline Browser Node-Graph Wizard (`/wizard`)** — zero Node.js, zero npm, zero CDN:
  1. `Ideation` → 2. `Preview Assets (10 Views)` → 3. `Body (Meta MHR)` → 4. `Head & Face` → 5. `Hair Strands` → 6. `Clothing & Cloth` → 7. `Final Fitting` → 8. **`Animation (kimodo-rs)`** → 9. `Export Final .GLB`
- **Smart Approval Policy (No Repetitive Popups!):**
  - **`Allow One Time`** — approves only the current stage run; asks again next time.
  - **`Always Allow` (per-stage)** — permanently remembers approval for that stage and auto-cascades past it.
  - **`Always Allow All` (global)** — auto-approves all 9 stages with **zero popups** (persisted in `wizard_state.json` + browser `localStorage`).
  - **`Revoke` / `Reset Approvals`** — switch interactive review back on anytime.
- **Optional API Toggles (OFF by default — `$0` local mode first):** `Nano Banana`, `Tripo Paid`, and future open-source `Google GNM Head`.
- **Upgraded 8-Tool Native `stdio` MCP Server (`humanoit mcp`):**
  - Character: `char_spec`, `char_build`, `char_bench`
  - Wizard & Animation: `wizard_status`, `wizard_approve`, `wizard_feedback`, `wizard_set_toggles`, `wizard_animate_kimodo`
- **Direct `kimodo-rs` Bridge:** automatically locates sibling `kimodo-rs` (`KIMODO_RS_BIN` or `../kimodo-rs/target/release/kimodo-rs`) to auto-rig & animate exported `.glb` characters!

## Quick Start
```bash
cargo build --release
cargo test --release

# Launch 3D Editor (/) AND 9-Stage Wizard (/wizard):
./target/release/humanoit serve --port 8787
# Open http://localhost:8787/wizard

# CLI Wizard control:
./target/release/humanoit wizard status
./target/release/humanoit wizard approve --stage ideation --mode allow_once
./target/release/humanoit wizard approve --mode always_allow_all
./target/release/humanoit wizard reset
```

## Connect MCP (Claude / Codex / Gemini / Antigravity / Cursor)
```json
{
  "mcpServers": {
    "humanoit-rs": {
      "command": "/path/to/humanoit",
      "args": ["mcp"]
    }
  }
}
```
License: MIT.
