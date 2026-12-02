# gslicer-proxy

Standalone `#![no_std]` HTTP + WebSocket printer proxy and live status hub for GSlicer.

## Features

- `host`: Standard-library TCP server (`ProxyServer`) and CLI binary (`gslicer-proxy`) for Linux/macOS/Windows testing and development.
- `freertos`: FreeRTOS + LwIP FFI bindings (`FreeRtosMutex`, `LwipStream`, `LwipConnector`, `gslicer_proxy_freertos_start`, `gslicer_proxy_register_printer`).
- `freertos-runtime`: Adds a FreeRTOS `pvPortMalloc`/`vPortFree` `#[global_allocator]` and `#[panic_handler]` for building a standalone `staticlib` (`libgslicer_proxy.a`).
- `esp32c6`: Bare-metal ESP32-C6 helpers using `esp-hal`, `esp-alloc`, and `esp-bootloader-esp-idf`.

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
