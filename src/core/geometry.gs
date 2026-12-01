[indent=4]

uses GLib
uses Gee

namespace GSlicer

    /**
     * Two-dimensional vector in double precision.
     *
     * {{{ #!genie
     * uses GSlicer
     * var v = Vec2(3.0, 4.0)
     * assert(v.x == 3.0 and v.y == 4.0)
     * }}}
     */
    struct Vec2
        x : double
        y : double

        /**
         * Creates a 2D vector with optional x and y components.
         *
         * {{{ #!genie
         * uses GSlicer
         * var zero = Vec2()
         * assert(zero.x == 0.0 and zero.y == 0.0)
         * var p = Vec2(1.5, -2.5)
         * assert(p.x == 1.5 and p.y == -2.5)
         * }}}
         */
        construct(x : double = 0.0, y : double = 0.0)
            self.x = x
            self.y = y

        /**
         * Returns the sum of this vector and o.
         *
         * {{{ #!genie
         * uses GSlicer
         * var r = Vec2(1.0, 2.0).add(Vec2(3.0, -4.0))
         * assert(r.approx_eq(Vec2(4.0, -2.0)))
         * }}}
         */
        def add(o : Vec2) : Vec2
            return Vec2(x + o.x, y + o.y)

        /**
         * Returns the difference between this vector and o.
         *
         * {{{ #!genie
         * uses GSlicer
         * var r = Vec2(5.0, 2.0).sub(Vec2(3.0, 4.0))
         * assert(r.approx_eq(Vec2(2.0, -2.0)))
         * }}}
         */
        def sub(o : Vec2) : Vec2
            return Vec2(x - o.x, y - o.y)

        /**
         * Returns this vector scaled by scalar s.
         *
         * {{{ #!genie
         * uses GSlicer
         * var r = Vec2(2.0, -3.0).scale(2.5)
         * assert(r.approx_eq(Vec2(5.0, -7.5)))
         * }}}
         */
        def scale(s : double) : Vec2
            return Vec2(x * s, y * s)

        /**
         * Returns the dot product of this vector and o.
         *
         * {{{ #!genie
         * uses GSlicer
         * var d = Vec2(2.0, 3.0).dot(Vec2(4.0, -1.0))
         * assert(Math.fabs(d - 5.0) < 1.0e-9)
         * }}}
         */
        def dot(o : Vec2) : double
            return x * o.x + y * o.y

        /**
         * Returns the Euclidean length of this vector.
         *
         * {{{ #!genie
         * uses GSlicer
         * assert(Math.fabs(Vec2(3.0, 4.0).length() - 5.0) < 1.0e-9)
         * }}}
         */
        def length() : double
            return Math.sqrt(x * x + y * y)

        /**
         * Returns the Euclidean distance from this vector to o.
         *
         * {{{ #!genie
         * uses GSlicer
         * var d = Vec2(1.0, 1.0).distance_to(Vec2(4.0, 5.0))
         * assert(Math.fabs(d - 5.0) < 1.0e-9)
         * }}}
         */
        def distance_to(o : Vec2) : double
            return sub(o).length()

        /**
         * Returns true if both components are within eps of o.
         *
         * {{{ #!genie
         * uses GSlicer
         * assert(Vec2(1.0, 2.0).approx_eq(Vec2(1.0 + 1.0e-8, 2.0 - 1.0e-8)))
         * assert(not Vec2(1.0, 2.0).approx_eq(Vec2(1.1, 2.0)))
         * }}}
         */
        def approx_eq(o : Vec2, eps : double = 1.0e-6) : bool
            return Math.fabs(x - o.x) <= eps and Math.fabs(y - o.y) <= eps


    /**
     * Three-dimensional vector in double precision.
     *
     * {{{ #!genie
     * uses GSlicer
     * var v = Vec3(1.0, 2.0, 3.0)
     * assert(v.x == 1.0 and v.y == 2.0 and v.z == 3.0)
     * }}}
     */
    struct Vec3
        x : double
        y : double
        z : double

        /**
         * Creates a 3D vector with optional x, y, and z components.
         *
         * {{{ #!genie
         * uses GSlicer
         * var zero = Vec3()
         * assert(zero.x == 0.0 and zero.y == 0.0 and zero.z == 0.0)
         * var p = Vec3(1.0, -2.0, 3.5)
         * assert(p.z == 3.5)
         * }}}
         */
        construct(x : double = 0.0, y : double = 0.0, z : double = 0.0)
            self.x = x
            self.y = y
            self.z = z

        /**
         * Returns the sum of this vector and o.
         *
         * {{{ #!genie
         * uses GSlicer
         * var r = Vec3(1.0, 2.0, 3.0).add(Vec3(4.0, -2.0, 1.0))
         * assert(r.approx_eq(Vec3(5.0, 0.0, 4.0)))
         * }}}
         */
        def add(o : Vec3) : Vec3
            return Vec3(x + o.x, y + o.y, z + o.z)

        /**
         * Returns the difference between this vector and o.
         *
         * {{{ #!genie
         * uses GSlicer
         * var r = Vec3(5.0, 2.0, 3.0).sub(Vec3(1.0, 2.0, 4.0))
         * assert(r.approx_eq(Vec3(4.0, 0.0, -1.0)))
         * }}}
         */
        def sub(o : Vec3) : Vec3
            return Vec3(x - o.x, y - o.y, z - o.z)

        /**
         * Returns this vector scaled by scalar s.
         *
         * {{{ #!genie
         * uses GSlicer
         * var r = Vec3(1.0, -2.0, 3.0).scale(2.0)
         * assert(r.approx_eq(Vec3(2.0, -4.0, 6.0)))
         * }}}
         */
        def scale(s : double) : Vec3
            return Vec3(x * s, y * s, z * s)

        /**
         * Returns the dot product of this vector and o.
         *
         * {{{ #!genie
         * uses GSlicer
         * var d = Vec3(1.0, 2.0, 3.0).dot(Vec3(4.0, -5.0, 6.0))
         * assert(Math.fabs(d - 12.0) < 1.0e-9)
         * }}}
         */
        def dot(o : Vec3) : double
            return x * o.x + y * o.y + z * o.z

        /**
         * Returns the cross product of this vector and o.
         *
         * {{{ #!genie
         * uses GSlicer
         * var c = Vec3(1.0, 0.0, 0.0).cross(Vec3(0.0, 1.0, 0.0))
         * assert(c.approx_eq(Vec3(0.0, 0.0, 1.0)))
         * }}}
         */
        def cross(o : Vec3) : Vec3
            return Vec3(
                y * o.z - z * o.y,
                z * o.x - x * o.z,
                x * o.y - y * o.x)

        /**
         * Returns the Euclidean length of this vector.
         *
         * {{{ #!genie
         * uses GSlicer
         * assert(Math.fabs(Vec3(2.0, 3.0, 6.0).length() - 7.0) < 1.0e-9)
         * }}}
         */
        def length() : double
            return Math.sqrt(x * x + y * y + z * z)

        /**
         * Returns a unit vector in the same direction, or zero if length <= 1.0e-12.
         *
         * {{{ #!genie
         * uses GSlicer
         * assert(Vec3(0.0, 0.0, 5.0).normalized().approx_eq(Vec3(0.0, 0.0, 1.0)))
         * assert(Vec3(0.0, 0.0, 0.0).normalized().approx_eq(Vec3(0.0, 0.0, 0.0)))
         * }}}
         */
        def normalized() : Vec3
            var len = length()
            if len <= 1.0e-12
                return Vec3()
            return Vec3(x / len, y / len, z / len)

        /**
         * Returns true if all three components are within eps of o.
         *
         * {{{ #!genie
         * uses GSlicer
         * assert(Vec3(1.0, 2.0, 3.0).approx_eq(Vec3(1.0, 2.0 + 1.0e-8, 3.0)))
         * assert(not Vec3(1.0, 2.0, 3.0).approx_eq(Vec3(1.0, 2.1, 3.0)))
         * }}}
         */
        def approx_eq(o : Vec3, eps : double = 1.0e-6) : bool
            return Math.fabs(x - o.x) <= eps and \
                Math.fabs(y - o.y) <= eps and \
                Math.fabs(z - o.z) <= eps


    /**
     * Axis-aligned 3D bounding box.
     *
     * {{{ #!genie
     * uses GSlicer
     * var b = Bounds3()
     * assert(not b.valid)
     * }}}
     */
    struct Bounds3
        min : Vec3
        max : Vec3
        valid : bool

        /**
         * Initializes an invalid empty bounding box.
         *
         * {{{ #!genie
         * uses GSlicer
         * var b = Bounds3()
         * assert(not b.valid)
         * assert(b.min.approx_eq(Vec3()))
         * assert(b.max.approx_eq(Vec3()))
         * }}}
         */
        construct()
            self.valid = false
            self.min = Vec3()
            self.max = Vec3()

        /**
         * Returns an empty invalid bounding box.
         *
         * {{{ #!genie
         * uses GSlicer
         * var b = Bounds3.empty()
         * assert(not b.valid)
         * }}}
         */
        def static empty() : Bounds3
            return Bounds3()

        /**
         * Returns a new bounding box expanded to include point p.
         *
         * {{{ #!genie
         * uses GSlicer
         * var b = Bounds3.empty().expanded_with(Vec3(1.0, 2.0, 3.0))
         * assert(b.valid)
         * b = b.expanded_with(Vec3(-1.0, 5.0, 0.0))
         * assert(b.min.approx_eq(Vec3(-1.0, 2.0, 0.0)))
         * assert(b.max.approx_eq(Vec3(1.0, 5.0, 3.0)))
         * }}}
         */
        def expanded_with(p : Vec3) : Bounds3
            var res = Bounds3()
            if not valid
                res.min = p
                res.max = p
                res.valid = true
                return res
            res.min = Vec3(
                Math.fmin(min.x, p.x),
                Math.fmin(min.y, p.y),
                Math.fmin(min.z, p.z))
            res.max = Vec3(
                Math.fmax(max.x, p.x),
                Math.fmax(max.y, p.y),
                Math.fmax(max.z, p.z))
            res.valid = true
            return res

        /**
         * Returns the dimensions of the bounding box, or zero if invalid.
         *
         * {{{ #!genie
         * uses GSlicer
         * assert(Bounds3.empty().size().approx_eq(Vec3()))
         * var b = Bounds3.empty().expanded_with(Vec3(1.0, 2.0, 3.0)).expanded_with(Vec3(4.0, 6.0, 8.0))
         * assert(b.size().approx_eq(Vec3(3.0, 4.0, 5.0)))
         * }}}
         */
        def size() : Vec3
            if not valid
                return Vec3()
            return max.sub(min)

        /**
         * Returns the center point of the bounding box, or zero if invalid.
         *
         * {{{ #!genie
         * uses GSlicer
         * assert(Bounds3.empty().center().approx_eq(Vec3()))
         * var b = Bounds3.empty().expanded_with(Vec3(0.0, 0.0, 0.0)).expanded_with(Vec3(2.0, 4.0, 6.0))
         * assert(b.center().approx_eq(Vec3(1.0, 2.0, 3.0)))
         * }}}
         */
        def center() : Vec3
            if not valid
                return Vec3()
            return min.add(max).scale(0.5)


    /**
     * 3D triangle defined by three vertices and a unit surface normal.
     *
     * {{{ #!genie
     * uses GSlicer
     * var tri = Triangle(Vec3(0.0, 0.0, 0.0), Vec3(1.0, 0.0, 0.0), Vec3(0.0, 1.0, 0.0))
     * assert(tri.normal.approx_eq(Vec3(0.0, 0.0, 1.0)))
     * }}}
     */
    struct Triangle
        v0 : Vec3
        v1 : Vec3
        v2 : Vec3
        normal : Vec3

        /**
         * Creates a triangle from three vertices and computes its normal automatically.
         *
         * {{{ #!genie
         * uses GSlicer
         * var tri = Triangle(Vec3(0.0, 0.0, 0.0), Vec3(2.0, 0.0, 0.0), Vec3(0.0, 2.0, 0.0))
         * assert(tri.normal.approx_eq(Vec3(0.0, 0.0, 1.0)))
         * }}}
         */
        construct(v0 : Vec3, v1 : Vec3, v2 : Vec3)
            self.v0 = v0
            self.v1 = v1
            self.v2 = v2
            self.normal = compute_normal()

        /**
         * Creates a triangle with an explicit normal vector.
         *
         * {{{ #!genie
         * uses GSlicer
         * var n = Vec3(0.0, 0.0, -1.0)
         * var tri = Triangle.with_normal(Vec3(0.0, 0.0, 0.0), Vec3(1.0, 0.0, 0.0), Vec3(0.0, 1.0, 0.0), n)
         * assert(tri.normal.approx_eq(n))
         * }}}
         */
        construct with_normal(v0 : Vec3, v1 : Vec3, v2 : Vec3, normal : Vec3)
            self.v0 = v0
            self.v1 = v1
            self.v2 = v2
            self.normal = normal

        /**
         * Computes the normalized cross product (v1 - v0) x (v2 - v0).
         *
         * {{{ #!genie
         * uses GSlicer
         * var tri = Triangle.with_normal(Vec3(0.0, 0.0, 0.0), Vec3(0.0, 1.0, 0.0), Vec3(0.0, 0.0, 1.0), Vec3())
         * assert(tri.compute_normal().approx_eq(Vec3(1.0, 0.0, 0.0)))
         * }}}
         */
        def compute_normal() : Vec3
            var e1 = v1.sub(v0)
            var e2 = v2.sub(v0)
            return e1.cross(e2).normalized()

        /**
         * Returns the area of the triangle.
         *
         * {{{ #!genie
         * uses GSlicer
         * var tri = Triangle(Vec3(0.0, 0.0, 0.0), Vec3(3.0, 0.0, 0.0), Vec3(0.0, 4.0, 0.0))
         * assert(Math.fabs(tri.area() - 6.0) < 1.0e-9)
         * }}}
         */
        def area() : double
            var e1 = v1.sub(v0)
            var e2 = v2.sub(v0)
            return 0.5 * e1.cross(e2).length()


    /**
     * Triangle mesh representing a 3D model.
     *
     * {{{ #!genie
     * uses GSlicer
     * var mesh = new Mesh("cube")
     * assert(mesh.name == "cube")
     * assert(mesh.triangle_count() == 0)
     * }}}
     */
    class Mesh : Object
        prop name : string = "model"
        prop triangles : list of Triangle?

        /**
         * Creates an empty mesh with the given name.
         *
         * {{{ #!genie
         * uses GSlicer
         * var mesh = new Mesh()
         * assert(mesh.name == "model")
         * assert(mesh.triangles.size == 0)
         * }}}
         */
        construct(name : string = "model")
            self.name = name
            self.triangles = new list of Triangle?

        /**
         * Appends a triangle to the mesh.
         *
         * {{{ #!genie
         * uses GSlicer
         * var mesh = new Mesh()
         * mesh.add_triangle(Triangle(Vec3(0.0, 0.0, 0.0), Vec3(1.0, 0.0, 0.0), Vec3(0.0, 1.0, 0.0)))
         * assert(mesh.triangle_count() == 1)
         * }}}
         */
        def add_triangle(tri : Triangle)
            triangles.add(tri)

        /**
         * Returns the number of triangles in the mesh.
         *
         * {{{ #!genie
         * uses GSlicer
         * var mesh = new Mesh()
         * assert(mesh.triangle_count() == 0)
         * mesh.add_triangle(Triangle(Vec3(), Vec3(1.0, 0.0, 0.0), Vec3(0.0, 1.0, 0.0)))
         * assert(mesh.triangle_count() == 1)
         * }}}
         */
        def triangle_count() : int
            return triangles.size

        /**
         * Computes the axis-aligned bounding box of all triangle vertices.
         *
         * {{{ #!genie
         * uses GSlicer
         * var mesh = new Mesh()
         * assert(not mesh.bounds().valid)
         * mesh.add_triangle(Triangle(Vec3(1.0, 2.0, 3.0), Vec3(4.0, 2.0, 3.0), Vec3(1.0, 6.0, 8.0)))
         * var b = mesh.bounds()
         * assert(b.valid)
         * assert(b.min.approx_eq(Vec3(1.0, 2.0, 3.0)))
         * assert(b.max.approx_eq(Vec3(4.0, 6.0, 8.0)))
         * }}}
         */
        def bounds() : Bounds3
            var b = Bounds3.empty()
            for var tri in triangles
                b = b.expanded_with(tri.v0)
                b = b.expanded_with(tri.v1)
                b = b.expanded_with(tri.v2)
            return b

        /**
         * Translates all vertices in the mesh by delta.
         *
         * {{{ #!genie
         * uses GSlicer
         * var mesh = new Mesh()
         * mesh.add_triangle(Triangle(Vec3(0.0, 0.0, 0.0), Vec3(1.0, 0.0, 0.0), Vec3(0.0, 1.0, 0.0)))
         * mesh.translate(Vec3(10.0, 20.0, 5.0))
         * var b = mesh.bounds()
         * assert(b.min.approx_eq(Vec3(10.0, 20.0, 5.0)))
         * assert(b.max.approx_eq(Vec3(11.0, 21.0, 5.0)))
         * }}}
         */
        def translate(delta : Vec3)
            var count = triangles.size
            var i = 0
            while i < count
                var tri = triangles.get(i)
                tri.v0 = tri.v0.add(delta)
                tri.v1 = tri.v1.add(delta)
                tri.v2 = tri.v2.add(delta)
                triangles.set(i, tri)
                i++

        /**
         * Centers the mesh horizontally on the print bed and rests its bottom at Z = 0.
         *
         * {{{ #!genie
         * uses GSlicer
         * var mesh = new Mesh()
         * mesh.center_on_bed(150.0, 150.0)
         * assert(mesh.triangle_count() == 0)
         * mesh.add_triangle(Triangle(Vec3(0.0, 0.0, 5.0), Vec3(10.0, 0.0, 5.0), Vec3(0.0, 20.0, 15.0)))
         * mesh.center_on_bed(150.0, 150.0)
         * var b = mesh.bounds()
         * assert(Math.fabs(b.center().x - 75.0) < 1.0e-6)
         * assert(Math.fabs(b.center().y - 75.0) < 1.0e-6)
         * assert(Math.fabs(b.min.z) < 1.0e-6)
         * }}}
         */
        def center_on_bed(bed_width : double, bed_depth : double)
            center_on_bed_with_origin(bed_width, bed_depth, false)

        /**
         * Centers the mesh on a corner-origin or center-origin print bed and rests Z min at 0.
         *
         * {{{ #!genie
         * uses GSlicer
         * var mesh = new Mesh()
         * mesh.add_triangle(Triangle(Vec3(0.0, 0.0, 5.0), Vec3(10.0, 0.0, 5.0), Vec3(0.0, 20.0, 15.0)))
         * mesh.center_on_bed_with_origin(150.0, 150.0, true)
         * var b = mesh.bounds()
         * assert(Math.fabs(b.center().x) < 1.0e-6)
         * assert(Math.fabs(b.center().y) < 1.0e-6)
         * assert(Math.fabs(b.min.z) < 1.0e-6)
         * mesh.center_on_bed_with_origin(150.0, 150.0, false)
         * b = mesh.bounds()
         * assert(Math.fabs(b.center().x - 75.0) < 1.0e-6)
         * assert(Math.fabs(b.center().y - 75.0) < 1.0e-6)
         * }}}
         */
        def center_on_bed_with_origin(bed_width : double, bed_depth : double, center_origin : bool)
            if triangles.size == 0
                return
            var b = bounds()
            if not b.valid
                return
            var c = b.center()
            var target_x = center_origin ? 0.0 : (bed_width * 0.5)
            var target_y = center_origin ? 0.0 : (bed_depth * 0.5)
            var dx = target_x - c.x
            var dy = target_y - c.y
            var dz = -b.min.z
            translate(Vec3(dx, dy, dz))

        /**
         * Exports interleaved vertex positions and normals (px, py, pz, nx, ny, nz) as 18 floats per triangle.
         *
         * {{{ #!genie
         * uses GSlicer
         * var mesh = new Mesh()
         * assert(mesh.to_vertex_normal_buffer().length == 0)
         * mesh.add_triangle(Triangle.with_normal(Vec3(0.0, 0.0, 0.0), Vec3(1.0, 0.0, 0.0), Vec3(0.0, 1.0, 0.0), Vec3()))
         * var buf = mesh.to_vertex_normal_buffer()
         * assert(buf.length == 18)
         * assert(Math.fabs(buf[5] - 1.0f) < 1.0e-6)
         * assert(Math.fabs(buf[6] - 1.0f) < 1.0e-6)
         * assert(Math.fabs(buf[17] - 1.0f) < 1.0e-6)
         * }}}
         */
        def to_vertex_normal_buffer() : array of float
            var count = triangles.size
            var buf = new array of float[count * 18]
            var idx = 0
            for var tri in triangles
                var n = tri.normal
                if n.length() <= 1.0e-12
                    n = tri.compute_normal()
                idx = _write_vertex_normal(buf, idx, tri.v0, n)
                idx = _write_vertex_normal(buf, idx, tri.v1, n)
                idx = _write_vertex_normal(buf, idx, tri.v2, n)
            return buf

        def static _write_vertex_normal(buf : array of float, offset : int, v : Vec3, n : Vec3) : int
            buf[offset] = (float) v.x
            buf[offset + 1] = (float) v.y
            buf[offset + 2] = (float) v.z
            buf[offset + 3] = (float) n.x
            buf[offset + 4] = (float) n.y
            buf[offset + 5] = (float) n.z
            return offset + 6


    /**
     * Orbit/pan/zoom camera state for a Z-up 3D viewport.
     *
     * {{{ #!genie
     * uses GSlicer
     * var cam = new CameraState(150.0, 150.0)
     * assert(cam.target.approx_eq(Vec3(75.0, 75.0, 0.0)))
     * }}}
     */
    class CameraState : Object
        prop target : Vec3
        prop yaw : double
        prop pitch : double
        prop distance : double
        prop fov_deg : double = 45.0
        prop near_plane : double = 0.5
        prop far_plane : double = 2000.0

        /**
         * Creates a camera centered on the given bed dimensions.
         *
         * {{{ #!genie
         * uses GSlicer
         * var cam = new CameraState(200.0, 100.0)
         * assert(cam.target.approx_eq(Vec3(100.0, 50.0, 0.0)))
         * assert(Math.fabs(cam.distance - 360.0) < 1.0e-6)
         * }}}
         */
        construct(bed_width : double = 150.0, bed_depth : double = 150.0)
            reset(bed_width, bed_depth)

        /**
         * Resets camera target, angles, and distance for the given bed dimensions.
         *
         * {{{ #!genie
         * uses GSlicer
         * var cam = new CameraState()
         * cam.orbit(50.0, 50.0)
         * cam.reset(150.0, 150.0)
         * assert(cam.target.approx_eq(Vec3(75.0, 75.0, 0.0)))
         * assert(Math.fabs(cam.pitch - 0.61) < 1.0e-9)
         * }}}
         */
        def reset(bed_width : double, bed_depth : double)
            reset_with_origin(bed_width, bed_depth, false)

        /**
         * Resets camera target, angles, and distance for corner-origin or center-origin beds.
         *
         * {{{ #!genie
         * uses GSlicer
         * var cam = new CameraState()
         * cam.reset_with_origin(150.0, 150.0, true)
         * assert(cam.target.approx_eq(Vec3(0.0, 0.0, 0.0)))
         * cam.reset_with_origin(150.0, 150.0, false)
         * assert(cam.target.approx_eq(Vec3(75.0, 75.0, 0.0)))
         * }}}
         */
        def reset_with_origin(bed_width : double, bed_depth : double, center_origin : bool)
            if center_origin
                target = Vec3(0.0, 0.0, 0.0)
            else
                target = Vec3(bed_width * 0.5, bed_depth * 0.5, 0.0)
            yaw = -Math.PI / 4.0
            pitch = 0.61
            distance = Math.fmax(bed_width, bed_depth) * 1.8

        /**
         * Orbits the camera by pixel deltas, clamping pitch to [-1.50, 1.50] radians.
         *
         * {{{ #!genie
         * uses GSlicer
         * var cam = new CameraState()
         * var y0 = cam.yaw
         * cam.orbit(10.0, 10000.0)
         * assert(cam.yaw != y0)
         * assert(cam.pitch <= 1.50 and cam.pitch >= -1.50)
         * cam.orbit(0.0, -20000.0)
         * assert(Math.fabs(cam.pitch - (-1.50)) < 1.0e-9)
         * }}}
         */
        def orbit(delta_x : double, delta_y : double)
            var sensitivity = 0.008
            yaw -= delta_x * sensitivity
            var next_pitch = pitch + delta_y * sensitivity
            pitch = Math.fmin(1.50, Math.fmax(-1.50, next_pitch))

        /**
         * Pans the camera target along camera right and up vectors scaled by distance.
         *
         * {{{ #!genie
         * uses GSlicer
         * var cam = new CameraState(150.0, 150.0)
         * var t0 = cam.target
         * cam.pan(20.0, -10.0)
         * assert(not cam.target.approx_eq(t0))
         * }}}
         */
        def pan(delta_x : double, delta_y : double)
            var eye = eye_position()
            var forward = target.sub(eye).normalized()
            var right = forward.cross(Vec3(0.0, 0.0, 1.0)).normalized()
            if right.length() <= 1.0e-12
                right = Vec3(1.0, 0.0, 0.0)
            var up = right.cross(forward).normalized()
            var pan_scale = distance * 0.0015
            var shift = right.scale(-delta_x * pan_scale).add(up.scale(delta_y * pan_scale))
            target = target.add(shift)

        /**
         * Applies multiplicative zoom from scroll delta, clamped to [10.0, 1500.0].
         *
         * {{{ #!genie
         * uses GSlicer
         * var cam = new CameraState(150.0, 150.0)
         * var d0 = cam.distance
         * cam.zoom(-1.0)
         * assert(cam.distance < d0)
         * cam.zoom(-1000.0)
         * assert(Math.fabs(cam.distance - 10.0) < 1.0e-9)
         * cam.zoom(1000.0)
         * assert(Math.fabs(cam.distance - 1500.0) < 1.0e-9)
         * }}}
         */
        def zoom(scroll_dy : double)
            var factor = Math.pow(1.1, scroll_dy)
            distance = Math.fmin(1500.0, Math.fmax(10.0, distance * factor))

        /**
         * Returns the camera eye position in Z-up spherical coordinates around target.
         *
         * {{{ #!genie
         * uses GSlicer
         * var cam = new CameraState(0.0, 0.0)
         * cam.yaw = 0.0
         * cam.pitch = 0.0
         * cam.distance = 100.0
         * assert(cam.eye_position().approx_eq(Vec3(100.0, 0.0, 0.0)))
         * }}}
         */
        def eye_position() : Vec3
            var cos_p = Math.cos(pitch)
            var offset = Vec3(
                distance * cos_p * Math.cos(yaw),
                distance * cos_p * Math.sin(yaw),
                distance * Math.sin(pitch))
            return target.add(offset)

        /**
         * Returns the 16-float column-major OpenGL look-at view matrix (Z-up).
         *
         * {{{ #!genie
         * uses GSlicer
         * var cam = new CameraState(0.0, 0.0)
         * cam.yaw = 0.0
         * cam.pitch = 0.0
         * cam.distance = 10.0
         * var v = cam.view_matrix()
         * assert(v.length == 16)
         * assert(Math.fabs(v[14] - (-10.0f)) < 1.0e-5)
         * assert(Math.fabs(v[15] - 1.0f) < 1.0e-6)
         * }}}
         */
        def view_matrix() : array of float
            var eye = eye_position()
            var f = target.sub(eye).normalized()
            var s = f.cross(Vec3(0.0, 0.0, 1.0)).normalized()
            if s.length() <= 1.0e-12
                s = Vec3(1.0, 0.0, 0.0)
            var u = s.cross(f).normalized()
            var m = new array of float[16]
            m[0] = (float) s.x
            m[1] = (float) u.x
            m[2] = (float) (-f.x)
            m[3] = 0.0f
            m[4] = (float) s.y
            m[5] = (float) u.y
            m[6] = (float) (-f.y)
            m[7] = 0.0f
            m[8] = (float) s.z
            m[9] = (float) u.z
            m[10] = (float) (-f.z)
            m[11] = 0.0f
            m[12] = (float) (-s.dot(eye))
            m[13] = (float) (-u.dot(eye))
            m[14] = (float) f.dot(eye)
            m[15] = 1.0f
            return m

        /**
         * Returns the 16-float column-major OpenGL perspective projection matrix.
         *
         * {{{ #!genie
         * uses GSlicer
         * var cam = new CameraState()
         * var p0 = cam.projection_matrix(0.0)
         * var p1 = cam.projection_matrix(1.0)
         * assert(p0.length == 16)
         * assert(Math.fabs(p0[0] - p1[0]) < 1.0e-6)
         * assert(Math.fabs(p1[11] - (-1.0f)) < 1.0e-6)
         * }}}
         */
        def projection_matrix(aspect : double) : array of float
            var safe_aspect = aspect > 1.0e-12 ? aspect : 1.0
            var fov_rad = fov_deg * Math.PI / 180.0
            var f = 1.0 / Math.tan(fov_rad * 0.5)
            // Scale near/far with camera distance to preserve depth-buffer precision.
            var eff_near = Math.fmax(near_plane, distance * 0.05)
            var eff_far = Math.fmax(eff_near + 100.0, Math.fmin(far_plane, Math.fmax(distance * 6.0, 500.0)))
            var nf = 1.0 / (eff_near - eff_far)
            var m = new array of float[16]
            var i = 0
            while i < 16
                m[i] = 0.0f
                i++
            m[0] = (float) (f / safe_aspect)
            m[5] = (float) f
            m[10] = (float) ((eff_far + eff_near) * nf)
            m[11] = -1.0f
            m[14] = (float) (2.0 * eff_far * eff_near * nf)
            return m

        /**
         * Returns the combined projection * view matrix in column-major order.
         *
         * {{{ #!genie
         * uses GSlicer
         * var cam = new CameraState()
         * var mvp = cam.mvp_matrix(16.0 / 9.0)
         * assert(mvp.length == 16)
         * }}}
         */
        def mvp_matrix(aspect : double) : array of float
            return mat4_multiply(projection_matrix(aspect), view_matrix())

        /**
         * Multiplies two 16-float column-major 4x4 matrices (a * b).
         *
         * {{{ #!genie
         * uses GSlicer
         * id : array of float = {
         *     1.0f, 0.0f, 0.0f, 0.0f,
         *     0.0f, 1.0f, 0.0f, 0.0f,
         *     0.0f, 0.0f, 1.0f, 0.0f,
         *     0.0f, 0.0f, 0.0f, 1.0f
         * }
         * t : array of float = {
         *     1.0f, 0.0f, 0.0f, 0.0f,
         *     0.0f, 1.0f, 0.0f, 0.0f,
         *     0.0f, 0.0f, 1.0f, 0.0f,
         *     5.0f, 6.0f, 7.0f, 1.0f
         * }
         * var r = CameraState.mat4_multiply(id, t)
         * assert(r.length == 16)
         * assert(Math.fabs(r[12] - 5.0f) < 1.0e-6)
         * assert(Math.fabs(r[13] - 6.0f) < 1.0e-6)
         * assert(Math.fabs(r[14] - 7.0f) < 1.0e-6)
         * }}}
         */
        def static mat4_multiply(a : array of float, b : array of float) : array of float
            var c = new array of float[16]
            var col = 0
            while col < 4
                var row = 0
                while row < 4
                    var sum = 0.0f
                    var k = 0
                    while k < 4
                        sum += a[k * 4 + row] * b[col * 4 + k]
                        k++
                    c[col * 4 + row] = sum
                    row++
                col++
            return c
