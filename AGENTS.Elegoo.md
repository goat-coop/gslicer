# Elegoo Printers — G-Code Dialects, Quirks & Network Protocols (`AGENTS.Elegoo.md`)

> **Scope:** Research reference for adding Elegoo FDM 3D printers to GSlicer. Covers G-code dialects, start/end sequences, bed-zone and fan quirks, thumbnail formats, network print protocols (Moonraker and SDCP 3.0), and terminal/shell access. Written so an implementing agent does not need to redo the research.
>
> **Sources and confidence.** Every fact is tagged:
> - **[Slicer]** from documented OrcaSlicer / ElegooSlicer / PrusaSlicer / Cura Elegoo machine profiles and post-processing plugins. High confidence.
> - **[Spec]** from Elegoo specifications, Klipper/Moonraker docs, or documented SDCP 3.0 protocol schemas. High confidence.
> - **[Web]** from community wikis (OpenCentauri, OpenNept4une), GitHub issues, and user reports. Medium confidence; verify on hardware where critical.
> - **[Unverified]** an inference. Test before relying on it.
>
> Nothing here is tested on hardware. No code was changed.

---

## 1. Three Generations, Three Architectures

Do not treat "Elegoo" as a single profile. Elegoo FDM printers span **three distinct firmware and protocol families**:

| Gen | Representative Printers | Firmware / Controller | G-Code Flavor | Network & Upload Protocol | Terminal / Shell Access |
|---|---|---|---|---|---|
| **A. Marlin / Robin Nano** | Neptune 2, 2S, 2D, X; **Neptune 3, 3 Pro, 3 Plus, 3 Max** | Elegoo Marlin on ZNP / MKS Robin Nano (32-bit) | `marlin2` / `marlin` | **None** (USB serial + SD/TF card; optional ESP-01 Wi-Fi on some Neptune 2) | USB serial (`115200` baud); no Linux shell |
| **B. Elegoo Klipper + Moonraker** | **Neptune 4, 4 Pro, 4 Plus, 4 Max**; **OrangeStorm Giga** | Elegoo-modified Klipper + Moonraker on MKS / RK-series Linux host | `klipper` | **Moonraker HTTP/WS (`:7125`)**, Fluidd/Mainsail web UI (`:80`) | **SSH (`:22`)** (`mks`/`makerbase` or `elegoo`/`giga3dp`) |
| **C. Elegoo OS / SDCP 3.0** | **Centauri**, **Centauri Carbon** *(+ CC2)* | Closed-source Chitu/CBD-Tech Klipper derivative | `klipper` (macro-wrapped) | **SDCP 3.0**: UDP discovery (`:3000`), WebSocket + HTTP upload (`:3030`) | **Locked on stock**; root SSH only via OpenCentauri / COSMOS |

*(Out of GSlicer FDM scope: Mars, Saturn, and Jupiter MSLA resin printers print `.goo`/`.ctb` files and share the SDCP 3.0 network protocol.)*

---

## 2. Complete Elegoo FDM Printer Matrix

| Model | Build Volume (X × Y × Z mm) | Gen | Extruders | Bed / Zone Notes | Key Quirks |
|---|---|---|---|---|---|
| **Neptune 2 / 2S** | `220 × 220 × 250` | A | 1× | Single bed | Silent board on 2S; custom TFT serial screen |
| **Neptune 2D** | `220 × 220 × 250` | A | 2× (`T0`/`T1`) | Single bed | Dual-extruder (`T0`/`T1`); strict soft-endstop bounds |
| **Neptune X** | `220 × 220 × 300` | A | 1× | Single bed | CoreXY kinematics; Marlin |
| **Neptune 3** | `220 × 220 × 280` | A | 1× | Single bed | Requires `M420 S1` after `G28` |
| **Neptune 3 Pro** | `225 × 225 × 280` | A | 1× Direct | Single bed | `M420 S1` after `G28`; `;simage:` / `;gimage:` thumbnails |
| **Neptune 3 Plus** | `320 × 320 × 400` | A | 1× Direct | Single bed | `M420 S1` after `G28`; `;simage:` / `;gimage:` thumbnails |
| **Neptune 3 Max** | `420 × 420 × 500` | A | 1× Direct | Large single bed | Slow bed heat-up can trip thermal protection; `M303` often locked |
| **Neptune 4** | `225 × 225 × 265` | B | 1× Direct | Single bed | Klipper; rear aux fan bar; `M104 S140` preheat before `G28` |
| **Neptune 4 Pro** | `225 × 225 × 265` | B | 1× Direct | **2-zone bed** (inner + outer) | Outer zone ignored by standard `M140`/`M190` in mainline/Orca |
| **Neptune 4 Plus** | `320 × 320 × 385` | B | 1× Direct | Single bed | Klipper + Moonraker `:7125` |
| **Neptune 4 Max** | `420 × 420 × 480` | B | 1× Direct | Single bed | Klipper + Moonraker `:7125` |
| **OrangeStorm Giga** | `800 × 800 × 1000` | B | 1× (up to **4×** optional) | **4-zone bed (`T0`–`T3`)** | ~1.5–1.6 kW peak draw; stagger bed zones to avoid tripping 15A breakers |
| **Centauri / Centauri Carbon** | `256 × 256 × 256` | C | 1× CoreXY | Single bed | `PRINT_START` macro; `M106 P...` fans; poop-chute purge; SDCP 3.0 `:3030` |

---

## 3. Gen A: Marlin Series Quirks (Neptune 2 / 3)

### 3.1 Start & End G-Code
On Elegoo's Marlin builds, **`G28` clears the active bed-leveling mesh**. The slicer must explicitly restore it with `M420 S1` after homing. [Slicer]

```gcode
M900 K0                                        ; Disable/set Linear Advance
G90                                            ; Absolute positioning
M83                                            ; Relative extrusion
M140 S[first_layer_bed_temperature]
M104 S140                                      ; Anti-ooze preheat before homing
M190 S[first_layer_bed_temperature]
G28                                            ; Home all axes (clears mesh)
M420 S1                                        ; Re-enable stored ABL mesh
G1 Z50 F240
G1 X2 Y10 F3000
M104 S[first_layer_temperature]
M109 S[first_layer_temperature]
; Prime line
G1 Z0.28 F240
G92 E0
G1 Y140 E10 F1500
G1 X2.3 F5000
G92 E0
G1 Y10 E10 F1200
G92 E0
```

### 3.2 Marlin Firmware & Screen Quirks
- **Touchscreen serial protocol:** Neptune 2S, 2D, and 3 series use a custom serial TFT protocol (DWIN/MKS-style) rather than standard Marlin 12864 displays. Upstream Marlin builds leave the screen blank unless Elegoo's `TFT_COLOR_UI` / ZNP Robin Nano patches are used. [Web]
- **Neptune 3 Max thermal protection:** The `420 × 420 mm` bed heats slowly; stock firmware often locks `M303` (bed PID autotune) and can trigger false-positive thermal runaway errors if `BED_CHECK_INTERVAL` / hysteresis are too tight. [Web]
- **Soft endstops:** Moves near `X_BED_SIZE` / `Y_BED_SIZE` with probe offsets can trigger `Min/Max Endstop Triggered` halts if prime lines sit at `X0` or `Y0`. Keep prime lines inset (e.g., `X2..X10`). [Slicer]
- **Thumbnails (`ColPic`):** Stock Marlin touchscreens ignore standard `; thumbnail begin ...` base64 PNG blocks. They expect Elegoo's proprietary **`ColPic`** (`libColPic`) encoded blocks under `;simage:` (small preview) and `;gimage:` (e.g. `200×200` large preview) at the top of the `.gcode` file. Community tools (`ElegooNeptuneThumbnailPrusaMod`) convert standard PNG thumbnails into `simage`/`gimage`. [Web]

---

## 4. Gen B: Elegoo Klipper + Moonraker (Neptune 4 & OrangeStorm Giga)

### 4.1 Neptune 4 / 4 Plus / 4 Max G-Code
Standard OrcaSlicer profiles emit inline Klipper G-code (rather than a single `START_PRINT` macro) on stock Neptune 4 firmware: [Slicer]

```gcode
; Start G-code
M220 S100
M221 S100
M140 S[bed_temperature_initial_layer_single]
M104 S140                                      ; Temporary non-ooze temp
G90
G28
M190 S[bed_temperature_initial_layer_single]
M109 S[nozzle_temperature_initial_layer]
G92 E0
G1 Z5.0 F3000
G1 X10.1 Y20 Z0.28 F5000.0
G1 X10.1 Y140.0 Z0.28 F1500.0 E15
G1 X10.4 Y140.0 Z0.28 F5000.0
G1 X10.4 Y20 Z0.28 F1500.0 E30
G92 E0
G1 Z2.0 F3000
```

```gcode
; End G-code
G91
G1 E-2 F2700
G1 E-8 X5 Y5 Z3 F3000
G90
G1 X10 Y{print_bed_max[1]*0.8} F6000
M106 S0
M104 S0
M140 S0
M84 X Y E                                      ; Keep Z enabled to avoid gantry drop
```

**Neptune 4 Quirks:**
- **Mesh loading desync:** Elegoo's touchscreen saves meshes under profile names (such as `default`, `6`, or `11`). Mixing touchscreen calibration with console `BED_MESH_CALIBRATE` can leave prints running without an active mesh unless `BED_MESH_PROFILE LOAD=default` (or the active profile name) is called explicitly. [Web]
- **Neptune 4 Pro Dual-Zone Bed:** The 4 Pro splits the bed into an inner zone (`heater_bed`) and an outer zone (`heater_bed1` / `[heater_generic]`). Standard `M140`/`M190` only heats the inner zone in OrcaSlicer/mainline Klipper unless custom `printer.cfg` macros inspect `first_layer_print_min`/`max` and enable the outer zone. [Web]
- **Auxiliary Fan (`M106 P2`):** Stock Klipper does not parse `M106 P<index>` natively. Independent control of the rear/side aux fan bar requires `[fan_generic aux_fan]` + an `M106` macro override in `printer.cfg` (or Elegoo's stock config). [Web]
- **Thumbnails:** Fluidd/Mainsail web UIs use standard `96x96` and `300x300` PNG thumbnails. The physical Neptune 4 touchscreen still requires `ColPic` (`;simage:` / `;gimage:`) conversion on stock firmware. [Slicer] [Web]

### 4.2 OrangeStorm Giga (`800 × 800 × 1000 mm`) Quirks

The OrangeStorm Giga is a Klipper + Moonraker machine with three major hardware-driven G-code quirks:

1. **4-Zone Heated Bed (`T0`–`T3`):**
   - The `800 × 800 mm` bed is split into four independent quadrants (`T0`–`T3`, mapped to `heater_bed`, `heater_bed1`, `heater_bed2`, `heater_bed3` in `printer.cfg`). [Spec] [Web]
   - Elegoo's `printer.cfg` overrides `M140` and `M190` to accept a **`T<0..3>`** parameter (`M140 T1 S60`, `M190 T1 S60`) via `SET_HEATER_TEMPERATURE` and `TEMPERATURE_WAIT`. [Web]
   - **Stray global `M140` hazard:** Layer-change or filament scripts emitting a bare `M140 S...` without `T` can reset or re-enable unintended bed zones mid-print. [Web]
2. **Breaker & Power Draw Staggering:**
   - Heating all 4 quadrants + hotend simultaneously draws ~1500–1600 W+ and **trips standard 15 A household breakers**. [Web]
   - **Mitigation:** Stagger zone heating in `PRINT_START` (heat `T0`/`T1` with `M190`, then `T2`/`T3`) and turn off unused quadrants (`M140 T<x> S0`) when printing small parts in one corner. [Web]
3. **Thermal Expansion, Mesh & Multi-Head (up to 4 toolheads):**
   - Home (`G28`) **after** the bed reaches target temperature; use adaptive meshing (`BED_MESH_CALIBRATE` / KAMP) because an 800 mm bed warps noticeably with temperature. [Web]
   - Multi-head setups (up to 4 heads on one X rail) use `T0`–`T3` / `ACTIVATE_EXTRUDER` macros and require strict X-spacing guards so adjacent carriages do not collide. [Web]
   - Enable `[exclude_object]` in `printer.cfg` + Moonraker for multi-part plates. [Spec] [Web]
   - **Huge G-code files:** 100+ MB G-code files can stall Moonraker's metadata/thumbnail parser; keep embedded thumbnails compact. [Web]

### 4.3 Moonraker Network Protocol (`:7125`)
Used by all Gen B printers (Neptune 4 series and OrangeStorm Giga): [Spec]
- **Upload G-code:** `POST http://<ip>:7125/server/files/upload` (`multipart/form-data`, `file` field).
- **Start Print:** `POST http://<ip>:7125/printer/print/start?filename=<name>` (or combine with `print=true` in upload).
- **Status / Control:** JSON-RPC over WebSocket `ws://<ip>:7125/websocket` or REST `/printer/objects/query`.

---

## 5. Gen C: Centauri Carbon & SDCP 3.0

### 5.1 Firmware & G-Code Quirks
The Centauri Carbon (`256 × 256 × 256 mm` CoreXY) runs a closed-source Chitu/CBD-Tech derivative of Klipper. [Web]

- **Start G-Code Contract:** OrcaSlicer / ElegooSlicer profiles suppress default heating and delegate to `PRINT_START`: [Slicer]
  ```gcode
  M104 S0
  M140 S0
  SET_PRINT_STATS_INFO TOTAL_LAYER=[total_layer_count]
  PRINT_START EXTRUDER=[first_layer_temperature] BED=[first_layer_bed_temperature] CHAMBER=[chamber_temperature]
  ```
- **Raw Klipper fallback:** If bypassing `PRINT_START`, preheat nozzle to `M104 S140` before `G28`, turn fans off (`M106 S0`), and use `BED_MESH_CALIBRATE ADAPTIVE=1` instead of Marlin `G29`. [Slicer] [Web]
- **Known G-Code Quirks:**
  - **Cool Plate / B-side `M190` bug:** Some stock start templates hardcode a `60°C` `M190` wait during bed mesh probing instead of using `[bed_temperature_initial_layer_single]`. [Web]
  - **Fan indices (`M106 P...`):** Uses `M106 P<index>` to control part cooling, auxiliary, and chamber fans independently. [Slicer] [Web]
  - **Buffer sync (`M400`) & Poop Chute:** Emits `M400` before temperature changes or toolhead moves to the rear/side wipe & poop-chute coordinates (`G1 X... Y...`). [Slicer] [Web]
  - **Progress (`M73`):** Emits `M73 P<percent> R<remaining_mins>` for touchscreen progress display. [Slicer]
  - **Slicer mismatch halts:** Cross-importing profiles with unrecognized header variables can cause the printer to run only the purge line and halt. [Web]

### 5.2 SDCP 3.0 Network Protocol (Smart Device Control Protocol)
Used by Centauri Carbon (and modern Elegoo resin printers) instead of Moonraker: [Spec] [Web]

1. **Discovery (UDP `3000`):**
   - Broadcast (or unicast) ASCII `M99999` to UDP port `3000`.
   - Printer replies with JSON containing `MainboardIP`, `MainboardID` (16/32-char hex ID), device name, and protocol version (`3.0.0`).
2. **WebSocket Control (`ws://<MainboardIP>:3030/websocket`):**
   - Unauthenticated on LAN.
   - **60-second idle timeout:** The printer drops idle WebSocket connections after ~45–60 s. Clients must send periodic `Cmd: 0` (status) or `Cmd: 1` (attributes) keepalives. [Web]
   - **Request envelope:**
     ```json
     {
       "Id": "<MainboardID>",
       "T": 1,
       "Topic": "sdcp/request/<MainboardID>",
       "Data": { "Cmd": 0, "Data": {} },
       "TimeStamp": 1710000000,
       "From": 0
     }
     ```
   - **Pushed topics:** `sdcp/status/<MainboardID>` (temps, `CurrentStatus`, layer progress) and `sdcp/attributes/<MainboardID>`.
   - **Key `Cmd` IDs:**
     - `0`: Request status
     - `1`: Request attributes
     - `128`: Start print job (filename / start layer)
     - `129`: Pause print
     - `130`: Stop / cancel print
     - `258`: Retrieve file list (internal / USB)
     - `386`: Toggle camera / RTSP video stream
3. **Chunked File Upload (`POST http://<MainboardIP>:3030/uploadFile/upload`):**
   - Large `.gcode` files are uploaded in **1 MB chunks** via `multipart/form-data`. [Web]
   - Required form fields: `Uuid` (transfer session ID), `Offset` (byte offset of chunk), `TotalSize` (total file bytes), `Check` (`1` or `0` for MD5 verification), `S-File-MD5`, and the file chunk. [Web]
   - Printer transitions `CurrentStatus` to `2` (file transfer) during upload and `8` (checking) before the file appears in the local file list. [Web]

---

## 6. Terminals, Shells & Management Ports

| Gen | Web UI | API / Upload | Terminal / Shell | Notes & Warnings |
|---|---|---|---|---|
| **A (Neptune 2/3)** | None | None (USB/SD) | USB Serial `115200` baud | Custom TFT serial protocol; do not flash generic Marlin. |
| **B (Neptune 4 / Giga)** | Fluidd (`:80`) | Moonraker (`:7125`) | **SSH (`:22`)**: `mks` / `makerbase` (Neptune 4) or `elegoo` / `giga3dp` (Giga, enable Root Device on touchscreen) | **Do not run `apt-get upgrade`** or blind Moonraker self-updates; custom Elegoo configs and MKS packages will break. |
| **C (Centauri Carbon)** | Custom web panel (`:80`) | SDCP 3.0 (`:3030`, UDP `:3000`) | **Locked on stock** | Community firmware (**OpenCentauri / COSMOS**) unlocks root SSH and standard Moonraker access. |

---

## 7. GSlicer Architectural Notes

- **Three profile templates needed:**
  1. `elegoo-marlin` (Gen A): `marlin2` flavor, mandatory `M420 S1` after `G28`, inset prime lines, optional `ColPic` `;simage:` / `;gimage:` thumbnail generator.
  2. `elegoo-klipper` (Gen B): `klipper` flavor, `M104 S140` preheat, `BED_MESH_PROFILE LOAD=default`, `M84 X Y E`, PNG thumbnails (`96x96`, `300x300`) + Moonraker `:7125` uploader.
     - *Giga variant:* Expose 4-zone bed heating (`M140 T0..T3` / `M190 T0..T3`) with staggered warm-up option to prevent 15 A breaker trips, and guard against bare `M140` overrides.
     - *Neptune 4 Pro variant:* Optional dual-zone bed macro parameters (`first_layer_print_min`/`max`).
  3. `elegoo-sdcp` (Gen C — Centauri Carbon): `klipper` flavor with `PRINT_START EXTRUDER=... BED=... CHAMBER=...`, `SET_PRINT_STATS_INFO`, `M106 P...`, `M400` sync, `M73` progress, and an **SDCP 3.0** upload/control client (UDP `:3000` `M99999` + 1 MB chunked `POST :3030/uploadFile/upload` + WebSocket `:3030` with `<60 s` keepalive).
