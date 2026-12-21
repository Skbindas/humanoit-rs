# humanoit-rs · GeForce RTX 3050 Laptop GPU

Measured on Windows x86-64, 21 December 2026. NVIDIA driver 617.42, 4 GB dedicated memory, release build at [the tested revision](https://github.com/Skbindas/humanoit-rs/tree/64dc5580248f692a78f174cbdcfbeec1912998b3). This is a single laptop under normal desktop load. Power settings, thermal conditions and other applications can change the timings.

Blender Cycles rendered the exported athletic character in 34.127 s at 1280 × 720, 24 samples, with the RTX 3050 Laptop GPU selected as the only OptiX device. This is one cold render under shared load.

The Rust CLI built the mesh on CPU. This test covers an external Blender scene assembled from the GLB, with two views, a wireframe overlay, studio lighting and material overrides. It measures the render call through PNG writing. Setup and import time are excluded. Other renders were running during part of this session. Avoid comparisons with isolated runs.

Run the release binary from a fresh folder and use the included [scene script](studio.py) with Blender's bpy 5.2.6 for Python 3.13. Place the script next to the GLB. The script resets the scene in its own process and writes humanoit.png and humanoit.json.

```sh
humanoit build --preset athletic --pose a_pose --out athletic.glb
python studio.py humanoit 24 1
```

An earlier front-view study took 21.430, 19.778, 33.450 and 25.670 seconds. Its framing and material setup differed, so those numbers are excluded from the final picture timing.

[Recorded measurements](results.json) · [Earlier documentation](https://github.com/Skbindas/humanoit-rs/blob/64dc5580248f692a78f174cbdcfbeec1912998b3/README.md)
