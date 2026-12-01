[indent=4]

uses GLib

namespace GSlicer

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
     * assert(p.validate())
     * }}}
     */
    class PrinterProfile : Object
        prop name : string = "RepRapFirmware DIY"
        prop bed_width : double = 150.0
        prop bed_depth : double = 150.0
        prop bed_height : double = 150.0
        prop nozzle_diameter : double = 0.4
        prop filament_diameter : double = 1.75
        prop hotend_temp : int = 205
        prop bed_temp : int = 60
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
         * Returns true when all physical dimensions and temperatures are valid.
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
         * }}}
         */
        def validate() : bool
            if bed_width <= 0.0 or bed_depth <= 0.0 or bed_height <= 0.0
                return false
            if nozzle_diameter <= 0.0 or filament_diameter <= 0.0
                return false
            if hotend_temp < 0 or bed_temp < 0
                return false
            return true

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
            return _format_gcode(start_gcode)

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

        def _format_gcode(template : string) : string
            var result = template.replace("{bed_temp}", bed_temp.to_string())
            result = result.replace("{hotend_temp}", hotend_temp.to_string())
            result = result.replace("{bed_width}", _format_dim(bed_width))
            result = result.replace("{bed_depth}", _format_dim(bed_depth))
            return result

        def _format_dim(val : double) : string
            buf : array of char = new array of char[double.DTOSTR_BUF_SIZE]
            formatted : unowned string = val.format(buf, "%.1f")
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
