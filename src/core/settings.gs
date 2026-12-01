[indent=4]

uses GLib

namespace GSlicer

    /**
     * Coordinate origin convention for a printer build plate.
     *
     * {{{ #!genie
     * uses GSlicer
     * assert(OriginMode.CORNER != OriginMode.CENTER)
     * }}}
     */
    enum OriginMode
        CORNER
        CENTER


    /**
     * Firmware G-code dialect emitted by GCodeEmitter.
     *
     * {{{ #!genie
     * uses GSlicer
     * assert(GCodeDialect.REPRAP != GCodeDialect.FLASHFORGE_GX)
     * }}}
     */
    enum GCodeDialect
        REPRAP
        FLASHFORGE_GX


    /**
     * Exported print file container format.
     *
     * {{{ #!genie
     * uses GSlicer
     * assert(OutputFormat.GCODE != OutputFormat.GX)
     * }}}
     */
    enum OutputFormat
        GCODE
        GX


    /**
     * Network transport backend used to communicate with a printer.
     *
     * {{{ #!genie
     * uses GSlicer
     * assert(PrinterTransport.NONE != PrinterTransport.FLASHFORGE_TCP)
     * }}}
     */
    enum PrinterTransport
        NONE
        FLASHFORGE_TCP


    /**
     * Printer hardware profile and start/end G-code templates.
     *
     * {{{ #!genie
     * uses GSlicer
     * var p = new PrinterProfile()
     * assert(p.name == "RepRapFirmware DIY")
     * assert(p.bed_width == 150.0)
     * assert(p.bed_depth == 150.0)
     * assert(p.bed_height == 150.0)
     * assert(p.nozzle_diameter == 0.4)
     * assert(p.filament_diameter == 1.75)
     * assert(p.hotend_temp == 205)
     * assert(p.bed_temp == 60)
     * assert(p.origin_mode == OriginMode.CORNER)
     * assert(p.dialect == GCodeDialect.REPRAP)
     * assert(p.output_format == OutputFormat.GCODE)
     * assert(p.transport == PrinterTransport.NONE)
     * assert(p.validate())
     * }}}
     */
    class PrinterProfile : Object
        prop id : string = "reprap-diy"
        prop name : string = "RepRapFirmware DIY"
        prop model : string = "reprap-generic"
        prop bed_width : double = 150.0
        prop bed_depth : double = 150.0
        prop bed_height : double = 150.0
        prop origin_mode : OriginMode = OriginMode.CORNER
        prop dialect : GCodeDialect = GCodeDialect.REPRAP
        prop output_format : OutputFormat = OutputFormat.GCODE
        prop transport : PrinterTransport = PrinterTransport.NONE
        prop host : string = ""
        prop port : int = 0
        prop nozzle_diameter : double = 0.4
        prop filament_diameter : double = 1.75
        prop hotend_temp : int = 205
        prop bed_temp : int = 60
        prop max_hotend_temp : int = 300
        prop max_bed_temp : int = 120
        prop start_gcode : string
        prop end_gcode : string

        /**
         * Creates a printer profile with default RepRapFirmware start and end G-code.
         *
         * {{{ #!genie
         * uses GSlicer
         * var p = new PrinterProfile()
         * assert(p.start_gcode.contains("{hotend_temp}"))
         * assert(p.end_gcode.contains("{bed_depth}"))
         * }}}
         */
        construct()
            start_gcode = "G21 ; mm\nG90 ; absolute positioning\nM83 ; relative extruder\nG28 ; home all axes\nM140 S{bed_temp}\nM104 S{hotend_temp}\nM190 S{bed_temp}\nM109 S{hotend_temp}\nG92 E0\n"
            end_gcode = "M104 S0\nM140 S0\nG91\nG1 Z5 F600\nG90\nG1 X0 Y{bed_depth} F3000\nM84\n"

        /**
         * Returns true when all physical dimensions, ports, and temperatures are valid.
         *
         * {{{ #!genie
         * uses GSlicer
         * var p = new PrinterProfile()
         * assert(p.validate())
         * p.bed_width = 0.0
         * assert(not p.validate())
         * p.bed_width = 150.0
         * p.hotend_temp = 0
         * p.bed_temp = 0
         * assert(p.validate())
         * p.bed_temp = -1
         * assert(not p.validate())
         * p.bed_temp = 60
         * p.port = 70000
         * assert(not p.validate())
         * p.port = 8899
         * p.hotend_temp = 350
         * assert(not p.validate())
         * }}}
         */
        def validate() : bool
            if bed_width <= 0.0 or bed_depth <= 0.0 or bed_height <= 0.0
                return false
            if nozzle_diameter <= 0.0 or filament_diameter <= 0.0
                return false
            if max_hotend_temp < 0 or max_bed_temp < 0
                return false
            if hotend_temp < 0 or bed_temp < 0
                return false
            if hotend_temp > max_hotend_temp or bed_temp > max_bed_temp
                return false
            if port < 0 or port > 65535
                return false
            return true

        /**
         * Returns true when this printer places coordinate (0, 0) at the center of the bed.
         *
         * {{{ #!genie
         * uses GSlicer
         * var p = new PrinterProfile()
         * assert(not p.uses_center_origin())
         * p.origin_mode = OriginMode.CENTER
         * assert(p.uses_center_origin())
         * }}}
         */
        def uses_center_origin() : bool
            return origin_mode == OriginMode.CENTER

        /**
         * Returns the preferred output file extension (".gcode" or ".gx").
         *
         * {{{ #!genie
         * uses GSlicer
         * var p = new PrinterProfile()
         * assert(p.file_extension() == ".gcode")
         * p.output_format = OutputFormat.GX
         * assert(p.file_extension() == ".gx")
         * }}}
         */
        def file_extension() : string
            return output_format == OutputFormat.GX ? ".gx" : ".gcode"

        /**
         * Returns true when a network transport, non-empty host, and valid port are configured.
         *
         * {{{ #!genie
         * uses GSlicer
         * var p = new PrinterProfile()
         * assert(not p.has_network())
         * p.transport = PrinterTransport.FLASHFORGE_TCP
         * p.host = "192.168.1.50"
         * p.port = 8899
         * assert(p.has_network())
         * }}}
         */
        def has_network() : bool
            return transport != PrinterTransport.NONE and host.strip().length > 0 and port > 0

        /**
         * Returns an independent copy of this PrinterProfile.
         *
         * {{{ #!genie
         * uses GSlicer
         * var p = new PrinterProfile()
         * p.name = "Copy Source"
         * p.hotend_temp = 215
         * var c = p.clone()
         * c.name = "Mutated"
         * assert(p.name == "Copy Source")
         * assert(c.hotend_temp == 215)
         * }}}
         */
        def clone() : PrinterProfile
            var copy = new PrinterProfile()
            copy.id = id
            copy.name = name
            copy.model = model
            copy.bed_width = bed_width
            copy.bed_depth = bed_depth
            copy.bed_height = bed_height
            copy.origin_mode = origin_mode
            copy.dialect = dialect
            copy.output_format = output_format
            copy.transport = transport
            copy.host = host
            copy.port = port
            copy.nozzle_diameter = nozzle_diameter
            copy.filament_diameter = filament_diameter
            copy.hotend_temp = hotend_temp
            copy.bed_temp = bed_temp
            copy.max_hotend_temp = max_hotend_temp
            copy.max_bed_temp = max_bed_temp
            copy.start_gcode = start_gcode
            copy.end_gcode = end_gcode
            return copy

        /**
         * Formats start_gcode by substituting bed and temperature placeholders.
         *
         * {{{ #!genie
         * uses GSlicer
         * var p = new PrinterProfile()
         * p.hotend_temp = 210
         * p.bed_temp = 65
         * var gcode = p.format_start_gcode()
         * assert(gcode.contains("M104 S210"))
         * assert(gcode.contains("M140 S65"))
         * assert(not gcode.contains("{hotend_temp}"))
         * assert(not gcode.contains("{bed_temp}"))
         * p.start_gcode = "W={bed_width} D={bed_depth}"
         * p.bed_width = 200.5
         * p.bed_depth = 180.0
         * assert(p.format_start_gcode() == "W=200.5 D=180.0")
         * }}}
         */
        def format_start_gcode() : string
            return format_start_gcode_with_bounds(0.0, 0.0, 0.0)

        /**
         * Formats start_gcode substituting bed, temperature, and model bounding-box placeholders.
         *
         * {{{ #!genie
         * uses GSlicer
         * var p = new PrinterProfile()
         * p.start_gcode = "M118 X{bound_x} Y{bound_y} Z{bound_z} T0"
         * assert(p.format_start_gcode_with_bounds(12.5, 25.0, 10.25) == "M118 X12.50 Y25.00 Z10.25 T0")
         * }}}
         */
        def format_start_gcode_with_bounds(bound_x : double, bound_y : double, bound_z : double) : string
            var result = _format_gcode(start_gcode)
            result = result.replace("{bound_x}", _format_num(bound_x, "%.2f"))
            result = result.replace("{bound_y}", _format_num(bound_y, "%.2f"))
            result = result.replace("{bound_z}", _format_num(bound_z, "%.2f"))
            return result

        /**
         * Formats end_gcode by substituting bed and temperature placeholders.
         *
         * {{{ #!genie
         * uses GSlicer
         * var p = new PrinterProfile()
         * p.bed_depth = 175.5
         * var gcode = p.format_end_gcode()
         * assert(gcode.contains("G1 X0 Y175.5 F3000"))
         * assert(not gcode.contains("{bed_depth}"))
         * }}}
         */
        def format_end_gcode() : string
            return _format_gcode(end_gcode)

        /**
         * Serializes OriginMode to its config string ("corner" or "center").
         *
         * {{{ #!genie
         * uses GSlicer
         * assert(PrinterProfile.origin_mode_to_string(OriginMode.CENTER) == "center")
         * assert(PrinterProfile.origin_mode_from_string("center") == OriginMode.CENTER)
         * assert(PrinterProfile.origin_mode_from_string("corner") == OriginMode.CORNER)
         * }}}
         */
        def static origin_mode_to_string(mode : OriginMode) : string
            return mode == OriginMode.CENTER ? "center" : "corner"

        /**
         * Parses OriginMode from a config string, defaulting to CORNER.
         */
        def static origin_mode_from_string(raw : string) : OriginMode
            return raw.strip().ascii_down() == "center" ? OriginMode.CENTER : OriginMode.CORNER

        /**
         * Serializes GCodeDialect to its config string ("reprap" or "flashforge-gx").
         *
         * {{{ #!genie
         * uses GSlicer
         * assert(PrinterProfile.dialect_to_string(GCodeDialect.FLASHFORGE_GX) == "flashforge-gx")
         * assert(PrinterProfile.dialect_from_string("flashforge-gx") == GCodeDialect.FLASHFORGE_GX)
         * assert(PrinterProfile.dialect_from_string("reprap") == GCodeDialect.REPRAP)
         * }}}
         */
        def static dialect_to_string(dialect : GCodeDialect) : string
            return dialect == GCodeDialect.FLASHFORGE_GX ? "flashforge-gx" : "reprap"

        /**
         * Parses GCodeDialect from a config string, defaulting to REPRAP.
         */
        def static dialect_from_string(raw : string) : GCodeDialect
            return raw.strip().ascii_down() == "flashforge-gx" ? GCodeDialect.FLASHFORGE_GX : GCodeDialect.REPRAP

        /**
         * Serializes OutputFormat to its config string ("gcode" or "gx").
         *
         * {{{ #!genie
         * uses GSlicer
         * assert(PrinterProfile.output_format_to_string(OutputFormat.GX) == "gx")
         * assert(PrinterProfile.output_format_from_string("gx") == OutputFormat.GX)
         * assert(PrinterProfile.output_format_from_string("gcode") == OutputFormat.GCODE)
         * }}}
         */
        def static output_format_to_string(fmt : OutputFormat) : string
            return fmt == OutputFormat.GX ? "gx" : "gcode"

        /**
         * Parses OutputFormat from a config string, defaulting to GCODE.
         */
        def static output_format_from_string(raw : string) : OutputFormat
            return raw.strip().ascii_down() == "gx" ? OutputFormat.GX : OutputFormat.GCODE

        /**
         * Serializes PrinterTransport to its config string ("none" or "flashforge-tcp").
         *
         * {{{ #!genie
         * uses GSlicer
         * assert(PrinterProfile.transport_to_string(PrinterTransport.FLASHFORGE_TCP) == "flashforge-tcp")
         * assert(PrinterProfile.transport_from_string("flashforge-tcp") == PrinterTransport.FLASHFORGE_TCP)
         * assert(PrinterProfile.transport_from_string("none") == PrinterTransport.NONE)
         * }}}
         */
        def static transport_to_string(transport : PrinterTransport) : string
            return transport == PrinterTransport.FLASHFORGE_TCP ? "flashforge-tcp" : "none"

        /**
         * Parses PrinterTransport from a config string, defaulting to NONE.
         */
        def static transport_from_string(raw : string) : PrinterTransport
            return raw.strip().ascii_down() == "flashforge-tcp" ? PrinterTransport.FLASHFORGE_TCP : PrinterTransport.NONE

        def _format_gcode(template : string) : string
            var result = template.replace("{bed_temp}", bed_temp.to_string())
            result = result.replace("{hotend_temp}", hotend_temp.to_string())
            result = result.replace("{bed_width}", _format_num(bed_width, "%.1f"))
            result = result.replace("{bed_depth}", _format_num(bed_depth, "%.1f"))
            return result

        def _format_num(val : double, fmt : string) : string
            buf : array of char = new array of char[double.DTOSTR_BUF_SIZE]
            formatted : unowned string = val.format(buf, fmt)
            return formatted

    /**
     * Slicing parameters controlling layer height, perimeters, infill, speed, and retraction.
     *
     * {{{ #!genie
     * uses GSlicer
     * var s = new SliceSettings()
     * assert(s.layer_height == 0.2)
     * assert(s.first_layer_height == 0.2)
     * assert(s.perimeters == 2)
     * assert(s.infill_percent == 20)
     * assert(s.print_speed == 50.0)
     * assert(s.travel_speed == 120.0)
     * assert(s.extrusion_width == 0.42)
     * assert(s.retract_length == 0.8)
     * assert(s.retract_speed == 35.0)
     * assert(s.validate())
     * }}}
     */
    class SliceSettings : Object
        prop layer_height : double = 0.2
        prop first_layer_height : double = 0.2
        prop perimeters : int = 2
        prop infill_percent : int = 20
        prop print_speed : double = 50.0
        prop travel_speed : double = 120.0
        prop extrusion_width : double = 0.42
        prop retract_length : double = 0.8
        prop retract_speed : double = 35.0

        /**
         * Returns true when all slicing parameters are within valid ranges.
         *
         * {{{ #!genie
         * uses GSlicer
         * var s = new SliceSettings()
         * assert(s.validate())
         * s.infill_percent = 0
         * s.retract_length = 0.0
         * assert(s.validate())
         * s.infill_percent = 101
         * assert(not s.validate())
         * s.infill_percent = 20
         * s.perimeters = 0
         * assert(not s.validate())
         * s.perimeters = 2
         * s.layer_height = -0.1
         * assert(not s.validate())
         * }}}
         */
        def validate() : bool
            if layer_height <= 0.0 or first_layer_height <= 0.0
                return false
            if perimeters < 1
                return false
            if infill_percent < 0 or infill_percent > 100
                return false
            if print_speed <= 0.0 or travel_speed <= 0.0
                return false
            if extrusion_width <= 0.0 or retract_length < 0.0 or retract_speed <= 0.0
                return false
            return true

        /**
         * Computes filament extrusion length per millimeter of nozzle travel.
         *
         * {{{ #!genie
         * uses GSlicer
         * var s = new SliceSettings()
         * assert(s.extrusion_per_mm(0.0, 1.75) == 0.0)
         * assert(s.extrusion_per_mm(0.2, 0.0) == 0.0)
         * var e = s.extrusion_per_mm(0.2, 1.75)
         * var r = 1.75 / 2.0
         * var expected = (0.42 * 0.2) / (Math.PI * r * r)
         * assert(Math.fabs(e - expected) < 1.0e-12)
         * }}}
         */
        def extrusion_per_mm(layer_h : double, filament_diameter : double) : double
            if layer_h <= 0.0 or filament_diameter <= 0.0
                return 0.0
            var r = filament_diameter / 2.0
            return (extrusion_width * layer_h) / (Math.PI * r * r)

        /**
         * Computes center-to-center infill line spacing in millimeters.
         *
         * {{{ #!genie
         * uses GSlicer
         * var s = new SliceSettings()
         * assert(Math.fabs(s.infill_spacing() - 2.1) < 1.0e-12)
         * s.infill_percent = 0
         * assert(s.infill_spacing() == 0.0)
         * s.infill_percent = 100
         * assert(Math.fabs(s.infill_spacing() - 0.42) < 1.0e-12)
         * }}}
         */
        def infill_spacing() : double
            if infill_percent <= 0
                return 0.0
            return extrusion_width * 100.0 / (double) infill_percent
