# FlashForge Printers — Protocol, File Format, & G-Code Reference (`AGENTS.FlashForge.md`)

> **Scope:** Engineering research reference for adding FlashForge printer support to GSlicer. Covers all major FlashForge 3D printer families—with deep dives on the **Adventurer 3 Lite** and **Creator Pro**—detailing hardware variants, network discovery/upload protocols, binary container formats (`.gx`, `.x3g`), coordinate conventions, and G-code dialect quirks.
>
> *No code changes are prescribed here; Section 7 records architectural notes for future GSlicer integration.*

---

## Table of Contents

1. [Generation Taxonomy](#1-generation-taxonomy)
2. [Complete FlashForge Printer Matrix](#2-complete-flashforge-printer-matrix)
3. [Deep Dive: Adventurer 3 & Adventurer 3 Lite](#3-deep-dive-adventurer-3--adventurer-3-lite)
4. [Deep Dive: Creator Pro & Creator Series](#4-deep-dive-creator-pro--creator-series)
5. [Legacy & Mid-Gen ARM Printers Reference](#5-legacy--mid-gen-arm-printers-reference)
6. [Modern Klipper Generation Reference](#6-modern-klipper-generation-reference)
7. [GSlicer Architectural Implications](#7-gslicer-architectural-implications)

---

## 1. Generation Taxonomy

FlashForge 3D printers fall into **four distinct firmware and protocol architectures**. Treating them as a single profile will fail—each family differs in file container, coordinate origin, G-code dialect, and network transport:

| Family | Representative Printers | Controller / Firmware | Native File Format | Origin Convention | Primary Network / Host Protocol |
|---|---|---|---|---|---|
| **1. MightyBoard / Sailfish** | Creator, Creator X, **Creator Pro (original / 2016)**, Creator Max | ATmega1280/2560 MightyBoard + **Sailfish** (v7.7 / v7.8) | **`.x3g`** (via GPX) | **Center `(0, 0)`** | USB-B serial (`115200` baud) **S3G** binary packets (`0xD5`); SD card (FAT32). *(Creator Max adds Wi-Fi)* |
| **2. Legacy & Mid-Gen ARM (`.gx` / TCP `8899`)** | **Adventurer 3 / 3 Lite / 3 Pro / 3C**, Finder 1–3, Dreamer / NX, Inventor I/II/IIS, Guider II/IIS, Adventurer 4/4 Pro, Creator Pro 2, Creator 3/4 | FlashForge 32-bit ARM (Marlin/Sailfish-hybrid G-code parser) | **`.gx`** (`xgcode 1.0`), `.g` | **Center `(0, 0)`** *(except Guider 3+; see matrix)* | **TCP `8899`** (`~M...` CRLF commands + 4112B `0x5A5AA5A5` CRC32 `M28` uploads); UDP discovery `225.0.0.9:19000` / `48899`; MJPEG `:8080` *(CP2 is USB/SD only)* |
| **3. Modern Klipper-Class (HTTP `8898`)** | Adventurer 5M, Adventurer 5M Pro, **AD5X**, Guider 3 / 3 Plus / 3 Ultra | Embedded Linux + Klipper-derived backend | **`.gcode`**, **`.3mf`** / `.gcode.3mf` *(Guider 3 also accepts `.gx`)* | **Center `[-110..+110]`** on AD5M/5MP/AD5X; **Corner `(0,0)`** on Guider 3/3+ | **HTTP `8898`** REST/JSON + `multipart/form-data` (`/uploadGcode` w/ `serialNumber` + `checkCode`); limited legacy **TCP `8899`**; community **Moonraker `7125`** |
| **4. Resin / DLP / WaxJet** *(Out of GSlicer FDM scope)* | Hunter, Foto 6.0 / 8.9 / 9.25 / 13.3, Focus 8.9 / 6K, WaxJet 400–530 | Chitu / TI DLP / proprietary | `.svgx`, `.fdg`, proprietary | Pixel grid | FlashDLPrint / Chitubox / UVtools |

---

## 2. Complete FlashForge Printer Matrix

### 2.1 FDM Printers

| Model | Build Volume (X × Y × Z mm) | Extruders / Max Nozzle | Heated Bed | Origin | Native Format(s) | Network / Ports | Notes & Quirks |
|---|---|---|---|---|---|---|---|
| **Creator / Creator X** | ~`225 × 145 × 150` | 2× Coupled (Mk10) | Yes (`120°C`) | Center `(0,0)` | **`.x3g`** | USB S3G (`115200`), SD | ATmega1280/2560 Sailfish |
| **Creator Pro (2016)** | `227 × 148 × 150` | 2× Coupled (`~34 mm` X offset) | Yes (`120°C`) | Center `(0,0)` | **`.x3g`** | **None** (USB S3G `115200`, FAT32 SD ≤32 GB) | Sailfish v7.7/7.8; A/B extruder axes; GPX `-m fcp` / `-m r1d` |
| **Creator Max** | `227 × 148 × 150` | 2× Coupled | Yes (`120°C`) | Center `(0,0)` | **`.x3g`** | USB, SD, Wi-Fi | Touchscreen + Wi-Fi, still Sailfish `.x3g` |
| **Creator Pro 2** | `200 × 148 × 150` *(Mirror `<80`, Dup `≤95`)* | 2× **IDEX** | Yes | Center `(0,0)` | **`.gx`**, `.g` | **None** (USB / SD only) | 32-bit ARM; `M108 T0`/`T1`; drops `.x3g` |
| **Creator Max 2** | `200 × 148 × 150` | 2× **IDEX** | Yes | Center `(0,0)` | **`.gx`**, `.g` | USB / SD | CP2-class IDEX |
| **Creator 3 / 3 Pro** | `300 × 250 × 200` *(IDEX `133`)* | 2× **IDEX** (`320°C` on Pro) | Yes | Center `(0,0)` | **`.gx`**, `.g`, `.gcode` | Wi-Fi/Eth **TCP `8899`**, Cam `:8080` | `M108 T0`/`T1`, `G28` + `M132` |
| **Creator 4 / 4S** | `400 × 350 × 500` *(IDEX `183`)* | 2× **IIDEX** | Yes + `65°C` chamber | Center `(0,0)` *(FF profiles)* | **`.gx`**, `.g`, `.gcode` | Eth/Wi-Fi **TCP `8899`** | Interchangeable `-F`/`-HT`/`-HS` heads |
| **Finder / Finder 2.0** | `140 × 140 × 140` | 1× (`240°C`) | **No** | Center `(0,0)` | **`.gx`**, `.g` | Wi-Fi (USR `10.10.100.254`) **TCP `8899`**, USB | PLA only; older USB uses `~M601 S0` / 1024B chunks |
| **Finder 3 (3.0)** | `190 × 195 × 200` | 1× Direct (`260°C`) | Yes (`110°C`) | Center `(0,0)` | **`.gx`**, `.gcode`, `.g` | Wi-Fi **TCP `8899`**, USB | Magnetic PEI/glass bed |
| **Dreamer / Dreamer NX** | `230 × 150 × 140` | 2× (`240°C`) / 1× on NX | Yes | Center `(0,0)` | **`.gx`**, `.g` | Wi-Fi (USR) **TCP `8899`**, USB, SD | Requires `M132 X Y Z A B` |
| **Inventor (I)** | `230 × 150 × 160` | 2× MK9 | Yes | Center `(0,0)` | **`.gx`**, `.g` | Wi-Fi **TCP `8899`**, USB | Dreamer-derived dual |
| **Inventor II / IIS** | `150 × 140 × 140` (`Z=150` IIS) | 1× | **No** | Center `(0,0)` | **`.gx`**, `.g` | Wi-Fi **TCP `8899`**, USB | Safety door sensor; IIS adds camera + filter |
| **Adventurer 3 / 3C** | `150 × 150 × 150` | 1× Quick-swap (`240°C`, `265°C` rev) | Yes (`100°C`) | Center `(0,0)` | **`.gx`**, `.g` | Wi-Fi/Eth **TCP `8899`**, Cam `:8080` on 3 (**No cam/runout on 3C**) | `0:/user/` 8 GB storage; binary `M106`/`M107` fan |
| **Adventurer 3 Lite** | `150 × 150 × 150` | 1× Quick-swap (`240°C`) | Yes (`100°C`) | Center `(0,0)` | **`.gx`**, `.g` | Wi-Fi/Eth **TCP `8899`** (**No cam**, **no runout sensor**) | See Section 3 |
| **Adventurer 3 Pro (V2)** | `150 × 150 × 150` | 1× (`265°C` + `240°C` 0.3mm) | Yes (`100°C`) | Center `(0,0)` | **`.gx`**, `.g` | Wi-Fi/Eth **TCP `8899`**, Cam `:8080` | Glass/upgraded magnetic plate |
| **Adventurer 4 / 4 Lite** | `220 × 200 × 250` | 1× (`240/265°C`) | Yes | Center `(0,0)` | **`.gx`**, `.gcode` | Wi-Fi/Eth **TCP `8899`**, Cam `:8080` on 4 (**No cam on 4 Lite**) | 9-pt assisted leveling; HEPA |
| **Adventurer 4 Pro** | `220 × 200 × 250` | 1× (`240/265°C`) | Yes | Center `(0,0)` | **`.gx`**, `.gcode` | Wi-Fi/Eth **TCP `8899`**, Cam `:8080` | 30-pt auto-leveling, PEI, 3-fan head |
| **Guider II / IIS** | `280 × 250 × 300` | 1× (`240°C` / `300°C` IIS) | Yes | Center `(0,0)` | **`.gx`**, `.g` | Wi-Fi/Eth **TCP `8899`**, Cam `:8080` on IIS | Cura requires `Origin at Center` |
| **Guider 3 / 3 Plus** | `300×250×340` / `350×350×600` | 1× CoreXY (`320°C`) | Yes (`120°C`) | **Corner `(0,0)`** | **`.gx`**, `.gcode`, `.g` | LAN **TCP `8899`** / **HTTP `8898`** | Dual ball-screw Z; closed firmware |
| **Guider 3 Ultra** | `330×330×600` *(Dual `300`)* | 2× Lifting (`350°C`) | Yes | *(Discrepancy: Corner `(0,0)` in FlashPrint vs `165,165` center offset in Orca)* | **`.gcode`**, **`.3mf`**, `.gx` | **HTTP `8898`** + **TCP `8899`** | Closed-source Klipper backend (500 mm/s) |
| **Adventurer 5M** | `220 × 220 × 220` | 1× Quick-swap (`280°C`) | Yes | **Center `[-110..+110]`** | **`.gcode`**, **`.3mf`** | **HTTP `8898`** + limited **TCP `8899`** | Open-frame CoreXY (600 mm/s); Forge-X/KlipperMod (`:7125`) |
| **Adventurer 5M Pro** | `220 × 220 × 220` | 1× Quick-swap (`280°C`) | Yes | **Center `[-110..+110]`** | **`.gcode`**, **`.3mf`** | **HTTP `8898`**, Cam `:8080`, **TCP `8899`** | Enclosed + HEPA/carbon; Forge-X/KlipperMod |
| **AD5X** | `220 × 220 × 220` | 1× w/ 4-color **IFS** (`300°C`) | Yes | **Center `[-110..+110]`** | **`.gcode`**, **`.3mf`** | **HTTP `8898`** + limited **TCP `8899`** | Negative X/Y down to `-110` needed for cutter/poop chute; Z-Mod support |

### 2.2 Resin / DLP / WaxJet Printers *(Out of GSlicer FDM Scope)*

| Series / Model | Tech | Build Volume (mm) | Native Format(s) & Notes |
|---|---|---|---|
| **Hunter** | DLP (`62.5 µm`, 1080p) | `120 × 67.5 × 150` | `.svgx` (FlashDLPrint) |
| **Foto 6.0 / 8.9 / 9.25 / 13.3** | Monochrome MSLA | `130×82×155` up to `292×165×400` | `.svgx` (FlashDLPrint) / `.fdg` (Chitubox/Chitu board); Foto 8.9 often requires `.svgx` via UVtools despite Chitubox defaulting to `.fdg` |
| **Focus 8.9 / 6K / Ultra** | Dental MSLA | `192×120×200` / `197×122×200` | `.svgx` (FlashDLPrint) |
| **WaxJet 400 / 410 / 510 / 530** | MultiJet Wax (MJP) | `289×218×150` / `289×207×150` | Proprietary WaxJet software |

---

## 3. Deep Dive: Adventurer 3 & Adventurer 3 Lite

### 3.1 Hardware & Lite Differences
- **Shared Chassis:** Enclosed `150 × 150 × 150 mm` build volume, quick-swap snap-off `0.4 mm` nozzle, removable flexible heated build plate (`100°C` max), `8 GB` internal flash (`0:/user/`), Wi-Fi, Ethernet, and FAT32 USB stick support (`≤8–16 GB` recommended).
- **Adventurer 3 Lite Omissions:** Removes the **built-in HD camera** and **filament runout sensor**, ships with a **240°C** nozzle cap (vs `265°C` on Pro V2 / late-rev nozzles) and smaller starter spool. Identical motion system, `.gx` format, G-code parser, and TCP `8899` network protocol to the standard Adventurer 3.

### 3.2 Network Discovery & TCP Port `8899` Wire Protocol

#### Discovery
- **UDP Multicast `225.0.0.9:19000`** (primary FlashPrint / `FlashForgePrinterApi` discovery; some clients also broadcast to `255.0.0.0` / `255.255.255.255`):
  - Client sends a **16-byte** datagram: bytes `0..3` = client's local IPv4 address (big-endian), bytes `4..5` = magic/port (`0x46 0x50` or `0x46 0x51`), bytes `6..15` = `0x00`. Printer responds unicast with IP, name, and serial/MAC.
- **UDP `48899`** (legacy Hi-Flying / USR Wi-Fi module probe):
  - Sending ASCII `"HF-A11ASSISTHREAD"` discovers older embedded Wi-Fi modules. *(Note: TCP `48899` is sometimes misstated online—control is always **TCP `8899`**.)*

#### Session Framing on TCP `8899`
- **Request:** ASCII string prefixed with `~` (`0x7E`) and terminated with `\r\n`.
- **Response:** `CMD <code_> Received.\r\n` followed by optional payload lines, ending with `ok\r\n` (or `ok.\r\n`).
- **Rule:** Never pipeline commands before receiving `ok`; older firmware daemons drop or hang if commands overlap.

#### Essential TCP `8899` Commands

| Command | Purpose | Typical Response / Notes |
|---|---|---|
| `~M601 S1\r\n` | Claim host control session | Must be sent first (`Control Success.\r\nok\r\n`). Older USB tools use `~M601 S0`. |
| `~M602\r\n` | Release control session | Frees printer back to touchscreen (`Control Release.\r\nok\r\n`). |
| `~M115\r\n` | Machine info | `Machine Type`, `Machine Name`, `Firmware`, `SN`, `X: 150 Y: 150 Z: 150`, `Tool Count: 1`, `Mac Address`. |
| `~M119\r\n` | Endstops & state | `Endstop`, `MachineStatus` (`READY`, `PAUSED`, `BUILDING_FROM_SD`, `MOVING`), `MoveMode`, `CurrentFile`. |
| `~M105\r\n` | Temperatures | `T0:22 /0 B:11/0` (nozzle / target, bed / target). |
| `~M27\r\n` | Print progress | `SD printing byte <cur>/<total>`. |
| `~M114\r\n` | Axis position | `X:0 Y:0 Z:0 A:0 B:0`. |
| `~M650\r\n` | Calibration offsets | Returns stored home/calibration offsets. |
| `~M661\r\n` | List files on `0:/user/` | Works on Adv3/mid-gen; deprecated on AD5M class. |
| `~M146 r<R> g<G> b<B> F0\r\n` | Chamber RGB LED | `r`/`g`/`b` in `0..255`. |
| `~M25` / `~M24` / `~M26\r\n` | Pause / Resume / Cancel | Cancels (`M26`) or controls active SD/internal print. |

### 3.3 File Upload (`~M28` -> Binary Frames -> `~M29`) & Print Trigger

1. **Open file stream:** Send `~M28 <unpadded_byte_size> 0:/user/<filename>\r\n` and wait for `ok`.
   - **Filename limits:** Keep short (**≤ 20–30 chars**, `~36` byte path buffer limit), ASCII `[A-Za-z0-9_-]` only, no spaces or extra dots, ending in `.gx` (or `.g`).
2. **Stream 4,112-byte binary packets** (16-byte header + 4,096-byte payload):

   | Bytes | Size | Endianness | Meaning |
   |---|---|---|---|
   | `0..3` | 4 B | Fixed bytes | Sync magic: `0x5A 0x5A 0xA5 0xA5` |
   | `4..7` | 4 B | **Big-endian** `uint32` | Packet counter (`0, 1, 2, ...`) |
   | `8..11` | 4 B | **Big-endian** `uint32` | Unpadded payload length (`4096`, or remainder `< 4096` on final packet) |
   | `12..15` | 4 B | **Big-endian** `uint32` | Standard **CRC32** over the **unpadded** payload bytes (`length` bytes) |
   | `16..4111` | 4096 B | Raw bytes | File chunk, right-padded with `0x00` to 4096 bytes |

   - Wait for `ok` (or `N0000 ok`) after each packet before sending the next.
3. **Close file stream:** Send `~M29\r\n` and wait for `Done saving file.` + `ok`.
4. **Start print:** Send `~M23 0:/user/<filename>\r\n`.
   - *Firmware quirk:* On many Adventurer 3 firmware versions, `M23` immediately begins printing; on others, send `~M24\r\n` afterwards. Check `~M119` (`BUILDING_FROM_SD`) before blindly issuing `M24`.

> **`.gx` vs `.g` / `.gcode`:** Always generate **`.gx`** for Adventurer 3 / 3 Lite. Raw `.gcode` fails on USB sticks in the touchscreen UI, and while `M28` with `.g` can execute plain-text G-code on some firmware builds (if stripped of `G0`/float temps), `.gx` provides the required container, metadata, and thumbnail reliably across all Adventurer 3 revisions.

### 3.4 Exact `.gx` Binary File Format (`xgcode 1.0`)

All multi-byte integer fields in the **58-byte** (`0x00`–`0x39`) header are **little-endian**.

| Offset (Hex) | Offset (Dec) | Size | Type | Field | Description / Value |
|---|---|---|---|---|---|
| `0x00`–`0x0B` | `0`–`11` | 12 B | ASCII | Magic | `"xgcode 1.0\n\0"` (12 bytes) |
| `0x0C`–`0x0F` | `12`–`15` | 4 B | `int32` | Reserved | `0` |
| `0x10`–`0x13` | `16`–`19` | 4 B | `int32` | `bmp_start` | `58` (`0x3A`) — byte offset of embedded BMP |
| `0x14`–`0x17` | `20`–`23` | 4 B | `int32` | `gcode_start` | `14512` (`0x38B0`) — byte offset of ASCII G-code |
| `0x18`–`0x1B` | `24`–`27` | 4 B | `int32` | `gcode_start2` | `14512` (`0x38B0`) — duplicated G-code offset |
| `0x1C`–`0x1F` | `28`–`31` | 4 B | `int32` | `print_time` | Estimated print time (seconds) |
| `0x20`–`0x23` | `32`–`35` | 4 B | `int32` | `filament_usage_right` | Primary/right extruder filament (mm) |
| `0x24`–`0x27` | `36`–`39` | 4 B | `int32` | `filament_usage_left` | Left extruder filament (mm; `0` on single-nozzle) |
| `0x28`–`0x29` | `40`–`41` | 2 B | `int16` | `multi_extruder` | Extruder mode flags (`0` or `1` for single) |
| `0x2A`–`0x2B` | `42`–`43` | 2 B | `int16` | `layer_height` | Layer height in **microns** (e.g. `200` = `0.20 mm`) |
| `0x2C`–`0x2D` | `44`–`45` | 2 B | `int16` | `indeterminate` | `0` |
| `0x2E`–`0x2F` | `46`–`47` | 2 B | `int16` | `shells` | Perimeter count |
| `0x30`–`0x31` | `48`–`49` | 2 B | `int16` | `print_speed` | Print speed (`mm/s`) |
| `0x32`–`0x33` | `50`–`51` | 2 B | `int16` | `bed_temp` | Bed temperature (`°C`) |
| `0x34`–`0x35` | `52`–`53` | 2 B | `int16` | `right_temp` | Primary/right nozzle temperature (`°C`) |
| `0x36`–`0x37` | `54`–`55` | 2 B | `int16` | `left_temp` | Left nozzle temperature (`°C`; `0` on Adv 3) |
| `0x38`–`0x39` | `56`–`57` | 2 B | `int16` | Sentinel | `0xFEFE` (or `0`) |

- **Note on older secondary blog docs:** One unofficial write-up omitted the trailing `\0` of `"xgcode 1.0\n\0"` (claiming 11 bytes), shifting offsets by 1 byte. Production writers (`GXWriter`, `rust-xgcode`) use the 12-byte magic string ending at `0x0B` so every `int32`/`int16` aligns cleanly and ends at `58` (`0x3A`).
- **Embedded BMP (`0x3A`–`0x38AF`, 14,454 bytes):** Uncompressed **80 × 60, 24-bit RGB Windows BMP** (`14 + 40 + 80 * 3 * 60 = 14,454` bytes; `58 + 14454 = 14512 = 0x38B0`).
- **G-code Payload (`0x38B0`..EOF):** Plain ASCII G-code.

### 3.5 G-Code Dialect & Mandatory Quirks (Adventurer 3 / 3 Lite)

1. **Center-Origin Coordinate System:** `X` in `[-75, +75]`, `Y` in `[-75, +75]`, `Z` in `[0, 150]`.
2. **NO `G0` Moves:** Stock Adventurer 3 firmware ignores or mishandles `G0`. **Emit `G1` for all travel and extrusion moves.**
3. **Integer Temperatures Only + `T0`:** `M104 S205 T0` and `M140 S60 T0`. Float temperatures like `S205.0` can parse as `0`. Always include `T0` (and `M104 S0 T1` in start script).
4. **Mandatory `M132 X Y Z A B` After `G28`:** `G28` clears active offsets; `M132 X Y Z A B` reloads factory Z/XY home offsets from EEPROM. Omitting `M132` risks crashing the nozzle into the bed.
5. **Stabilization & Homing M-Codes:**
   - `M118 X... Y... Z... T0`: Bounding-box extents header (used by FlashPrint for bounds checking).
   - `G161 X Y F3300` / `G162 Z F1800`: Home X/Y to min / send Z to max.
   - `M7 T0` / `M6 T0`: Wait for bed (`M7`) and extruder (`M6`) temperatures (replaces `M190` / `M109`).
   - `M108 T0`: Clear tool wait state after heating.
   - `M651` / `M652`: Case/exhaust fan ON / OFF.
6. **Part Cooling Fan (`M106` / `M107`) is Binary & Unbuffered:**
   - Adventurer 3 hardware/firmware treats `M106` as **ON/OFF only** (ignoring `S<pwm>` duty cycle) and evaluates `M106`/`M107` at parse-time ahead of the motion planner queue.
7. **Extrusion, Units, Comments:** `mm/min` feedrates, `M82` (or `M83` **after** `G90`, because `G90` resets the extruder axis back to absolute mode) + `G92 E0`, `;` comments (keep verbose comments & `N` line numbers off), consistent `\r\n` (or `\n` inside `.gx`).

#### Verified Adventurer 3 Lite Start & End G-Code

```gcode
; --- Adventurer 3 Lite Start G-Code ---
M118 X30.00 Y30.00 Z20.00 T0 ; model bounding extents
M140 S60 T0                  ; bed temp (integer)
M104 S205 T0                 ; nozzle temp (integer)
M104 S0 T1                   ; ensure T1 off
M107                         ; part fan off
G90                          ; absolute XYZ (resets E mode; M82/M83 must follow G90)
M82                          ; absolute extruder
G28                          ; home axes
M132 X Y Z A B               ; MANDATORY: reload EEPROM home offsets
G1 Z50.00 F400               ; drop bed to safe clearance
G161 X Y F3300               ; home XY min
M7 T0                        ; wait for bed
M6 T0                        ; wait for nozzle
M651                         ; chassis fan on
M108 T0                      ; clear tool wait state
G92 E0                       ; zero extruder
```

```gcode
; --- Adventurer 3 Lite End G-Code ---
M104 S0 T0                   ; nozzle off
M140 S0 T0                   ; bed off
G162 Z F1800                 ; lower bed / Z to max
G28 X Y                      ; home XY
M132 X Y A B                 ; recall offsets
M652                         ; chassis fan off
M107                         ; part fan off
G91                          ; relative mode
M18                          ; disable steppers
```

---

## 4. Deep Dive: Creator Pro & Creator Series

### 4.1 Creator Pro (Original / 2016)

#### Hardware & Firmware
- **Controller:** MakerBot MightyBoard Rev E / Rev G derivative (`ATmega2560` on 2016+ units; earliest clones used `ATmega1280` with smaller flash).
- **Firmware:** MakerBot / **Sailfish** (commonly `v7.7` or `v7.8`, e.g. `ff_creatorx-2560_v7.8.0-Pro`).
- **Extruders:** Coupled dual **Mk10** direct-drive on a single fixed carriage; nominal X offset between `T0` (right) and `T1` (left) is **`34.0 mm`** (`33–34 mm`).
- **Build Volume:** **`227 × 148 × 150 mm`** (conservative profiles sometimes list `225 × 145 × 150 mm`). Heated bed up to `120°C`; 3-point leveling standardized on 2016 refresh.
- **Storage & Connectivity:** **No native Wi-Fi.** USB-B serial at **`115200` baud** (bootloader flashing `57600`) and **FAT32** SD card (`≤32 GB`; exFAT/NTFS unsupported). Keep SD filenames short (**≤15–18 chars** to avoid Sailfish LCD menu buffer truncation).

#### `.x3g` Binary Format, S3G Protocol, & GPX Conversion
- The Creator Pro **cannot read `.gcode` or `.gx`**. It executes **`.x3g`** binary motor-step packets (identical wire commands to the **S3G** serial protocol).
- **S3G Serial Framing (`115200` baud):** `0xD5` start byte + 1-byte payload length (`0..255`) + payload (byte 0 = command ID) + 1-byte 8-bit CRC/checksum.
- **GPX (`markwal/GPX`) Converter:**
  - CLI: `gpx [-CFdgilpqrtvw] [-b BAUDRATE] [-c CONFIG] [-e EEPROM_INI] [-f DIAMETER] [-m MACHINE] [-N h|t|ht] [-n SCALE] [-x X] [-y Y] [-z Z] IN [OUT]`
  - Machine flag: **`-m fcp`** (FlashForge Creator Pro on newer GPX) or **`-m r1d`** (Replicator 1 Dual, classic fallback; `cr1d` for clone R1 dual). *Note: `-m cp` is NOT Creator Pro, and `-e` takes an EEPROM `.ini` path, not an extruder offset.*
  - `steps_per_mm` variants seen across `r1d`/`fcp` configs: X/Y `94.117647` (17T GT2, standard `r1d`) or `94.139704` (clone calibration) vs `88.573186` (18T pulley); Z `400.0`; A/B extruders `96.275201`.

#### MakerBot / Sailfish G-Code Dialect (Pre-GPX)
- **Origin:** **Center `(0, 0)`** (`X: -113.5..+113.5`, `Y: -74..+74`, `Z: 0..150`).
- **Axes:** Sailfish names extruders **`A`** (`T0` right) and **`B`** (`T1` left). GPX maps `E` moves to `A` or `B` based on the active tool, while start scripts zero `G92 A0 B0`.
- **Distinctive Commands:**
  - `M136` / `M137`: Begin / end build.
  - `M73 P0`..`P100`: LCD progress percentage (`P0` init, `P1` start, `P100` done).
  - `G162 X Y F3000` (home XY to **max** back-right endstops) & `G161 Z F1200` (home Z to **min**).
  - `G92 X0 Y0 Z-5 A0 B0` + `M132 X Y Z A B`: Recall EEPROM home offsets.
  - `M135 T0` / `M135 T1`: Load Sailfish toolhead offsets. *(Avoid double-applying the 34 mm offset in both Sailfish EEPROM and slicer/GPX!)*
  - `M133 T0`/`T1` & `M134 T0`: Wait for extruder / heated bed stabilization (Sailfish equivalents of `M109`/`M190`).
  - `G130 X20 Y20 Z20 A20 B20` / `G130 X127 Y127 Z40 A127 B127`: Lower digital-pot stepper Vrefs while heating at endstops, then restore before printing.
  - `M126` / `M127`: Part cooling fan **ON** (`M126`) / **OFF** (`M127`).
  - `M70 P3` / `M72 P1`: LCD message / play "Ta-Da" chime.
- **Dual-Extruder Quirks:** Fixed-carriage nozzles scrape if not mechanically leveled to the same Z height; preheat idle nozzles at ~`140°C` during bed heat-up and use ooze shields / prime towers to limit cross-extruder drool.

#### Verified Creator Pro Start & End G-Code (Pre-GPX)

```gcode
; **** FlashForge Creator Pro Start G-Code ****
M136                           ; enable build
M73 P0                         ; reset LCD progress
G162 X Y F3000                 ; home XY maximum (back-right)
G161 Z F1200                   ; home Z minimum
G92 Z-5                        ; temporary Z offset
G1 Z0                          ; move to Z0
G161 Z F100                    ; slow Z re-home
M132 X Y Z A B                 ; recall EEPROM home offsets
M135 T0                        ; load right extruder offset
G1 X150 Y-70 Z30 F9000         ; park off-bed for heating
G130 X20 Y20 Z20 A20 B20       ; lower stepper Vrefs
M140 S60 T0                    ; set bed temp
M134 T0                        ; wait for bed
M104 S205 T0                   ; set right nozzle temp
M133 T0                        ; wait for right nozzle
G130 X127 Y127 Z40 A127 B127   ; restore stepper Vrefs
G92 A0 B0                      ; zero extruders (A=T0, B=T1)
G1 Z0.4 F1000                  ; approach bed
G1 X110 Y-70 E25 F300          ; prime line
G1 X120 Y-70 Z0.15 F1200       ; wipe
G92 A0 B0                      ; zero extruders
M73 P1                         ; notify build active
```

```gcode
; **** FlashForge Creator Pro End G-Code ****
M73 P100                       ; complete progress
G1 Z150 F1000                  ; lower bed to bottom
M140 S0 T0                     ; bed off
M104 S0 T0                     ; right nozzle off
M104 S0 T1                     ; left nozzle off
M127                           ; blower fan off
G162 X Y F3000                 ; park XY at max endstops
M18                            ; disable steppers
M70 P3                         ; display completion message
M72 P1                         ; play chime
M137                           ; end build
```

#### Remote Printing Options for Creator Pro
- **OctoPrint + `OctoPrint-GPX`:** Streams `.gcode` converted live to S3G over USB (`115200` baud) with `r1d` or `fcp`.
- **Toshiba FlashAir (W-03/W-04) Wi-Fi SD Card:** FAT32 `≤32 GB`; uploads `.x3g` wirelessly, though prints still start via LCD and there is no live telemetry.

---

### 4.2 Creator Pro 2, Creator Max, Creator 3 / 3 Pro, & Creator 4

- **Creator Max:** Coupled dual extruder (`227 × 148 × 150 mm`), adds touchscreen + Wi-Fi, **still uses `.x3g` (Sailfish)**—does **not** parse `.gx`.
- **Creator Pro 2 (IDEX):** Switches to FlashForge's 32-bit ARM controller and **`.gx` / `.g`** (`200 × 148 × 150 mm`; Mirror `<80 mm`, Duplicate `≤95 mm`; **no built-in Wi-Fi**). Uses center origin `(0,0)`, `G28` + `M132 X Y Z A B`, and **`M108 T0`/`T1`** for tool changes. Duplicate/Mirror modes are tightly bound to FlashPrint's `.gx` header flags rather than clean standalone Marlin `M605`.
- **Creator Max 2:** CP2-class IDEX (`200 × 148 × 150 mm`, `.gx`, USB/SD).
- **Creator 3 / 3 Pro:** IDEX (`300 × 250 × 200 mm`, `133 mm` max width in mirror/duplicate), Wi-Fi/Ethernet **TCP `8899`**, `.gx`/`.g`, center origin `(0,0)`, `M108 T0`/`T1`. Pro adds dual-fan cooling per head and `320°C` nozzles.
- **Creator 4 / 4S:** Industrial IIDEX (`400 × 350 × 500 mm`, `183 mm` IDEX limit, `65°C` heated chamber), **TCP `8899`** primary protocol, `.gx`/`.g`, center origin `(0,0)` in FlashForge profiles.

---

## 5. Legacy & Mid-Gen ARM Printers Reference

- **Finder / Finder 2.0 / Finder 3:** Finder 1 & 2 (`140×140×140`, no heated bed, PLA) and Finder 3 (`190×195×200`, `110°C` bed) use `.gx`/`.g`, center origin `(0,0)`, and **TCP `8899`**. Finder 1/2/Dreamer embed a PUSR **USR-WIFI232** Wi-Fi bridge (AP web config at `http://10.10.100.254`, default `admin`/`admin`); legacy USB plugins use `~M601 S0` and 1024-byte chunks instead of the 4112-byte `0x5A5AA5A5` TCP network packet.
- **Dreamer / Dreamer NX & Inventor / Inventor II / IIS:** Dreamer (`230×150×140`, dual; NX single) and Inventor (`230×150×160`, dual) have heated beds; Inventor II/IIS (`150×140×140–150`, single) omit the heated bed. All use `.gx`, center origin, `G28` + `M132`, and TCP `8899`.
- **Guider II / Guider IIS:** `280×250×300 mm`, center origin `(0,0)`, `.gx`/`.g`, **TCP `8899`**. Guider IIS adds a `300°C` hotend and MJPEG camera on **`http://<ip>:8080/?action=stream`**.
- **Adventurer 4 / 4 Lite / 4 Pro:** `220×200×250 mm`, **center origin `(0,0)`** (`X±110, Y±100`) in FlashPrint/Cura profiles, `.gx`/`.gcode`, **TCP `8899`**, `G28` + `M132` + `G161`. 4 & 4 Pro include `:8080/?action=stream` camera; **4 Lite omits camera**; 4 Pro adds 30-pt auto-leveling, PEI plate, and 3-fan cooling.

---

## 6. Modern Klipper Generation Reference

Applies to **Adventurer 5M**, **Adventurer 5M Pro**, **AD5X**, and **Guider 3 Ultra** (stock firmware).

### 6.1 Hardware & Origin Differences
- **AD5M / 5M Pro / AD5X:** `220 × 220 × 220 mm` CoreXY (`600 mm/s`, `20,000 mm/s²`).
  - **Origin:** **Center-origin `[-110..+110]`** on both X and Y (verified in OrcaSlicer `fdm_adventurer5m_common.json` and `printer.cfg` `position_min: -110`). On the **AD5X** (4-color IFS, `T0`–`T3`), negative X/Y coordinates down to `-110` are required to reach the filament cutter, wiper, and purge chute.
- **Guider 3 Ultra:** `330 × 330 × 600 mm` single / `300 × 330 × 600 mm` dual CoreXY (`350°C` nozzles), closed-source Klipper backend. *(Discrepancy: FlashPrint Cartesian setups use `[0..330]` corner origin, while centered Orca profiles use `[165, 165]` center offset.)*

### 6.2 HTTP Port `8898` LAN-Only REST API (Stock Firmware)
- **Authentication:** `serialNumber` + `checkCode` (8-char pairing token displayed in the printer's LAN-only settings).
- **Discovery:** UDP multicast `225.0.0.9:19000` (16-byte probe); camera MJPEG stream on `:8080`.
- **Key Endpoints:**
  - `POST /product` — Static model/capability info.
  - `POST /detail` — Live state, temps (`nozzleTemp`, `bedTemp`, `chamberTemp`), `printProgress`, `materialStationInfo`.
  - `POST /control` — JSON `cmd` dispatch (`jobCtl_cmd`, `lightCtrl_cmd`, `printerCtl_cmd`, `tempCtrl_cmd`, `streamCtrl_cmd`).
  - `POST /gcodeList` & `POST /gcodeThumb` — List stored files and fetch thumbnails.
  - `POST /printGcode` — Start an uploaded file (`levelingBeforePrint`, `flowCalibration`).
  - `POST /uploadGcode` (`multipart/form-data`, form field `gcodeFile`) — Uses HTTP headers `serialNumber`, `checkCode`, `fileSize`, `printNow`, `levelingBeforePrint`, `flowCalibration`, `firstLayerInspection`, `timeLapseVideo`, `useMatlStation`, `gcodeToolCnt`, `materialMappings` (Base64 JSON for AD5X IFS), and `gcodeMetadata`.
- **Legacy TCP `8899` on 5M/AD5X:** Read-only/basic commands (`~M601 S1` -> `Control Success V2.1`, `~M115`, `~M105`, `~M114`, `~M119`, `~M27`, `~M23`/`M24`) mostly remain, but single-client lockouts and large `~M28` transfer timeouts make **HTTP `8898`** the reliable upload path on stock firmware.

### 6.3 G-Code & Community Klipper Mods
- **Format & Thumbnails:** Standard Klipper-flavor `.gcode` and `.3mf` / `.gcode.3mf` with `; thumbnail begin <W>x<H>` base64 **PNG** blocks (avoid QOI thumbnails on stock uploaders).
- **Object Exclusion & Layer Info:** Stock AD5M `v2.6.5+` supports OrcaSlicer object exclusion (`EXCLUDE_OBJECT_*`); pure Klipper rejects `M486` unless aliased. Use `SET_PRINT_STATS_INFO` for layer counts on modded setups.
- **Community Firmware:** **KlipperMod**, **Forge-X** (`DrA1ex/ff5m`), and **Z-Mod** (`ghzserg/zmod`, also supporting AD5X) expose standard **Moonraker** on port **`7125`** (`POST /server/files/upload`, `POST /printer/print/start`) and Mainsail/Fluidd (`4000`/`4001`), bypassing ports `8898`/`8899`.

---

## 7. GSlicer Architectural Implications

*(Design guidance only — no implementation in this document.)*

1. **Coordinate Origin Field on `PrinterProfile`:**
   - GSlicer's current `Mesh.center_on_bed` centers meshes at `(bed_width / 2, bed_depth / 2)` (RepRapFirmware front-left `(0, 0)` origin).
   - Almost all FlashForge printers (Creator Pro, Adventurer 3 Lite, Finder, Dreamer, Adventurer 4, AD5M/AD5X) use **bed-center `(0, 0)`** (`[-W/2..+W/2, -D/2..+D/2]`), while Guider 3/3+ use corner `(0, 0)`. `PrinterProfile` will eventually need an explicit `origin_mode` (`CORNER` vs `CENTER`).
2. **G-Code Dialect Flags (`GCodeDialect`):**
   - `Adventurer 3 Lite` requires: **no `G0`** (use `G1` for travel), **integer temperatures with `T0`**, `M6`/`M7`/`M108` stabilization, `G28` + `M132 X Y Z A B`, and binary `M106`/`M107`.
   - `Creator Pro` requires: MakerBot/Sailfish dialect (`M136`/`M137`, `M73`, `G161`/`G162`, `M132`, `M133`/`M134`, `M135 T0`/`T1`, `A`/`B` extruder mapping) piped through **GPX** (`-m fcp` / `-m r1d`) to produce `.x3g`.
   - `Adventurer 5M / AD5X` uses standard Klipper `.gcode` (with `[-110..+110]` center origin and PNG thumbnails).
3. **Output Container Layer (`.gcode` vs `.gx` vs `.x3g`):**
   - Keep `Slicer` and `GCodeEmitter` decoupled from container packaging:
     - RepRapFirmware & Klipper: raw `.gcode`
     - Legacy/Mid-gen ARM (Adventurer 3 Lite): `.gx` writer prepending the 58-byte `xgcode 1.0` header + 80×60 24-bit BMP thumbnail
     - Creator Pro: external or integrated GPX post-processor emitting `.x3g`
4. **Network Transport Plugins (Future):**
   - Split transport behind a simple interface: **TCP `8899`** (`M601 S1` + `M28`/`M29` 4112-byte `0x5A5AA5A5` CRC32 chunking + `M23`/`M24`) for Adventurer 3 Lite / legacy ARM; **HTTP `8898`** (`multipart/form-data` `/uploadGcode` + `checkCode`) for stock 5M/AD5X; **Moonraker `7125`** for modded Klipper; **USB S3G / OctoPrint** for Creator Pro.
