//! Sans-I/O printer driver traits, metadata types, and protocol action contracts.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::geometry::Mesh;
use crate::settings::{PrinterProfile, SliceSettings};
use crate::slicer::SliceLayer;

/// Error raised by printer driver lookup, payload packaging, or protocol operations.
///
/// ```
/// use gslicer_core::DriverError;
/// let err = DriverError::ModelNotFound("unknown".into());
/// assert!(err.to_string().contains("unknown"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DriverError {
    DriverNotFound(String),
    ModelNotFound(String),
    ProtocolError(String),
    InvalidData(String),
    UnsupportedOperation(String),
}

impl fmt::Display for DriverError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DriverNotFound(msg) => write!(f, "Driver not found: {msg}"),
            Self::ModelNotFound(msg) => write!(f, "Model not found: {msg}"),
            Self::ProtocolError(msg) => write!(f, "Protocol error: {msg}"),
            Self::InvalidData(msg) => write!(f, "Invalid data: {msg}"),
            Self::UnsupportedOperation(msg) => write!(f, "Unsupported operation: {msg}"),
        }
    }
}

impl std::error::Error for DriverError {}

/// Metadata describing a printer model template provided by a driver.
///
/// ```
/// use gslicer_core::PrinterModelInfo;
/// let m = PrinterModelInfo::new("id", "Name", "Maker", "Desc", 8899, "mock");
/// assert_eq!(m.default_port, 8899);
/// assert_eq!(m.driver_id, "mock");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrinterModelInfo {
    pub model_id: String,
    pub display_name: String,
    pub manufacturer: String,
    pub description: String,
    pub default_port: u16,
    pub driver_id: String,
}

impl PrinterModelInfo {
    /// Creates a `PrinterModelInfo` record.
    pub fn new(
        model_id: impl Into<String>,
        display_name: impl Into<String>,
        manufacturer: impl Into<String>,
        description: impl Into<String>,
        default_port: u16,
        driver_id: impl Into<String>,
    ) -> Self {
        Self {
            model_id: model_id.into(),
            display_name: display_name.into(),
            manufacturer: manufacturer.into(),
            description: description.into(),
            default_port,
            driver_id: driver_id.into(),
        }
    }
}

/// Static printer identification returned by a printer driver.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrinterInfo {
    pub machine_type: String,
    pub machine_name: String,
    pub firmware: String,
    pub serial_number: String,
    pub x_size: i32,
    pub y_size: i32,
    pub z_size: i32,
    pub tool_count: i32,
    pub mac_address: String,
    pub raw_response: String,
}

impl Default for PrinterInfo {
    fn default() -> Self {
        Self {
            machine_type: String::new(),
            machine_name: String::new(),
            firmware: String::new(),
            serial_number: String::new(),
            x_size: 0,
            y_size: 0,
            z_size: 0,
            tool_count: 1,
            mac_address: String::new(),
            raw_response: String::new(),
        }
    }
}

/// Live printer state, temperatures, and print progress reported by a printer driver.
///
/// ```
/// use gslicer_core::PrinterStatus;
/// let mut st = PrinterStatus::default();
/// assert_eq!(st.progress_percent(), 0.0);
/// st.progress_bytes = 250;
/// st.total_bytes = 1000;
/// assert!((st.progress_percent() - 25.0).abs() < 1.0e-6);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PrinterStatus {
    pub machine_status: String,
    pub move_mode: String,
    pub current_file: String,
    pub nozzle_temp: i32,
    pub nozzle_target: i32,
    #[serde(default)]
    pub nozzle_temp_t1: i32,
    #[serde(default)]
    pub nozzle_target_t1: i32,
    pub bed_temp: i32,
    pub bed_target: i32,
    pub progress_bytes: u64,
    pub total_bytes: u64,
}

impl PrinterStatus {
    /// Returns print completion percentage in `[0.0, 100.0]`.
    pub fn progress_percent(&self) -> f64 {
        if self.total_bytes == 0 {
            return 0.0;
        }
        ((self.progress_bytes as f64) * 100.0 / (self.total_bytes as f64)).clamp(0.0, 100.0)
    }
}

/// Printer entry discovered over LAN UDP broadcast/multicast.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DiscoveredPrinter {
    pub driver_id: String,
    pub model_id: String,
    pub name: String,
    pub ip: String,
    pub port: u16,
    pub serial_or_mac: String,
    pub raw_response: String,
}

/// Step emitted by a sans-I/O printer protocol session running inside WASM or native code.
///
/// ```
/// use gslicer_core::DriverAction;
/// let act = DriverAction::Progress { sent: 50, total: 100 };
/// assert_eq!(act, DriverAction::Progress { sent: 50, total: 100 });
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum DriverAction {
    SendBytes {
        #[serde(skip)]
        bytes: Vec<u8>,
        byte_length: usize,
    },
    NeedInput,
    Progress {
        sent: u64,
        total: u64,
    },
    Status {
        status: PrinterStatus,
    },
    Info {
        info: PrinterInfo,
    },
    Files {
        files: Vec<String>,
    },
    Done {
        message: String,
        remote_filename: Option<String>,
    },
    Error {
        message: String,
    },
}

/// Trait implemented by built-in printer drivers (compiled to both native and `wasm32-unknown-unknown`).
pub trait PrinterDriver: Send + Sync {
    fn driver_id(&self) -> &'static str;
    fn display_name(&self) -> &'static str;
    fn version(&self) -> &'static str;
    fn supported_models(&self) -> Vec<PrinterModelInfo>;

    fn supports_model(&self, model_id: &str) -> bool {
        let clean = model_id.trim();
        self.supported_models()
            .iter()
            .any(|m| m.model_id.eq_ignore_ascii_case(clean))
    }

    fn create_profile(
        &self,
        model_id: &str,
        id: &str,
        name: &str,
        host: &str,
        port: u16,
    ) -> Result<PrinterProfile, DriverError>;

    fn matches_output_path(&self, path: &str) -> bool {
        path.trim().to_ascii_lowercase().ends_with(".gcode")
    }

    fn default_port(&self) -> u16 {
        0
    }

    fn sanitize_remote_filename(&self, raw: &str, profile: &PrinterProfile) -> String {
        let base = raw.rsplit(['/', '\\']).next().unwrap_or(raw).trim();
        let ext = profile.file_extension();
        let stem = base
            .strip_suffix(".gcode")
            .or_else(|| base.strip_suffix(".stl"))
            .or_else(|| base.strip_suffix(".gx"))
            .unwrap_or(base);
        let cleaned: String = stem
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let final_stem = if cleaned.is_empty() {
            "print"
        } else {
            &cleaned
        };
        format!("{final_stem}{ext}")
    }

    fn package_payload(
        &self,
        _layers: &[SliceLayer],
        gcode: &str,
        _profile: &PrinterProfile,
        _settings: &SliceSettings,
        _mesh: Option<&Mesh>,
    ) -> Result<Vec<u8>, DriverError> {
        Ok(gcode.as_bytes().to_vec())
    }

    fn supports_network(&self) -> bool {
        false
    }
}
