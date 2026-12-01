[indent=4]

uses GLib
uses Gee

namespace GSlicer

    /**
     * Two-dimensional line segment defined by endpoints a and b.
     *
     * {{{ #!genie
     * uses GSlicer
     * var s = Segment2D(Vec2(0.0, 0.0), Vec2(3.0, 4.0))
     * assert(s.a.approx_eq(Vec2(0.0, 0.0)))
     * assert(s.b.approx_eq(Vec2(3.0, 4.0)))
     * }}}
     */
    struct Segment2D
        a : Vec2
        b : Vec2

        /**
         * Creates a 2D line segment with optional endpoints a and b.
         *
         * {{{ #!genie
         * uses GSlicer
         * var zero = Segment2D()
         * assert(zero.a.approx_eq(Vec2()) and zero.b.approx_eq(Vec2()))
         * var seg = Segment2D(Vec2(1.0, 2.0), Vec2(4.0, 6.0))
         * assert(seg.a.approx_eq(Vec2(1.0, 2.0)))
         * assert(seg.b.approx_eq(Vec2(4.0, 6.0)))
         * }}}
         */
        construct(a : Vec2 = Vec2(), b : Vec2 = Vec2())
            self.a = a
            self.b = b

        /**
         * Returns the Euclidean length of the segment.
         *
         * {{{ #!genie
         * uses GSlicer
         * var seg = Segment2D(Vec2(1.0, 2.0), Vec2(4.0, 6.0))
         * assert(Math.fabs(seg.length() - 5.0) < 1.0e-9)
         * }}}
         */
        def length() : double
            return a.distance_to(b)


    /**
     * Sequence of 2D vertices representing an open polyline or closed polygon contour.
     *
     * {{{ #!genie
     * uses GSlicer
     * var p = new Polyline2D()
     * assert(not p.closed)
     * assert(p.points.size == 0)
     * }}}
     */
    class Polyline2D : Object
        prop points : list of Vec2?
        prop closed : bool = false

        /**
         * Initializes an empty open polyline.
         *
         * {{{ #!genie
         * uses GSlicer
         * var p = new Polyline2D()
         * p.points.add(Vec2(0.0, 0.0))
         * p.points.add(Vec2(5.0, 0.0))
         * assert(p.points.size == 2)
         * assert(not p.closed)
         * }}}
         */
        construct()
            self.points = new list of Vec2?
            self.closed = false

        /**
         * Returns the total path length, including the closing segment when closed.
         *
         * {{{ #!genie
         * uses GSlicer
         * var p = new Polyline2D()
         * assert(p.length() == 0.0)
         * p.points.add(Vec2(0.0, 0.0))
         * p.points.add(Vec2(10.0, 0.0))
         * p.points.add(Vec2(10.0, 10.0))
         * p.points.add(Vec2(0.0, 10.0))
         * assert(Math.fabs(p.length() - 30.0) < 1.0e-9)
         * p.closed = true
         * assert(Math.fabs(p.length() - 40.0) < 1.0e-9)
         * }}}
         */
        def length() : double
            if points.size < 2
                return 0.0
            total : double = 0.0
            var i = 0
            while i + 1 < points.size
                var p0 = (!) points.get(i)
                var p1 = (!) points.get(i + 1)
                total += p0.distance_to(p1)
                i++
            if closed
                var last_p = (!) points.get(points.size - 1)
                var first_p = (!) points.get(0)
                total += last_p.distance_to(first_p)
            return total

        /**
         * Computes the signed area using the shoelace formula (positive for CCW, negative for CW).
         *
         * {{{ #!genie
         * uses GSlicer
         * var ccw = new Polyline2D()
         * ccw.points.add(Vec2(0.0, 0.0))
         * ccw.points.add(Vec2(10.0, 0.0))
         * ccw.points.add(Vec2(10.0, 5.0))
         * ccw.points.add(Vec2(0.0, 5.0))
         * ccw.closed = true
         * assert(Math.fabs(ccw.signed_area() - 50.0) < 1.0e-9)
         * var cw = new Polyline2D()
         * cw.points.add(Vec2(0.0, 0.0))
         * cw.points.add(Vec2(0.0, 5.0))
         * cw.points.add(Vec2(10.0, 5.0))
         * cw.points.add(Vec2(10.0, 0.0))
         * assert(Math.fabs(cw.signed_area() - (-50.0)) < 1.0e-9)
         * }}}
         */
        def signed_area() : double
            var n = points.size
            if n < 3
                return 0.0
            sum : double = 0.0
            var i = 0
            while i < n
                var p0 = (!) points.get(i)
                var p1 = (!) points.get((i + 1) % n)
                sum += (p0.x * p1.y) - (p1.x * p0.y)
                i++
            return 0.5 * sum


    /**
     * Motion classification for toolpath segments.
     *
     * {{{ #!genie
     * uses GSlicer
     * var k = MoveKind.PERIMETER
     * assert(k != MoveKind.TRAVEL)
     * assert(k != MoveKind.INFILL)
     * }}}
     */
    enum MoveKind
        TRAVEL
        PERIMETER
        INFILL


    /**
     * Single 2D toolpath move between start and end with an associated MoveKind.
     *
     * {{{ #!genie
     * uses GSlicer
     * var tp = ToolpathSegment(Vec2(1.0, 2.0), Vec2(3.0, 4.0), MoveKind.INFILL)
     * assert(tp.start.approx_eq(Vec2(1.0, 2.0)))
     * assert(tp.end.approx_eq(Vec2(3.0, 4.0)))
     * assert(tp.kind == MoveKind.INFILL)
     * }}}
     */
    struct ToolpathSegment
        start : Vec2
        end : Vec2
        kind : MoveKind

        /**
         * Creates a toolpath segment with optional endpoints and move kind.
         *
         * {{{ #!genie
         * uses GSlicer
         * var tp = ToolpathSegment()
         * assert(tp.kind == MoveKind.TRAVEL)
         * assert(tp.start.approx_eq(Vec2()) and tp.end.approx_eq(Vec2()))
         * }}}
         */
        construct(start : Vec2 = Vec2(), end : Vec2 = Vec2(), kind : MoveKind = MoveKind.TRAVEL)
            self.start = start
            self.end = end
            self.kind = kind


    /**
     * Sliced horizontal layer holding contours, perimeters, infill, and ordered toolpaths.
     *
     * {{{ #!genie
     * uses GSlicer
     * var layer = new SliceLayer(2, 0.6, 0.2)
     * assert(layer.index == 2)
     * assert(Math.fabs(layer.z - 0.6) < 1.0e-9)
     * assert(Math.fabs(layer.height - 0.2) < 1.0e-9)
     * assert(layer.contours.size == 0)
     * }}}
     */
    class SliceLayer : Object
        prop index : int = 0
        prop z : double = 0.0
        prop height : double = 0.2
        prop contours : list of Polyline2D
        prop perimeters : list of Polyline2D
        prop infill : list of Segment2D?
        prop toolpaths : list of ToolpathSegment?

        /**
         * Creates a slice layer with the given index, Z height, and layer thickness.
         *
         * {{{ #!genie
         * uses GSlicer
         * var layer = new SliceLayer()
         * assert(layer.index == 0)
         * assert(layer.perimeters.size == 0)
         * assert(layer.infill.size == 0)
         * assert(layer.toolpaths.size == 0)
         * }}}
         */
        construct(index : int = 0, z : double = 0.0, height : double = 0.2)
            self.index = index
            self.z = z
            self.height = height
            self.contours = new list of Polyline2D
            self.perimeters = new list of Polyline2D
            self.infill = new list of Segment2D?
            self.toolpaths = new list of ToolpathSegment?

        /**
         * Exports toolpaths as 12 floats per segment: (sx, sy, z, r, g, b, ex, ey, z, r, g, b).
         *
         * {{{ #!genie
         * uses GSlicer
         * var layer = new SliceLayer(0, 0.2, 0.2)
         * layer.toolpaths.add(ToolpathSegment(Vec2(0.0, 0.0), Vec2(10.0, 0.0), MoveKind.PERIMETER))
         * layer.toolpaths.add(ToolpathSegment(Vec2(10.0, 0.0), Vec2(5.0, 5.0), MoveKind.TRAVEL))
         * layer.toolpaths.add(ToolpathSegment(Vec2(5.0, 5.0), Vec2(8.0, 5.0), MoveKind.INFILL))
         * var buf = layer.to_line_buffer()
         * assert(buf.length == 36)
         * assert(Math.fabs(buf[3] - 1.0f) < 1.0e-5 and Math.fabs(buf[4] - 0.55f) < 1.0e-5)
         * assert(Math.fabs(buf[15] - 0.45f) < 1.0e-5)
         * assert(Math.fabs(buf[27] - 0.2f) < 1.0e-5 and Math.fabs(buf[28] - 0.85f) < 1.0e-5)
         * }}}
         */
        def to_line_buffer() : array of float
            var count = toolpaths.size
            var buf = new array of float[count * 12]
            var zf = (float) z
            var idx = 0
            for var boxed_tp in toolpaths
                var tp = (!) boxed_tp
                r : float = 0.45f
                g : float = 0.45f
                b : float = 0.55f
                if tp.kind == MoveKind.PERIMETER
                    r = 1.0f
                    g = 0.55f
                    b = 0.1f
                else if tp.kind == MoveKind.INFILL
                    r = 0.2f
                    g = 0.85f
                    b = 0.95f
                buf[idx] = (float) tp.start.x
                buf[idx + 1] = (float) tp.start.y
                buf[idx + 2] = zf
                buf[idx + 3] = r
                buf[idx + 4] = g
                buf[idx + 5] = b
                buf[idx + 6] = (float) tp.end.x
                buf[idx + 7] = (float) tp.end.y
                buf[idx + 8] = zf
                buf[idx + 9] = r
                buf[idx + 10] = g
                buf[idx + 11] = b
                idx += 12
            return buf


    /**
     * Planar mesh slicer producing contours, inset perimeters, rectilinear infill, and toolpaths.
     *
     * {{{ #!genie
     * uses GSlicer
     * var cube = StlParser.build_unit_cube(10.0)
     * var settings = new SliceSettings()
     * var layers = Slicer.slice_mesh(cube, settings)
     * assert(layers.size == 50)
     * }}}
     */
    class Slicer : Object

        /**
         * Intersects a triangle with horizontal plane Z using a half-open (vz < z vs vz >= z) test.
         *
         * {{{ #!genie
         * uses GSlicer
         * var tri = Triangle(Vec3(0.0, 0.0, 0.0), Vec3(10.0, 0.0, 0.0), Vec3(0.0, 10.0, 10.0))
         * seg : Segment2D
         * assert(Slicer.intersect_triangle_z(tri, 5.0, out seg))
         * assert(Math.fabs(seg.length() - 5.0) < 1.0e-6)
         * assert(not Slicer.intersect_triangle_z(tri, 0.0, out seg))
         * assert(not Slicer.intersect_triangle_z(tri, 10.0, out seg))
         * }}}
         */
        def static intersect_triangle_z(tri : Triangle, z : double, out seg : Segment2D) : bool
            seg = Segment2D()
            var b0 = tri.v0.z < z
            var b1 = tri.v1.z < z
            var b2 = tri.v2.z < z
            if b0 == b1 and b1 == b2
                return false

            iso : Vec3
            o1 : Vec3
            o2 : Vec3
            if b0 != b1 and b0 != b2
                iso = tri.v0
                o1 = tri.v1
                o2 = tri.v2
            else if b1 != b0 and b1 != b2
                iso = tri.v1
                o1 = tri.v2
                o2 = tri.v0
            else
                iso = tri.v2
                o1 = tri.v0
                o2 = tri.v1

            var p0 = _interp_edge_z(iso, o1, z)
            var p1 = _interp_edge_z(iso, o2, z)
            seg = Segment2D(p0, p1)
            return seg.length() > 1.0e-7

        /**
         * Collects all 2D intersection segments of a mesh at height z.
         *
         * {{{ #!genie
         * uses GSlicer
         * var cube = StlParser.build_unit_cube(10.0)
         * var segs = Slicer.slice_mesh_at_z(cube, 5.0)
         * assert(segs.size == 8)
         * }}}
         */
        def static slice_mesh_at_z(mesh : Mesh, z : double) : list of Segment2D?
            var result = new list of Segment2D?
            for var boxed_tri in mesh.triangles
                var tri = (!) boxed_tri
                seg : Segment2D
                if intersect_triangle_z(tri, z, out seg)
                    result.add(seg)
            return result

        /**
         * Chains unordered segments matching within eps into open or closed Polyline2D contours.
         *
         * {{{ #!genie
         * uses GSlicer
         * var segs = new list of Segment2D?
         * segs.add(Segment2D(Vec2(0.0, 0.0), Vec2(10.0, 0.0)))
         * segs.add(Segment2D(Vec2(10.0, 10.0), Vec2(10.0, 0.0)))
         * segs.add(Segment2D(Vec2(10.0, 10.0), Vec2(0.0, 10.0)))
         * segs.add(Segment2D(Vec2(0.0, 10.0), Vec2(0.0, 0.0)))
         * var contours = Slicer.stitch_contours(segs)
         * assert(contours.size == 1)
         * var poly = contours.get(0)
         * assert(poly.closed)
         * assert(poly.points.size == 4)
         * assert(Math.fabs(poly.length() - 40.0) < 1.0e-6)
         * }}}
         */
        def static stitch_contours(segments : list of (Segment2D?), eps : double = 1.0e-4) : list of Polyline2D
            var contours = new list of Polyline2D
            var count = segments.size
            if count == 0
                return contours

            var used = new array of bool[count]
            var ui = 0
            while ui < count
                used[ui] = false
                ui++

            var i = 0
            while i < count
                if used[i]
                    i++
                    continue

                used[i] = true
                var seg0 = (!) segments.get(i)
                var poly = new Polyline2D()
                poly.points.add(seg0.a)
                poly.points.add(seg0.b)

                // Extend forward from the current tail endpoint.
                while true
                    var start_pt = (!) poly.points.get(0)
                    var end_pt = (!) poly.points.get(poly.points.size - 1)
                    var close_dist = end_pt.distance_to(start_pt)

                    best_idx : int = -1
                    best_dist : double = eps + 1.0
                    best_next : Vec2 = Vec2()
                    _find_best_match(segments, used, end_pt, eps, out best_idx, out best_dist, out best_next)

                    if poly.points.size >= 4 and close_dist <= eps and (best_idx < 0 or close_dist <= best_dist + 1.0e-9)
                        break
                    if best_idx < 0
                        break
                    used[best_idx] = true
                    poly.points.add(best_next)

                // Extend backward from the head if the contour is not yet closed.
                var first_pt = (!) poly.points.get(0)
                var last_pt = (!) poly.points.get(poly.points.size - 1)
                if poly.points.size < 3 or first_pt.distance_to(last_pt) > eps
                    while true
                        var head_pt = (!) poly.points.get(0)
                        best_idx : int = -1
                        best_dist : double = eps + 1.0
                        best_prev : Vec2 = Vec2()
                        _find_best_match(segments, used, head_pt, eps, out best_idx, out best_dist, out best_prev)
                        if best_idx < 0
                            break
                        used[best_idx] = true
                        poly.points.insert(0, best_prev)

                first_pt = (!) poly.points.get(0)
                last_pt = (!) poly.points.get(poly.points.size - 1)
                if poly.points.size >= 3 and first_pt.distance_to(last_pt) <= eps
                    poly.points.remove_at(poly.points.size - 1)
                    poly.closed = true

                contours.add(poly)
                i++

            return contours

        /**
         * Offsets a closed contour inward by distance using clamped mitered bisectors.
         *
         * {{{ #!genie
         * uses GSlicer
         * var sq = new Polyline2D()
         * sq.points.add(Vec2(0.0, 0.0))
         * sq.points.add(Vec2(10.0, 0.0))
         * sq.points.add(Vec2(10.0, 10.0))
         * sq.points.add(Vec2(0.0, 10.0))
         * sq.closed = true
         * var inset = Slicer.offset_contour_inward(sq, 1.0)
         * assert(inset != null)
         * assert(inset.closed)
         * assert(Math.fabs(inset.signed_area() - 64.0) < 1.0e-6)
         * assert(Slicer.offset_contour_inward(sq, 6.0) == null)
         * }}}
         */
        def static offset_contour_inward(contour : Polyline2D, distance : double) : Polyline2D?
            if not contour.closed or contour.points.size < 3 or distance <= 0.0
                return null

            var area = contour.signed_area()
            if Math.fabs(area) <= 1.0e-9
                return null

            var pts = _normalized_ccw_points(contour, area < 0.0)
            var n = pts.size
            if n < 3
                return null

            var result = new Polyline2D()
            result.closed = true
            var max_miter = 2.0 * distance

            var i = 0
            while i < n
                var prev_pt = (!) pts.get((i - 1 + n) % n)
                var curr_pt = (!) pts.get(i)
                var next_pt = (!) pts.get((i + 1) % n)

                var e1 = curr_pt.sub(prev_pt)
                var e2 = next_pt.sub(curr_pt)
                var l1 = e1.length()
                var l2 = e2.length()
                if l1 <= 1.0e-12 or l2 <= 1.0e-12
                    return null

                // For a CCW polygon, the inward normal lies to the left of each directed edge.
                var n1 = Vec2(-e1.y / l1, e1.x / l1)
                var n2 = Vec2(-e2.y / l2, e2.x / l2)

                var bisector = n1.add(n2)
                var b_len = bisector.length()
                offset_vec : Vec2
                if b_len <= 1.0e-12
                    offset_vec = n1.scale(distance)
                else
                    var b_unit = Vec2(bisector.x / b_len, bisector.y / b_len)
                    var denom = b_unit.dot(n1)
                    var miter_len = denom > 1.0e-6 ? (distance / denom) : max_miter
                    if miter_len > max_miter
                        miter_len = max_miter
                    offset_vec = b_unit.scale(miter_len)

                result.points.add(curr_pt.add(offset_vec))
                i++

            var result_area = result.signed_area()
            if result_area <= 1.0e-4 or result_area >= Math.fabs(area)
                return null

            // Reject inside-out double inversions where all edges reverse direction.
            dot_sum : double = 0.0
            i = 0
            while i < n
                var orig_a = (!) pts.get(i)
                var orig_b = (!) pts.get((i + 1) % n)
                var orig_dir = orig_b.sub(orig_a)
                var orig_len = orig_dir.length()
                if orig_len > 1.0e-12
                    var new_a = (!) result.points.get(i)
                    var new_b = (!) result.points.get((i + 1) % n)
                    var new_edge = new_b.sub(new_a)
                    dot_sum += (orig_dir.x * new_edge.x + orig_dir.y * new_edge.y) / orig_len
                i++
            if dot_sum <= 1.0e-6
                return null
            return result

        /**
         * Generates parallel rectilinear infill segments across closed contours at angle_deg.
         *
         * {{{ #!genie
         * uses GSlicer
         * var sq = new Polyline2D()
         * sq.points.add(Vec2(0.0, 0.0))
         * sq.points.add(Vec2(10.0, 0.0))
         * sq.points.add(Vec2(10.0, 10.0))
         * sq.points.add(Vec2(0.0, 10.0))
         * sq.closed = true
         * var contours = new list of Polyline2D
         * contours.add(sq)
         * var lines = Slicer.generate_rectilinear_infill(contours, 2.0, 0.0)
         * assert(lines.size == 5)
         * var diag = Slicer.generate_rectilinear_infill(contours, 2.0, 45.0)
         * assert(diag.size > 0)
         * assert(Slicer.generate_rectilinear_infill(contours, 0.0, 0.0).size == 0)
         * }}}
         */
        def static generate_rectilinear_infill(contours : list of (Polyline2D), spacing : double, angle_deg : double) : list of Segment2D?
            var result = new list of Segment2D?
            if spacing <= 0.0 or contours.size == 0
                return result

            var rad = angle_deg * Math.PI / 180.0
            var cos_a = Math.cos(rad)
            var sin_a = Math.sin(rad)

            var rotated_polys = new list of Gee.ArrayList of Vec2?
            has_verts : bool = false
            min_y : double = 0.0
            max_y : double = 0.0

            for var poly in contours
                if not poly.closed or poly.points.size < 3
                    continue
                var rpoly = new list of Vec2?
                for var boxed_pt in poly.points
                    var p = (!) boxed_pt
                    var rp = _rotate_vec2(p, cos_a, -sin_a)
                    rpoly.add(rp)
                    if not has_verts
                        min_y = rp.y
                        max_y = rp.y
                        has_verts = true
                    else
                        if rp.y < min_y
                            min_y = rp.y
                        if rp.y > max_y
                            max_y = rp.y
                rotated_polys.add(rpoly)

            if not has_verts
                return result

            var scan_y = min_y + spacing * 0.5
            while scan_y < max_y
                var crossings = new list of double?
                for var rpoly in rotated_polys
                    var n = rpoly.size
                    var i = 0
                    while i < n
                        var p0 = (!) rpoly.get(i)
                        var p1 = (!) rpoly.get((i + 1) % n)
                        var y0 = p0.y
                        var y1 = p1.y
                        if (y0 <= scan_y and y1 > scan_y) or (y1 <= scan_y and y0 > scan_y)
                            var t = (scan_y - y0) / (y1 - y0)
                            crossings.add(p0.x + t * (p1.x - p0.x))
                        i++

                _sort_doubles(crossings)
                var k = 0
                while k + 1 < crossings.size
                    var x0 = (!) crossings.get(k)
                    var x1 = (!) crossings.get(k + 1)
                    if x1 - x0 > 1.0e-4
                        var a = _rotate_vec2(Vec2(x0, scan_y), cos_a, sin_a)
                        var b = _rotate_vec2(Vec2(x1, scan_y), cos_a, sin_a)
                        result.add(Segment2D(a, b))
                    k += 2

                scan_y += spacing

            return result

        /**
         * Slices a 3D mesh into ordered SliceLayer toolpaths according to SliceSettings.
         *
         * {{{ #!genie
         * uses GSlicer
         * var cube = StlParser.build_unit_cube(20.0)
         * var settings = new SliceSettings()
         * settings.layer_height = 1.0
         * settings.first_layer_height = 1.0
         * settings.perimeters = 2
         * settings.infill_percent = 20
         * var layers = Slicer.slice_mesh(cube, settings)
         * assert(layers.size == 20)
         * var first = layers.get(0)
         * assert(first.index == 0)
         * assert(Math.fabs(first.z - 1.0) < 1.0e-6)
         * assert(first.contours.size == 1)
         * assert(first.perimeters.size == 2)
         * assert(first.infill.size > 0)
         * assert(first.toolpaths.size > 0)
         * assert(first.to_line_buffer().length == first.toolpaths.size * 12)
         * }}}
         */
        def static slice_mesh(mesh : Mesh, settings : SliceSettings) : list of SliceLayer
            var job = new SliceJob(mesh, settings)
            while not job.is_finished()
                job.step_layer()
            return job.layers

        /**
         * Slices a single horizontal layer from a pre-filtered triangle list.
         */
        def static slice_layer_triangles(triangles : list of (Triangle?), index : int, slice_z : double, print_z : double, layer_h : double, settings : SliceSettings) : SliceLayer
            var layer = new SliceLayer(index, print_z, layer_h)
            var segs = new list of Segment2D?
            for var boxed_tri in triangles
                var tri = (!) boxed_tri
                seg : Segment2D
                if intersect_triangle_z(tri, slice_z, out seg)
                    segs.add(seg)
            layer.contours = stitch_contours(segs)

            var infill_bounds = new list of Polyline2D
            for var contour in layer.contours
                var outer_inset = offset_contour_inward(contour, 0.5 * settings.extrusion_width)
                var current = outer_inset != null ? (!) outer_inset : contour
                layer.perimeters.add(current)

                var last_valid = current
                var p = 1
                while p < settings.perimeters
                    var next_p = offset_contour_inward(last_valid, settings.extrusion_width)
                    if next_p == null
                        break
                    last_valid = (!) next_p
                    layer.perimeters.add(last_valid)
                    p++
                infill_bounds.add(last_valid)

            if settings.infill_percent > 0
                var targets = layer.perimeters.size > 0 ? infill_bounds : layer.contours
                var angle = (index % 2 == 0) ? 45.0 : 135.0
                layer.infill = generate_rectilinear_infill(targets, settings.infill_spacing(), angle)

            _build_layer_toolpaths(layer)
            return layer

        def static _interp_edge_z(p : Vec3, q : Vec3, z : double) : Vec2
            var dz = q.z - p.z
            if Math.fabs(dz) <= 1.0e-12
                return Vec2(p.x, p.y)
            var t = (z - p.z) / dz
            return Vec2(p.x + t * (q.x - p.x), p.y + t * (q.y - p.y))

        def static _find_best_match(segments : list of (Segment2D?), used : array of bool, target : Vec2, eps : double, out best_idx : int, out best_dist : double, out best_other : Vec2)
            best_idx = -1
            best_dist = eps + 1.0
            best_other = Vec2()
            var count = segments.size
            var j = 0
            while j < count
                if not used[j]
                    var seg = (!) segments.get(j)
                    var da = target.distance_to(seg.a)
                    if da <= eps and da < best_dist
                        best_idx = j
                        best_dist = da
                        best_other = seg.b
                    var db = target.distance_to(seg.b)
                    if db <= eps and db < best_dist
                        best_idx = j
                        best_dist = db
                        best_other = seg.a
                j++

        def static _normalized_ccw_points(contour : Polyline2D, reverse_order : bool) : list of Vec2?
            var raw = new list of Vec2?
            var count = contour.points.size
            if reverse_order
                var i = count - 1
                while i >= 0
                    raw.add(contour.points.get(i))
                    i--
            else
                for var pt in contour.points
                    raw.add(pt)

            // Deduplicate consecutive near-identical vertices so edge normals remain well-defined.
            var clean = new list of Vec2?
            for var boxed_pt in raw
                var pt = (!) boxed_pt
                if clean.size == 0
                    clean.add(pt)
                else
                    var prev = (!) clean.get(clean.size - 1)
                    if prev.distance_to(pt) > 1.0e-9
                        clean.add(pt)
            if clean.size >= 2
                var first = (!) clean.get(0)
                var last = (!) clean.get(clean.size - 1)
                if first.distance_to(last) <= 1.0e-9
                    clean.remove_at(clean.size - 1)
            return clean

        def static _rotate_vec2(p : Vec2, cos_a : double, sin_a : double) : Vec2
            return Vec2(p.x * cos_a - p.y * sin_a, p.x * sin_a + p.y * cos_a)

        def static _sort_doubles(values : list of double?)
            var n = values.size
            var i = 1
            while i < n
                var key = (!) values.get(i)
                var j = i - 1
                while j >= 0 and ((!) values.get(j)) > key
                    values.set(j + 1, values.get(j))
                    j--
                values.set(j + 1, key)
                i++

        def static _build_layer_toolpaths(layer : SliceLayer)
            has_pos : bool = false
            cur_pos : Vec2 = Vec2()

            for var perim in layer.perimeters
                if perim.points.size < 2
                    continue
                var p0 = (!) perim.points.get(0)
                if has_pos and cur_pos.distance_to(p0) > 1.0e-4
                    layer.toolpaths.add(ToolpathSegment(cur_pos, p0, MoveKind.TRAVEL))

                var k = 0
                while k + 1 < perim.points.size
                    var a = (!) perim.points.get(k)
                    var b = (!) perim.points.get(k + 1)
                    layer.toolpaths.add(ToolpathSegment(a, b, MoveKind.PERIMETER))
                    k++

                if perim.closed
                    var last_p = (!) perim.points.get(perim.points.size - 1)
                    layer.toolpaths.add(ToolpathSegment(last_p, p0, MoveKind.PERIMETER))
                    cur_pos = p0
                else
                    cur_pos = (!) perim.points.get(perim.points.size - 1)
                has_pos = true

            for var boxed_seg in layer.infill
                var seg = (!) boxed_seg
                if has_pos and cur_pos.distance_to(seg.a) > 1.0e-4
                    layer.toolpaths.add(ToolpathSegment(cur_pos, seg.a, MoveKind.TRAVEL))
                layer.toolpaths.add(ToolpathSegment(seg.a, seg.b, MoveKind.INFILL))
                cur_pos = seg.b
                has_pos = true


    /**
     * Incremental Z-binned slicer job that yields to the GLib MainLoop between layers.
     *
     * Pre-bins mesh triangles by Z-layer overlap so each layer only tests intersecting
     * triangles, and slices within a ~12 ms per-tick budget via Idle.add so GTK/D-Bus
     * remain responsive on large models.
     *
     * {{{ #!genie
     * uses GLib, Gee, GSlicer
     * init
     *     var cube = StlParser.build_unit_cube(10.0)
     *     var settings = new SliceSettings()
     *     var job = new SliceJob(cube, settings)
     *     assert(job.total_layers == 50)
     *     var h = new SliceHarness(job)
     *     assert(h.run() == 50)
     *
     * class SliceHarness : Object
     *     _loop : MainLoop
     *     _count : int = 0
     *     construct(job : SliceJob)
     *         _loop = new MainLoop()
     *         job.finished.connect(on_done)
     *         job.start()
     *     def on_done(layers : list of SliceLayer)
     *         _count = layers.size
     *         _loop.quit()
     *     def run() : int
     *         _loop.run()
     *         return _count
     * }}}
     */
    class SliceJob : Object
        event progress(completed_layers : int, total_layers : int)
        event finished(layers : list of SliceLayer)

        prop layers : list of SliceLayer
        prop total_layers : int = 0
        prop current_index : int = 0
        prop cancelled : bool = false

        _settings : SliceSettings
        _bins : list of Gee.ArrayList of Triangle?
        _slice_zs : list of double?
        _print_zs : list of double?
        _layer_heights : list of double?
        _idle_id : uint = 0

        /**
         * Prepares Z-layer metadata and bins triangles by their Z span.
         */
        construct(mesh : Mesh, settings : SliceSettings)
            layers = new list of SliceLayer
            _settings = settings
            _bins = new list of Gee.ArrayList of Triangle?
            _slice_zs = new list of double?
            _print_zs = new list of double?
            _layer_heights = new list of double?

            if mesh.triangle_count() == 0 or not settings.validate()
                return
            var b = mesh.bounds()
            if not b.valid
                return

            var z0 = b.min.z + settings.first_layer_height * 0.5
            var i = 0
            while true
                var slice_z = z0 + (double) i * settings.layer_height
                if slice_z >= b.max.z - 1.0e-6
                    break
                var print_z = b.min.z + settings.first_layer_height + (double) i * settings.layer_height
                var layer_h = i == 0 ? settings.first_layer_height : settings.layer_height
                _slice_zs.add(slice_z)
                _print_zs.add(print_z)
                _layer_heights.add(layer_h)
                _bins.add(new list of Triangle?)
                i++

            total_layers = _bins.size
            if total_layers == 0
                return

            var lh = settings.layer_height
            for var boxed_tri in mesh.triangles
                var tri = (!) boxed_tri
                var t_min = Math.fmin(tri.v0.z, Math.fmin(tri.v1.z, tri.v2.z))
                var t_max = Math.fmax(tri.v0.z, Math.fmax(tri.v1.z, tri.v2.z))
                var first_idx = (int) Math.floor((t_min - z0) / lh)
                var last_idx = (int) Math.ceil((t_max - z0) / lh)
                if first_idx < 0
                    first_idx = 0
                if last_idx >= total_layers
                    last_idx = total_layers - 1
                var bi = first_idx
                while bi <= last_idx
                    _bins.get(bi).add(tri)
                    bi++

        /**
         * Returns true when all layers have been sliced or the job was cancelled.
         */
        def is_finished() : bool
            return cancelled or current_index >= total_layers

        /**
         * Synchronously slices the next pending layer; returns true if more layers remain.
         */
        def step_layer() : bool
            if cancelled or current_index >= total_layers
                return false
            var idx = current_index
            var layer = Slicer.slice_layer_triangles(
                _bins.get(idx),
                idx,
                (!) _slice_zs.get(idx),
                (!) _print_zs.get(idx),
                (!) _layer_heights.get(idx),
                _settings)
            layers.add(layer)
            current_index++
            return current_index < total_layers

        /**
         * Schedules incremental slicing on the GLib MainLoop via Idle.add.
         */
        def start()
            if _idle_id != 0
                return
            if is_finished()
                _idle_id = Idle.add(_emit_immediate_finish)
                return
            _idle_id = Idle.add(_on_idle)

        /**
         * Cancels any scheduled Idle callback and marks the job cancelled.
         */
        def cancel()
            cancelled = true
            if _idle_id != 0
                Source.remove(_idle_id)
                _idle_id = 0

        def _emit_immediate_finish() : bool
            _idle_id = 0
            if not cancelled
                finished(layers)
            return false

        def _on_idle() : bool
            if cancelled
                _idle_id = 0
                return false
            var deadline = get_monotonic_time() + 12000
            while current_index < total_layers
                step_layer()
                if get_monotonic_time() >= deadline
                    break
            progress(current_index, total_layers)
            if current_index >= total_layers
                _idle_id = 0
                finished(layers)
                return false
            return true

