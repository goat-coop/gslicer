use std::fs;
use std::process::Command;

use gslicer_core::StlParser;
use gslicer_drivers::FlashForge;

#[test]
fn cli_list_drivers_and_slice_gx() {
    let bin = env!("CARGO_BIN_EXE_gslicer-cli");
    let list_out = Command::new(bin).arg("--list-drivers").output().unwrap();
    assert!(list_out.status.success());
    let stdout = String::from_utf8_lossy(&list_out.stdout);
    assert!(stdout.contains("flashforge-adventurer-3-lite"));
    assert!(stdout.contains("reprap-generic"));

    let dir = std::env::temp_dir().join(format!("gslicer-cli-test-{}", std::process::id()));
    let _ = fs::create_dir_all(&dir);
    let stl_path = dir.join("cube.stl");
    let gx_path = dir.join("cube.gx");

    let cube = StlParser::build_unit_cube(10.0);
    fs::write(&stl_path, StlParser::write_binary_bytes(&cube)).unwrap();

    let slice_out = Command::new(bin)
        .args([
            "--slice",
            stl_path.to_str().unwrap(),
            "-o",
            gx_path.to_str().unwrap(),
            "--printer",
            "flashforge-adventurer-3-lite",
            "--layer-height",
            "0.5",
            "--support",
            "tree",
            "--material",
            "petg",
            "--fan",
            "50",
            "--first-layer-speed",
            "15",
        ])
        .output()
        .unwrap();
    assert!(
        slice_out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&slice_out.stderr)
    );
    let gx = fs::read(&gx_path).unwrap();
    assert!(gx.len() > FlashForge::GX_GCODE_OFFSET);
    assert_eq!(&gx[..12], b"xgcode 1.0\n\0");

    let _ = fs::remove_dir_all(&dir);
}
