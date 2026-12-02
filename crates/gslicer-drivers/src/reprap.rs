//! RepRapFirmware generic printer driver.

use gslicer_core::{
    DriverError, PrinterDriver, PrinterModelInfo, PrinterProfile,
};

/// Built-in driver for generic RepRapFirmware printers (`.gcode` output).
///
/// ```
/// use gslicer_core::PrinterDriver;
/// use gslicer_drivers::RepRapDriver;
/// let drv = RepRapDriver;
/// assert_eq!(drv.driver_id(), "reprap");
/// assert!(drv.supports_model("reprap-generic"));
/// let prof = drv.create_profile("reprap-generic", "lab", "Lab RepRap", "", 0).unwrap();
/// assert_eq!(prof.file_extension(), ".gcode");
/// ```
#[derive(Debug, Clone, Copy, Default)]
pub struct RepRapDriver;

impl RepRapDriver {
    pub const DRIVER_ID: &'static str = "reprap";
    pub const MODEL_ID: &'static str = "reprap-generic";
}

impl PrinterDriver for RepRapDriver {
    fn driver_id(&self) -> &'static str {
        Self::DRIVER_ID
    }

    fn display_name(&self) -> &'static str {
        "RepRapFirmware"
    }

    fn version(&self) -> &'static str {
        "0.1.0"
    }

    fn supported_models(&self) -> Vec<PrinterModelInfo> {
        vec![PrinterModelInfo::new(
            Self::MODEL_ID,
            "RepRapFirmware DIY",
            "RepRap",
            "150x150x150 mm corner-origin, .gcode format",
            0,
            Self::DRIVER_ID,
        )]
    }

    fn create_profile(
        &self,
        model_id: &str,
        id: &str,
        name: &str,
        host: &str,
        port: u16,
    ) -> Result<PrinterProfile, DriverError> {
        if !self.supports_model(model_id) {
            return Err(DriverError::ModelNotFound(format!(
                "Unsupported RepRap model: {model_id}"
            )));
        }
        let mut p = PrinterProfile::default();
        if !id.trim().is_empty() {
            p.id = id.trim().to_string();
        }
        if !name.trim().is_empty() {
            p.name = name.trim().to_string();
        }
        p.host = host.trim().to_string();
        p.port = port;
        Ok(p)
    }
}
