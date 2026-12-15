# GSlicer

GSlicer slices STL and scripted models directly in your browser using two lockstep WebAssembly modules (`gslicer.wasm` for Rust slicing, drivers, and WebGL; `micropython.wasm` with the built-in `goat` module for Python plugins) and exports print jobs locally.

To print directly from the browser over a LAN or remote tunnel:
- **[`gprint`](../gprint)** is the ESP32-C6 / host WebSocket bridge that talks to printers over TCP/Wi-Fi.
- **[`gyard`](../gyard)** is the webapp, user account, and `wss://` tunnel service (contract in [docs/WEBAPP_SPEC.md](docs/WEBAPP_SPEC.md)).

## Quick start (build, test, preview)

This repository is a single Rust crate that defaults to `wasm32-unknown-unknown` (via `.cargo/config.toml`), paired with static web assets in `web/` and the MicroPython `goat` module in `mpy-goat/`.

```sh
# Build gslicer.wasm + stage the web bundle into target/web/ and target/gslicer-web.tar.gz
./scripts/build-web.sh

# Or build just the Rust WebAssembly binary
cargo build --release

# Run all Rust unit, integration, and doc tests on your host target
cargo test --target "$(rustc -vV | awk '/host:/ {print $2}')" --offline

# Preview locally in a browser
python3 -m http.server -d target/web 8000
```

**Layout:** `src/` (slicer core, WebGL viewport, frontend controller, WASM ABI), `src/drivers/` (printer drivers & model catalog), `tests/` (integration tests), `web/` (HTML/CSS/JS loader & starter plugins), `mpy-goat/` (MicroPython `goat` C/Python bindings).

## Python Scripting (`import goat`) — Humans & AI

Write, edit, and debug procedural CAD, selective fuzzy fur, multi-thickness doll hair, custom file loaders (`.obj`, `.stl`), and multi-filament / CMYK toolpath rules interactively in the browser under **Settings → Plugins** (with a built-in Python editor and live console)—no `git clone` required.

- **[GOAT Scripting Guide](docs/GOAT_SCRIPTING_GUIDE.md)** (also served at `/goat-guide.md` and `/llms.txt` on the hosted web app)
- **Plugin Repository (`https://github.com/goat-coop/plugins`):** Set in **Settings → Basic → Plugin Repository URL** (defaults to `https://github.com/goat-coop/plugins`, or any GitHub/raw/local URL) and browse/install with one click in **Settings → Plugins**:
  - `test_cube_1cm.py` — Minimal 10 × 10 × 10 mm (1 cm³) test cube generator
  - `painted_fur.py` — Paint persistent 3D fuzzy fur zones with cosine feathering
  - `doll_hair.py` — Paint variable-thickness doll hair zones (fine bangs, medium locks, thick braids, bald eraser)
  - `meshy_ai.py` — Pure-Python `.obj` importer + Meshy AI v2 (`gyard` `/api/remote/meshy`) workflow
  - `multi_filament.py` — Z-band `T0..T7` switching, dedicated `SUPPORT` / `OUTER_PERIMETER` tools, speed overrides & CMYK blending
  - `parametric_cad.py` — Watertight CAD primitives building an L-bracket, spool bushing, enclosure box & cable clip
  - `fuzzy_waves.py` · `cmyk_gradient.py` · `stl_loader.py` — Minimal starter examples

**More than 500 printer models and configurations are expected to work with GSlicer’s single-tool file export.** The directory maps 540 named entries to 462 selectable export profiles. For example, an Anycubic Kobra 3 Combo uses the Kobra 3 profile when printing from a single spool. Hardware verification is ongoing.

## Find your printer

Look up the printer alphabetically and select the model associated with its **Profile ID** in the browser. For example, the FlashForge Adventurer 3 Lite has its own profile, while the Adventurer 3 Pro uses the Adventurer 3 Series profile.

Each row identifies the driver implementation and profile to select. **Registry** means GSlicer lists the model or its series directly. **Shared** links to the evidence for using another model’s settings. The count includes named hardware revisions, controller configurations, fitted toolheads and manufacturer-sold printer combos. Each series is represented by its member printers. Cosmetic editions, consumable bundles and alternate nozzle diameters alone add no entries.

Multi-tool, MMU, AMS and CFS variants are listed for printing with one tool and one material. Bambu Lab profiles produce raw G-code. The count concerns slicing and file export only. Laser, CNC, automatic material changes, printer-specific upload and native job containers each require separate support. [Driver registry](src/drivers/mod.rs) · [Model data](src/drivers/models.json) · [Export tests](tests/catalog.rs)

Snapmaker 2.0 owners should match both the frame size and installed modules. **BKit** means the bracing kit, **QSKit** means the quick-swap kit, and **Dual** means the dual-extrusion module. These combinations change the usable build volume. The A250T and F250 entries use the corresponding A250 configuration, and the A350T and F350 entries use the corresponding A350 configuration. [Machine specifications][Snapmaker fit guide] · [Dual-module work areas](https://us.snapmaker.com/products/snapmaker-dual-extrusion-3d-printing-module) · [Quick-swap compatibility](https://us.snapmaker.com/products/snapmaker-2-0-quick-swap-kit) · [Bracing compatibility](https://us.snapmaker.com/products/bracing-kit-for-snapmaker-2-0-linear-modules) · [Manufacturer’s slicer presets](https://github.com/Snapmaker/Orca_Presets/blob/main/Snapmaker.json)

[A](#a) · [B](#b) · [C](#c) · [D](#d) · [E](#e) · [F](#f) · [G](#g) · [I](#i) · [K](#k) · [L](#l) · [M](#m) · [O](#o) · [P](#p) · [Q](#q) · [R](#r) · [S](#s) · [T](#t) · [U](#u) · [V](#v) · [W](#w) · [Z](#z)

### A

| Printer model or configuration | Driver | Profile ID | Mapping |
|---|---|---|---|
| Afinia H+1(HS) | `catalog` | `afinia-h-plus-1-hs` | Registry |
| Anker M5 | `catalog` | `anker-m5` | Registry |
| Anker M5 All-Metal Hot End | `catalog` | `anker-m5-all-metal-hot-end` | Registry |
| Anker M5C | `catalog` | `anker-m5c` | Registry |
| Anycubic 4Max Pro | `catalog` | `anycubic-4max-pro` | Registry |
| Anycubic 4Max Pro 2 | `catalog` | `anycubic-4max-pro-2` | Registry |
| Anycubic Chiron | `catalog` | `anycubic-chiron` | Registry |
| Anycubic i3 Mega S | `catalog` | `anycubic-i3-mega-s` | Registry |
| Anycubic Kobra | `catalog` | `anycubic-kobra` | Registry |
| Anycubic Kobra 2 | `catalog` | `anycubic-kobra-2` | Registry |
| Anycubic Kobra 2 Max | `catalog` | `anycubic-kobra-2-max` | Registry |
| Anycubic Kobra 2 Neo | `catalog` | `anycubic-kobra-2-neo` | Registry |
| Anycubic Kobra 2 Plus | `catalog` | `anycubic-kobra-2-plus` | Registry |
| Anycubic Kobra 2 Pro | `catalog` | `anycubic-kobra-2-pro` | Registry |
| Anycubic Kobra 3 | `catalog` | `anycubic-kobra-3` | Registry |
| Anycubic Kobra 3 Combo | `catalog` | `anycubic-kobra-3` | [Shared][Anycubic models] |
| Anycubic Kobra 3 Max | `catalog` | `anycubic-kobra-3-max` | Registry |
| Anycubic Kobra 3 Max Combo | `catalog` | `anycubic-kobra-3-max` | [Shared][Anycubic models] |
| Anycubic Kobra 3 Max V2 | `catalog` | `anycubic-kobra-3-max-v2` | Registry |
| Anycubic Kobra 3 Max V2 Combo | `catalog` | `anycubic-kobra-3-max-v2` | [Shared][Anycubic comparison] |
| Anycubic Kobra 3 V2 | `catalog` | `anycubic-kobra-3-v2` | Registry |
| Anycubic Kobra 3 V2 Combo | `catalog` | `anycubic-kobra-3-v2` | [Shared][Anycubic models] |
| Anycubic Kobra Max | `catalog` | `anycubic-kobra-max` | Registry |
| Anycubic Kobra Neo | `catalog` | `anycubic-kobra-neo` | Registry |
| Anycubic Kobra Plus | `catalog` | `anycubic-kobra-plus` | Registry |
| Anycubic Kobra S1 | `catalog` | `anycubic-kobra-s1` | Registry |
| Anycubic Kobra S1 ACE 2 Pro Combo | `catalog` | `anycubic-kobra-s1` | [Shared][Anycubic comparison] |
| Anycubic Kobra S1 Combo | `catalog` | `anycubic-kobra-s1` | [Shared][Anycubic models] |
| Anycubic Kobra S1 Max | `catalog` | `anycubic-kobra-s1-max` | Registry |
| Anycubic Kobra S1 Max Combo | `catalog` | `anycubic-kobra-s1-max` | [Shared][Anycubic models] |
| Anycubic Kobra X | `catalog` | `anycubic-kobra-x` | Registry |
| Anycubic Kobra X Combo | `catalog` | `anycubic-kobra-x` | [Shared][Anycubic models] |
| Anycubic Predator | `catalog` | `anycubic-predator` | Registry |
| Anycubic Vyper | `catalog` | `anycubic-vyper` | Registry |
| Artillery Genius | `catalog` | `artillery-genius` | Registry |
| Artillery Genius Pro | `catalog` | `artillery-genius-pro` | Registry |
| Artillery Hornet | `catalog` | `artillery-hornet` | Registry |
| Artillery M1 Pro | `catalog` | `artillery-m1-pro` | Registry |
| Artillery Sidewinder X1 | `catalog` | `artillery-sidewinder-x1` | Registry |
| Artillery Sidewinder X2 | `catalog` | `artillery-sidewinder-x2` | Registry |
| Artillery Sidewinder X3 Plus | `catalog` | `artillery-sidewinder-x3-plus` | Registry |
| Artillery Sidewinder X3 Pro | `catalog` | `artillery-sidewinder-x3-pro` | Registry |
| Artillery Sidewinder X4 Plus | `catalog` | `artillery-sidewinder-x4-plus` | Registry |
| Artillery Sidewinder X4 Pro | `catalog` | `artillery-sidewinder-x4-pro` | Registry |

### B

| Printer model or configuration | Driver | Profile ID | Mapping |
|---|---|---|---|
| Bambu Lab A1 | `catalog` | `bambu-lab-a1` | Registry |
| Bambu Lab A1 Combo | `catalog` | `bambu-lab-a1` | [Shared][A1 Combo documentation] |
| Bambu Lab A1 mini | `catalog` | `bambu-lab-a1-mini` | Registry |
| Bambu Lab A1 mini Combo | `catalog` | `bambu-lab-a1-mini` | [Shared][A1 mini Combo documentation] |
| Bambu Lab A2L | `catalog` | `bambu-lab-a2l` | Registry |
| Bambu Lab A2L Combo | `catalog` | `bambu-lab-a2l` | [Shared][A2L Combo documentation] |
| Bambu Lab H2C (AMS Combo) | `catalog` | `bambu-lab-h2c` | Registry |
| Bambu Lab H2C Laser Full Combo | `catalog` | `bambu-lab-h2c` | [Shared][H2C Laser Full Combo documentation] |
| Bambu Lab H2D | `catalog` | `bambu-lab-h2d` | Registry |
| Bambu Lab H2D AMS Combo | `catalog` | `bambu-lab-h2d` | [Shared][H2D AMS Combo documentation] |
| Bambu Lab H2D Laser Full Combo | `catalog` | `bambu-lab-h2d` | [Shared][H2D Laser Full Combo documentation] |
| Bambu Lab H2D Pro | `catalog` | `bambu-lab-h2d-pro` | Registry |
| Bambu Lab H2S | `catalog` | `bambu-lab-h2s` | Registry |
| Bambu Lab H2S AMS Combo | `catalog` | `bambu-lab-h2s` | [Shared][H2S AMS Combo documentation] |
| Bambu Lab H2S Laser Full Combo | `catalog` | `bambu-lab-h2s` | [Shared][H2S Laser Full Combo documentation] |
| Bambu Lab P1P | `catalog` | `bambu-lab-p1p` | Registry |
| Bambu Lab P1S | `catalog` | `bambu-lab-p1s` | Registry |
| Bambu Lab P1S Combo | `catalog` | `bambu-lab-p1s` | [Shared][P1S Combo documentation] |
| Bambu Lab P2S | `catalog` | `bambu-lab-p2s` | Registry |
| Bambu Lab P2S Combo | `catalog` | `bambu-lab-p2s` | [Shared][P2S Combo documentation] |
| Bambu Lab X1 | `catalog` | `bambu-lab-x1` | Registry |
| Bambu Lab X1 Carbon | `catalog` | `bambu-lab-x1-carbon` | Registry |
| Bambu Lab X1 Carbon Combo | `catalog` | `bambu-lab-x1-carbon` | [Shared][X1 Carbon Combo documentation] |
| Bambu Lab X1 Combo | `catalog` | `bambu-lab-x1` | [Shared][X1 Combo documentation] |
| Bambu Lab X1E | `catalog` | `bambu-lab-x1e` | Registry |
| Bambu Lab X2D | `catalog` | `bambu-lab-x2d` | Registry |
| Bambu Lab X2D Combo | `catalog` | `bambu-lab-x2d` | [Shared][X2D Combo documentation] |
| BenFab 450 | `catalog` | `benfab-450` | Registry |
| BIQU B1 | `catalog` | `biqu-b1` | Registry |
| BIQU BX | `catalog` | `biqu-bx` | Registry |
| BIQU Hurakan | `catalog` | `biqu-hurakan` | Registry |
| BLOCKS Pro S100 | `catalog` | `blocks-pro-s100` | Registry |
| BLOCKS RD50 V2 | `catalog` | `blocks-rd50-v2` | Registry |
| BLOCKS RF50 | `catalog` | `blocks-rf50` | Registry |
| BQ Hephestos 2 | `catalog` | `bq-hephestos-2` | Registry |
| BQ Prusa i3 Hephestos | `catalog` | `bq-prusa-i3-hephestos` | Registry |
| BQ Prusa i3 Hephestos XL | `catalog` | `bq-prusa-i3-hephestos-xl` | Registry |
| BQ Witbox | `catalog` | `bq-witbox` | Registry |
| BQ Witbox 2 | `catalog` | `bq-witbox-2` | Registry |

### C

| Printer model or configuration | Driver | Profile ID | Mapping |
|---|---|---|---|
| Chuanying X1 | `catalog` | `chuanying-x1` | Registry |
| Co Print ChromaSet | `catalog` | `co-print-chromaset` | Registry |
| CoLiDo 160 V2 | `catalog` | `colido-160-v2` | Registry |
| CoLiDo DIY 4.0 | `catalog` | `colido-diy-4.0` | Registry |
| CoLiDo DIY 4.0 V2 | `catalog` | `colido-diy-4.0-v2` | Registry |
| CoLiDo SR1 | `catalog` | `colido-sr1` | Registry |
| CoLiDo X16 | `catalog` | `colido-x16` | Registry |
| Comgrow T300 | `catalog` | `comgrow-t300` | Registry |
| Comgrow T500 | `catalog` | `comgrow-t500` | Registry |
| CONSTRUCT3D Construct 1 | `catalog` | `construct3d-construct-1` | Registry |
| CONSTRUCT3D Construct 1 XL | `catalog` | `construct3d-construct-1-xl` | Registry |
| Creality CR-10 | `catalog` | `creality-cr-10` | Registry |
| Creality CR-10 Max | `catalog` | `creality-cr-10-max` | Registry |
| Creality CR-10 SE | `catalog` | `creality-cr-10-se` | Registry |
| Creality CR-10 Smart | `catalog` | `creality-cr-10-smart` | Registry |
| Creality CR-10 Smart Pro | `catalog` | `creality-cr-10-smart-pro` | Registry |
| Creality CR-10 V2 | `creality` | `creality-cr-10-v2` | Registry |
| Creality CR-10 V3 | `creality` | `creality-cr-10-v3` | Registry |
| Creality CR-10S Pro V2 | `catalog` | `creality-cr-10s-pro-v2` | Registry |
| Creality CR-20 Pro | `catalog` | `creality-cr-20-pro` | Registry |
| Creality CR-6 Max | `catalog` | `creality-cr-6-max` | Registry |
| Creality CR-6 SE | `catalog` | `creality-cr-6-se` | Registry |
| Creality CR-M4 | `catalog` | `creality-cr-m4` | Registry |
| Creality CR-M4 SE | `catalog` | `creality-cr-m4-se` | Registry |
| Creality Ender-2 Pro | `catalog` | `creality-ender-2-pro` | Registry |
| Creality Ender-3 | `creality` | `creality-ender-3` | Registry |
| Creality Ender-3 Max | `catalog` | `creality-ender-3-max` | Registry |
| Creality Ender-3 Max Neo | `catalog` | `creality-ender-3-max-neo` | Registry |
| Creality Ender-3 Neo | `catalog` | `creality-ender-3-neo` | Registry |
| Creality Ender-3 Pro | `creality` | `creality-ender-3-pro` | Registry |
| Creality Ender-3 S1 | `creality` | `creality-ender-3-s1` | Registry |
| Creality Ender-3 S1 Plus | `creality` | `creality-ender-3-s1-plus` | Registry |
| Creality Ender-3 S1 Pro | `creality` | `creality-ender-3-s1-pro` | Registry |
| Creality Ender-3 S1 Sonic | `catalog` | `creality-ender-3-s1-sonic` | Registry |
| Creality Ender-3 V2 | `creality` | `creality-ender-3-v2` | Registry |
| Creality Ender-3 V2 Neo | `creality` | `creality-ender-3-v2-neo` | Registry |
| Creality Ender-3 V3 | `creality` | `creality-ender-3-v3` | Registry |
| Creality Ender-3 V3 KE | `creality` | `creality-ender-3-v3-ke` | Registry |
| Creality Ender-3 V3 Plus | `creality` | `creality-ender-3-v3-plus` | Registry |
| Creality Ender-3 V3 SE | `creality` | `creality-ender-3-v3-se` | Registry |
| Creality Ender-3 V4 | `creality` | `creality-ender-3-v4` | Registry |
| Creality Ender-3 V4 Combo | `creality` | `creality-ender-3-v4` | [Shared][Creality combos] |
| Creality Ender-5 | `creality` | `creality-ender-5` | Registry |
| Creality Ender-5 Max | `creality` | `creality-ender-5-max` | Registry |
| Creality Ender-5 Plus | `creality` | `creality-ender-5-plus` | Registry |
| Creality Ender-5 Pro (2019) | `creality` | `creality-ender-5-pro` | Registry |
| Creality Ender-5 S1 | `creality` | `creality-ender-5-s1` | Registry |
| Creality Ender-5 S1 Sonic | `catalog` | `creality-ender-5-s1-sonic` | Registry |
| Creality Ender-5S | `creality` | `creality-ender-5s` | Registry |
| Creality Ender-6 | `creality` | `creality-ender-6` | Registry |
| Creality Hi | `creality` | `creality-hi` | Registry |
| Creality Hi Combo | `creality` | `creality-hi` | [Shared][Hi Combo] |
| Creality K1 | `creality` | `creality-k1` | Registry |
| Creality K1 CFS-C | `catalog` | `creality-k1-cfs-c` | Registry |
| Creality K1 Max | `creality` | `creality-k1-max` | Registry |
| Creality K1 Max CFS-C | `catalog` | `creality-k1-max-cfs-c` | Registry |
| Creality K1 SE | `catalog` | `creality-k1-se` | Registry |
| Creality K1 SE CFS-C | `catalog` | `creality-k1-se-cfs-c` | Registry |
| Creality K1C | `creality` | `creality-k1c` | Registry |
| Creality K1C CFS-C | `catalog` | `creality-k1c-cfs-c` | Registry |
| Creality K2 | `catalog` | `creality-k2` | Registry |
| Creality K2 Combo | `catalog` | `creality-k2` | [Shared][Creality combos] |
| Creality K2 Plus | `catalog` | `creality-k2-plus` | Registry |
| Creality K2 Plus Combo | `catalog` | `creality-k2-plus` | [Shared][Creality combos] |
| Creality K2 Pro | `catalog` | `creality-k2-pro` | Registry |
| Creality K2 Pro Combo | `catalog` | `creality-k2-pro` | [Shared][Creality combos] |
| Creality K2 SE | `catalog` | `creality-k2-se` | Registry |
| Creality Sermoon D3 | `catalog` | `creality-sermoon-d3` | Registry |
| Creality Sermoon D3 Pro | `catalog` | `creality-sermoon-d3-pro` | Registry |
| Creality Sermoon M300 | `catalog` | `creality-sermoon-m300` | Registry |
| Creality Sermoon V1 | `catalog` | `creality-sermoon-v1` | Registry |
| Creality Sermoon V1 Pro | `catalog` | `creality-sermoon-v1-pro` | Registry |
| Creality SPARKX i7 | `catalog` | `creality-sparkx-i7` | Registry |
| Creality SPARKX i7 Autofill Combo | `catalog` | `creality-sparkx-i7` | [Shared][i7 product options] |
| Creality SPARKX i7 Color Combo | `catalog` | `creality-sparkx-i7` | [Shared][i7 configurations] |
| Cubicon xCeler-I | `catalog` | `cubicon-xceler-i` | Registry |
| Cubicon xCeler-Mini | `catalog` | `cubicon-xceler-mini` | Registry |
| Cubicon xCeler-Plus | `catalog` | `cubicon-xceler-plus` | Registry |

### D

| Printer model or configuration | Driver | Profile ID | Mapping |
|---|---|---|---|
| DeltaMaker 2 | `catalog` | `deltamaker-2` | Registry |
| DeltaMaker 2T | `catalog` | `deltamaker-2t` | Registry |
| DeltaMaker 2XT | `catalog` | `deltamaker-2xt` | Registry |
| Dremel 3D20 | `catalog` | `dremel-3d20` | Registry |
| Dremel 3D40 | `catalog` | `dremel-3d40` | Registry |
| Dremel 3D45 | `catalog` | `dremel-3d45` | Registry |

### E

| Printer model or configuration | Driver | Profile ID | Mapping |
|---|---|---|---|
| Elegoo Centauri | `elegoo` | `elegoo-centauri` | Registry |
| Elegoo Centauri 2 | `catalog` | `elegoo-centauri-2` | Registry |
| Elegoo Centauri Carbon | `elegoo` | `elegoo-centauri-carbon` | Registry |
| Elegoo Centauri Carbon 2 | `catalog` | `elegoo-centauri-carbon-2` | Registry |
| Elegoo Neptune | `catalog` | `elegoo-neptune` | Registry |
| Elegoo Neptune 2 | `elegoo` | `elegoo-neptune-2` | Registry |
| Elegoo Neptune 2D | `elegoo` | `elegoo-neptune-2d` | Registry |
| Elegoo Neptune 2S | `elegoo` | `elegoo-neptune-2s` | Registry |
| Elegoo Neptune 3 | `elegoo` | `elegoo-neptune-3` | Registry |
| Elegoo Neptune 3 Max | `elegoo` | `elegoo-neptune-3-max` | Registry |
| Elegoo Neptune 3 Plus | `elegoo` | `elegoo-neptune-3-plus` | Registry |
| Elegoo Neptune 3 Pro | `elegoo` | `elegoo-neptune-3-pro` | Registry |
| Elegoo Neptune 4 | `elegoo` | `elegoo-neptune-4` | Registry |
| Elegoo Neptune 4 Max | `elegoo` | `elegoo-neptune-4-max` | Registry |
| Elegoo Neptune 4 Plus | `elegoo` | `elegoo-neptune-4-plus` | Registry |
| Elegoo Neptune 4 Pro | `elegoo` | `elegoo-neptune-4-pro` | Registry |
| Elegoo Neptune X | `elegoo` | `elegoo-neptune-x` | Registry |
| Elegoo OrangeStorm Giga | `elegoo` | `elegoo-orangestorm-giga` | Registry |
| Eryone ER20 | `catalog` | `eryone-er20` | Registry |
| Eryone ER20 Klipper | `catalog` | `eryone-er20-klipper` | Registry |

### F

| Printer model or configuration | Driver | Profile ID | Mapping |
|---|---|---|---|
| FELIX Food Double | `catalog` | `felix-printers-felix-food-double` | Registry |
| FELIX Food Single | `catalog` | `felix-printers-felix-food-single` | Registry |
| FELIX Food Switch | `catalog` | `felix-printers-felix-food-switch` | Registry |
| FELIX Pro 3 | `catalog` | `felix-printers-felix-pro-3` | Registry |
| FELIX Pro L 3.0 | `catalog` | `felix-printers-felix-pro-l-3.0` | Registry |
| FELIX Pro XL 3.0 | `catalog` | `felix-printers-felix-pro-xl-3.0` | Registry |
| FELIX Tec 4 | `catalog` | `felix-printers-felix-tec-4` | Registry |
| FlashForge AD5X | `catalog` | `flashforge-ad5x` | Registry |
| FlashForge Adventurer 3 | `catalog` | `flashforge-adventurer-3-series` | Registry |
| FlashForge Adventurer 3 Lite | `flashforge` | `flashforge-adventurer-3-lite` | Registry |
| FlashForge Adventurer 3 Pro | `catalog` | `flashforge-adventurer-3-series` | [Shared][Adventurer 3 manual] |
| FlashForge Adventurer 3 Pro 2 | `catalog` | `flashforge-adventurer-3-series` | [Shared][Pro 2 manual] |
| FlashForge Adventurer 3C | `catalog` | `flashforge-adventurer-3-series` | [Shared][Adventurer family] |
| FlashForge Adventurer 4 | `catalog` | `flashforge-adventurer-4-series` | Registry |
| FlashForge Adventurer 4 Lite | `catalog` | `flashforge-adventurer-4-series` | [Shared][Adventurer family] |
| FlashForge Adventurer 4 Pro | `catalog` | `flashforge-adventurer-4-series` | [Shared][Adventurer family] |
| FlashForge Adventurer 5M | `catalog` | `flashforge-adventurer-5m` | Registry |
| FlashForge Adventurer 5M Pro | `catalog` | `flashforge-adventurer-5m-pro` | Registry |
| FlashForge Adventurer A5 | `catalog` | `flashforge-adventurer-a5` | Registry |
| FlashForge Artemis | `catalog` | `flashforge-artemis` | Registry |
| FlashForge Creator 5 | `catalog` | `flashforge-creator-5` | Registry |
| FlashForge Creator 5 Pro | `catalog` | `flashforge-creator-5-pro` | Registry |
| FlashForge Guider 2s | `catalog` | `flashforge-guider-2s` | Registry |
| FlashForge Guider 3 Ultra | `catalog` | `flashforge-guider-3-ultra` | Registry |
| FlashForge Guider4 | `catalog` | `flashforge-guider4` | Registry |
| FlashForge Guider4 Pro | `catalog` | `flashforge-guider4-pro` | Registry |
| FLSun Q5 | `catalog` | `flsun-q5` | Registry |
| FLSun QQ-S Pro | `catalog` | `flsun-qq-s-pro` | Registry |
| FLSun S1 | `catalog` | `flsun-s1` | Registry |
| FLSun Super Racer (SR) | `catalog` | `flsun-super-racer-sr` | Registry |
| FLSun T1 | `catalog` | `flsun-t1` | Registry |
| FLSun V400 | `catalog` | `flsun-v400` | Registry |
| FlyingBear Ghost 6 | `catalog` | `flyingbear-ghost-6` | Registry |
| FlyingBear Ghost7 | `catalog` | `flyingbear-ghost7` | Registry |
| FlyingBear Reborn3 | `catalog` | `flyingbear-reborn3` | Registry |
| FlyingBear S1 | `catalog` | `flyingbear-s1` | Registry |
| Folgertech FT-5 | `catalog` | `folgertech-ft-5` | Registry |
| Folgertech FT-6 | `catalog` | `folgertech-ft-6` | Registry |
| Folgertech i3 | `catalog` | `folgertech-i3` | Registry |

### G

| Printer model or configuration | Driver | Profile ID | Mapping |
|---|---|---|---|
| Geeetech A10 M | `catalog` | `geeetech-a10-m` | Registry |
| Geeetech A10 Pro | `catalog` | `geeetech-a10-pro` | Registry |
| Geeetech A10 T | `catalog` | `geeetech-a10-t` | Registry |
| Geeetech A20 | `catalog` | `geeetech-a20` | Registry |
| Geeetech A20 M | `catalog` | `geeetech-a20-m` | Registry |
| Geeetech A20 T | `catalog` | `geeetech-a20-t` | Registry |
| Geeetech A30 M | `catalog` | `geeetech-a30-m` | Registry |
| Geeetech A30 Pro | `catalog` | `geeetech-a30-pro` | Registry |
| Geeetech A30 T | `catalog` | `geeetech-a30-t` | Registry |
| Geeetech M1 | `catalog` | `geeetech-m1` | Registry |
| Geeetech Mizar | `catalog` | `geeetech-mizar` | Registry |
| Geeetech Mizar M | `catalog` | `geeetech-mizar-m` | Registry |
| Geeetech Mizar Max | `catalog` | `geeetech-mizar-max` | Registry |
| Geeetech Mizar Pro | `catalog` | `geeetech-mizar-pro` | Registry |
| Geeetech Mizar S | `catalog` | `geeetech-mizar-s` | Registry |
| Geeetech Thunder | `catalog` | `geeetech-thunder` | Registry |
| Ginger G1 | `catalog` | `ginger-additive-ginger-g1` | Registry |
| Goofoo GP1 | `catalog` | `goofoo-gp1` | Registry |
| Goofoo TurboM | `catalog` | `goofoo-turbom` | Registry |
| Goofoo Velo+ | `catalog` | `goofoo-velo-plus` | Registry |
| Goofoo Velo+ Tool | `catalog` | `goofoo-velo-plus-tool` | Registry |

### I

| Printer model or configuration | Driver | Profile ID | Mapping |
|---|---|---|---|
| InfiMech EX | `catalog` | `infimech-ex` | Registry |
| InfiMech EX+APS | `catalog` | `infimech-ex-plus-aps` | Registry |
| InfiMech TX | `catalog` | `infimech-tx` | Registry |
| InfiMech TX Hardened Steel Nozzle | `catalog` | `infimech-tx-hardened-steel-nozzle` | Registry |
| iQ TiQ2 | `catalog` | `iq-tiq2` | Registry |
| iQ TiQ8 | `catalog` | `iq-tiq8` | Registry |

### K

| Printer model or configuration | Driver | Profile ID | Mapping |
|---|---|---|---|
| Kingroon KLP1 | `catalog` | `kingroon-klp1` | Registry |
| Kingroon KP3S 3.0 | `catalog` | `kingroon-kp3s-3.0` | Registry |
| Kingroon KP3S PRO S1 | `catalog` | `kingroon-kp3s-pro-s1` | Registry |
| Kingroon KP3S PRO V2 | `catalog` | `kingroon-kp3s-pro-v2` | Registry |
| Kingroon KP3S V1 | `catalog` | `kingroon-kp3s-v1` | Registry |

### L

| Printer model or configuration | Driver | Profile ID | Mapping |
|---|---|---|---|
| Leapfrog Bolt Pro | `catalog` | `leapfrog-bolt-pro` | Registry |
| Leapfrog Creatr HS | `catalog` | `leapfrog-creatr-hs` | Registry |
| Leapfrog Creatr HS XL | `catalog` | `leapfrog-creatr-hs-xl` | Registry |
| LH Stinger | `catalog` | `lh-stinger` | Registry |
| LH Stinger MMU | `catalog` | `lh-stinger-mmu` | Registry |
| LONGER LK10 | `catalog` | `longer-lk10` | Registry |
| LONGER LK10 Plus | `catalog` | `longer-lk10-plus` | Registry |
| Lulzbot Mini 1 | `catalog` | `lulzbot-mini-1` | Registry |
| Lulzbot Taz 4 or 5 | `catalog` | `lulzbot-taz-4-or-5` | Registry |
| Lulzbot Taz 6 | `catalog` | `lulzbot-taz-6` | Registry |
| Lulzbot Taz Pro Dual | `catalog` | `lulzbot-taz-pro-dual` | Registry |
| Lulzbot Taz Pro S | `catalog` | `lulzbot-taz-pro-s` | Registry |

### M

| Printer model or configuration | Driver | Profile ID | Mapping |
|---|---|---|---|
| M3D Enabler D7500 | `catalog` | `m3d-enabler-d7500` | Registry |
| M3D Enabler D8500 | `catalog` | `m3d-enabler-d8500` | Registry |
| MagicMaker MM BoneKing | `catalog` | `magicmaker-mm-boneking` | Registry |
| MagicMaker MM hj SK | `catalog` | `magicmaker-mm-hj-sk` | Registry |
| MagicMaker MM hqs hj | `catalog` | `magicmaker-mm-hqs-hj` | Registry |
| MagicMaker MM hqs SF | `catalog` | `magicmaker-mm-hqs-sf` | Registry |
| MagicMaker MM slb | `catalog` | `magicmaker-mm-slb` | Registry |
| MakerGear M2 | `catalog` | `makergear-m2` | Registry |
| Mellow M1 | `catalog` | `mellow-m1` | Registry |
| Meltingplot CHX 350 | `catalog` | `meltingplot-chx-350` | Registry |
| Meltingplot MBL 133 | `catalog` | `meltingplot-mbl-133` | Registry |
| Meltingplot MBL 136 | `catalog` | `meltingplot-mbl-136` | Registry |
| Meltingplot MBL 308 | `catalog` | `meltingplot-mbl-308` | Registry |
| Meltingplot MBL 480 | `catalog` | `meltingplot-mbl-480` | Registry |
| Monoprice MP Voxel | `catalog` | `flashforge-adventurer-3-series` | [Shared][Voxel review] |
| Monoprice Voxel Pro | `catalog` | `flashforge-adventurer-4-series` | [Shared][Voxel Pro review] |

### O

| Printer model or configuration | Driver | Profile ID | Mapping |
|---|---|---|---|
| OpenEYE Peacock V2 | `catalog` | `openeye-peacock-v2` | Registry |
| Orca Arena X1 Carbon | `catalog` | `orcaarena-orca-arena-x1-carbon` | Registry |

### P

| Printer model or configuration | Driver | Profile ID | Mapping |
|---|---|---|---|
| Peopoly Magneto X | `catalog` | `peopoly-magneto-x` | Registry |
| Phrozen Arco | `catalog` | `phrozen-arco` | Registry |
| Positron3D The Positron | `catalog` | `positron3d-the-positron` | Registry |
| Pragostroj KINARB 1HB | `catalog` | `pragostroj-kinarb-1hb` | Registry |
| Pragostroj KINARB 2HB | `catalog` | `pragostroj-kinarb-2hb` | Registry |
| Prusa CORE One | `catalog` | `prusa-core-one` | Registry |
| Prusa CORE One HF | `catalog` | `prusa-core-one-hf` | Registry |
| Prusa CORE One INDX 4T | `catalog` | `prusa-core-one-indx-4t` | Registry |
| Prusa CORE One INDX 8T | `catalog` | `prusa-core-one-indx-8t` | Registry |
| Prusa CORE One L | `catalog` | `prusa-core-one-l` | Registry |
| Prusa CORE One L HF | `catalog` | `prusa-core-one-l-hf` | Registry |
| Prusa CORE One MMU3 | `catalog` | `prusa-core-one-mmu3` | Registry |
| Prusa CORE One+ | `catalog` | `prusa-core-one` | [Shared][CORE One compatibility] |
| Prusa CORE One+ HF | `catalog` | `prusa-core-one-hf` | [Shared][CORE One compatibility] |
| Prusa CORE One+ INDX 4T | `catalog` | `prusa-core-one-indx-4t` | [Shared][CORE One compatibility] |
| Prusa CORE One+ INDX 8T | `catalog` | `prusa-core-one-indx-8t` | [Shared][CORE One compatibility] |
| Prusa CORE One+ MMU3 | `catalog` | `prusa-core-one-mmu3` | [Shared][CORE One compatibility] |
| Prusa i3 MK2.5 | `prusa` | `prusa-mk2.5` | Registry |
| Prusa i3 MK2.5S | `prusa` | `prusa-mk2.5s` | Registry |
| Prusa i3 MK2.5S+ (documented modification) | `prusa` | `prusa-mk2.5s` | [Shared][Prusa upgrade guide] |
| Prusa i3 MK2S | `prusa` | `prusa-mk2s` | Registry |
| Prusa i3 MK3 | `prusa` | `prusa-mk3` | Registry |
| Prusa i3 MK3S | `prusa` | `prusa-mk3s` | Registry |
| Prusa i3 MK3S+ | `prusa` | `prusa-mk3s` | [Shared][Prusa driver] |
| Prusa MINI | `prusa` | `prusa-mini` | Registry |
| Prusa MINI IS | `catalog` | `prusa-mini-is` | Registry |
| Prusa MINI+ | `prusa` | `prusa-mini` | [Shared][Prusa driver] |
| Prusa MINI+ IS | `catalog` | `prusa-mini-is` | [Shared][Prusa input shaper] |
| Prusa MK3.5 | `catalog` | `prusa-mk3.5` | Registry |
| Prusa MK3.9 | `prusa` | `prusa-mk3.9` | Registry |
| Prusa MK4 | `prusa` | `prusa-mk4` | Registry |
| Prusa MK4 MMU3 | `catalog` | `prusa-mk4-mmu3` | Registry |
| Prusa MK4 MMU3 HF | `catalog` | `prusa-mk4-mmu3-hf` | Registry |
| Prusa MK4S | `prusa` | `prusa-mk4s` | Registry |
| Prusa MK4S HF | `catalog` | `prusa-mk4s-hf` | Registry |
| Prusa MK4S MMU3 | `catalog` | `prusa-mk4s-mmu3` | Registry |
| Prusa MK4S MMU3 HF | `catalog` | `prusa-mk4s-mmu3-hf` | Registry |
| Prusa XL (single tool) | `prusa` | `prusa-xl` | Registry |
| Prusa XL 2T | `catalog` | `prusa-xl-5t` | [Shared][Prusa XL tool configurations] |
| Prusa XL 5T | `catalog` | `prusa-xl-5t` | Registry |

### Q

| Printer model or configuration | Driver | Profile ID | Mapping |
|---|---|---|---|
| Qidi Q1 Pro | `catalog` | `qidi-q1-pro` | Registry |
| Qidi Q2 | `catalog` | `qidi-q2` | Registry |
| Qidi Q2C | `catalog` | `qidi-q2c` | Registry |
| Qidi X-CF Pro | `catalog` | `qidi-x-cf-pro` | Registry |
| Qidi X-Max | `catalog` | `qidi-x-max` | Registry |
| Qidi X-Max 3 | `catalog` | `qidi-x-max-3` | Registry |
| Qidi X-Max 4 | `catalog` | `qidi-x-max-4` | Registry |
| Qidi X-Plus | `catalog` | `qidi-x-plus` | Registry |
| Qidi X-Plus 3 | `catalog` | `qidi-x-plus-3` | Registry |
| Qidi X-Plus 4 | `catalog` | `qidi-x-plus-4` | Registry |
| Qidi X-Plus 5 | `catalog` | `qidi-x-plus-5` | Registry |
| Qidi X-Smart 3 | `catalog` | `qidi-x-smart-3` | Registry |
| Qidi X-Smart 5 | `catalog` | `qidi-x-smart-5` | Registry |

### R

| Printer model or configuration | Driver | Profile ID | Mapping |
|---|---|---|---|
| Raise3D Pro3 | `catalog` | `raise3d-pro3` | Registry |
| Raise3D Pro3 Plus | `catalog` | `raise3d-pro3-plus` | Registry |
| RatRig V-Cast | `catalog` | `ratrig-v-cast` | Registry |
| RatRig V-Core 3 200 | `catalog` | `ratrig-v-core-3-200` | Registry |
| RatRig V-Core 3 300 | `catalog` | `ratrig-v-core-3-300` | Registry |
| RatRig V-Core 3 400 | `catalog` | `ratrig-v-core-3-400` | Registry |
| RatRig V-Core 3 500 | `catalog` | `ratrig-v-core-3-500` | Registry |
| RatRig V-Core 4 300 | `catalog` | `ratrig-v-core-4-300` | Registry |
| RatRig V-Core 4 400 | `catalog` | `ratrig-v-core-4-400` | Registry |
| RatRig V-Core 4 500 | `catalog` | `ratrig-v-core-4-500` | Registry |
| RatRig V-Core 4 HYBRID 300 | `catalog` | `ratrig-v-core-4-hybrid-300` | Registry |
| RatRig V-Core 4 HYBRID 400 | `catalog` | `ratrig-v-core-4-hybrid-400` | Registry |
| RatRig V-Core 4 HYBRID 500 | `catalog` | `ratrig-v-core-4-hybrid-500` | Registry |
| RatRig V-Core 4 IDEX 300 | `catalog` | `ratrig-v-core-4-idex-300` | Registry |
| RatRig V-Core 4 IDEX 400 | `catalog` | `ratrig-v-core-4-idex-400` | Registry |
| RatRig V-Core 4 IDEX 500 | `catalog` | `ratrig-v-core-4-idex-500` | Registry |
| RatRig V-Minion | `catalog` | `ratrig-v-minion` | Registry |
| re3D Gigabot 4 | `catalog` | `re3d-gigabot-4` | Registry |
| re3D Gigabot 4 XLT | `catalog` | `re3d-gigabot-4-xlt` | Registry |
| re3D GigabotX 2 | `catalog` | `re3d-gigabotx-2` | Registry |
| re3D GigabotX 2 XLT | `catalog` | `re3d-gigabotx-2-xlt` | Registry |
| re3D Terabot 4 | `catalog` | `re3d-terabot-4` | Registry |
| re3D TerabotX 2 | `catalog` | `re3d-terabotx-2` | Registry |
| RH3D E3NG v1.2S | `catalog` | `rh3d-e3ng-v1.2s` | Registry |
| RH3D VIRTU E3 | `catalog` | `rh3d-virtu-e3` | Registry |
| Robo 3D R1 | `catalog` | `robo-3d-r1` | Registry |
| Rolohaun Delta Flyer Refit | `catalog` | `rolohaundesign-rolohaun-delta-flyer-refit` | Registry |
| Rook MK1 LDO | `catalog` | `rolohaundesign-rook-mk1-ldo` | Registry |

### S

| Printer model or configuration | Driver | Profile ID | Mapping |
|---|---|---|---|
| Seckit Go3 | `catalog` | `seckit-go3` | Registry |
| SecKit SK-Tank | `catalog` | `seckit-sk-tank` | Registry |
| SeeMeCNC Artemis 300 | `catalog` | `seemecnc-artemis-300` | Registry |
| SeeMeCNC BOSSdelta 300 | `catalog` | `seemecnc-bossdelta-300` | Registry |
| SeeMeCNC BOSSdelta 500 0505 | `catalog` | `seemecnc-bossdelta-500-0505` | Registry |
| SeeMeCNC BOSSdelta 500 0510 | `catalog` | `seemecnc-bossdelta-500-0510` | Registry |
| SeeMeCNC BOSSdelta 500 0521 | `catalog` | `seemecnc-bossdelta-500-0521` | Registry |
| SeeMeCNC RostockMAX v3.2 | `catalog` | `seemecnc-rostockmax-v3.2` | Registry |
| SeeMeCNC RostockMAX v4 | `catalog` | `seemecnc-rostockmax-v4` | Registry |
| Snapmaker A250 | `catalog` | `snapmaker-a250` | Registry |
| Snapmaker A250 BKit | `catalog` | `snapmaker-a250-bkit` | Registry |
| Snapmaker A250 Dual | `catalog` | `snapmaker-a250-dual` | Registry |
| Snapmaker A250 Dual BKit | `catalog` | `snapmaker-a250-dual-bkit` | Registry |
| Snapmaker A250 Dual QS+B Kit | `catalog` | `snapmaker-a250-dual-qs-plus-b-kit` | Registry |
| Snapmaker A250 Dual QSKit | `catalog` | `snapmaker-a250-dual-qskit` | Registry |
| Snapmaker A250 QS+B Kit | `catalog` | `snapmaker-a250-qs-plus-b-kit` | Registry |
| Snapmaker A250 QSKit | `catalog` | `snapmaker-a250-qskit` | Registry |
| Snapmaker A250T | `catalog` | `snapmaker-a250` | [Shared][Snapmaker fit guide] |
| Snapmaker A250T BKit | `catalog` | `snapmaker-a250-bkit` | [Shared][Snapmaker fit guide] |
| Snapmaker A250T Dual | `catalog` | `snapmaker-a250-dual` | [Shared][Snapmaker fit guide] |
| Snapmaker A250T Dual BKit | `catalog` | `snapmaker-a250-dual-bkit` | [Shared][Snapmaker fit guide] |
| Snapmaker A250T Dual QS+B Kit | `catalog` | `snapmaker-a250-dual-qs-plus-b-kit` | [Shared][Snapmaker fit guide] |
| Snapmaker A250T Dual QSKit | `catalog` | `snapmaker-a250-dual-qskit` | [Shared][Snapmaker fit guide] |
| Snapmaker A250T QS+B Kit | `catalog` | `snapmaker-a250-qs-plus-b-kit` | [Shared][Snapmaker fit guide] |
| Snapmaker A250T QSKit | `catalog` | `snapmaker-a250-qskit` | [Shared][Snapmaker fit guide] |
| Snapmaker A350 | `catalog` | `snapmaker-a350` | Registry |
| Snapmaker A350 BKit | `catalog` | `snapmaker-a350-bkit` | Registry |
| Snapmaker A350 Dual | `catalog` | `snapmaker-a350-dual` | Registry |
| Snapmaker A350 Dual BKit | `catalog` | `snapmaker-a350-dual-bkit` | Registry |
| Snapmaker A350 Dual QS+B Kit | `catalog` | `snapmaker-a350-dual-qs-plus-b-kit` | Registry |
| Snapmaker A350 Dual QSKit | `catalog` | `snapmaker-a350-dual-qskit` | Registry |
| Snapmaker A350 QS+B Kit | `catalog` | `snapmaker-a350-qs-plus-b-kit` | Registry |
| Snapmaker A350 QSKit | `catalog` | `snapmaker-a350-qskit` | Registry |
| Snapmaker A350T | `catalog` | `snapmaker-a350` | [Shared][Snapmaker fit guide] |
| Snapmaker A350T BKit | `catalog` | `snapmaker-a350-bkit` | [Shared][Snapmaker fit guide] |
| Snapmaker A350T Dual | `catalog` | `snapmaker-a350-dual` | [Shared][Snapmaker fit guide] |
| Snapmaker A350T Dual BKit | `catalog` | `snapmaker-a350-dual-bkit` | [Shared][Snapmaker fit guide] |
| Snapmaker A350T Dual QS+B Kit | `catalog` | `snapmaker-a350-dual-qs-plus-b-kit` | [Shared][Snapmaker fit guide] |
| Snapmaker A350T Dual QSKit | `catalog` | `snapmaker-a350-dual-qskit` | [Shared][Snapmaker fit guide] |
| Snapmaker A350T QS+B Kit | `catalog` | `snapmaker-a350-qs-plus-b-kit` | [Shared][Snapmaker fit guide] |
| Snapmaker A350T QSKit | `catalog` | `snapmaker-a350-qskit` | [Shared][Snapmaker fit guide] |
| Snapmaker Artisan | `catalog` | `snapmaker-artisan` | Registry |
| Snapmaker F250 | `catalog` | `snapmaker-a250` | [Shared][Snapmaker fit guide] |
| Snapmaker F250 BKit | `catalog` | `snapmaker-a250-bkit` | [Shared][Snapmaker fit guide] |
| Snapmaker F250 Dual | `catalog` | `snapmaker-a250-dual` | [Shared][Snapmaker fit guide] |
| Snapmaker F250 Dual BKit | `catalog` | `snapmaker-a250-dual-bkit` | [Shared][Snapmaker fit guide] |
| Snapmaker F250 Dual QS+B Kit | `catalog` | `snapmaker-a250-dual-qs-plus-b-kit` | [Shared][Snapmaker fit guide] |
| Snapmaker F250 Dual QSKit | `catalog` | `snapmaker-a250-dual-qskit` | [Shared][Snapmaker fit guide] |
| Snapmaker F250 QS+B Kit | `catalog` | `snapmaker-a250-qs-plus-b-kit` | [Shared][Snapmaker fit guide] |
| Snapmaker F250 QSKit | `catalog` | `snapmaker-a250-qskit` | [Shared][Snapmaker fit guide] |
| Snapmaker F350 | `catalog` | `snapmaker-a350` | [Shared][Snapmaker fit guide] |
| Snapmaker F350 BKit | `catalog` | `snapmaker-a350-bkit` | [Shared][Snapmaker fit guide] |
| Snapmaker F350 Dual | `catalog` | `snapmaker-a350-dual` | [Shared][Snapmaker fit guide] |
| Snapmaker F350 Dual BKit | `catalog` | `snapmaker-a350-dual-bkit` | [Shared][Snapmaker fit guide] |
| Snapmaker F350 Dual QS+B Kit | `catalog` | `snapmaker-a350-dual-qs-plus-b-kit` | [Shared][Snapmaker fit guide] |
| Snapmaker F350 Dual QSKit | `catalog` | `snapmaker-a350-dual-qskit` | [Shared][Snapmaker fit guide] |
| Snapmaker F350 QS+B Kit | `catalog` | `snapmaker-a350-qs-plus-b-kit` | [Shared][Snapmaker fit guide] |
| Snapmaker F350 QSKit | `catalog` | `snapmaker-a350-qskit` | [Shared][Snapmaker fit guide] |
| Snapmaker J1 | `catalog` | `snapmaker-j1` | Registry |
| Snapmaker J1s | `catalog` | `snapmaker-j1` | [Shared][J1 and J1s commands] |
| Snapmaker U1 | `catalog` | `snapmaker-u1` | Registry |
| Sovol SV01 | `catalog` | `sovol-sv01` | Registry |
| Sovol SV01 Pro | `catalog` | `sovol-sv01-pro` | Registry |
| Sovol SV02 | `catalog` | `sovol-sv02` | Registry |
| Sovol SV05 | `catalog` | `sovol-sv05` | Registry |
| Sovol SV06 | `catalog` | `sovol-sv06` | Registry |
| Sovol SV06 ACE | `catalog` | `sovol-sv06-ace` | Registry |
| Sovol SV06 Plus | `catalog` | `sovol-sv06-plus` | Registry |
| Sovol SV06 Plus ACE | `catalog` | `sovol-sv06-plus-ace` | Registry |
| Sovol SV07 | `catalog` | `sovol-sv07` | Registry |
| Sovol SV07 Plus | `catalog` | `sovol-sv07-plus` | Registry |
| Sovol SV08 | `catalog` | `sovol-sv08` | Registry |
| Sovol SV08 MAX | `catalog` | `sovol-sv08-max` | Registry |
| Sovol Zero | `catalog` | `sovol-zero` | Registry |

### T

| Printer model or configuration | Driver | Profile ID | Mapping |
|---|---|---|---|
| Thinker X400 | `catalog` | `eryone-thinker-x400` | Registry |
| Tiertime UP300 HS | `catalog` | `tiertime-up300-hs` | Registry |
| Tiertime UP310 Pro | `catalog` | `tiertime-up310-pro` | Registry |
| Tiertime UP400 Pro | `catalog` | `tiertime-up400-pro` | Registry |
| Tiertime UP600 HS | `catalog` | `tiertime-up600-hs` | Registry |
| Tronxy X5SA 400 Marlin Firmware | `catalog` | `tronxy-x5sa-400-marlin-firmware` | Registry |
| TwoTrees SK1 | `catalog` | `twotrees-sk1` | Registry |
| TwoTrees SP-5 Klipper | `catalog` | `twotrees-sp-5-klipper` | Registry |

### U

| Printer model or configuration | Driver | Profile ID | Mapping |
|---|---|---|---|
| UltiMaker 2 | `catalog` | `ultimaker-2` | Registry |
| UltiMaker 2 extended+ | `catalog` | `ultimaker-2-extended-plus` | Registry |
| UltiMaker 2+ | `catalog` | `ultimaker-2-plus` | Registry |
| Ultimaker Original | `catalog` | `ultimaker-original` | Registry |
| Ultimaker Original+ | `catalog` | `ultimaker-original-plus` | Registry |
| UltiMaker S5 | `catalog` | `ultimaker-s5` | Registry |

### V

| Printer model or configuration | Driver | Profile ID | Mapping |
|---|---|---|---|
| Vivedino Troodon 2.0 - Klipper | `catalog` | `vivedino-troodon-2.0-klipper` | Registry |
| Vivedino Troodon 2.0 - RRF | `catalog` | `vivedino-troodon-2.0-rrf` | Registry |
| Vivedino Xplorer Dual Gantry | `catalog` | `vivedino-xplorer-dual-gantry` | Registry |
| Vivedino Xplorer IDEX | `catalog` | `vivedino-xplorer-idex` | Registry |
| Vivedino Xplorer IQEX | `catalog` | `vivedino-xplorer-iqex` | Registry |
| Vivedino Xplorer Single | `catalog` | `vivedino-xplorer-single` | Registry |
| Volumic EXO42 | `catalog` | `volumic-exo42` | Registry |
| Volumic EXO42 IDRE | `catalog` | `volumic-exo42-idre` | Registry |
| Volumic EXO42 Performance | `catalog` | `volumic-exo42-performance` | Registry |
| Volumic EXO42 Stage 2 | `catalog` | `volumic-exo42-stage-2` | Registry |
| Volumic EXO65 | `catalog` | `volumic-exo65` | Registry |
| Volumic EXO65 IDRE | `catalog` | `volumic-exo65-idre` | Registry |
| Volumic EXO65 Performance | `catalog` | `volumic-exo65-performance` | Registry |
| Volumic EXO65 Stage 2 | `catalog` | `volumic-exo65-stage-2` | Registry |
| Volumic SH65 | `catalog` | `volumic-sh65` | Registry |
| Volumic SH65 IDRE | `catalog` | `volumic-sh65-idre` | Registry |
| Volumic SH65 Performance | `catalog` | `volumic-sh65-performance` | Registry |
| Volumic SH65 Stage 2 | `catalog` | `volumic-sh65-stage-2` | Registry |
| Volumic VS20MK2 | `catalog` | `volumic-vs20mk2` | Registry |
| Volumic VS30MK2 | `catalog` | `volumic-vs30mk2` | Registry |
| Volumic VS30MK3 | `catalog` | `volumic-vs30mk3` | Registry |
| Volumic VS30MK3 Stage 2 | `catalog` | `volumic-vs30mk3-stage-2` | Registry |
| Volumic VS30SC | `catalog` | `volumic-vs30sc` | Registry |
| Volumic VS30SC2 | `catalog` | `volumic-vs30sc2` | Registry |
| Volumic VS30SC2 Performance | `catalog` | `volumic-vs30sc2-performance` | Registry |
| Volumic VS30SC2 Stage 2 | `catalog` | `volumic-vs30sc2-stage-2` | Registry |
| Volumic VS30ULTRA | `catalog` | `volumic-vs30ultra` | Registry |
| Voron 0.1 | `catalog` | `voron-0.1` | Registry |
| Voron 2.4 250 | `catalog` | `voron-2.4-250` | Registry |
| Voron 2.4 300 | `catalog` | `voron-2.4-300` | Registry |
| Voron 2.4 350 | `catalog` | `voron-2.4-350` | Registry |
| Voron Switchwire 250 | `catalog` | `voron-switchwire-250` | Registry |
| Voron Trident 250 | `catalog` | `voron-trident-250` | Registry |
| Voron Trident 300 | `catalog` | `voron-trident-300` | Registry |
| Voron Trident 350 | `catalog` | `voron-trident-350` | Registry |
| Voxelab Aquila X2 | `catalog` | `voxelab-aquila-x2` | Registry |
| Vzbot 235 AWD | `catalog` | `vzbot-235-awd` | Registry |
| Vzbot 330 AWD | `catalog` | `vzbot-330-awd` | Registry |

### W

| Printer model or configuration | Driver | Profile ID | Mapping |
|---|---|---|---|
| Wanhao D12-300 | `catalog` | `wanhao-d12-300` | Registry |
| Wanhao D9-300 MK1 | `catalog` | `wanhao-d9-300-mk1` | Registry |
| Wanhao D9-300 MK1 BLTouch kit | `catalog` | `wanhao-d9-300-mk1-bltouch-kit` | Registry |
| Wanhao D9-300 MK2 | `catalog` | `wanhao-d9-300-mk2` | Registry |
| Wanhao D9-300 MK3 | `catalog` | `wanhao-d9-300-mk3` | Registry |
| Wanhao D9-400 MK1 | `catalog` | `wanhao-d9-400-mk1` | Registry |
| Wanhao D9-400 MK1 BLTouch kit | `catalog` | `wanhao-d9-400-mk1-bltouch-kit` | Registry |
| Wanhao D9-400 MK2 | `catalog` | `wanhao-d9-400-mk2` | Registry |
| Wanhao D9-400 MK3 | `catalog` | `wanhao-d9-400-mk3` | Registry |
| Wanhao D9-500 MK1 | `catalog` | `wanhao-d9-500-mk1` | Registry |
| Wanhao D9-500 MK1 BLTouch kit | `catalog` | `wanhao-d9-500-mk1-bltouch-kit` | Registry |
| Wanhao D9-500 MK2 | `catalog` | `wanhao-d9-500-mk2` | Registry |
| Wanhao D9-500 MK3 | `catalog` | `wanhao-d9-500-mk3` | Registry |
| Wanhao France D12 230 PRO M2 DIRECT | `catalog` | `wanhao-france-d12-230-pro-m2-direct` | Registry |
| Wanhao France D12 230 PRO M2 MONO DUAL | `catalog` | `wanhao-france-d12-230-pro-m2-mono-dual` | Registry |
| Wanhao France D12 230 PRO M2 MONO DUAL PoopTool | `catalog` | `wanhao-france-d12-230-pro-m2-mono-dual-pooptool` | Registry |
| Wanhao France D12 230 PRO SMARTPAD DIRECT | `catalog` | `wanhao-france-d12-230-pro-smartpad-direct` | Registry |
| Wanhao France D12 230 PRO SMARTPAD MONO DUAL | `catalog` | `wanhao-france-d12-230-pro-smartpad-mono-dual` | Registry |
| Wanhao France D12 230 PRO SMARTPAD MONO DUAL PoopTool | `catalog` | `wanhao-france-d12-230-pro-smartpad-mono-dual-pooptool` | Registry |
| Wanhao France D12 300 PRO M2 DIRECT | `catalog` | `wanhao-france-d12-300-pro-m2-direct` | Registry |
| Wanhao France D12 300 PRO M2 MONO DUAL | `catalog` | `wanhao-france-d12-300-pro-m2-mono-dual` | Registry |
| Wanhao France D12 300 PRO M2 MONO DUAL PoopTool | `catalog` | `wanhao-france-d12-300-pro-m2-mono-dual-pooptool` | Registry |
| Wanhao France D12 300 PRO SMARTPAD DIRECT | `catalog` | `wanhao-france-d12-300-pro-smartpad-direct` | Registry |
| Wanhao France D12 300 PRO SMARTPAD MONO DUAL | `catalog` | `wanhao-france-d12-300-pro-smartpad-mono-dual` | Registry |
| Wanhao France D12 300 PRO SMARTPAD MONO DUAL PoopTool | `catalog` | `wanhao-france-d12-300-pro-smartpad-mono-dual-pooptool` | Registry |
| Wanhao France D12 500 PRO M2 DIRECT | `catalog` | `wanhao-france-d12-500-pro-m2-direct` | Registry |
| Wanhao France D12 500 PRO M2 MONO DUAL | `catalog` | `wanhao-france-d12-500-pro-m2-mono-dual` | Registry |
| Wanhao France D12 500 PRO M2 MONO DUAL PoopTool | `catalog` | `wanhao-france-d12-500-pro-m2-mono-dual-pooptool` | Registry |
| Wanhao France D12 500 PRO SMARTPAD DIRECT | `catalog` | `wanhao-france-d12-500-pro-smartpad-direct` | Registry |
| Wanhao France D12 500 PRO SMARTPAD MONO DUAL | `catalog` | `wanhao-france-d12-500-pro-smartpad-mono-dual` | Registry |
| Wanhao France D12 500 PRO SMARTPAD MONO DUAL PoopTool | `catalog` | `wanhao-france-d12-500-pro-smartpad-mono-dual-pooptool` | Registry |
| WEMAKE3D PhoenixProV1 | `catalog` | `wemake3d-phoenixprov1` | Registry |
| WEMAKE3D TinyBotV1 | `catalog` | `wemake3d-tinybotv1` | Registry |
| WonderMaker ZR | `catalog` | `wondermaker-zr` | Registry |
| WonderMaker ZR Ultra | `catalog` | `wondermaker-zr-ultra` | Registry |
| WonderMaker ZR Ultra S | `catalog` | `wondermaker-zr-ultra-s` | Registry |

### Z

| Printer model or configuration | Driver | Profile ID | Mapping |
|---|---|---|---|
| Z-Bolt S1000 | `catalog` | `z-bolt-s1000` | Registry |
| Z-Bolt S1000 Dual | `catalog` | `z-bolt-s1000-dual` | Registry |
| Z-Bolt S300 | `catalog` | `z-bolt-s300` | Registry |
| Z-Bolt S300 Dual | `catalog` | `z-bolt-s300-dual` | Registry |
| Z-Bolt S400 | `catalog` | `z-bolt-s400` | Registry |
| Z-Bolt S400 Dual | `catalog` | `z-bolt-s400-dual` | Registry |
| Z-Bolt S600 | `catalog` | `z-bolt-s600` | Registry |
| Z-Bolt S600 Dual | `catalog` | `z-bolt-s600-dual` | Registry |
| Z-Bolt S800 Dual | `catalog` | `z-bolt-s800-dual` | Registry |

## Additional registry entries

These profiles sit outside the headline count. Generic templates cover user-configured machines. Belt profiles allow preview. RatRig copy and mirror presets refer to machines already listed above.

| Registry entry | Profile ID | Scope |
|---|---|---|
| Generic Belt Printer | `generic-belt-printer` | Preview only |
| Generic Klipper Printer | `generic-klipper-printer` | Generic export template |
| Generic Marlin Printer | `generic-marlin-printer` | Generic export template |
| Generic Repetier Printer | `generic-repetier-printer` | Generic export template |
| Generic ToolChanger Printer | `generic-toolchanger-printer` | Generic export template |
| IdeaFormer IR3 V2 | `ideaformer-ir3-v2` | Preview only |
| Printcepts BabyBelt Pro | `printcepts-babybelt-pro` | Preview only |
| RatRig V-Core 4 IDEX 300 COPY MODE | `ratrig-v-core-4-idex-300-copy-mode` | Alternate mode preset, tool 0 export |
| RatRig V-Core 4 IDEX 300 MIRROR MODE | `ratrig-v-core-4-idex-300-mirror-mode` | Alternate mode preset, tool 0 export |
| RatRig V-Core 4 IDEX 400 COPY MODE | `ratrig-v-core-4-idex-400-copy-mode` | Alternate mode preset, tool 0 export |
| RatRig V-Core 4 IDEX 400 MIRROR MODE | `ratrig-v-core-4-idex-400-mirror-mode` | Alternate mode preset, tool 0 export |
| RatRig V-Core 4 IDEX 500 COPY MODE | `ratrig-v-core-4-idex-500-copy-mode` | Alternate mode preset, tool 0 export |
| RatRig V-Core 4 IDEX 500 MIRROR MODE | `ratrig-v-core-4-idex-500-mirror-mode` | Alternate mode preset, tool 0 export |
| RepRapFirmware DIY | `reprap-generic` | Generic export template |

[A1 Combo documentation]: https://cdn1.bambulab.com/documentation/quick-start-b5f1a684f77/A1%20Combo%20Quick%20Start_V0%28EN%29.pdf
[A1 mini Combo documentation]: https://cdn1.bambulab.com/documentation/Quick%20Start%20Guide%20for%20A1%20mini%20Combo.pdf
[A2L Combo documentation]: https://blog.bambulab.com/bambu-lab-a2l-creative-playground-extra-large/
[Adventurer 3 manual]: https://en.fss.flashforge.com/10000/software/2ff1e48618315861cfee296866c0392a.pdf
[Adventurer family]: src/drivers/flashforge.rs
[Anycubic comparison]: https://store.anycubic.com/pages/3d-printer-compare
[Anycubic models]: https://store.anycubic.com/products/cutter
[CORE One compatibility]: https://blog.prusa3d.com/exploring-core-one-new-features-upgrades-indx_128466/
[Creality combos]: https://store.creality.com/collections/for-multi-color-printing
[H2C Laser Full Combo documentation]: https://forum.bambulab.com/t/bambu-h2c-the-full-reveal-is-here/209312
[H2D AMS Combo documentation]: https://blog.bambulab.com/bambu-lab-launches-h2d-to-rethink-personal-manufacturing/
[H2D Laser Full Combo documentation]: https://blog.bambulab.com/bambu-lab-launches-h2d-to-rethink-personal-manufacturing/
[H2S AMS Combo documentation]: https://blog.bambulab.com/h2s-the-ultimate-single-nozzle-3d-printer-now-bigger-than-ever/
[H2S Laser Full Combo documentation]: https://blog.bambulab.com/h2s-the-ultimate-single-nozzle-3d-printer-now-bigger-than-ever/
[Hi Combo]: https://www.creality.com/products/creality-hi-combo
[J1 and J1s commands]: https://wiki.snapmaker.cn/en/Snapmaker_Luban/manual/j1_j1s_supported_gcode_references
[P1S Combo documentation]: https://cdn1.bambulab.com/documentation/quick-start-0fa3c8ddd3d3f/P1S%20Combo/English%20version-Quick%20Start%20Guide%20for%20P1S-Combo.pdf
[P2S Combo documentation]: https://blog.bambulab.com/the-icon-redefined-meet-the-p2s-a-completely-reengineered-version-of-the-ultra-productive-p1-series/
[Pro 2 manual]: https://en.fss.flashforge.com/10000/software/0195d9c78d64913accfdc8a63e88454c.pdf
[Prusa XL tool configurations]: https://github.com/prusa3d/PrusaSlicer-settings/blob/master/live/PrusaResearch/1.11.7.ini#L20948
[Prusa driver]: src/drivers/prusa.rs
[Prusa input shaper]: https://help.prusa3d.com/article/input-shaper-core-one-mk4-s-mk3-9-s-mk3-5-s-xl-mini_451816
[Prusa upgrade guide]: https://help.prusa3d.com/article/upgrading-mk2-s-and-mk2-5-s-to-mk2-5s_200009
[Snapmaker fit guide]: https://www.snapmaker.com/en/snapmaker-2/specs-at/
[Voxel Pro review]: https://www.tomshardware.com/reviews/monoprice-voxel-pro
[Voxel review]: https://all3dp.com/1/monoprice-mp-voxel-review-3d-printer-specs/
[X1 Carbon Combo documentation]: https://cdn1.bambulab.com/documentation/Quick%20Start%20Guide%20for%20X1%20Combo%26X1-Carbon%20Combo-v1.pdf
[X1 Combo documentation]: https://cdn1.bambulab.com/documentation/Quick%20Start%20Guide%20for%20X1%20Combo%26X1-Carbon%20Combo-v1.pdf
[X2D Combo documentation]: https://blog.bambulab.com/first-time-together-makerworld-makers-from-across-the-u-s-meet-in-san-jose/
[i7 configurations]: https://forum.creality.com/t/sparkx-i7-faq/49357
[i7 product options]: https://store.creality.com/eu/blogs/news/creality-sparkx-i7-combo-new-arrival
