[indent=4]

uses GLib
uses Gee

namespace GSlicer

    /**
     * Error domain raised when loading or parsing STL files fails.
     *
     * {{{ #!genie
     * uses GSlicer
     * var caught = false
     * try
     *     raise new StlError.INVALID_HEADER("bad header")
     * except e : StlError
     *     caught = e isa StlError.INVALID_HEADER
     * assert(caught)
     * }}}
     */
    exception StlError
        INVALID_HEADER
        TRUNCATED_FILE
        MALFORMED_ASCII
        EMPTY_MESH
        IO_FAILED


    /**
     * Parser and serializer for binary and ASCII STL 3D mesh files.
     *
     * {{{ #!genie,throws
     * uses GSlicer
     * var cube = StlParser.build_unit_cube(10.0)
     * var bytes = StlParser.write_binary_bytes(cube)
     * var loaded = StlParser.parse_bytes(bytes, "cube")
     * assert(loaded.triangle_count() == 12)
     * }}}
     */
    class StlParser : Object

        /**
         * Returns true if data matches binary STL layout (84 + 50 * triangle_count bytes).
         *
         * Binary STL files whose 80-byte header happens to begin with "solid" are
         * still detected as binary when the byte length matches the header count.
         *
         * {{{ #!genie
         * uses GSlicer
         * assert(not StlParser.is_binary_stl(new array of uint8[83]))
         * var cube = StlParser.build_unit_cube(10.0)
         * var bin = StlParser.write_binary_bytes(cube)
         * assert(StlParser.is_binary_stl(bin))
         * var header = "solid fake_ascii_header"
         * var i = 0
         * while i < header.length
         *     bin[i] = header.data[i]
         *     i++
         * assert(StlParser.is_binary_stl(bin))
         * var ascii = "solid tri\n  facet normal 0 0 1\n    outer loop\n      vertex 0 0 0\n      vertex 1 0 0\n      vertex 0 1 0\n    endloop\n  endfacet\nendsolid tri\n"
         * assert(not StlParser.is_binary_stl(ascii.data))
         * }}}
         */
        def static is_binary_stl(data : array of uint8) : bool
            if data.length < 84
                return false
            var count = _read_uint32_le(data, 80)
            var expected = (uint64) 84 + (uint64) count * 50
            if (uint64) data.length == expected
                return true
            if _ascii_prefix_starts_with_solid(data)
                return false
            return false

        /**
         * Reads a 32-bit IEEE 754 little-endian float from data starting at offset.
         *
         * {{{ #!genie
         * uses GSlicer
         * var buf = new array of uint8[8]
         * StlParser.write_float_le(buf, 2, -12.375f)
         * var val = StlParser.read_float_le(buf, 2)
         * assert(Math.fabs(val - (-12.375f)) < 1.0e-6)
         * }}}
         */
        def static read_float_le(data : array of uint8, offset : int) : float
            bits : uint32 = _read_uint32_le(data, offset)
            f : float = 0.0f
            GLib.Memory.copy(&f, &bits, 4)
            return f

        /**
         * Writes a 32-bit IEEE 754 float in little-endian byte order into data at offset.
         *
         * {{{ #!genie
         * uses GSlicer
         * var buf = new array of uint8[4]
         * StlParser.write_float_le(buf, 0, 1.0f)
         * assert(buf[0] == 0x00 and buf[1] == 0x00 and buf[2] == 0x80 and buf[3] == 0x3F)
         * assert(Math.fabs(StlParser.read_float_le(buf, 0) - 1.0f) < 1.0e-6)
         * }}}
         */
        def static write_float_le(data : array of uint8, offset : int, val : float)
            bits : uint32 = 0
            GLib.Memory.copy(&bits, &val, 4)
            _write_uint32_le(data, offset, bits)

        /**
         * Parses a binary STL byte array into a Mesh.
         *
         * {{{ #!genie,throws
         * uses GSlicer
         * var cube = StlParser.build_unit_cube(20.0)
         * var bytes = StlParser.write_binary_bytes(cube)
         * var parsed = StlParser.parse_binary(bytes, "cube")
         * assert(parsed.name == "cube")
         * assert(parsed.triangle_count() == 12)
         * var truncated = bytes[0:100]
         * var threw_trunc = false
         * try
         *     StlParser.parse_binary(truncated)
         * except e : StlError
         *     threw_trunc = e isa StlError.TRUNCATED_FILE
         * assert(threw_trunc)
         * }}}
         */
        def static parse_binary(data : array of uint8, name : string = "model") : Mesh raises StlError
            if data.length < 84
                raise new StlError.INVALID_HEADER("Binary STL requires at least 84 bytes")
            var count = _read_uint32_le(data, 80)
            if count == 0
                raise new StlError.EMPTY_MESH("Binary STL contains 0 triangles")
            var required = (uint64) 84 + (uint64) count * 50
            if (uint64) data.length < required
                raise new StlError.TRUNCATED_FILE(
                    "Binary STL truncated: expected %s bytes, got %d".printf(required.to_string(), data.length))

            var mesh = new Mesh(name)
            i : uint32 = 0
            while i < count
                var offset = 84 + ((int) i) * 50
                var n = _read_vec3_le(data, offset)
                var v0 = _read_vec3_le(data, offset + 12)
                var v1 = _read_vec3_le(data, offset + 24)
                var v2 = _read_vec3_le(data, offset + 36)
                var tri = Triangle.with_normal(v0, v1, v2, n)
                if tri.normal.length() <= 1.0e-6
                    tri.normal = tri.compute_normal()
                mesh.add_triangle(tri)
                i++
            return mesh

        /**
         * Parses an ASCII STL string into a Mesh.
         *
         * {{{ #!genie,throws
         * uses GSlicer
         * var prism = "solid prism\r\n" + \
         *     "  facet normal 0 0 -1\r\n" + \
         *     "    outer loop\r\n" + \
         *     "      vertex 0 0 0\r\n" + \
         *     "      vertex 0 10 0\r\n" + \
         *     "      vertex 10 0 0\r\n" + \
         *     "    endloop\r\n" + \
         *     "  endfacet\r\n" + \
         *     "  facet normal 0 0 1\r\n" + \
         *     "    outer loop\r\n" + \
         *     "      vertex 0 0 5\r\n" + \
         *     "      vertex 10 0 5\r\n" + \
         *     "      vertex 0 10 5\r\n" + \
         *     "    endloop\r\n" + \
         *     "  endfacet\r\n" + \
         *     "endsolid prism\r\n"
         * var mesh = StlParser.parse_ascii(prism, "prism")
         * assert(mesh.triangle_count() == 2)
         * var b = mesh.bounds()
         * assert(b.min.approx_eq(Vec3(0.0, 0.0, 0.0)))
         * assert(b.max.approx_eq(Vec3(10.0, 10.0, 5.0)))
         * var bad = "solid broken\n  facet normal 0 0 1\n    outer loop\n      vertex 1 2 not_a_float\n    endloop\n  endfacet\nendsolid\n"
         * var threw_bad = false
         * try
         *     StlParser.parse_ascii(bad)
         * except e : StlError
         *     threw_bad = e isa StlError.MALFORMED_ASCII
         * assert(threw_bad)
         * }}}
         */
        def static parse_ascii(text : string, name : string = "model") : Mesh raises StlError
            var mesh = new Mesh(name)
            var state = _AsciiState.EXPECT_SOLID
            var cur_normal = Vec3()
            var verts = new array of Vec3[3]
            var vert_count = 0

            var lines = text.split("\n")
            for var raw_line in lines
                var trimmed = raw_line.replace("\r", "").strip()
                if trimmed.length == 0
                    continue
                var tokens = _split_whitespace(trimmed)
                if tokens.length == 0
                    continue
                var kw = tokens[0].ascii_down()

                case state
                    when _AsciiState.EXPECT_SOLID
                        if kw != "solid"
                            raise new StlError.MALFORMED_ASCII("Expected 'solid' header in ASCII STL")
                        state = _AsciiState.IN_SOLID

                    when _AsciiState.IN_SOLID
                        if kw == "endsolid"
                            state = _AsciiState.AFTER_ENDSOLID
                        else if kw == "facet"
                            cur_normal = _parse_facet_normal(tokens)
                            vert_count = 0
                            state = _AsciiState.EXPECT_OUTER_LOOP
                        else
                            raise new StlError.MALFORMED_ASCII("Expected 'facet' or 'endsolid', got: " + tokens[0])

                    when _AsciiState.EXPECT_OUTER_LOOP
                        if tokens.length != 2 or kw != "outer" or tokens[1].ascii_down() != "loop"
                            raise new StlError.MALFORMED_ASCII("Expected 'outer loop' after 'facet normal'")
                        state = _AsciiState.IN_LOOP

                    when _AsciiState.IN_LOOP
                        if kw == "vertex"
                            if vert_count >= 3
                                raise new StlError.MALFORMED_ASCII("Too many vertices inside facet loop")
                            verts[vert_count] = _parse_vertex(tokens)
                            vert_count++
                        else if kw == "endloop"
                            if tokens.length != 1 or vert_count != 3
                                raise new StlError.MALFORMED_ASCII("Facet loop must contain exactly 3 vertices")
                            state = _AsciiState.EXPECT_ENDFACET
                        else
                            raise new StlError.MALFORMED_ASCII("Expected 'vertex' or 'endloop', got: " + tokens[0])

                    when _AsciiState.EXPECT_ENDFACET
                        if tokens.length != 1 or kw != "endfacet"
                            raise new StlError.MALFORMED_ASCII("Expected 'endfacet' after 'endloop'")
                        var tri = Triangle.with_normal(verts[0], verts[1], verts[2], cur_normal)
                        if tri.normal.length() <= 1.0e-6
                            tri.normal = tri.compute_normal()
                        mesh.add_triangle(tri)
                        state = _AsciiState.IN_SOLID

                    when _AsciiState.AFTER_ENDSOLID
                        raise new StlError.MALFORMED_ASCII("Unexpected content after 'endsolid': " + tokens[0])

                    default
                        pass

            if state != _AsciiState.AFTER_ENDSOLID
                raise new StlError.MALFORMED_ASCII("Incomplete ASCII STL: missing 'endsolid'")
            if mesh.triangle_count() == 0
                raise new StlError.EMPTY_MESH("ASCII STL contains 0 triangles")
            return mesh

        /**
         * Auto-detects binary vs ASCII STL from raw bytes and parses into a Mesh.
         *
         * {{{ #!genie,throws
         * uses GSlicer
         * var cube = StlParser.build_unit_cube(15.0)
         * var bin = StlParser.write_binary_bytes(cube)
         * var m_bin = StlParser.parse_bytes(bin, "bin_cube")
         * assert(m_bin.triangle_count() == 12)
         * var ascii = "solid tri\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid tri\n"
         * var m_ascii = StlParser.parse_bytes(ascii.data, "ascii_tri")
         * assert(m_ascii.triangle_count() == 1)
         * }}}
         */
        def static parse_bytes(data : array of uint8, name : string = "model") : Mesh raises StlError
            if is_binary_stl(data)
                return parse_binary(data, name)
            var buf = new array of uint8[data.length + 1]
            if data.length > 0
                GLib.Memory.copy(buf, data, data.length)
            buf[data.length] = 0
            var text = (string) buf
            return parse_ascii(text, name)

        /**
         * Reads an STL file from disk and parses it into a Mesh.
         *
         * {{{ #!genie,throws
         * uses GSlicer
         * var tmp = DirUtils.make_tmp("gslicer-stl-XXXXXX")
         * var path = Path.build_filename(tmp, "cube.stl")
         * try
         *     var bytes = StlParser.write_binary_bytes(StlParser.build_unit_cube(12.0))
         *     FileUtils.set_data(path, bytes)
         *     var loaded = StlParser.load_file(path)
         *     assert(loaded.name == "cube.stl")
         *     assert(loaded.triangle_count() == 12)
         *     assert(loaded.bounds().size().approx_eq(Vec3(12.0, 12.0, 12.0)))
         * finally
         *     FileUtils.unlink(path)
         *     DirUtils.remove(tmp)
         * }}}
         */
        def static load_file(path : string) : Mesh raises StlError, GLib.Error
            data : array of uint8
            try
                FileUtils.get_data(path, out data)
            except e : FileError
                raise new StlError.IO_FAILED("Failed to read '%s': %s".printf(path, e.message))
            return parse_bytes(data, Path.get_basename(path))

        /**
         * Builds a watertight 12-triangle axis-aligned cube spanning [0..size]^3.
         *
         * {{{ #!genie
         * uses GSlicer
         * var cube = StlParser.build_unit_cube(20.0)
         * assert(cube.triangle_count() == 12)
         * var b = cube.bounds()
         * assert(b.valid)
         * assert(b.min.approx_eq(Vec3(0.0, 0.0, 0.0)))
         * assert(b.max.approx_eq(Vec3(20.0, 20.0, 20.0)))
         * }}}
         */
        def static build_unit_cube(size : double = 20.0) : Mesh
            var mesh = new Mesh("unit_cube")
            var p000 = Vec3(0.0, 0.0, 0.0)
            var p100 = Vec3(size, 0.0, 0.0)
            var p110 = Vec3(size, size, 0.0)
            var p010 = Vec3(0.0, size, 0.0)
            var p001 = Vec3(0.0, 0.0, size)
            var p101 = Vec3(size, 0.0, size)
            var p111 = Vec3(size, size, size)
            var p011 = Vec3(0.0, size, size)

            _add_quad(mesh, p000, p010, p110, p100)
            _add_quad(mesh, p001, p101, p111, p011)
            _add_quad(mesh, p000, p100, p101, p001)
            _add_quad(mesh, p010, p011, p111, p110)
            _add_quad(mesh, p000, p001, p011, p010)
            _add_quad(mesh, p100, p110, p111, p101)
            return mesh

        /**
         * Serializes a Mesh into standard binary STL bytes (84 + 50 * N bytes).
         *
         * {{{ #!genie,throws
         * uses GSlicer
         * var cube = StlParser.build_unit_cube(25.0)
         * var bytes = StlParser.write_binary_bytes(cube)
         * assert(bytes.length == 84 + 12 * 50)
         * var roundtrip = StlParser.parse_binary(bytes, "rt")
         * assert(roundtrip.triangle_count() == 12)
         * assert(roundtrip.bounds().max.approx_eq(Vec3(25.0, 25.0, 25.0)))
         * }}}
         */
        def static write_binary_bytes(mesh : Mesh) : array of uint8
            var count = mesh.triangle_count()
            var data = new array of uint8[84 + count * 50]
            var header = "GSlicer binary STL"
            var h_len = header.length < 80 ? header.length : 80
            var hi = 0
            while hi < h_len
                data[hi] = header.data[hi]
                hi++
            _write_uint32_le(data, 80, (uint32) count)

            var idx = 0
            for var tri in mesh.triangles
                var offset = 84 + idx * 50
                var n = tri.normal
                if n.length() <= 1.0e-12
                    n = tri.compute_normal()
                _write_vec3_le(data, offset, n)
                _write_vec3_le(data, offset + 12, tri.v0)
                _write_vec3_le(data, offset + 24, tri.v1)
                _write_vec3_le(data, offset + 36, tri.v2)
                idx++
            return data

        enum _AsciiState
            EXPECT_SOLID
            IN_SOLID
            EXPECT_OUTER_LOOP
            IN_LOOP
            EXPECT_ENDFACET
            AFTER_ENDSOLID

        def static _read_uint32_le(data : array of uint8, offset : int) : uint32
            return ((uint32) data[offset]) | \
                (((uint32) data[offset + 1]) << 8) | \
                (((uint32) data[offset + 2]) << 16) | \
                (((uint32) data[offset + 3]) << 24)

        def static _write_uint32_le(data : array of uint8, offset : int, val : uint32)
            data[offset] = (uint8) (val & 0xFF)
            data[offset + 1] = (uint8) ((val >> 8) & 0xFF)
            data[offset + 2] = (uint8) ((val >> 16) & 0xFF)
            data[offset + 3] = (uint8) ((val >> 24) & 0xFF)

        def static _read_vec3_le(data : array of uint8, offset : int) : Vec3
            return Vec3(
                (double) read_float_le(data, offset),
                (double) read_float_le(data, offset + 4),
                (double) read_float_le(data, offset + 8))

        def static _write_vec3_le(data : array of uint8, offset : int, v : Vec3)
            write_float_le(data, offset, (float) v.x)
            write_float_le(data, offset + 4, (float) v.y)
            write_float_le(data, offset + 8, (float) v.z)

        def static _ascii_prefix_starts_with_solid(data : array of uint8) : bool
            var limit = data.length < 256 ? data.length : 256
            var buf = new array of uint8[limit + 1]
            var i = 0
            while i < limit
                var b = data[i]
                buf[i] = b == 0 ? (uint8) ' ' : b
                i++
            buf[limit] = 0
            var prefix = ((string) buf).strip().ascii_down()
            return prefix.has_prefix("solid")

        def static _split_whitespace(line : string) : array of string
            var parts = line.split_set(" \t")
            var tokens = new list of string
            for var part in parts
                if part.length > 0
                    tokens.add(part)
            var arr = new array of string[tokens.size]
            i : int = 0
            while i < tokens.size
                arr[i] = tokens.get(i)
                i++
            return arr

        def static _parse_double(token : string) : double raises StlError
            val : double = 0.0
            if not double.try_parse(token, out val) or not val.is_finite()
                raise new StlError.MALFORMED_ASCII("Invalid floating-point number: " + token)
            return val

        def static _parse_vec3_tokens(tokens : array of string, start_idx : int) : Vec3 raises StlError
            return Vec3(
                _parse_double(tokens[start_idx]),
                _parse_double(tokens[start_idx + 1]),
                _parse_double(tokens[start_idx + 2]))

        def static _parse_facet_normal(tokens : array of string) : Vec3 raises StlError
            if tokens.length != 5 or tokens[1].ascii_down() != "normal"
                raise new StlError.MALFORMED_ASCII("Malformed 'facet normal' line")
            return _parse_vec3_tokens(tokens, 2)

        def static _parse_vertex(tokens : array of string) : Vec3 raises StlError
            if tokens.length != 4
                raise new StlError.MALFORMED_ASCII("Malformed 'vertex' line")
            return _parse_vec3_tokens(tokens, 1)

        def static _add_quad(mesh : Mesh, a : Vec3, b : Vec3, c : Vec3, d : Vec3)
            mesh.add_triangle(Triangle(a, b, c))
            mesh.add_triangle(Triangle(a, c, d))
