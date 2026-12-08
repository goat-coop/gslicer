# gslicer-proxy

Standalone `#![no_std]` HTTP + WebSocket printer proxy and live status hub for GSlicer.

## Features

- `host`: Standard-library TCP server (`ProxyServer`) and CLI binary (`gslicer-proxy`) for Linux/macOS/Windows testing and development.
- `freertos`: FreeRTOS + LwIP FFI bindings (`FreeRtosMutex`, `LwipStream`, `LwipConnector`, `gslicer_proxy_freertos_start`, `gslicer_proxy_register_printer`).
- `freertos-runtime`: Adds a FreeRTOS `pvPortMalloc`/`vPortFree` `#[global_allocator]` and `#[panic_handler]` for building a standalone `staticlib` (`libgslicer_proxy.a`).
- `esp32c6`: Standalone pure-Rust async ESP32-C6 firmware (`gslicer-proxy-esp32c6` binary) using `esp-hal`, `esp-rtos`, `esp-radio` (Wi-Fi AP+STA), `embassy-net` (DHCP client/server + TCP/UDP), `#![no_std]` DHCPv4 server (`192.168.4.1/24`), and `#![no_std]` mDNS responder (`gslicer.local` + `_http._tcp.local`).

## Standalone ESP32-C6 Firmware (Pure Rust)

Prerequisites:

- Target installed: `rustup target add riscv32imac-unknown-none-elf`
- Flasher installed: `cargo install espflash`
- Linux serial permissions (for `/dev/ttyACM0`): `sudo usermod -aG dialout "$USER"` (re-login after adding)

Build the firmware with your Wi-Fi credentials and mDNS hostname baked in at compile time:

```bash
cd gslicer-proxy
WIFI_SSID="YourSSID" WIFI_PASS="YourPassword" MDNS_HOST="gslicer" \
  cargo build --bin gslicer-proxy-esp32c6 --target riscv32imac-unknown-none-elf --release --features esp32c6
```

Optional environment variables:

- `MDNS_HOST` (default `gslicer` -> announces `http://gslicer.local/` and `_http._tcp.local` port `80`)
- `AP_SSID` (default `UpStart 3D Printers` -> SoftAP on `192.168.4.1/24` with DHCP pool `192.168.4.10–192.168.4.25`)
- `AP_PASS` (default `k9p4mx2vr8nl` -> WPA2-PSK CCMP/AES; set empty for open AP)
- `AP_CHANNEL` (default `1`, valid `1..=13`, applies in AP-only mode when `WIFI_SSID` is empty)
- `ASSET_BASE_URL` (default `https://gslicer.swarm.im` for ESP32-C6 thin HTML mode: ESP32-C6 serves only `index.html` with `window.GSLICER_CONFIG = { proxy: true, assetBase: "https://gslicer.swarm.im" }`, and the browser fetches `style.css`, `boot.js`, `goat.svg`, and `gslicer.wasm` from the CDN. Set `ASSET_BASE_URL=""` to embed all assets locally in flash for fully offline AP-only use.)
- `PRINTER_HOST` / `PRINTER_PORT` / `PRINTER_NAME` / `PRINTER_DRIVER` (optional pre-registered printer IPv4)

Note: When using `ASSET_BASE_URL` (cross-origin CDN hosting such as `https://gslicer.swarm.im/`), ensure the CDN serves static files with `Access-Control-Allow-Origin: *` and `Content-Type: application/wasm` for `.wasm`.

The firmware automatically routes printer IPv4 addresses in `192.168.4.x` over the SoftAP interface and all other addresses over the main STA Wi-Fi interface. When `WIFI_SSID` is omitted, the ESP32-C6 runs in SoftAP-only mode serving `http://192.168.4.1/`.

Flash and open the serial monitor:

```bash
espflash flash --monitor --port /dev/ttyACM0 \
  target/riscv32imac-unknown-none-elf/release/gslicer-proxy-esp32c6
```

## Host Development & Tests

```bash
cargo test --features host --offline
cargo run --features host --offline -- --bind 127.0.0.1:8080 --web ../web
```

## ESP32-C6 / ESP-IDF Static Library

Build the static library for RISC-V (`riscv32imac-unknown-none-elf`):

```bash
cargo rustc --lib --target riscv32imac-unknown-none-elf --release --features freertos-runtime --crate-type staticlib --offline
```

Include this directory as an ESP-IDF component via `EXTRA_COMPONENT_DIRS` and include `gslicer_proxy.h` in `app_main`:

```c
#include "gslicer_proxy.h"

void app_main(void) {
    gslicer_proxy_register_printer(
        "ff-adv3",
        "Adventurer 3 Lite",
        "Adventurer 3 Lite",
        "flashforge",
        "192.168.1.50",
        8899
    );
    gslicer_proxy_freertos_start(80);
}
```
