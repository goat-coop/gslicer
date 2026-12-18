use gslicer::{AdhesionType, CalibrationPattern, DriverAction, GCodeEmitter, SliceSettings, Slicer, StlParser};
use gslicer::drivers::{DriverRegistry, FlashForge, FlashForgeOp, FlashForgeSession};

#[test]
fn package_gx_from_sliced_cube() {
    let reg = DriverRegistry::with_builtin_drivers();
    let profile = reg
        .create_profile(
            "flashforge-adventurer-3-lite",
            "ff-lab",
            "Lab Adv3",
            "192.168.1.50",
            8899,
        )
        .unwrap();
    let mut cube = StlParser::build_unit_cube(20.0);
    cube.center_on_bed_with_origin(profile.bed_width, profile.bed_depth, profile.uses_center_origin());
    let settings = SliceSettings::default();
    let layers = Slicer::slice_mesh(&cube, &settings);
    let gcode = GCodeEmitter::emit(&layers, &profile, &settings);
    let gx = reg
        .package_payload(&layers, &gcode, &profile, &settings, Some(&cube))
        .unwrap();

    assert!(gx.len() > FlashForge::GX_GCODE_OFFSET);
    assert_eq!(&gx[..12], b"xgcode 1.0\n\0");
    let meta = FlashForge::parse_gx_header(&gx).unwrap();
    assert_eq!(meta.bed_temp, 60);
    assert_eq!(meta.right_temp, 205);
    let extracted = FlashForge::extract_gx_gcode(&gx).unwrap();
    assert!(extracted.contains("M132 X Y Z A B"));
    assert!(extracted.contains("\nM652\n"));
    assert!(!extracted.contains("G0 "));
}

#[test]
fn sans_io_v21_raw_upload_and_start_print() {
    let payload = vec![b'G'; 20_000];
    let mut session = FlashForgeSession::new(FlashForgeOp::Upload {
        filename: "My Test Cube.stl".into(),
        data: payload.clone(),
        start_after: true,
    });

    // ~M601 S1
    match session.poll() {
        DriverAction::SendBytes { bytes, .. } => assert_eq!(bytes, b"~M601 S1\r\n"),
        other => panic!("expected M601, got {other:?}"),
    }
    assert_eq!(session.poll(), DriverAction::NeedInput);
    session.feed(b"CMD M601 Received.\nControl Success V2.1.\nok\n");

    // ~M28
    match session.poll() {
        DriverAction::SendBytes { bytes, .. } => {
            assert_eq!(String::from_utf8_lossy(&bytes), "~M28 20000 0:/user/My_Test_Cube.gx\r\n");
        }
        other => panic!("expected M28, got {other:?}"),
    }
    session.feed(b"CMD M28 Received.\nok\n");

    // Stream all raw chunks (4096 bytes each, plus trailing 3616 bytes)
    let mut streamed = Vec::new();
    while streamed.len() < payload.len() {
        match session.poll() {
            DriverAction::SendBytes { bytes, .. } => {
                let expected = (payload.len() - streamed.len()).min(FlashForge::RAW_CHUNK_SIZE);
                assert_eq!(bytes.len(), expected);
                streamed.extend_from_slice(&bytes);
            }
            other => panic!("expected raw chunk at {}, got {other:?}", streamed.len()),
        }
        assert_eq!(
            session.poll(),
            DriverAction::Progress {
                sent: streamed.len() as u64,
                total: 20000
            }
        );
    }
    assert_eq!(streamed, payload);

    // ~M29 -> ~M23 -> ~M119 -> ~M24 -> ~M602 -> Done
    match session.poll() {
        DriverAction::SendBytes { bytes, .. } => assert_eq!(bytes, b"~M29\r\n"),
        other => panic!("expected M29, got {other:?}"),
    }
    session.feed(b"ok\n");
    match session.poll() {
        DriverAction::SendBytes { bytes, .. } => {
            assert_eq!(bytes, b"~M23 0:/user/My_Test_Cube.gx\r\n");
        }
        other => panic!("expected M23, got {other:?}"),
    }
    session.feed(b"ok\n");
    match session.poll() {
        DriverAction::SendBytes { bytes, .. } => assert_eq!(bytes, b"~M119\r\n"),
        other => panic!("expected M119, got {other:?}"),
    }
    session.feed(b"MachineStatus: READY\nok\n");
    match session.poll() {
        DriverAction::SendBytes { bytes, .. } => assert_eq!(bytes, b"~M24\r\n"),
        other => panic!("expected M24, got {other:?}"),
    }
    session.feed(b"ok\n");
    match session.poll() {
        DriverAction::SendBytes { bytes, .. } => assert_eq!(bytes, b"~M602\r\n"),
        other => panic!("expected M602, got {other:?}"),
    }
    session.feed(b"ok\n");
    match session.poll() {
        DriverAction::Done {
            remote_filename, ..
        } => assert_eq!(remote_filename.as_deref(), Some("My_Test_Cube.gx")),
        other => panic!("expected Done, got {other:?}"),
    }
}

#[test]
fn sans_io_legacy_crc_packet_upload_and_errors() {
    let payload = b"G28\nG1 X10\n".to_vec();
    let mut session = FlashForgeSession::new(FlashForgeOp::Upload {
        filename: "test.gx".into(),
        data: payload.clone(),
        start_after: false,
    });
    assert!(matches!(session.poll(), DriverAction::SendBytes { .. }));
    session.feed(b"Control Success.\nok\n");
    assert!(matches!(session.poll(), DriverAction::SendBytes { .. }));
    session.feed(b"ok\n");

    match session.poll() {
        DriverAction::SendBytes { bytes, .. } => {
            assert_eq!(bytes.len(), FlashForge::PACKET_SIZE);
            let (counter, len, _) = FlashForge::parse_data_packet_header(&bytes).unwrap();
            assert_eq!(counter, 0);
            assert_eq!(len as usize, payload.len());
        }
        other => panic!("expected legacy 4112-byte packet, got {other:?}"),
    }
    assert_eq!(session.poll(), DriverAction::NeedInput);
    session.feed(b"ok\n");
    assert_eq!(
        session.poll(),
        DriverAction::Progress {
            sent: payload.len() as u64,
            total: payload.len() as u64
        }
    );
    match session.poll() {
        DriverAction::SendBytes { bytes, .. } => assert_eq!(bytes, b"~M29\r\n"),
        other => panic!("expected M29, got {other:?}"),
    }
    session.feed(b"ok\n");
    match session.poll() {
        DriverAction::SendBytes { bytes, .. } => assert_eq!(bytes, b"~M602\r\n"),
        other => panic!("expected M602, got {other:?}"),
    }
    session.feed(b"ok\n");
    assert!(matches!(session.poll(), DriverAction::Done { .. }));

    // Control failed error path
    let mut err_session = FlashForgeSession::new(FlashForgeOp::FetchInfo);
    let _ = err_session.poll();
    err_session.feed(b"Control failed.\nok\n");
    assert!(matches!(err_session.poll(), DriverAction::Error { .. }));
}

#[test]
fn calibration_pattern_packages_to_valid_gx() {
    let reg = DriverRegistry::with_builtin_drivers();
    let profile = reg
        .create_profile(
            "flashforge-adventurer-3-lite",
            "ff-lab",
            "Lab Adv3",
            "192.168.1.50",
            8899,
        )
        .unwrap();
    let mut settings = SliceSettings::default();
    settings.retract_length = 5.0;
    let layers = CalibrationPattern::generate_layers(&profile, &settings);
    let gcode = CalibrationPattern::emit_gcode(&profile, &settings);
    let mut calib_settings = settings;
    calib_settings.adhesion_type = AdhesionType::None;
    let gx = reg
        .package_payload(&layers, &gcode, &profile, &calib_settings, None)
        .unwrap();
    assert!(gx.len() > FlashForge::GX_GCODE_OFFSET);
    assert_eq!(&gx[..12], b"xgcode 1.0\n\0");
    let extracted = FlashForge::extract_gx_gcode(&gx).unwrap();
    assert!(extracted.contains("F3000"));
    assert!(!extracted.contains("E-"));
}

#[test]
fn extruder_diagnostic_packages_to_valid_gx() {
    let reg = DriverRegistry::with_builtin_drivers();
    let profile = reg
        .create_profile(
            "flashforge-adventurer-3-lite",
            "ff-lab",
            "Lab Adv3",
            "192.168.1.50",
            8899,
        )
        .unwrap();
    let settings = SliceSettings::default();
    let layers = CalibrationPattern::generate_extruder_diagnostic_layers(&profile, &settings);
    let gcode = CalibrationPattern::emit_extruder_diagnostic(&profile, &settings);
    let mut diag_settings = settings;
    diag_settings.adhesion_type = AdhesionType::None;
    let gx = reg
        .package_payload(&layers, &gcode, &profile, &diag_settings, None)
        .unwrap();
    assert!(gx.len() > FlashForge::GX_GCODE_OFFSET);
    assert_eq!(&gx[..12], b"xgcode 1.0\n\0");
    let extracted = FlashForge::extract_gx_gcode(&gx).unwrap();
    assert!(!extracted.contains("G0 "));
    assert!(!extracted.contains("E-"));
    assert!(extracted.contains("F1200 E"));
    assert!(extracted.contains("; Strip 1:"));
    assert!(extracted.contains("; Strip 6:"));
}

#[test]
fn retract_dwell_test_packages_to_valid_gx() {
    let reg = DriverRegistry::with_builtin_drivers();
    let profile = reg
        .create_profile(
            "flashforge-adventurer-3-lite",
            "ff-lab",
            "Lab Adv3",
            "192.168.1.50",
            8899,
        )
        .unwrap();
    let mut settings = SliceSettings::default();
    settings.retract_length = 5.0;
    settings.retract_speed = 25.0;
    let test_profile = CalibrationPattern::retract_dwell_profile(&profile);
    assert_eq!(test_profile.bed_temp, 100);
    let layers = CalibrationPattern::generate_retract_dwell_layers(&test_profile, &settings);
    let gcode = CalibrationPattern::emit_retract_dwell_test(&test_profile, &settings);
    let mut diag_settings = settings;
    diag_settings.adhesion_type = AdhesionType::None;
    let gx = reg
        .package_payload(&layers, &gcode, &test_profile, &diag_settings, None)
        .unwrap();
    assert!(gx.len() > FlashForge::GX_GCODE_OFFSET);
    assert_eq!(&gx[..12], b"xgcode 1.0\n\0");
    let meta = FlashForge::parse_gx_header(&gx).unwrap();
    assert_eq!(meta.bed_temp, 100);
    let extracted = FlashForge::extract_gx_gcode(&gx).unwrap();
    assert!(!extracted.contains("G0 "));
    assert!(!extracted.contains("E-"));
    assert!(extracted.contains("M203 X150 Y150 Z20 E60"));
    assert!(extracted.contains("M140 S100 T0"));
    assert!(extracted.contains("Nozzle: 0.40 mm"));
    assert!(extracted.contains("100% flow"));
    assert!(extracted.contains("G1 E5.0000 F1500"));
    assert!(extracted.contains("F1500 E"));
    assert!(extracted.contains("F7200"));
    assert!(extracted.contains("G4 P250"));
    assert!(extracted.contains("G4 P1500"));
}

#[test]
fn dreamer_profile_dual_gx_and_m105_t1() {
    use gslicer::{OriginMode, PrinterStatus};

    let reg = DriverRegistry::with_builtin_drivers();
    let mut profile = reg
        .create_profile("flashforge-dreamer", "drm-1", "Lab Dreamer", "192.168.1.77", 0)
        .unwrap();
    assert_eq!((profile.bed_width, profile.bed_depth, profile.bed_height), (230.0, 150.0, 140.0));
    assert_eq!(profile.origin_mode, OriginMode::Center);
    assert_eq!(profile.extruder_count, 2);
    assert!((profile.default_retract_length - 1.2).abs() < 1.0e-9);
    assert_eq!(profile.port, 8899);
    profile.hotend_temp = 205;
    profile.second_hotend_temp = 195;

    let mut cube = StlParser::build_unit_cube(10.0);
    cube.center_on_bed_with_origin(profile.bed_width, profile.bed_depth, true);
    let mut settings = SliceSettings::default();
    settings.layer_height = 2.0;
    settings.first_layer_height = 2.0;
    settings.adhesion_type = AdhesionType::None;
    settings.swap_at_layer = Some(3);
    settings.prime_tower = true;

    let layers = Slicer::slice_mesh(&cube, &settings);
    let gcode = GCodeEmitter::emit(&layers, &profile, &settings);
    let gx = reg
        .package_payload(&layers, &gcode, &profile, &settings, Some(&cube))
        .unwrap();
    let meta = FlashForge::parse_gx_header(&gx).unwrap();
    assert_eq!(meta.multi_extruder, 2);
    assert!(meta.filament_mm_right > 0);
    assert!(meta.filament_mm_left > 0);
    assert_eq!(meta.right_temp, 205);
    assert_eq!(meta.left_temp, 195);

    let extracted = FlashForge::extract_gx_gcode(&gx).unwrap();
    assert!(extracted.contains("M108 T0"));
    assert!(extracted.contains("M108 T1"));
    assert!(!extracted.contains("G0 "));
    assert!(!extracted.contains("E-"));

    let mut st = PrinterStatus::default();
    FlashForge::parse_m105_response("CMD M105 Received.\nT0:204 /205 T1:194 /195 B:59/60\nok\n", &mut st);
    assert_eq!((st.nozzle_temp, st.nozzle_target), (204, 205));
    assert_eq!((st.nozzle_temp_t1, st.nozzle_target_t1), (194, 195));
    assert_eq!((st.bed_temp, st.bed_target), (59, 60));
}

#[test]
fn upload_surfaces_m23_file_open_failed_and_accepts_error_named_file() {
    // Rejection on M23 must emit DriverAction::Error with details.
    let mut s = FlashForgeSession::new(FlashForgeOp::Upload {
        filename: "fail_test.gx".into(),
        data: b"G28\n".to_vec(),
        start_after: true,
    });
    assert!(matches!(s.poll(), DriverAction::SendBytes { .. })); // ~M601 S1
    s.feed(b"Control Success V2.1.\nok\n");
    assert!(matches!(s.poll(), DriverAction::SendBytes { .. })); // ~M28
    s.feed(b"ok\n");
    assert!(matches!(s.poll(), DriverAction::SendBytes { .. })); // raw data
    assert!(matches!(s.poll(), DriverAction::Progress { .. }));
    assert!(matches!(s.poll(), DriverAction::SendBytes { .. })); // ~M29
    s.feed(b"ok\n");
    assert!(matches!(s.poll(), DriverAction::SendBytes { .. })); // ~M23
    s.feed(b"CMD M23 Received.\nFile open failed\nok\n");
    match s.poll() {
        DriverAction::Error { message } => {
            assert!(message.contains("File open failed"), "unexpected error: {message}");
        }
        other => panic!("expected Error for M23 rejection, got {other:?}"),
    }

    // M23 reporting Size: 0 must also fail instead of starting a 0-byte print.
    let mut zero_s = FlashForgeSession::new(FlashForgeOp::Upload {
        filename: "3DBenchy.gx".into(),
        data: b"G28\n".to_vec(),
        start_after: true,
    });
    assert!(matches!(zero_s.poll(), DriverAction::SendBytes { .. })); // ~M601 S1
    zero_s.feed(b"Control Success V2.1.\nok\n");
    assert!(matches!(zero_s.poll(), DriverAction::SendBytes { .. })); // ~M28
    zero_s.feed(b"ok\n");
    assert!(matches!(zero_s.poll(), DriverAction::SendBytes { .. })); // raw data
    assert!(matches!(zero_s.poll(), DriverAction::Progress { .. }));
    assert!(matches!(zero_s.poll(), DriverAction::SendBytes { .. })); // ~M29
    zero_s.feed(b"ok\n");
    assert!(matches!(zero_s.poll(), DriverAction::SendBytes { .. })); // ~M23
    zero_s.feed(b"CMD M23 Received. File opened: 3DBenchy.gx Size: 0 File selected ok\n");
    match zero_s.poll() {
        DriverAction::Error { message } => {
            assert!(message.contains("Size: 0"), "unexpected error: {message}");
        }
        other => panic!("expected Error for M23 Size: 0, got {other:?}"),
    }

    // Filenames containing "fail" or "error" must not trigger a false-positive rejection.
    let mut ok_s = FlashForgeSession::new(FlashForgeOp::Upload {
        filename: "fail_test.gx".into(),
        data: b"G28\n".to_vec(),
        start_after: true,
    });
    assert!(matches!(ok_s.poll(), DriverAction::SendBytes { .. })); // ~M601 S1
    ok_s.feed(b"Control Success V2.1.\nok\n");
    assert!(matches!(ok_s.poll(), DriverAction::SendBytes { .. })); // ~M28
    ok_s.feed(b"ok\n");
    assert!(matches!(ok_s.poll(), DriverAction::SendBytes { .. })); // raw data
    assert!(matches!(ok_s.poll(), DriverAction::Progress { .. }));
    assert!(matches!(ok_s.poll(), DriverAction::SendBytes { .. })); // ~M29
    ok_s.feed(b"ok\n");
    assert!(matches!(ok_s.poll(), DriverAction::SendBytes { .. })); // ~M23
    ok_s.feed(b"File opened: 0:/user/fail_test.gx\nFile selected\nok\n");
    match ok_s.poll() {
        DriverAction::SendBytes { bytes, .. } => assert_eq!(bytes, b"~M119\r\n"),
        other => panic!("expected M119 verify start, got {other:?}"),
    }
}
