# gslicer-proxy

Standalone `#![no_std]` HTTP + WebSocket printer proxy and live status hub for GSlicer.

## Features

- `host`: Standard-library TCP server (`ProxyServer`) and CLI binary (`gslicer-proxy`) for Linux/macOS/Windows testing and development.
- `freertos`: FreeRTOS + LwIP FFI bindings (`FreeRtosMutex`, `LwipStream`, `LwipConnector`, `gslicer_proxy_freertos_start`, `gslicer_proxy_register_printer`).
- `freertos-runtime`: Adds a FreeRTOS `pvPortMalloc`/`vPortFree` `#[global_allocator]` and `#[panic_handler]` for building a standalone `staticlib` (`libgslicer_proxy.a`).
- `esp32c6`: Standalone pure-Rust async ESP32-C6 firmware (`gslicer-proxy-esp32c6` binary) using `esp-hal`, `esp-rtos`, `esp-radio` (Wi-Fi STA), `embassy-net` (DHCP + TCP/UDP), and the `#![no_std]` mDNS responder (`gslicer.local` + `_http._tcp.local`).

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
- `PRINTER_HOST` / `PRINTER_PORT` / `PRINTER_NAME` / `PRINTER_DRIVER` (optional pre-registered LAN printer IPv4)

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
