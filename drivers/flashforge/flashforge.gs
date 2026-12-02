[indent=4]

uses GLib
uses Gee
uses GSlicer

namespace GSlicerFlashForge

    /**
     * Error domain raised by FlashForge file formatting and network transport operations.
     *
     * {{{ #!genie
     * uses GSlicerFlashForge
     * var caught = false
     * try
     *     raise new FlashForgeError.PROTOCOL_ERROR("bad reply")
     * except e : FlashForgeError
     *     caught = e isa FlashForgeError.PROTOCOL_ERROR
     * assert(caught)
     * }}}
     */
    exception FlashForgeError
        CONNECTION_FAILED
        PROTOCOL_ERROR
        TIMEOUT
        TRANSFER_FAILED
        INVALID_FILENAME
        INVALID_DATA


    /**
     * Supported FlashForge hardware models.
     *
     * {{{ #!genie
     * uses GSlicerFlashForge
     * var m = FlashForgeModel.ADVENTURER_3_LITE
     * assert(m == FlashForgeModel.ADVENTURER_3_LITE)
     * }}}
     */
    enum FlashForgeModel
        ADVENTURER_3_LITE


    /**
     * Metadata fields stored in the 58-byte FlashForge .gx (xgcode 1.0) header.
     *
     * {{{ #!genie
     * uses GSlicerFlashForge
     * var meta = GxMetadata()
     * meta.layer_height_um = 200
     * meta.bed_temp = 60
     * meta.right_temp = 205
     * assert(meta.multi_extruder == 1)
     * assert(meta.layer_height_um == 200)
     * }}}
     */
    struct GxMetadata
        print_time_sec : int32
        filament_mm_right : int32
        filament_mm_left : int32
        multi_extruder : int16
        layer_height_um : int16
        shells : int16
        print_speed : int16
        bed_temp : int16
        right_temp : int16
        left_temp : int16

        /**
         * Initializes default single-extruder metadata values.
         */
        construct()
            print_time_sec = 0
            filament_mm_right = 0
            filament_mm_left = 0
            multi_extruder = 1
            layer_height_um = 200
            shells = 2
            print_speed = 50
            bed_temp = 60
            right_temp = 205
            left_temp = 0


    /**
     * FlashForge protocol, .gx container encoding, discovery, and printer profile helpers.
     *
     * Implements the FlashForge Adventurer 3 Lite (center-origin 150x150x150, xgcode 1.0
     * .gx format, TCP port 8899 ~M601/~M28/~M29/~M23/~M115/~M119/~M105/~M27 protocol).
     */
    class FlashForge : Object

        const DRIVER_ID : string = "flashforge"
        const DEFAULT_PORT : int = 8899
        const GX_HEADER_SIZE : int = 58
        const GX_BMP_WIDTH : int = 80
        const GX_BMP_HEIGHT : int = 60
        const GX_BMP_SIZE : int = 14454
        const GX_GCODE_OFFSET : int = 14512
        const PACKET_SIZE : int = 4112
        const PACKET_PAYLOAD_SIZE : int = 4096
        const RAW_CHUNK_SIZE : int = 16384
        const DEFAULT_SEND_BUFFER_BYTES : int = 32768
        const ADVENTURER_3_LITE_MODEL_ID : string = "flashforge-adventurer-3-lite"

        _crc32_table : static array of uint32 = new array of uint32[0]

        /**
         * Builds a configured PrinterProfile for the FlashForge Adventurer 3 Lite.
         *
         * Uses center-origin [-75..+75] coordinates, G1-only travel moves, integer
         * temperatures with T0, M132 EEPROM offset recall, and TCP 8899 transport.
         *
         * {{{ #!genie
         * uses GSlicer, GSlicerFlashForge
         * var p = FlashForge.adventurer_3_lite_profile("adv3", "Lab Adv3", "192.168.1.42", 8899)
         * assert(p.id == "adv3")
         * assert(p.driver_id == FlashForge.DRIVER_ID)
         * assert(p.model == FlashForge.ADVENTURER_3_LITE_MODEL_ID)
         * assert(p.uses_center_origin())
         * assert(p.use_g1_for_travel)
         * assert(p.dialect == "flashforge-gx")
         * assert(p.output_format == "gx")
         * assert(p.transport == "flashforge-tcp")
         * assert(p.has_network())
         * assert(p.max_hotend_temp == 240)
         * assert(p.max_bed_temp == 100)
         * assert(p.start_gcode.contains("M132 X Y Z A B"))
         * assert(p.validate())
         * }}}
         */
        def static adventurer_3_lite_profile(id : string = "adventurer-3-lite", name : string = "FlashForge Adventurer 3 Lite", host : string = "", port : int = 8899) : PrinterProfile
            var p = new PrinterProfile()
            p.id = id
            p.name = name
            p.model = ADVENTURER_3_LITE_MODEL_ID
            p.driver_id = DRIVER_ID
            p.bed_width = 150.0
            p.bed_depth = 150.0
            p.bed_height = 150.0
            p.origin_mode = OriginMode.CENTER
            p.use_g1_for_travel = true
            p.dialect = "flashforge-gx"
            p.output_format = "gx"
            p.transport = "flashforge-tcp"
            p.host = host
            p.port = port > 0 ? port : DEFAULT_PORT
            p.nozzle_diameter = 0.4
            p.filament_diameter = 1.75
            p.hotend_temp = 205
            p.bed_temp = 60
            p.max_hotend_temp = 240
            p.max_bed_temp = 100
            p.start_gcode = (
                "M118 X{bound_x} Y{bound_y} Z{bound_z} T0\n" +
                "M83\n" +
                "M140 S{bed_temp} T0\n" +
                "M104 S{hotend_temp} T0\n" +
                "M104 S0 T1\n" +
                "M107\n" +
                "G90\n" +
                "G28\n" +
                "M132 X Y Z A B\n" +
                "G1 Z50.00 F400\n" +
                "G161 X Y F3300\n" +
                "M7 T0\n" +
                "M6 T0\n" +
                "M651\n" +
                "M108 T0\n" +
                "G92 E0\n"
            )
            p.end_gcode = (
                "M104 S0 T0\n" +
                "M140 S0 T0\n" +
                "G162 Z F1800\n" +
                "G28 X Y\n" +
                "M132 X Y A B\n" +
                "M652\n" +
                "M107\n" +
                "G91\n" +
                "M18\n"
            )
            return p

        /**
         * Returns true if model_id identifies a FlashForge Adventurer 3 Lite alias.
         *
         * {{{ #!genie
         * uses GSlicerFlashForge
         * assert(FlashForge.is_adventurer_3_lite_model("flashforge-adventurer-3-lite"))
         * assert(FlashForge.is_adventurer_3_lite_model("adventurer-3-lite"))
         * assert(FlashForge.is_adventurer_3_lite_model("adv3-lite"))
         * assert(not FlashForge.is_adventurer_3_lite_model("other-printer"))
         * }}}
         */
        def static is_adventurer_3_lite_model(model_id : string) : bool
            var clean = model_id.strip().ascii_down()
            return clean == ADVENTURER_3_LITE_MODEL_ID or clean == "adventurer-3-lite" or clean == "adv3-lite"

        /**
         * Sanitizes a model or file name into a short ASCII .gx filename safe for 0:/user/.
         *
         * Keeps only [A-Za-z0-9_-] in the stem and caps stem length at 20 characters so
         * 0:/user/<name>.gx stays safely under the firmware's 36-byte path limit.
         *
         * {{{ #!genie
         * uses GSlicerFlashForge
         * assert(FlashForge.sanitize_filename("/tmp/My Cool Part (v2).stl") == "My_Cool_Part__v2_.gx")
         * assert(FlashForge.sanitize_filename("very_long_model_filename_exceeding_limit.gx").length <= 23)
         * assert(FlashForge.sanitize_filename("...").has_suffix(".gx"))
         * }}}
         */
        def static sanitize_filename(raw : string) : string
            var base = Path.get_basename(raw).strip()
            var lower = base.ascii_down()
            if lower.has_suffix(".gcode")
                base = base.substring(0, base.length - 6)
            else if lower.has_suffix(".stl")
                base = base.substring(0, base.length - 4)
            else if lower.has_suffix(".gx")
                base = base.substring(0, base.length - 3)

            var sb = new GLib.StringBuilder()
            var i = 0
            while i < base.length and sb.len < 20
                var ch = base[i]
                var is_alpha = (ch >= 'A' and ch <= 'Z') or (ch >= 'a' and ch <= 'z')
                var is_digit = (ch >= '0' and ch <= '9')
                if is_alpha or is_digit or ch == '_' or ch == '-'
                    sb.append_c(ch)
                else
                    sb.append_c('_')
                i++

            if sb.len == 0
                sb.append("print")
            return sb.str + ".gx"

        /**
         * Computes standard IEEE 802.3 CRC32 over data[offset : offset + length] using a 256-entry table.
         *
         * {{{ #!genie
         * uses GSlicerFlashForge
         * var sample = "123456789".data
         * assert(FlashForge.crc32(sample) == 0xCBF43926U)
         * assert(FlashForge.crc32(new array of uint8[0]) == 0U)
         * }}}
         */
        def static crc32(data : array of uint8, offset : int = 0, length : int = -1) : uint32
            if offset < 0 or offset >= data.length
                return 0U
            var actual_len = length < 0 ? (data.length - offset) : length
            if actual_len <= 0
                return 0U
            if offset + actual_len > data.length
                actual_len = data.length - offset

            _ensure_crc32_table()
            crc : uint32 = 0xFFFFFFFFU
            var i = 0
            while i < actual_len
                crc = _crc32_table[(crc ^ (uint32) data[offset + i]) & 0xFFU] ^ (crc >> 8)
                i++
            return crc ^ 0xFFFFFFFFU

        /**
         * Renders an uncompressed 80x60 24-bit Windows BMP thumbnail (14,454 bytes).
         *
         * {{{ #!genie
         * uses GSlicer, GSlicerFlashForge
         * var cube = StlParser.build_unit_cube(20.0)
         * cube.center_on_bed_with_origin(150.0, 150.0, true)
         * var bmp = FlashForge.render_thumbnail_bmp(cube, 150.0, 150.0, true)
         * assert(bmp.length == FlashForge.GX_BMP_SIZE)
         * assert(bmp[0] == 'B' and bmp[1] == 'M')
         * }}}
         */
        def static render_thumbnail_bmp(mesh : Mesh?, bed_width : double = 150.0, bed_depth : double = 150.0, center_origin : bool = true) : array of uint8
            var bmp = new array of uint8[GX_BMP_SIZE]

            // 14-byte BITMAPFILEHEADER
            bmp[0] = (uint8) 'B'
            bmp[1] = (uint8) 'M'
            _write_uint32_le(bmp, 2, (uint32) GX_BMP_SIZE)
            _write_uint32_le(bmp, 6, 0U)
            _write_uint32_le(bmp, 10, 54U)

            // 40-byte BITMAPINFOHEADER
            _write_uint32_le(bmp, 14, 40U)
            _write_int32_le(bmp, 18, GX_BMP_WIDTH)
            _write_int32_le(bmp, 22, GX_BMP_HEIGHT)
            _write_uint16_le(bmp, 26, (uint16) 1)
            _write_uint16_le(bmp, 28, (uint16) 24)
            _write_uint32_le(bmp, 30, 0U)
            _write_uint32_le(bmp, 34, (uint32) (GX_BMP_WIDTH * GX_BMP_HEIGHT * 3))
            _write_int32_le(bmp, 38, 2835)
            _write_int32_le(bmp, 42, 2835)
            _write_uint32_le(bmp, 46, 0U)
            _write_uint32_le(bmp, 50, 0U)

            // Fill dark background
            var y = 0
            while y < GX_BMP_HEIGHT
                var x = 0
                while x < GX_BMP_WIDTH
                    _set_bmp_pixel(bmp, x, y, 32, 36, 44)
                    x++
                y++

            // Draw build plate border
            var bx = 6
            while bx < GX_BMP_WIDTH - 6
                _set_bmp_pixel(bmp, bx, 6, 95, 105, 120)
                _set_bmp_pixel(bmp, bx, GX_BMP_HEIGHT - 7, 95, 105, 120)
                bx++
            var by = 6
            while by < GX_BMP_HEIGHT - 6
                _set_bmp_pixel(bmp, 6, by, 95, 105, 120)
                _set_bmp_pixel(bmp, GX_BMP_WIDTH - 7, by, 95, 105, 120)
                by++

            if mesh != null and ((!) mesh).triangle_count() > 0
                var m = (!) mesh
                var safe_w = bed_width > 1.0 ? bed_width : 150.0
                var safe_d = bed_depth > 1.0 ? bed_depth : 150.0
                var min_x = center_origin ? (-safe_w * 0.5) : 0.0
                var min_y = center_origin ? (-safe_d * 0.5) : 0.0

                for var boxed_tri in m.triangles
                    var tri = (!) boxed_tri
                    x0 : int = 0
                    y0 : int = 0
                    x1 : int = 0
                    y1 : int = 0
                    x2 : int = 0
                    y2 : int = 0
                    _project_bmp_point(tri.v0, min_x, safe_w, min_y, safe_d, out x0, out y0)
                    _project_bmp_point(tri.v1, min_x, safe_w, min_y, safe_d, out x1, out y1)
                    _project_bmp_point(tri.v2, min_x, safe_w, min_y, safe_d, out x2, out y2)
                    _draw_bmp_line(bmp, x0, y0, x1, y1, 224, 144, 64)
                    _draw_bmp_line(bmp, x1, y1, x2, y2, 224, 144, 64)
                    _draw_bmp_line(bmp, x2, y2, x0, y0, 224, 144, 64)

            return bmp

        /**
         * Builds GxMetadata from sliced layers, G-code text, printer profile, and slice settings.
         *
         * {{{ #!genie
         * uses Gee, GSlicer, GSlicerFlashForge
         * var p = FlashForge.adventurer_3_lite_profile()
         * var s = new SliceSettings()
         * var layer = new SliceLayer(0, 0.2, 0.2)
         * layer.toolpaths.add(ToolpathSegment(Vec2(-25.0, 0.0), Vec2(25.0, 0.0), MoveKind.PERIMETER))
         * var layers = new list of SliceLayer
         * layers.add(layer)
         * var gcode = GCodeEmitter.emit(layers, p, s)
         * var meta = FlashForge.build_gx_metadata(layers, gcode, p, s)
         * assert(meta.layer_height_um == 200)
         * assert(meta.bed_temp == 60)
         * assert(meta.right_temp == 205)
         * assert(meta.print_time_sec >= 1)
         * assert(meta.filament_mm_right > 0)
         * }}}
         */
        def static build_gx_metadata(layers : list of (SliceLayer), gcode : string, profile : PrinterProfile, settings : SliceSettings) : GxMetadata
            var meta = GxMetadata()
            meta.print_time_sec = (int32) GCodeEmitter.estimate_print_time_sec(layers, settings)
            meta.filament_mm_right = (int32) Math.round(GCodeEmitter.estimate_filament_mm(gcode))
            meta.filament_mm_left = 0
            meta.multi_extruder = 1
            meta.layer_height_um = (int16) Math.round(settings.layer_height * 1000.0)
            meta.shells = (int16) settings.perimeters
            meta.print_speed = (int16) Math.round(settings.print_speed)
            meta.bed_temp = (int16) profile.bed_temp
            meta.right_temp = (int16) profile.hotend_temp
            meta.left_temp = 0
            return meta

        /**
         * Packages ASCII G-code, metadata, and an 80x60 BMP thumbnail into a FlashForge .gx binary.
         *
         * {{{ #!genie,throws
         * uses GSlicerFlashForge
         * var meta = GxMetadata()
         * meta.print_time_sec = 123
         * meta.filament_mm_right = 456
         * meta.layer_height_um = 200
         * meta.shells = 2
         * meta.print_speed = 50
         * meta.bed_temp = 60
         * meta.right_temp = 205
         * var gx = FlashForge.encode_gx("G28\nM132 X Y Z A B\n", meta)
         * assert(gx.length == FlashForge.GX_GCODE_OFFSET + "G28\nM132 X Y Z A B\n".length)
         * var parsed = FlashForge.parse_gx_header(gx)
         * assert(parsed.print_time_sec == 123)
         * assert(parsed.filament_mm_right == 456)
         * assert(parsed.layer_height_um == 200)
         * assert(parsed.bed_temp == 60)
         * assert(parsed.right_temp == 205)
         * assert(FlashForge.extract_gx_gcode(gx) == "G28\nM132 X Y Z A B\n")
         * }}}
         */
        def static encode_gx(gcode : string, meta : GxMetadata, mesh : Mesh? = null, bed_width : double = 150.0, bed_depth : double = 150.0, center_origin : bool = true) : array of uint8
            var bmp = render_thumbnail_bmp(mesh, bed_width, bed_depth, center_origin)
            var gcode_len = gcode.length
            var out_bytes = new array of uint8[GX_GCODE_OFFSET + gcode_len]

            // 12-byte magic: "xgcode 1.0\n\0"
            var magic = "xgcode 1.0\n"
            var mi = 0
            while mi < magic.length
                out_bytes[mi] = magic.data[mi]
                mi++
            out_bytes[11] = 0

            _write_int32_le(out_bytes, 12, 0)
            _write_int32_le(out_bytes, 16, GX_HEADER_SIZE)
            _write_int32_le(out_bytes, 20, GX_GCODE_OFFSET)
            _write_int32_le(out_bytes, 24, GX_GCODE_OFFSET)
            _write_int32_le(out_bytes, 28, meta.print_time_sec)
            _write_int32_le(out_bytes, 32, meta.filament_mm_right)
            _write_int32_le(out_bytes, 36, meta.filament_mm_left)
            _write_int16_le(out_bytes, 40, meta.multi_extruder)
            _write_int16_le(out_bytes, 42, meta.layer_height_um)
            _write_int16_le(out_bytes, 44, (int16) 0)
            _write_int16_le(out_bytes, 46, meta.shells)
            _write_int16_le(out_bytes, 48, meta.print_speed)
            _write_int16_le(out_bytes, 50, meta.bed_temp)
            _write_int16_le(out_bytes, 52, meta.right_temp)
            _write_int16_le(out_bytes, 54, meta.left_temp)
            out_bytes[56] = 0xFE
            out_bytes[57] = 0xFE

            GLib.Memory.copy(&out_bytes[GX_HEADER_SIZE], bmp, GX_BMP_SIZE)
            if gcode_len > 0
                GLib.Memory.copy(&out_bytes[GX_GCODE_OFFSET], gcode.data, gcode_len)
            return out_bytes

        /**
         * Validates and parses the 58-byte xgcode 1.0 header from a .gx byte buffer.
         */
        def static parse_gx_header(data : array of uint8) : GxMetadata raises FlashForgeError
            if data.length < GX_GCODE_OFFSET
                raise new FlashForgeError.INVALID_DATA("GX file too short")
            var expected_magic = "xgcode 1.0\n"
            var i = 0
            while i < expected_magic.length
                if data[i] != expected_magic.data[i]
                    raise new FlashForgeError.INVALID_DATA("Invalid xgcode 1.0 magic header")
                i++
            if data[11] != 0
                raise new FlashForgeError.INVALID_DATA("Missing null terminator in xgcode magic")

            var bmp_start = _read_int32_le(data, 16)
            var gcode_start = _read_int32_le(data, 20)
            if bmp_start != GX_HEADER_SIZE or gcode_start < GX_GCODE_OFFSET or gcode_start > data.length
                raise new FlashForgeError.INVALID_DATA("Invalid xgcode section offsets")

            var meta = GxMetadata()
            meta.print_time_sec = _read_int32_le(data, 28)
            meta.filament_mm_right = _read_int32_le(data, 32)
            meta.filament_mm_left = _read_int32_le(data, 36)
            meta.multi_extruder = _read_int16_le(data, 40)
            meta.layer_height_um = _read_int16_le(data, 42)
            meta.shells = _read_int16_le(data, 46)
            meta.print_speed = _read_int16_le(data, 48)
            meta.bed_temp = _read_int16_le(data, 50)
            meta.right_temp = _read_int16_le(data, 52)
            meta.left_temp = _read_int16_le(data, 54)
            return meta

        /**
         * Extracts the embedded ASCII G-code payload from a .gx byte buffer.
         */
        def static extract_gx_gcode(data : array of uint8) : string raises FlashForgeError
            parse_gx_header(data)
            var gcode_start = _read_int32_le(data, 20)
            var gcode_len = data.length - gcode_start
            var buf = new array of uint8[gcode_len + 1]
            if gcode_len > 0
                GLib.Memory.copy(buf, &data[gcode_start], gcode_len)
            buf[gcode_len] = 0
            return (string) buf

        /**
         * Writes binary .gx data to disk.
         *
         * {{{ #!genie,throws
         * uses GLib, GSlicerFlashForge
         * # var tmp = DirUtils.make_tmp("gslicer-gx-XXXXXX")
         * # var path = Path.build_filename(tmp, "part.gx")
         * var gx = FlashForge.encode_gx("G28\n", GxMetadata())
         * FlashForge.write_gx_file(path, gx)
         * loaded : array of uint8
         * FileUtils.get_data(path, out loaded)
         * assert(loaded.length == gx.length)
         * # FileUtils.unlink(path)
         * # DirUtils.remove(tmp)
         * }}}
         */
        def static write_gx_file(path : string, gx_bytes : array of uint8) raises GLib.Error
            FileUtils.set_data(path, gx_bytes)

        /**
         * Populates a pre-allocated 4,112-byte FlashForge TCP 8899 packet in-place.
         *
         * Zeroes any trailing padding bytes when length < PACKET_PAYLOAD_SIZE so a
         * single buffer can be reused across all packets in an upload.
         *
         * {{{ #!genie,throws
         * uses GSlicerFlashForge
         * var pkt = new array of uint8[FlashForge.PACKET_SIZE]
         * var payload = "HELLO".data
         * FlashForge.fill_data_packet(pkt, 3U, payload, 0, payload.length)
         * counter : uint32 = 0
         * plen : uint32 = 0
         * crc : uint32 = 0
         * assert(FlashForge.parse_data_packet_header(pkt, out counter, out plen, out crc))
         * assert(counter == 3U and plen == 5U and pkt[16 + 5] == 0)
         * }}}
         */
        def static fill_data_packet(pkt : array of uint8, counter : uint32, payload : array of uint8, offset : int, length : int) raises FlashForgeError
            if pkt.length != PACKET_SIZE
                raise new FlashForgeError.INVALID_DATA("Destination packet buffer must be 4112 bytes")
            if length <= 0 or length > PACKET_PAYLOAD_SIZE
                raise new FlashForgeError.INVALID_DATA("Packet length must be in 1..4096")
            if offset < 0 or offset + length > payload.length
                raise new FlashForgeError.INVALID_DATA("Packet slice out of bounds")

            pkt[0] = 0x5A
            pkt[1] = 0x5A
            pkt[2] = 0xA5
            pkt[3] = 0xA5
            _write_uint32_be(pkt, 4, counter)
            _write_uint32_be(pkt, 8, (uint32) length)
            var sum = crc32(payload, offset, length)
            _write_uint32_be(pkt, 12, sum)
            GLib.Memory.copy(&pkt[16], &payload[offset], length)
            if length < PACKET_PAYLOAD_SIZE
                GLib.Memory.set(&pkt[16 + length], 0, (size_t) (PACKET_PAYLOAD_SIZE - length))

        /**
         * Builds a 4,112-byte FlashForge TCP 8899 upload packet with CRC32 over unpadded payload.
         *
         * {{{ #!genie,throws
         * uses GSlicerFlashForge
         * var payload = "HELLO_FLASHFORGE".data
         * var pkt = FlashForge.build_data_packet(7U, payload, 0, payload.length)
         * assert(pkt.length == FlashForge.PACKET_SIZE)
         * counter : uint32 = 0
         * plen : uint32 = 0
         * crc : uint32 = 0
         * assert(FlashForge.parse_data_packet_header(pkt, out counter, out plen, out crc))
         * assert(counter == 7U)
         * assert(plen == (uint32) payload.length)
         * assert(crc == FlashForge.crc32(payload))
         * }}}
         */
        def static build_data_packet(counter : uint32, payload : array of uint8, offset : int, length : int) : array of uint8 raises FlashForgeError
            var pkt = new array of uint8[PACKET_SIZE]
            fill_data_packet(pkt, counter, payload, offset, length)
            return pkt

        /**
         * Verifies a 4,112-byte FlashForge upload packet header and unpadded CRC32 checksum.
         */
        def static parse_data_packet_header(packet : array of uint8, out counter : uint32, out length : uint32, out checksum : uint32) : bool
            counter = 0U
            length = 0U
            checksum = 0U
            if packet.length != PACKET_SIZE
                return false
            if packet[0] != 0x5A or packet[1] != 0x5A or packet[2] != 0xA5 or packet[3] != 0xA5
                return false
            counter = _read_uint32_be(packet, 4)
            length = _read_uint32_be(packet, 8)
            checksum = _read_uint32_be(packet, 12)
            if length == 0U or length > (uint32) PACKET_PAYLOAD_SIZE
                return false
            var actual = crc32(packet, 16, (int) length)
            return actual == checksum

        /**
         * Returns true when a response line marks command completion ("ok", "ok.", "N0000 ok").
         *
         * {{{ #!genie
         * uses GSlicerFlashForge
         * assert(FlashForge.is_ok_line("ok\r\n"))
         * assert(FlashForge.is_ok_line("ok."))
         * assert(FlashForge.is_ok_line("N0001 ok"))
         * assert(not FlashForge.is_ok_line("CMD M115 Received."))
         * }}}
         */
        def static is_ok_line(line : string) : bool
            var t = line.replace("\r", "").replace("\n", "").strip().ascii_down()
            if t == "ok" or t == "ok."
                return true
            if t.has_suffix(" ok") or t.has_suffix(" ok.")
                return true
            return false

        /**
         * Parses a ~M115 machine info response into PrinterInfo.
         *
         * {{{ #!genie
         * uses GSlicer, GSlicerFlashForge
         * var resp = "CMD M115 Received.\nMachine Type: FlashForge Adventurer 3 Lite\nMachine Name: MyAdv3\nFirmware: V1.3.7\nSN: SNFF123456\nX: 150 Y: 150 Z: 150\nTool Count: 1\nMac Address: 88:A9:A7:00:11:22\nok\n"
         * var info = FlashForge.parse_m115_response(resp)
         * assert(info.machine_type == "FlashForge Adventurer 3 Lite")
         * assert(info.machine_name == "MyAdv3")
         * assert(info.firmware == "V1.3.7")
         * assert(info.serial_number == "SNFF123456")
         * assert(info.x_size == 150 and info.y_size == 150 and info.z_size == 150)
         * assert(info.tool_count == 1)
         * assert(info.mac_address == "88:A9:A7:00:11:22")
         * }}}
         */
        def static parse_m115_response(text : string) : PrinterInfo
            var info = new PrinterInfo()
            info.raw_response = text
            var lines = text.split("\n")
            for var raw in lines
                var line = raw.replace("\r", "").strip()
                if line.length == 0
                    continue
                if line.has_prefix("Machine Type:")
                    info.machine_type = line.substring(13).strip()
                else if line.has_prefix("Machine Name:")
                    info.machine_name = line.substring(13).strip()
                else if line.has_prefix("Firmware:")
                    info.firmware = line.substring(9).strip()
                else if line.has_prefix("SN:")
                    info.serial_number = line.substring(3).strip()
                else if line.has_prefix("Tool Count:")
                    info.tool_count = int.parse(line.substring(11).strip())
                else if line.has_prefix("Mac Address:")
                    info.mac_address = line.substring(12).strip()
                else if line.has_prefix("X:")
                    info.x_size = _extract_labeled_int(line, "X:")
                    info.y_size = _extract_labeled_int(line, "Y:")
                    info.z_size = _extract_labeled_int(line, "Z:")
            return info

        /**
         * Parses a ~M119 status response into an existing PrinterStatus.
         *
         * {{{ #!genie
         * uses GSlicer, GSlicerFlashForge
         * var st = new PrinterStatus()
         * FlashForge.parse_m119_response("Endstop: X-max:0 Y-max:0 Z-min:0\nMachineStatus: BUILDING_FROM_SD\nMoveMode: MOVING\nCurrentFile: benchy.gx\nok\n", st)
         * assert(st.machine_status == "BUILDING_FROM_SD")
         * assert(st.move_mode == "MOVING")
         * assert(st.current_file == "benchy.gx")
         * }}}
         */
        def static parse_m119_response(text : string, status : PrinterStatus)
            var lines = text.split("\n")
            for var raw in lines
                var line = raw.replace("\r", "").strip()
                if line.has_prefix("MachineStatus:")
                    status.machine_status = line.substring(14).strip()
                else if line.has_prefix("MoveMode:")
                    status.move_mode = line.substring(9).strip()
                else if line.has_prefix("CurrentFile:")
                    status.current_file = line.substring(12).strip()

        /**
         * Parses a ~M105 temperature response into an existing PrinterStatus.
         *
         * {{{ #!genie
         * uses GSlicer, GSlicerFlashForge
         * var st = new PrinterStatus()
         * FlashForge.parse_m105_response("CMD M105 Received.\nT0:204 /205 B:59/60\nok\n", st)
         * assert(st.nozzle_temp == 204 and st.nozzle_target == 205)
         * assert(st.bed_temp == 59 and st.bed_target == 60)
         * }}}
         */
        def static parse_m105_response(text : string, status : PrinterStatus)
            cur_n : int = 0
            tgt_n : int = 0
            if _parse_temp_pair(text, "T0:", out cur_n, out tgt_n)
                status.nozzle_temp = cur_n
                status.nozzle_target = tgt_n
            cur_b : int = 0
            tgt_b : int = 0
            if _parse_temp_pair(text, "B:", out cur_b, out tgt_b)
                status.bed_temp = cur_b
                status.bed_target = tgt_b

        /**
         * Parses a ~M27 SD print progress response into an existing PrinterStatus.
         *
         * {{{ #!genie
         * uses GSlicer, GSlicerFlashForge
         * var st = new PrinterStatus()
         * FlashForge.parse_m27_response("CMD M27 Received.\nSD printing byte 1234/5678\nok\n", st)
         * assert(st.progress_bytes == 1234 and st.total_bytes == 5678)
         * }}}
         */
        def static parse_m27_response(text : string, status : PrinterStatus)
            var idx = text.index_of("SD printing byte ")
            if idx < 0
                return
            var rest = text.substring(idx + 17).strip()
            var slash = rest.index_of_char('/')
            if slash <= 0
                return
            var cur_str = rest.substring(0, slash).strip()
            var tail = rest.substring(slash + 1).strip()
            var end_pos = 0
            while end_pos < tail.length and tail[end_pos] >= '0' and tail[end_pos] <= '9'
                end_pos++
            if end_pos <= 0
                return
            var tot_str = tail.substring(0, end_pos)
            cur_val : int64 = 0
            tot_val : int64 = 0
            if int64.try_parse(cur_str, out cur_val) and int64.try_parse(tot_str, out tot_val)
                status.progress_bytes = cur_val
                status.total_bytes = tot_val

        /**
         * Parses file entries returned by ~M661 on 0:/user/.
         *
         * {{{ #!genie
         * uses GSlicerFlashForge
         * var files = FlashForge.parse_m661_response("CMD M661 Received.\n0:/user/cube.gx\n0:/user/benchy.gx\nok\n")
         * assert(files.size == 2)
         * assert(files.get(0) == "0:/user/cube.gx")
         * assert(files.get(1) == "0:/user/benchy.gx")
         * }}}
         */
        def static parse_m661_response(text : string) : list of string
            var files = new list of string
            var lines = text.split("\n")
            for var raw in lines
                var line = raw.replace("\r", "").strip()
                if line.length == 0 or line.has_prefix("CMD ") or is_ok_line(line)
                    continue
                if line.has_prefix("D") and line.length > 2 and line[1] == ':'
                    line = line.substring(2).strip()
                if line.length > 0
                    files.add(line)
            return files

        /**
         * Builds the 16-byte UDP multicast discovery probe for 225.0.0.9:19000.
         *
         * {{{ #!genie
         * uses GSlicerFlashForge
         * ip : array of uint8 = { 192, 168, 1, 100 }
         * var probe = FlashForge.build_multicast_probe(ip)
         * assert(probe.length == 16)
         * assert(probe[0] == 192 and probe[3] == 100)
         * assert(probe[4] == 0x46 and probe[5] == 0x50)
         * }}}
         */
        def static build_multicast_probe(local_ipv4 : array of uint8) : array of uint8
            var pkt = new array of uint8[16]
            if local_ipv4.length >= 4
                pkt[0] = local_ipv4[0]
                pkt[1] = local_ipv4[1]
                pkt[2] = local_ipv4[2]
                pkt[3] = local_ipv4[3]
            pkt[4] = 0x46
            pkt[5] = 0x50
            return pkt

        /**
         * Parses a FlashForge UDP multicast or HF-A11ASSISTHREAD discovery reply.
         *
         * {{{ #!genie
         * uses GSlicer, GSlicerFlashForge
         * var hf = FlashForge.parse_discovery_reply("192.168.1.50,88A9A7001122,Adventurer3Lite".data, "192.168.1.50")
         * assert(hf != null)
         * assert(hf.ip == "192.168.1.50")
         * assert(hf.name == "Adventurer3Lite")
         * assert(hf.serial_or_mac == "88A9A7001122")
         * assert(hf.driver_id == FlashForge.DRIVER_ID)
         * }}}
         */
        def static parse_discovery_reply(data : array of uint8, sender_ip : string) : DiscoveredPrinter?
            if data.length == 0
                return null

            var buf = new array of uint8[data.length + 1]
            GLib.Memory.copy(buf, data, data.length)
            buf[data.length] = 0

            var text = ((string) buf).replace("\r", "").replace("\n", "").strip()
            if text.contains(",") and text.length >= 7
                var parts = text.split(",")
                if parts.length >= 2 and parts[0].strip().contains(".")
                    var p = new DiscoveredPrinter()
                    p.driver_id = DRIVER_ID
                    p.model_id = ADVENTURER_3_LITE_MODEL_ID
                    p.ip = parts[0].strip()
                    p.port = DEFAULT_PORT
                    p.serial_or_mac = parts[1].strip()
                    p.name = parts.length >= 3 and parts[2].strip().length > 0 ? parts[2].strip() : "FlashForge Printer"
                    p.raw_response = text
                    return p

            // Binary FlashForge discovery reply: printer name in leading ASCII bytes
            var name_sb = new GLib.StringBuilder()
            var i = 0
            while i < data.length and i < 64
                var b = data[i]
                if b == 0
                    break
                if b >= 32 and b <= 126
                    name_sb.append_c((char) b)
                i++
            var found = new DiscoveredPrinter()
            found.driver_id = DRIVER_ID
            found.model_id = ADVENTURER_3_LITE_MODEL_ID
            found.ip = sender_ip
            found.port = DEFAULT_PORT
            found.name = name_sb.len > 0 ? name_sb.str.strip() : "FlashForge Printer"
            found.raw_response = found.name
            return found

        /**
         * Performs best-effort UDP LAN discovery on 225.0.0.9:19000 and broadcast 48899.
         */
        def static discover_printers(timeout_ms : int = 1200) : list of DiscoveredPrinter
            var found = new list of DiscoveredPrinter
            var seen_ips = new Gee.HashSet of string()
            sock : GLib.Socket? = null
            try
                sock = new GLib.Socket(SocketFamily.IPV4, SocketType.DATAGRAM, SocketProtocol.UDP)
                var s = (!) sock
                s.set_broadcast(true)
                s.set_blocking(false)
                s.bind(new InetSocketAddress(new InetAddress.any(SocketFamily.IPV4), 0), true)

                local_ip : array of uint8 = { 127, 0, 0, 1 }
                var probe = build_multicast_probe(local_ip)
                var mcast_addr = new InetSocketAddress(new InetAddress.from_string("225.0.0.9"), 19000)
                try
                    s.send_to(mcast_addr, probe, null)
                except
                    pass

                var bcast_addr = new InetSocketAddress(new InetAddress.from_string("255.255.255.255"), 48899)
                try
                    s.send_to(bcast_addr, "HF-A11ASSISTHREAD".data, null)
                except
                    pass

                var deadline = get_monotonic_time() + ((int64) timeout_ms * 1000)
                var rx_buf = new array of uint8[1024]
                while get_monotonic_time() < deadline
                    var rem = deadline - get_monotonic_time()
                    if rem <= 0
                        break
                    var wait_us = rem > 200000 ? 200000 : rem
                    if not s.condition_timed_wait(IOCondition.IN, wait_us, null)
                        continue
                    src_addr : SocketAddress? = null
                    try
                        var n = s.receive_from(out src_addr, rx_buf, null)
                        if n > 0 and src_addr != null and src_addr isa InetSocketAddress
                            var inet = ((InetSocketAddress) src_addr).get_address().to_string()
                            var slice = rx_buf[0:n]
                            var parsed = parse_discovery_reply(slice, inet)
                            if parsed != null and not seen_ips.contains(((!) parsed).ip)
                                seen_ips.add(((!) parsed).ip)
                                found.add((!) parsed)
                    except
                        break
            except
                pass
            finally
                if sock != null
                    try
                        ((!) sock).close()
                    except
                        pass
            return found

        def static _ensure_crc32_table()
            if _crc32_table.length == 256
                return
            var tbl = new array of uint32[256]
            i : uint32 = 0U
            while i < 256U
                var c = i
                var b = 0
                while b < 8
                    if (c & 1U) != 0U
                        c = (c >> 1) ^ 0xEDB88320U
                    else
                        c = c >> 1
                    b++
                tbl[i] = c
                i++
            _crc32_table = tbl

        def static _set_bmp_pixel(bmp : array of uint8, x : int, y : int, r : uint8, g : uint8, b : uint8)
            if x < 0 or x >= GX_BMP_WIDTH or y < 0 or y >= GX_BMP_HEIGHT
                return
            var offset = 54 + (y * GX_BMP_WIDTH + x) * 3
            bmp[offset] = b
            bmp[offset + 1] = g
            bmp[offset + 2] = r

        def static _project_bmp_point(v : Vec3, min_x : double, span_x : double, min_y : double, span_y : double, out px : int, out py : int)
            var nx = (v.x - min_x) / span_x
            var ny = (v.y - min_y) / span_y
            var fx = 8.0 + nx * (GX_BMP_WIDTH - 16)
            var fy = 8.0 + ny * (GX_BMP_HEIGHT - 16) + Math.fmin(10.0, v.z * 0.15)
            px = (int) Math.round(fx)
            py = (int) Math.round(fy)

        def static _draw_bmp_line(bmp : array of uint8, x0 : int, y0 : int, x1 : int, y1 : int, r : uint8, g : uint8, b : uint8)
            var dx = (x1 - x0).abs()
            var sx = x0 < x1 ? 1 : -1
            var dy = -(y1 - y0).abs()
            var sy = y0 < y1 ? 1 : -1
            var err = dx + dy
            var cx = x0
            var cy = y0
            while true
                _set_bmp_pixel(bmp, cx, cy, r, g, b)
                if cx == x1 and cy == y1
                    break
                var e2 = 2 * err
                if e2 >= dy
                    err += dy
                    cx += sx
                if e2 <= dx
                    err += dx
                    cy += sy

        def static _extract_labeled_int(line : string, label : string) : int
            var idx = line.index_of(label)
            if idx < 0
                return 0
            var sub = line.substring(idx + label.length).strip()
            var end_pos = 0
            while end_pos < sub.length and sub[end_pos] >= '0' and sub[end_pos] <= '9'
                end_pos++
            if end_pos == 0
                return 0
            return int.parse(sub.substring(0, end_pos))

        def static _parse_temp_pair(text : string, prefix : string, out cur : int, out tgt : int) : bool
            cur = 0
            tgt = 0
            var idx = text.index_of(prefix)
            if idx < 0
                return false
            var sub = text.substring(idx + prefix.length).strip()
            var slash = sub.index_of_char('/')
            if slash <= 0
                return false
            var cur_str = sub.substring(0, slash).strip()
            var tail = sub.substring(slash + 1).strip()
            var end_pos = 0
            while end_pos < tail.length and tail[end_pos] >= '0' and tail[end_pos] <= '9'
                end_pos++
            if end_pos <= 0
                return false
            cur_val : int = 0
            tgt_val : int = 0
            if int.try_parse(cur_str, out cur_val) and int.try_parse(tail.substring(0, end_pos), out tgt_val)
                cur = cur_val
                tgt = tgt_val
                return true
            return false

        def static _write_uint16_le(buf : array of uint8, offset : int, val : uint16)
            buf[offset] = (uint8) (val & 0xFFU)
            buf[offset + 1] = (uint8) ((val >> 8) & 0xFFU)

        def static _write_int16_le(buf : array of uint8, offset : int, val : int16)
            _write_uint16_le(buf, offset, (uint16) val)

        def static _read_int16_le(buf : array of uint8, offset : int) : int16
            var u = ((uint16) buf[offset]) | (((uint16) buf[offset + 1]) << 8)
            return (int16) u

        def static _write_uint32_le(buf : array of uint8, offset : int, val : uint32)
            buf[offset] = (uint8) (val & 0xFFU)
            buf[offset + 1] = (uint8) ((val >> 8) & 0xFFU)
            buf[offset + 2] = (uint8) ((val >> 16) & 0xFFU)
            buf[offset + 3] = (uint8) ((val >> 24) & 0xFFU)

        def static _write_int32_le(buf : array of uint8, offset : int, val : int32)
            _write_uint32_le(buf, offset, (uint32) val)

        def static _read_int32_le(buf : array of uint8, offset : int) : int32
            var u = ((uint32) buf[offset]) | \
                (((uint32) buf[offset + 1]) << 8) | \
                (((uint32) buf[offset + 2]) << 16) | \
                (((uint32) buf[offset + 3]) << 24)
            return (int32) u

        def static _write_uint32_be(buf : array of uint8, offset : int, val : uint32)
            buf[offset] = (uint8) ((val >> 24) & 0xFFU)
            buf[offset + 1] = (uint8) ((val >> 16) & 0xFFU)
            buf[offset + 2] = (uint8) ((val >> 8) & 0xFFU)
            buf[offset + 3] = (uint8) (val & 0xFFU)

        def static _read_uint32_be(buf : array of uint8, offset : int) : uint32
            return (((uint32) buf[offset]) << 24) | \
                (((uint32) buf[offset + 1]) << 16) | \
                (((uint32) buf[offset + 2]) << 8) | \
                ((uint32) buf[offset + 3])


    /**
     * Async TCP port 8899 client for FlashForge Adventurer 3 Lite and compatible printers.
     *
     * Uses TCP_NODELAY, bounded SO_SNDBUF for natural kernel TCP backpressure,
     * 16 KB raw V2.1 streaming chunks without artificial sleep delays, and
     * pre-allocated packet buffers for legacy 4,112-byte framed transfers.
     *
     * {{{ #!genie
     * uses GSlicerFlashForge
     * var client = new FlashForgeClient("192.168.1.50", 8899)
     * assert(client.host == "192.168.1.50")
     * assert(client.port == 8899)
     * assert(client.raw_chunk_size == FlashForge.RAW_CHUNK_SIZE)
     * assert(client.raw_chunk_delay_ms == 0)
     * assert(not client.connected)
     * }}}
     */
    class FlashForgeClient : Object
        prop host : string = ""
        prop port : int = FlashForge.DEFAULT_PORT
        prop timeout_sec : uint = 30
        prop connected : bool = false
        prop use_raw_upload : bool = false
        prop send_buffer_bytes : int = FlashForge.DEFAULT_SEND_BUFFER_BYTES
        prop raw_chunk_size : int = FlashForge.RAW_CHUNK_SIZE
        prop raw_chunk_delay_ms : uint = 0

        _conn : SocketConnection? = null
        _din : DataInputStream? = null
        _dout : OutputStream? = null

        /**
         * Creates a TCP 8899 client targeting host and port.
         */
        construct(host : string = "", port : int = 8899)
            self.host = host.strip()
            self.port = port > 0 ? port : FlashForge.DEFAULT_PORT
            delay_env : unowned string? = Environment.get_variable("GSLICER_FLASHFORGE_RAW_DELAY_MS")
            if delay_env != null and ((!) delay_env).strip().length > 0
                parsed_delay : int = 0
                if int.try_parse(((!) delay_env).strip(), out parsed_delay) and parsed_delay >= 0
                    self.raw_chunk_delay_ms = (uint) parsed_delay

        /**
         * Connects over TCP, tunes socket options for upload, and claims host control via ~M601 S1.
         */
        def async connect_async(cancellable : Cancellable? = null) raises FlashForgeError, GLib.Error
            if host.strip().length == 0
                raise new FlashForgeError.CONNECTION_FAILED("Printer host IP is empty")
            if connected
                return

            var client = new SocketClient()
            client.timeout = timeout_sec
            try
                _conn = yield client.connect_to_host_async(host, (uint16) port, cancellable)
            except e : GLib.Error
                _conn = null
                raise new FlashForgeError.CONNECTION_FAILED("Failed to connect to %s:%d: %s".printf(host, port, e.message))

            var c = (!) _conn
            GSlicer.socket_tune_for_upload(c.socket.fd, send_buffer_bytes)
            _din = new DataInputStream(c.input_stream)
            ((!) _din).set_newline_type(DataStreamNewlineType.ANY)
            _dout = c.output_stream
            connected = true

            var reply = yield send_command_async("M601 S1", cancellable)
            if reply.ascii_down().contains("control failed")
                yield disconnect_async(cancellable)
                raise new FlashForgeError.PROTOCOL_ERROR("Printer refused control session (~M601 S1)")
            // Adventurer 3 firmware (e.g. v1.2.5) replying "Control Success V2.1." expects raw
            // unframed byte streaming after ~M28 with no 0x5A5AA5A5 header or per-packet ok ACK.
            if reply.ascii_down().contains("v2.1")
                use_raw_upload = true

        /**
         * Releases host control via ~M602 and closes the TCP connection.
         */
        def async disconnect_async(cancellable : Cancellable? = null)
            if connected and _dout != null and _din != null
                try
                    yield send_command_async("M602", cancellable)
                except
                    pass
            connected = false
            _din = null
            _dout = null
            if _conn != null
                try
                    ((!) _conn).close(cancellable)
                except
                    pass
                _conn = null

        /**
         * Sends a single sequential ~<cmd>\r\n command and waits until an "ok" line is read.
         */
        def async send_command_async(cmd : string, cancellable : Cancellable? = null) : string raises FlashForgeError, GLib.Error
            if not connected or _din == null or _dout == null
                raise new FlashForgeError.CONNECTION_FAILED("Not connected to printer")

            var clean = cmd.strip()
            if clean.has_prefix("~")
                clean = clean.substring(1)
            var wire = @"~$clean\r\n"
            written : size_t = 0
            yield ((!) _dout).write_all_async(wire.data, Priority.DEFAULT, cancellable, out written)
            return yield _read_until_ok_async(cancellable)

        /**
         * Queries static printer identification (~M115).
         */
        def async get_info_async(cancellable : Cancellable? = null) : PrinterInfo raises FlashForgeError, GLib.Error
            var raw = yield send_command_async("M115", cancellable)
            return FlashForge.parse_m115_response(raw)

        /**
         * Queries live machine state (~M119), temperatures (~M105), and print progress (~M27).
         */
        def async get_status_async(cancellable : Cancellable? = null) : PrinterStatus raises FlashForgeError, GLib.Error
            var status = new PrinterStatus()
            var m119 = yield send_command_async("M119", cancellable)
            FlashForge.parse_m119_response(m119, status)
            var m105 = yield send_command_async("M105", cancellable)
            FlashForge.parse_m105_response(m105, status)
            var m27 = yield send_command_async("M27", cancellable)
            FlashForge.parse_m27_response(m27, status)
            return status

        /**
         * Lists stored print files on 0:/user/ (~M661).
         */
        def async list_files_async(cancellable : Cancellable? = null) : list of string raises FlashForgeError, GLib.Error
            var raw = yield send_command_async("M661", cancellable)
            return FlashForge.parse_m661_response(raw)

        /**
         * Uploads binary .gx bytes to 0:/user/<sanitized_filename>.
         *
         * In Control Success V2.1 mode, streams raw 16 KB chunks relying on bounded SO_SNDBUF
         * and TCP receive-window backpressure, then waits for kernel queue drain before ~M29.
         * In legacy mode, streams 4,112-byte CRC32 packets using a reusable packet buffer.
         */
        def async upload_file_async(filename : string, data : array of uint8, progress_cb : TransferProgressCallback? = null, cancellable : Cancellable? = null) : string raises FlashForgeError, GLib.Error
            if not connected or _din == null or _dout == null
                raise new FlashForgeError.CONNECTION_FAILED("Not connected to printer")
            if data.length == 0
                raise new FlashForgeError.INVALID_DATA("Cannot upload empty file")

            var remote_name = FlashForge.sanitize_filename(filename)
            var open_cmd = @"M28 $(data.length) 0:/user/$remote_name"
            var open_reply = yield send_command_async(open_cmd, cancellable)
            if open_reply.ascii_down().contains("error")
                raise new FlashForgeError.TRANSFER_FAILED("Printer rejected M28 upload open: " + open_reply)

            counter : uint32 = 0U
            var offset = 0
            if use_raw_upload
                var chunk_cap = raw_chunk_size > 0 ? raw_chunk_size : FlashForge.RAW_CHUNK_SIZE
                var alloc_cap = data.length < chunk_cap ? data.length : chunk_cap
                var chunk_buf = new array of uint8[alloc_cap]
                while offset < data.length
                    var remaining = data.length - offset
                    var chunk_len = remaining > chunk_cap ? chunk_cap : remaining
                    written : size_t = 0
                    if chunk_len == chunk_buf.length
                        GLib.Memory.copy(chunk_buf, &data[offset], chunk_len)
                        yield ((!) _dout).write_all_async(chunk_buf, Priority.DEFAULT, cancellable, out written)
                    else
                        var tail_buf = data[offset : offset + chunk_len]
                        yield ((!) _dout).write_all_async(tail_buf, Priority.DEFAULT, cancellable, out written)
                    if written != chunk_len
                        raise new FlashForgeError.TRANSFER_FAILED("Short write on raw chunk %u".printf(counter))
                    if raw_chunk_delay_ms > 0
                        yield GSlicer.delay_ms_async(raw_chunk_delay_ms, cancellable)
                    offset += chunk_len
                    counter++
                    if progress_cb != null
                        progress_cb((int64) offset, (int64) data.length)
                if _conn != null
                    yield GSlicer.wait_socket_drain_async(((!) _conn).socket, timeout_sec * 1000, cancellable)
            else
                var pkt_buf = new array of uint8[FlashForge.PACKET_SIZE]
                while offset < data.length
                    var remaining = data.length - offset
                    var chunk_len = remaining > FlashForge.PACKET_PAYLOAD_SIZE ? FlashForge.PACKET_PAYLOAD_SIZE : remaining
                    FlashForge.fill_data_packet(pkt_buf, counter, data, offset, chunk_len)
                    written : size_t = 0
                    yield ((!) _dout).write_all_async(pkt_buf, Priority.DEFAULT, cancellable, out written)
                    if written != pkt_buf.length
                        raise new FlashForgeError.TRANSFER_FAILED("Short write on packet %u".printf(counter))
                    var ack = yield _read_until_ok_async(cancellable)
                    if ack.ascii_down().contains("error") or ack.ascii_down().contains("resend")
                        raise new FlashForgeError.TRANSFER_FAILED("Packet %u rejected: %s".printf(counter, ack))
                    offset += chunk_len
                    counter++
                    if progress_cb != null
                        progress_cb((int64) offset, (int64) data.length)

            yield send_command_async("M29", cancellable)
            return remote_name

        /**
         * Starts printing a file already stored on 0:/user/, checking M119 before optional M24.
         */
        def async start_print_async(filename : string, cancellable : Cancellable? = null) raises FlashForgeError, GLib.Error
            var remote_name = FlashForge.sanitize_filename(filename)
            yield send_command_async(@"M23 0:/user/$remote_name", cancellable)
            var st = new PrinterStatus()
            var m119 = yield send_command_async("M119", cancellable)
            FlashForge.parse_m119_response(m119, st)
            if st.machine_status != "BUILDING_FROM_SD"
                yield send_command_async("M24", cancellable)

        /**
         * Uploads .gx data and optionally triggers printing on the printer.
         */
        def async upload_and_print_async(filename : string, data : array of uint8, start_now : bool = true, progress_cb : TransferProgressCallback? = null, cancellable : Cancellable? = null) : string raises FlashForgeError, GLib.Error
            var remote_name = yield upload_file_async(filename, data, progress_cb, cancellable)
            if start_now
                yield start_print_async(remote_name, cancellable)
            return remote_name

        /**
         * Pauses an active SD/internal print (~M25).
         */
        def async pause_print_async(cancellable : Cancellable? = null) raises FlashForgeError, GLib.Error
            yield send_command_async("M25", cancellable)

        /**
         * Resumes a paused SD/internal print (~M24).
         */
        def async resume_print_async(cancellable : Cancellable? = null) raises FlashForgeError, GLib.Error
            yield send_command_async("M24", cancellable)

        /**
         * Cancels an active SD/internal print (~M26).
         */
        def async cancel_print_async(cancellable : Cancellable? = null) raises FlashForgeError, GLib.Error
            yield send_command_async("M26", cancellable)

        /**
         * Sets chamber RGB LED color (~M146).
         */
        def async set_led_async(r : uint8, g : uint8, b : uint8, cancellable : Cancellable? = null) raises FlashForgeError, GLib.Error
            yield send_command_async(@"M146 r$r g$g b$b F0", cancellable)

        /**
         * Connects, fetches ~M115 info, and disconnects cleanly.
         */
        def async fetch_info_once_async(cancellable : Cancellable? = null) : PrinterInfo raises FlashForgeError, GLib.Error
            yield connect_async(cancellable)
            try
                return yield get_info_async(cancellable)
            finally
                yield disconnect_async(cancellable)

        /**
         * Connects, fetches live status (~M119/~M105/~M27), and disconnects cleanly.
         */
        def async fetch_status_once_async(cancellable : Cancellable? = null) : PrinterStatus raises FlashForgeError, GLib.Error
            yield connect_async(cancellable)
            try
                return yield get_status_async(cancellable)
            finally
                yield disconnect_async(cancellable)

        /**
         * Connects, uploads .gx data (and optionally starts print), and disconnects cleanly.
         */
        def async send_gx_once_async(filename : string, data : array of uint8, start_now : bool = true, progress_cb : TransferProgressCallback? = null, cancellable : Cancellable? = null) : string raises FlashForgeError, GLib.Error
            yield connect_async(cancellable)
            try
                return yield upload_and_print_async(filename, data, start_now, progress_cb, cancellable)
            finally
                yield disconnect_async(cancellable)

        def async _read_until_ok_async(cancellable : Cancellable? = null) : string raises FlashForgeError, GLib.Error
            if _din == null
                raise new FlashForgeError.CONNECTION_FAILED("Input stream closed")
            var sb = new GLib.StringBuilder()
            while true
                len : size_t = 0
                var line = yield ((!) _din).read_line_utf8_async(Priority.DEFAULT, cancellable, out len)
                if line == null
                    raise new FlashForgeError.PROTOCOL_ERROR("Unexpected EOF waiting for printer 'ok'")
                var l = (!) line
                sb.append(l)
                sb.append_c('\n')
                if FlashForge.is_ok_line(l)
                    break
            return sb.str
