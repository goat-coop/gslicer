//! Core geometry, STL parsing, slicing, G-code generation, and driver contracts.

pub mod calibration;
pub mod driver;
pub mod gcode;
pub mod geometry;
pub mod settings;
pub mod slicer;
pub mod stl;
pub mod support;

pub use calibration::CalibrationPattern;
pub use driver::{
    DiscoveredPrinter, DriverAction, DriverError, PrinterDriver, PrinterInfo, PrinterModelInfo,
    PrinterStatus,
};
pub use gcode::GCodeEmitter;
pub use geometry::{Bounds3, CameraState, Mesh, Triangle, Vec2, Vec3};
pub use settings::{
    AdhesionType, MaterialPreset, OriginMode, PrinterProfile, SliceSettings, SupportPlacement,
    SupportType,
};
pub use slicer::{MoveKind, Polyline2D, Segment2D, SliceJob, SliceLayer, Slicer, ToolpathSegment};
pub use stl::{StlError, StlParser};
pub use support::SupportPlan;
