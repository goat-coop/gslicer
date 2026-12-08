//! Flash-embedded static web UI and WASM binary assets for `#![no_std]` ESP32-C6 serving.

include!(concat!(env!("OUT_DIR"), "/embedded_assets.rs"));

/// Static web asset stored in flash (typically gzip-compressed at compile time).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EmbeddedAsset {
    pub bytes: &'static [u8],
    pub content_type: &'static str,
    pub gzip: bool,
}

/// Returns `true` when `gslicer.wasm` was found and embedded at build time.
pub fn has_wasm() -> bool {
    HAS_EMBEDDED_WASM && !EMBEDDED_WASM.is_empty()
}

/// Looks up an embedded static web asset by request path (ignoring query strings).
///
/// # Examples
///
/// ```
/// use gslicer_proxy::assets::lookup;
///
/// let index = lookup("/").expect("index.html is embedded");
/// assert_eq!(index.content_type, "text/html; charset=utf-8");
/// assert!(!index.bytes.is_empty());
///
/// let boot = lookup("/boot.js?v=1").expect("boot.js is embedded");
/// assert_eq!(boot.content_type, "application/javascript; charset=utf-8");
///
/// let logo = lookup("/assets/goat.svg").expect("goat.svg is embedded");
/// assert_eq!(logo.content_type, "image/svg+xml");
/// assert!(!logo.bytes.is_empty());
///
/// assert!(lookup("/nonexistent").is_none());
/// ```
pub fn lookup(path: &str) -> Option<EmbeddedAsset> {
    let clean = path.split(['?', '#']).next().unwrap_or("/");
    match clean {
        "/" | "/index.html" if !EMBEDDED_INDEX.is_empty() => Some(EmbeddedAsset {
            bytes: EMBEDDED_INDEX,
            content_type: "text/html; charset=utf-8",
            gzip: EMBEDDED_INDEX_GZIP,
        }),
        "/style.css" if !EMBEDDED_STYLE.is_empty() => Some(EmbeddedAsset {
            bytes: EMBEDDED_STYLE,
            content_type: "text/css; charset=utf-8",
            gzip: EMBEDDED_STYLE_GZIP,
        }),
        "/boot.js" if !EMBEDDED_BOOT.is_empty() => Some(EmbeddedAsset {
            bytes: EMBEDDED_BOOT,
            content_type: "application/javascript; charset=utf-8",
            gzip: EMBEDDED_BOOT_GZIP,
        }),
        "/assets/goat.svg" | "/goat.svg" if !EMBEDDED_GOAT_SVG.is_empty() => Some(EmbeddedAsset {
            bytes: EMBEDDED_GOAT_SVG,
            content_type: "image/svg+xml",
            gzip: EMBEDDED_GOAT_SVG_GZIP,
        }),
        "/gslicer.wasm" if has_wasm() => Some(EmbeddedAsset {
            bytes: EMBEDDED_WASM,
            content_type: "application/wasm",
            gzip: EMBEDDED_WASM_GZIP,
        }),
        _ => None,
    }
}
