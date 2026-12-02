[indent=4]

uses GLib
uses Gee
uses GSlicer

namespace GSlicerTest

    const FF_PACKET_SIZE : int = 4112
    const FF_PACKET_PAYLOAD_SIZE : int = 4096
    const FF_GX_GCODE_OFFSET : int = 14512

    def _test_crc32(data : array of uint8, offset : int, length : int) : uint32
        crc : uint32 = 0xFFFFFFFFU
        var i = 0
        while i < length
            crc = crc ^ (uint32) data[offset + i]
            var bit = 0
            while bit < 8
                if (crc & 1U) != 0U
                    crc = (crc >> 1) ^ 0xEDB88320U
                else
                    crc = crc >> 1
                bit++
            i++
        return crc ^ 0xFFFFFFFFU

    def _read_u32_be(buf : array of uint8, off : int) : uint32
        return (((uint32) buf[off]) << 24) | \
            (((uint32) buf[off + 1]) << 16) | \
            (((uint32) buf[off + 2]) << 8) | \
            ((uint32) buf[off + 3])

    def _verify_packet(pkt : array of uint8, out counter : uint32, out plen : uint32) : bool
        counter = 0U
        plen = 0U
        if pkt.length != FF_PACKET_SIZE
            return false
        if pkt[0] != 0x5A or pkt[1] != 0x5A or pkt[2] != 0xA5 or pkt[3] != 0xA5
            return false
        counter = _read_u32_be(pkt, 4)
        plen = _read_u32_be(pkt, 8)
        var crc = _read_u32_be(pkt, 12)
        if plen == 0U or plen > (uint32) FF_PACKET_PAYLOAD_SIZE
            return false
        return _test_crc32(pkt, 16, (int) plen) == crc


    class MockAdventurer3Server : Object
        prop service : SocketService
        prop port : uint16 = 0
        prop auto_start_on_m23 : bool = true
        prop raw_v21_mode : bool = false
        prop machine_status : string = "READY"
        prop uploaded_name : string = ""
        prop uploaded_bytes : array of uint8 = new array of uint8[0]
        prop commands_seen : list of string
        prop m24_count : int = 0
        prop packets_received : int = 0

        construct() raises GLib.Error
            commands_seen = new list of string
            service = new SocketService()
            port = service.add_any_inet_port(null)
            service.incoming.connect(_on_incoming)
            service.start()

        def stop()
            service.stop()
            service.close()

        def _on_incoming(conn : SocketConnection, source : GLib.Object?) : bool
            _serve_connection.begin(conn)
            return true

        def async _serve_connection(conn : SocketConnection)
            var din = new DataInputStream(conn.input_stream)
            din.set_newline_type(DataStreamNewlineType.ANY)
            var dout = conn.output_stream

            try
                while true
                    len : size_t = 0
                    var line = yield din.read_line_utf8_async(Priority.DEFAULT, null, out len)
                    if line == null
                        break
                    var cmd = ((!) line).strip()
                    if cmd.length == 0
                        continue
                    commands_seen.add(cmd)

                    if cmd == "~M601 S1"
                        if raw_v21_mode
                            yield _write_str(dout, "CMD M601 Received.\r\nControl Success V2.1.\r\nok\r\n")
                        else
                            yield _write_str(dout, "CMD M601 Received.\r\nControl Success.\r\nok\r\n")
                    else if cmd == "~M602"
                        yield _write_str(dout, "CMD M602 Received.\r\nControl Release.\r\nok\r\n")
                        break
                    else if cmd == "~M115"
                        yield _write_str(dout, (
                            "CMD M115 Received.\r\n" +
                            "Machine Type: FlashForge Adventurer 3 Lite\r\n" +
                            "Machine Name: TestAdv3Lite\r\n" +
                            "Firmware: V1.3.7\r\n" +
                            "SN: SNADV3LITE001\r\n" +
                            "X: 150 Y: 150 Z: 150\r\n" +
                            "Tool Count: 1\r\n" +
                            "Mac Address: 88:A9:A7:12:34:56\r\n" +
                            "ok\r\n"
                        ))
                    else if cmd == "~M119"
                        yield _write_str(dout, @"CMD M119 Received.\r\nEndstop: X-max:0 Y-max:0 Z-min:0\r\nMachineStatus: $machine_status\r\nMoveMode: READY\r\nCurrentFile: $uploaded_name\r\nok\r\n")
                    else if cmd == "~M105"
                        yield _write_str(dout, "CMD M105 Received.\r\nT0:205 /205 B:60/60\r\nok\r\n")
                    else if cmd == "~M27"
                        var total = uploaded_bytes.length
                        var prog = total > 0 ? total / 2 : 0
                        yield _write_str(dout, @"CMD M27 Received.\r\nSD printing byte $prog/$total\r\nok\r\n")
                    else if cmd == "~M661"
                        yield _write_str(dout, "CMD M661 Received.\r\n0:/user/sample.gx\r\nok\r\n")
                    else if cmd.has_prefix("~M28 ")
                        var rest = cmd.substring(5).strip()
                        var sp = rest.index_of_char(' ')
                        assert(sp > 0)
                        var expected_size = int.parse(rest.substring(0, sp))
                        uploaded_name = rest.substring(sp + 1).strip()
                        yield _write_str(dout, "CMD M28 Received.\r\nok\r\n")

                        var assembled = new array of uint8[expected_size]
                        if raw_v21_mode
                            read_n : size_t = 0
                            var ok_raw = yield din.read_all_async(assembled, Priority.DEFAULT, null, out read_n)
                            assert(ok_raw and (int) read_n == expected_size)
                        else
                            var got = 0
                            expected_counter : uint32 = 0U
                            packets_received = 0
                            while got < expected_size
                                var pkt = new array of uint8[FF_PACKET_SIZE]
                                read_n : size_t = 0
                                var ok_read = yield din.read_all_async(pkt, Priority.DEFAULT, null, out read_n)
                                if not ok_read or read_n != FF_PACKET_SIZE
                                    yield _write_str(dout, "error\r\n")
                                    break
                                counter : uint32 = 0U
                                plen : uint32 = 0U
                                var valid = _verify_packet(pkt, out counter, out plen)
                                assert(valid)
                                assert(counter == expected_counter)
                                assert(got + (int) plen <= expected_size)
                                GLib.Memory.copy(&assembled[got], &pkt[16], (size_t) plen)
                                got += (int) plen
                                expected_counter++
                                packets_received++
                                yield _write_str(dout, "N0000 ok\r\n")
                        uploaded_bytes = assembled
                    else if cmd == "~M29"
                        yield _write_str(dout, "CMD M29 Received.\r\nDone saving file.\r\nok\r\n")
                    else if cmd.has_prefix("~M23 ")
                        uploaded_name = cmd.substring(5).strip()
                        if auto_start_on_m23
                            machine_status = "BUILDING_FROM_SD"
                        yield _write_str(dout, "CMD M23 Received.\r\nok\r\n")
                    else if cmd == "~M24"
                        m24_count++
                        machine_status = "BUILDING_FROM_SD"
                        yield _write_str(dout, "CMD M24 Received.\r\nok\r\n")
                    else if cmd == "~M25"
                        machine_status = "PAUSED"
                        yield _write_str(dout, "CMD M25 Received.\r\nok\r\n")
                    else if cmd == "~M26"
                        machine_status = "READY"
                        yield _write_str(dout, "CMD M26 Received.\r\nok\r\n")
                    else
                        yield _write_str(dout, "ok\r\n")
            except e : GLib.Error
                printerr("Mock server error: %s\n", e.message)
            finally
                try
                    conn.close(null)
                except
                    pass

        def async _write_str(dout : OutputStream, text : string) raises GLib.Error
            written : size_t = 0
            yield dout.write_all_async(text.data, Priority.DEFAULT, null, out written)


    class _FlowRunner : Object
        prop async_err : string? = null
        prop last_sent : int64 = 0
        prop last_total : int64 = 0
        prop progress_calls : int = 0
        _loop : MainLoop
        _driver : PrinterDriver
        _profile : PrinterProfile
        _gx_bytes : array of uint8

        construct(loop : MainLoop, driver : PrinterDriver, profile : PrinterProfile, gx_bytes : array of uint8)
            _loop = loop
            _driver = driver
            _profile = profile
            _gx_bytes = gx_bytes

        def run()
            _run_async.begin(_on_done)
            _loop.run()

        def _on_progress(sent : int64, total : int64)
            progress_calls++
            last_sent = sent
            last_total = total

        def _on_done(obj : GLib.Object?, res : AsyncResult)
            try
                _run_async.end(res)
            except e : GLib.Error
                async_err = e.message
            _loop.quit()

        def async _run_async() raises GLib.Error
            var info = yield _driver.fetch_info_async(_profile)
            assert(info.machine_type == "FlashForge Adventurer 3 Lite")
            assert(info.machine_name == "TestAdv3Lite")
            assert(info.serial_number == "SNADV3LITE001")
            assert(info.x_size == 150 and info.y_size == 150 and info.z_size == 150)

            var files = yield _driver.list_files_async(_profile)
            assert(files.size == 1)
            assert(files.get(0) == "0:/user/sample.gx")

            var remote = yield _driver.upload_file_async(_profile, "test cube.stl", _gx_bytes, true, _on_progress)
            assert(remote == "test_cube.gx")

            var st = yield _driver.fetch_status_async(_profile)
            assert(st.machine_status == "BUILDING_FROM_SD")
            assert(st.nozzle_temp == 205 and st.nozzle_target == 205)
            assert(st.bed_temp == 60 and st.bed_target == 60)
            assert(st.total_bytes == _gx_bytes.length)
            assert(st.progress_percent() > 40.0)


    class _M24FallbackRunner : Object
        prop err_msg : string? = null
        _loop : MainLoop
        _driver : PrinterDriver
        _profile : PrinterProfile

        construct(loop : MainLoop, driver : PrinterDriver, profile : PrinterProfile)
            _loop = loop
            _driver = driver
            _profile = profile

        def run()
            _run_async.begin(_on_done)
            _loop.run()

        def _on_done(obj : GLib.Object?, res : AsyncResult)
            try
                _run_async.end(res)
            except e : GLib.Error
                err_msg = e.message
            _loop.quit()

        def async _run_async() raises GLib.Error
            yield _driver.start_print_async(_profile, "test_cube.gx")


    class _BenchmarkRunner : Object
        prop async_err : string? = null
        prop elapsed_us : int64 = 0
        _loop : MainLoop
        _driver : PrinterDriver
        _profile : PrinterProfile
        _payload : array of uint8

        construct(loop : MainLoop, driver : PrinterDriver, profile : PrinterProfile, payload : array of uint8)
            _loop = loop
            _driver = driver
            _profile = profile
            _payload = payload

        def run()
            _run_async.begin(_on_done)
            _loop.run()

        def _on_done(obj : GLib.Object?, res : AsyncResult)
            try
                _run_async.end(res)
            except e : GLib.Error
                async_err = e.message
            _loop.quit()

        def async _run_async() raises GLib.Error
            var t0 = get_monotonic_time()
            var remote = yield _driver.upload_file_async(_profile, "bench_512k.gx", _payload, false)
            elapsed_us = get_monotonic_time() - t0
            assert(remote == "bench_512k.gx")


init : int
    if args.length < 2
        printerr("Usage: %s <flashforge-plugin.so>\n", args[0])
        return 1

    var ok = true
    server : GSlicerTest.MockAdventurer3Server? = null

    try
        var reg = DriverRegistry.get_default()
        var drv = reg.load_plugin_file(args[1])

        // 1. Slice a 20 mm cube with Adventurer 3 Lite profile & verify center-origin + no G0
        var profile = drv.create_profile("adventurer-3-lite", "adv3-test", "Test Adv3 Lite", "127.0.0.1", 8899)
        var settings = new SliceSettings()
        settings.layer_height = 0.4
        settings.first_layer_height = 0.4
        settings.perimeters = 2
        settings.infill_percent = 25

        var cube = StlParser.build_unit_cube(20.0)
        cube.center_on_bed_with_origin(profile.bed_width, profile.bed_depth, profile.uses_center_origin())
        var bounds = cube.bounds()
        assert(bounds.min.approx_eq(Vec3(-10.0, -10.0, 0.0)))
        assert(bounds.max.approx_eq(Vec3(10.0, 10.0, 20.0)))

        var layers = Slicer.slice_mesh(cube, settings)
        assert(layers.size == 50)
        var gcode = GCodeEmitter.emit(layers, profile, settings)
        assert(not gcode.contains("G0 "))
        assert(gcode.contains("M118 X"))
        assert(gcode.contains("Z20.00 T0"))
        assert(not gcode.contains("{bound_x}"))
        assert(gcode.contains("M132 X Y Z A B"))
        assert(gcode.contains("M104 S205 T0"))
        assert(gcode.contains("M140 S60 T0"))
        assert(gcode.contains("G1 Z0.400 F1200"))

        var gx_bytes = drv.package_payload(layers, gcode, profile, settings, cube)
        assert(gx_bytes.length == GSlicerTest.FF_GX_GCODE_OFFSET + gcode.length)
        assert(gx_bytes.length > GSlicerTest.FF_PACKET_PAYLOAD_SIZE * 3)

        // 2. Spin up loopback mock Adventurer 3 Lite server & test TCP 8899 via driver
        server = new GSlicerTest.MockAdventurer3Server()
        var srv = (!) server
        profile.port = (int) srv.port

        var loop = new MainLoop()
        var runner = new GSlicerTest._FlowRunner(loop, drv, profile, gx_bytes)
        runner.run()

        if runner.async_err != null
            printerr("Client async failure: %s\n", (!) runner.async_err)
            return 1

        assert(runner.progress_calls >= 4)
        assert(runner.last_sent == gx_bytes.length)
        assert(runner.last_total == gx_bytes.length)
        assert(srv.uploaded_bytes.length == gx_bytes.length)
        var bi = 0
        while bi < gx_bytes.length
            assert(srv.uploaded_bytes[bi] == gx_bytes[bi])
            bi++
        assert(srv.uploaded_name == "0:/user/test_cube.gx")
        assert(srv.m24_count == 0)

        // 3. Test M23 firmware variant that stays READY and requires M24 to start
        srv.auto_start_on_m23 = false
        srv.machine_status = "READY"
        srv.m24_count = 0
        var loop2 = new MainLoop()
        var runner2 = new GSlicerTest._M24FallbackRunner(loop2, drv, profile)
        runner2.run()
        if runner2.err_msg != null
            printerr("M24 fallback test failed: %s\n", (!) runner2.err_msg)
            return 1
        assert(srv.m24_count == 1)

        // 4. Test Control Success V2.1. raw unframed streaming (as on Adventurer 3 v1.2.5)
        srv.raw_v21_mode = true
        srv.auto_start_on_m23 = true
        srv.machine_status = "READY"
        srv.uploaded_bytes = new array of uint8[0]
        var small_gx = drv.package_payload(layers, "G28\nM132 X Y Z A B\n", profile, settings, null)
        var loop3 = new MainLoop()
        var runner3 = new GSlicerTest._FlowRunner(loop3, drv, profile, small_gx)
        runner3.run()
        if runner3.async_err != null
            printerr("V2.1 raw upload test failed: %s\n", (!) runner3.async_err)
            return 1
        assert(srv.uploaded_bytes.length == small_gx.length)
        var ri = 0
        while ri < small_gx.length
            assert(srv.uploaded_bytes[ri] == small_gx[ri])
            ri++

        // 5. Throughput benchmark: 512 KiB V2.1 raw upload (old 45ms/4KB pace was ~79 KB/s => ~6.5s)
        var bench_size = 512 * 1024
        var bench_buf = new array of uint8[bench_size]
        var ki = 0
        while ki < bench_size
            bench_buf[ki] = (uint8) ((ki * 31 + 7) & 0xFF)
            ki++

        srv.raw_v21_mode = true
        srv.uploaded_bytes = new array of uint8[0]
        var loop4 = new MainLoop()
        var bench_raw = new GSlicerTest._BenchmarkRunner(loop4, drv, profile, bench_buf)
        bench_raw.run()
        if bench_raw.async_err != null
            printerr("V2.1 raw benchmark failed: %s\n", (!) bench_raw.async_err)
            return 1
        assert(srv.uploaded_bytes.length == bench_size)
        var bvi = 0
        while bvi < bench_size
            assert(srv.uploaded_bytes[bvi] == bench_buf[bvi])
            bvi++

        var raw_sec = ((double) bench_raw.elapsed_us) / 1000000.0
        var raw_kbps = ((double) bench_size / 1024.0) / Math.fmax(raw_sec, 1.0e-6)
        print("Benchmark V2.1 raw 512 KiB upload: %.2f ms (%.1f KB/s, %.1fx over 79 KB/s baseline)", raw_sec * 1000.0, raw_kbps, raw_kbps / 79.0)
        assert(raw_kbps >= 316.0)

        // 6. Throughput benchmark: 256 KiB legacy 4112-byte CRC32 framed upload
        var framed_size = 256 * 1024
        var framed_buf = bench_buf[0:framed_size]
        srv.raw_v21_mode = false
        srv.uploaded_bytes = new array of uint8[0]
        var loop5 = new MainLoop()
        var bench_framed = new GSlicerTest._BenchmarkRunner(loop5, drv, profile, framed_buf)
        bench_framed.run()
        if bench_framed.async_err != null
            printerr("Framed benchmark failed: %s\n", (!) bench_framed.async_err)
            return 1
        assert(srv.uploaded_bytes.length == framed_size)
        var framed_sec = ((double) bench_framed.elapsed_us) / 1000000.0
        var framed_kbps = ((double) framed_size / 1024.0) / Math.fmax(framed_sec, 1.0e-6)
        print("Benchmark framed 4112B 256 KiB upload: %.2f ms (%.1f KB/s)", framed_sec * 1000.0, framed_kbps)
        assert(framed_kbps >= 316.0)
    except e : GLib.Error
        printerr("FAIL: %s\n", e.message)
        ok = false
    finally
        if server != null
            ((!) server).stop()

    if not ok
        return 1

    print("PASS: flashforge network integration test")
    return 0
