//! Built-in printer drivers and sans-I/O protocol sessions (compiled to native and WASM).

mod catalog;
pub mod creality;
pub mod elegoo;
pub mod flashforge;
pub mod prusa;
pub mod reprap;

use std::sync::Arc;

use gslicer_core::{
    DriverError, Mesh, PrinterDriver, PrinterModelInfo, PrinterProfile, SliceLayer, SliceSettings,
};

pub use creality::CrealityDriver;
pub use elegoo::ElegooDriver;
pub use flashforge::{FlashForge, FlashForgeDriver, FlashForgeOp, FlashForgeSession, GxMetadata};
pub use prusa::PrusaDriver;
pub use reprap::RepRapDriver;

/// Registry of built-in printer drivers available in both native CLI and browser WASM.
///
/// ```
/// use gslicer_drivers::DriverRegistry;
/// let reg = DriverRegistry::with_builtin_drivers();
/// assert!(reg.supported_models().len() >= 2);
/// assert!(reg.find_driver("flashforge").is_some());
/// assert!(reg.find_driver_for_model("flashforge-adventurer-3-lite").is_some());
/// assert!(reg.find_driver_for_model("reprap-generic").is_some());
/// assert!(reg.find_driver_for_model("creality-k1").is_some());
/// assert!(reg.find_driver_for_model("elegoo-neptune-4").is_some());
/// let p = reg.create_profile("anker-m5c", "", "", "", 0).unwrap();
/// assert_eq!((p.bed_width, p.bed_height), (220.0, 250.0));
/// assert!(p.validate());
/// ```
#[derive(Clone, Default)]
pub struct DriverRegistry {
    drivers: Vec<Arc<dyn PrinterDriver>>,
}

impl DriverRegistry {
    /// Creates a registry populated with all built-in drivers.
    pub fn with_builtin_drivers() -> Self {
        let mut reg = Self {
            drivers: Vec::new(),
        };
        reg.register(Arc::new(RepRapDriver));
        reg.register(Arc::new(FlashForgeDriver));
        reg.register(Arc::new(CrealityDriver));
        reg.register(Arc::new(ElegooDriver));
        reg.register(Arc::new(PrusaDriver));
        reg.register(Arc::new(catalog::CatalogDriver));
        reg
    }

    /// Registers a printer driver instance, replacing any existing driver with the same ID.
    pub fn register(&mut self, driver: Arc<dyn PrinterDriver>) {
        let id = driver.driver_id();
        self.drivers.retain(|d| d.driver_id() != id);
        self.drivers.push(driver);
    }

    /// Returns all registered drivers.
    pub fn drivers(&self) -> &[Arc<dyn PrinterDriver>] {
        &self.drivers
    }

    /// Lists all printer model templates across all registered drivers.
    pub fn supported_models(&self) -> Vec<PrinterModelInfo> {
        let mut models = Vec::new();
        for d in &self.drivers {
            models.extend(d.supported_models());
        }
        models
    }

    /// Looks up a driver by its `driver_id` (case-insensitive).
    pub fn find_driver(&self, driver_id: &str) -> Option<Arc<dyn PrinterDriver>> {
        let clean = driver_id.trim();
        self.drivers
            .iter()
            .find(|d| d.driver_id().eq_ignore_ascii_case(clean))
            .cloned()
    }

    /// Looks up a driver that supports `model_id`.
    pub fn find_driver_for_model(&self, model_id: &str) -> Option<Arc<dyn PrinterDriver>> {
        self.drivers
            .iter()
            .find(|d| d.supports_model(model_id))
            .cloned()
    }

    /// Looks up the driver matching a `PrinterProfile` by `driver_id`, `model`, or output extension.
    pub fn find_driver_for_profile(&self, profile: &PrinterProfile) -> Option<Arc<dyn PrinterDriver>> {
        if !profile.driver_id.trim().is_empty() {
            if let Some(d) = self.find_driver(&profile.driver_id) {
                return Some(d);
            }
        }
        if !profile.model.trim().is_empty() {
            if let Some(d) = self.find_driver_for_model(&profile.model) {
                return Some(d);
            }
        }
        let ext = profile.file_extension();
        self.drivers
            .iter()
            .find(|d| d.matches_output_path(&format!("part{ext}")))
            .cloned()
    }

    /// Creates a `PrinterProfile` for `model_id` using the matching driver.
    pub fn create_profile(
        &self,
        model_id: &str,
        id: &str,
        name: &str,
        host: &str,
        port: u16,
    ) -> Result<PrinterProfile, DriverError> {
        let drv = self
            .find_driver_for_model(model_id)
            .ok_or_else(|| DriverError::ModelNotFound(model_id.to_string()))?;
        drv.create_profile(model_id, id, name, host, port)
    }

    /// Packages sliced layers and G-code using the driver associated with `profile`.
    pub fn package_payload(
        &self,
        layers: &[SliceLayer],
        gcode: &str,
        profile: &PrinterProfile,
        settings: &SliceSettings,
        mesh: Option<&Mesh>,
    ) -> Result<Vec<u8>, DriverError> {
        if let Some(drv) = self.find_driver_for_profile(profile) {
            drv.package_payload(layers, gcode, profile, settings, mesh)
        } else {
            Ok(gcode.as_bytes().to_vec())
        }
    }
}
