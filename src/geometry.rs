//! 2D/3D vector math, bounding boxes, triangle meshes, and Z-up viewport camera state.

use std::f64::consts::PI;

/// Two-dimensional vector in double precision.
///
/// ```
/// use gslicer::Vec2;
/// let v = Vec2::new(3.0, 4.0);
/// assert_eq!(v.x, 3.0);
/// assert_eq!(v.y, 4.0);
/// assert!((v.length() - 5.0).abs() < 1.0e-9);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vec2 {
    pub x: f64,
    pub y: f64,
}

impl Vec2 {
    /// Creates a 2D vector.
    ///
    /// ```
    /// use gslicer::Vec2;
    /// let p = Vec2::new(1.5, -2.5);
    /// assert_eq!(p.x, 1.5);
    /// assert_eq!(p.y, -2.5);
    /// ```
    pub fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    /// Returns the sum of `self` and `other`.
    ///
    /// ```
    /// use gslicer::Vec2;
    /// let r = Vec2::new(1.0, 2.0).add(Vec2::new(3.0, -4.0));
    /// assert!(r.approx_eq(Vec2::new(4.0, -2.0), 1.0e-6));
    /// ```
    pub fn add(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y)
    }

    /// Returns the difference between `self` and `other`.
    ///
    /// ```
    /// use gslicer::Vec2;
    /// let r = Vec2::new(5.0, 2.0).sub(Vec2::new(3.0, 4.0));
    /// assert!(r.approx_eq(Vec2::new(2.0, -2.0), 1.0e-6));
    /// ```
    pub fn sub(self, other: Self) -> Self {
        Self::new(self.x - other.x, self.y - other.y)
    }

    /// Returns `self` scaled by `s`.
    ///
    /// ```
    /// use gslicer::Vec2;
    /// let r = Vec2::new(2.0, -3.0).scale(2.5);
    /// assert!(r.approx_eq(Vec2::new(5.0, -7.5), 1.0e-6));
    /// ```
    pub fn scale(self, s: f64) -> Self {
        Self::new(self.x * s, self.y * s)
    }

    /// Returns the dot product of `self` and `other`.
    ///
    /// ```
    /// use gslicer::Vec2;
    /// let d = Vec2::new(2.0, 3.0).dot(Vec2::new(4.0, -1.0));
    /// assert!((d - 5.0).abs() < 1.0e-9);
    /// ```
    pub fn dot(self, other: Self) -> f64 {
        self.x * other.x + self.y * other.y
    }

    /// Returns the Euclidean length of this vector.
    ///
    /// ```
    /// use gslicer::Vec2;
    /// assert!((Vec2::new(3.0, 4.0).length() - 5.0).abs() < 1.0e-9);
    /// ```
    pub fn length(self) -> f64 {
        (self.x * self.x + self.y * self.y).sqrt()
    }

    /// Returns the Euclidean distance from `self` to `other`.
    ///
    /// ```
    /// use gslicer::Vec2;
    /// let d = Vec2::new(1.0, 1.0).distance_to(Vec2::new(4.0, 5.0));
    /// assert!((d - 5.0).abs() < 1.0e-9);
    /// ```
    pub fn distance_to(self, other: Self) -> f64 {
        self.sub(other).length()
    }

    /// Returns true if both components are within `eps` of `other`.
    ///
    /// ```
    /// use gslicer::Vec2;
    /// assert!(Vec2::new(1.0, 2.0).approx_eq(Vec2::new(1.0 + 1.0e-8, 2.0 - 1.0e-8), 1.0e-6));
    /// assert!(!Vec2::new(1.0, 2.0).approx_eq(Vec2::new(1.1, 2.0), 1.0e-6));
    /// ```
    pub fn approx_eq(self, other: Self, eps: f64) -> bool {
        (self.x - other.x).abs() <= eps && (self.y - other.y).abs() <= eps
    }
}

/// Three-dimensional vector in double precision.
///
/// ```
/// use gslicer::Vec3;
/// let v = Vec3::new(1.0, 2.0, 3.0);
/// assert_eq!(v.z, 3.0);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vec3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Vec3 {
    /// Creates a 3D vector.
    ///
    /// ```
    /// use gslicer::Vec3;
    /// let v = Vec3::new(1.0, -2.0, 3.5);
    /// assert_eq!(v.z, 3.5);
    /// ```
    pub fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }

    /// Returns the sum of `self` and `other`.
    ///
    /// ```
    /// use gslicer::Vec3;
    /// let r = Vec3::new(1.0, 2.0, 3.0).add(Vec3::new(4.0, -2.0, 1.0));
    /// assert!(r.approx_eq(Vec3::new(5.0, 0.0, 4.0), 1.0e-6));
    /// ```
    pub fn add(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y, self.z + other.z)
    }

    /// Returns the difference between `self` and `other`.
    ///
    /// ```
    /// use gslicer::Vec3;
    /// let r = Vec3::new(5.0, 2.0, 3.0).sub(Vec3::new(1.0, 2.0, 4.0));
    /// assert!(r.approx_eq(Vec3::new(4.0, 0.0, -1.0), 1.0e-6));
    /// ```
    pub fn sub(self, other: Self) -> Self {
        Self::new(self.x - other.x, self.y - other.y, self.z - other.z)
    }

    /// Returns `self` scaled by `s`.
    ///
    /// ```
    /// use gslicer::Vec3;
    /// let r = Vec3::new(1.0, -2.0, 3.0).scale(2.0);
    /// assert!(r.approx_eq(Vec3::new(2.0, -4.0, 6.0), 1.0e-6));
    /// ```
    pub fn scale(self, s: f64) -> Self {
        Self::new(self.x * s, self.y * s, self.z * s)
    }

    /// Returns the dot product of `self` and `other`.
    ///
    /// ```
    /// use gslicer::Vec3;
    /// let d = Vec3::new(1.0, 2.0, 3.0).dot(Vec3::new(4.0, -5.0, 6.0));
    /// assert!((d - 12.0).abs() < 1.0e-9);
    /// ```
    pub fn dot(self, other: Self) -> f64 {
        self.x * other.x + self.y * other.y + self.z * other.z
    }

    /// Returns the cross product of `self` and `other`.
    ///
    /// ```
    /// use gslicer::Vec3;
    /// let c = Vec3::new(1.0, 0.0, 0.0).cross(Vec3::new(0.0, 1.0, 0.0));
    /// assert!(c.approx_eq(Vec3::new(0.0, 0.0, 1.0), 1.0e-6));
    /// ```
    pub fn cross(self, other: Self) -> Self {
        Self::new(
            self.y * other.z - self.z * other.y,
            self.z * other.x - self.x * other.z,
            self.x * other.y - self.y * other.x,
        )
    }

    /// Returns the Euclidean length of this vector.
    ///
    /// ```
    /// use gslicer::Vec3;
    /// assert!((Vec3::new(2.0, 3.0, 6.0).length() - 7.0).abs() < 1.0e-9);
    /// ```
    pub fn length(self) -> f64 {
        (self.x * self.x + self.y * self.y + self.z * self.z).sqrt()
    }

    /// Returns a unit vector in the same direction, or zero if `length <= 1.0e-12`.
    ///
    /// ```
    /// use gslicer::Vec3;
    /// assert!(Vec3::new(0.0, 0.0, 5.0).normalized().approx_eq(Vec3::new(0.0, 0.0, 1.0), 1.0e-6));
    /// assert!(Vec3::default().normalized().approx_eq(Vec3::default(), 1.0e-6));
    /// ```
    pub fn normalized(self) -> Self {
        let len = self.length();
        if len <= 1.0e-12 {
            Self::default()
        } else {
            Self::new(self.x / len, self.y / len, self.z / len)
        }
    }

    /// Returns true if all three components are within `eps` of `other`.
    ///
    /// ```
    /// use gslicer::Vec3;
    /// assert!(Vec3::new(1.0, 2.0, 3.0).approx_eq(Vec3::new(1.0, 2.0 + 1.0e-8, 3.0), 1.0e-6));
    /// assert!(!Vec3::new(1.0, 2.0, 3.0).approx_eq(Vec3::new(1.0, 2.1, 3.0), 1.0e-6));
    /// ```
    pub fn approx_eq(self, other: Self, eps: f64) -> bool {
        (self.x - other.x).abs() <= eps
            && (self.y - other.y).abs() <= eps
            && (self.z - other.z).abs() <= eps
    }

    /// Rotates this vector around X, then Y, then Z by `(rot_x_deg, rot_y_deg, rot_z_deg)` degrees.
    ///
    /// ```
    /// use gslicer::Vec3;
    /// let r = Vec3::new(0.0, 1.0, 0.0).rotate_euler_xyz(90.0, 0.0, 0.0);
    /// assert!(r.approx_eq(Vec3::new(0.0, 0.0, 1.0), 1.0e-6));
    /// let ry = Vec3::new(1.0, 0.0, 0.0).rotate_euler_xyz(0.0, -90.0, 0.0);
    /// assert!(ry.approx_eq(Vec3::new(0.0, 0.0, 1.0), 1.0e-6));
    /// ```
    pub fn rotate_euler_xyz(self, rot_x_deg: f64, rot_y_deg: f64, rot_z_deg: f64) -> Self {
        let mut x = self.x;
        let mut y = self.y;
        let mut z = self.z;

        if rot_x_deg.abs() > 1.0e-9 {
            let (sx, cx) = rot_x_deg.to_radians().sin_cos();
            let ny = y * cx - z * sx;
            let nz = y * sx + z * cx;
            y = ny;
            z = nz;
        }
        if rot_y_deg.abs() > 1.0e-9 {
            let (sy, cy) = rot_y_deg.to_radians().sin_cos();
            let nx = x * cy + z * sy;
            let nz = -x * sy + z * cy;
            x = nx;
            z = nz;
        }
        if rot_z_deg.abs() > 1.0e-9 {
            let (sz, cz) = rot_z_deg.to_radians().sin_cos();
            let nx = x * cz - y * sz;
            let ny = x * sz + y * cz;
            x = nx;
            y = ny;
        }
        Self::new(x, y, z)
    }
}

/// Axis-aligned 3D bounding box.
///
/// ```
/// use gslicer::{Bounds3, Vec3};
/// let b = Bounds3::empty()
///     .expanded_with(Vec3::new(1.0, 2.0, 3.0))
///     .expanded_with(Vec3::new(-1.0, 5.0, 0.0));
/// assert!(b.valid);
/// assert!(b.min.approx_eq(Vec3::new(-1.0, 2.0, 0.0), 1.0e-6));
/// assert!(b.max.approx_eq(Vec3::new(1.0, 5.0, 3.0), 1.0e-6));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Bounds3 {
    pub min: Vec3,
    pub max: Vec3,
    pub valid: bool,
}

impl Bounds3 {
    /// Returns an empty invalid bounding box.
    ///
    /// ```
    /// use gslicer::Bounds3;
    /// let b = Bounds3::empty();
    /// assert!(!b.valid);
    /// ```
    pub fn empty() -> Self {
        Self::default()
    }

    /// Returns a new bounding box expanded to include `p`.
    ///
    /// ```
    /// use gslicer::{Bounds3, Vec3};
    /// let b = Bounds3::empty().expanded_with(Vec3::new(2.0, 3.0, 4.0));
    /// assert!(b.valid);
    /// assert!(b.size().approx_eq(Vec3::default(), 1.0e-6));
    /// ```
    pub fn expanded_with(self, p: Vec3) -> Self {
        if !self.valid {
            return Self {
                min: p,
                max: p,
                valid: true,
            };
        }
        Self {
            min: Vec3::new(self.min.x.min(p.x), self.min.y.min(p.y), self.min.z.min(p.z)),
            max: Vec3::new(self.max.x.max(p.x), self.max.y.max(p.y), self.max.z.max(p.z)),
            valid: true,
        }
    }

    /// Returns the dimensions of the bounding box, or zero if invalid.
    ///
    /// ```
    /// use gslicer::{Bounds3, Vec3};
    /// assert!(Bounds3::empty().size().approx_eq(Vec3::default(), 1.0e-6));
    /// let b = Bounds3::empty()
    ///     .expanded_with(Vec3::new(1.0, 2.0, 3.0))
    ///     .expanded_with(Vec3::new(4.0, 6.0, 8.0));
    /// assert!(b.size().approx_eq(Vec3::new(3.0, 4.0, 5.0), 1.0e-6));
    /// ```
    pub fn size(self) -> Vec3 {
        if !self.valid {
            return Vec3::default();
        }
        self.max.sub(self.min)
    }

    /// Returns the center point of the bounding box, or zero if invalid.
    ///
    /// ```
    /// use gslicer::{Bounds3, Vec3};
    /// assert!(Bounds3::empty().center().approx_eq(Vec3::default(), 1.0e-6));
    /// let b = Bounds3::empty()
    ///     .expanded_with(Vec3::default())
    ///     .expanded_with(Vec3::new(2.0, 4.0, 6.0));
    /// assert!(b.center().approx_eq(Vec3::new(1.0, 2.0, 3.0), 1.0e-6));
    /// ```
    pub fn center(self) -> Vec3 {
        if !self.valid {
            return Vec3::default();
        }
        self.min.add(self.max).scale(0.5)
    }
}

/// 3D triangle defined by three vertices and a unit surface normal.
///
/// ```
/// use gslicer::{Triangle, Vec3};
/// let tri = Triangle::new(
///     Vec3::new(0.0, 0.0, 0.0),
///     Vec3::new(2.0, 0.0, 0.0),
///     Vec3::new(0.0, 2.0, 0.0),
/// );
/// assert!(tri.normal.approx_eq(Vec3::new(0.0, 0.0, 1.0), 1.0e-6));
/// assert!((tri.area() - 2.0).abs() < 1.0e-9);
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Triangle {
    pub v0: Vec3,
    pub v1: Vec3,
    pub v2: Vec3,
    pub normal: Vec3,
}

impl Triangle {
    /// Creates a triangle from three vertices and computes its normal automatically.
    pub fn new(v0: Vec3, v1: Vec3, v2: Vec3) -> Self {
        let mut tri = Self {
            v0,
            v1,
            v2,
            normal: Vec3::default(),
        };
        tri.normal = tri.compute_normal();
        tri
    }

    /// Creates a triangle with an explicit normal vector.
    ///
    /// ```
    /// use gslicer::{Triangle, Vec3};
    /// let n = Vec3::new(0.0, 0.0, -1.0);
    /// let tri = Triangle::with_normal(
    ///     Vec3::default(),
    ///     Vec3::new(1.0, 0.0, 0.0),
    ///     Vec3::new(0.0, 1.0, 0.0),
    ///     n,
    /// );
    /// assert!(tri.normal.approx_eq(n, 1.0e-6));
    /// ```
    pub fn with_normal(v0: Vec3, v1: Vec3, v2: Vec3, normal: Vec3) -> Self {
        Self { v0, v1, v2, normal }
    }

    /// Computes the normalized cross product `(v1 - v0) x (v2 - v0)`.
    ///
    /// ```
    /// use gslicer::{Triangle, Vec3};
    /// let tri = Triangle::with_normal(
    ///     Vec3::default(),
    ///     Vec3::new(0.0, 1.0, 0.0),
    ///     Vec3::new(0.0, 0.0, 1.0),
    ///     Vec3::default(),
    /// );
    /// assert!(tri.compute_normal().approx_eq(Vec3::new(1.0, 0.0, 0.0), 1.0e-6));
    /// ```
    pub fn compute_normal(&self) -> Vec3 {
        let e1 = self.v1.sub(self.v0);
        let e2 = self.v2.sub(self.v0);
        e1.cross(e2).normalized()
    }

    /// Returns the area of the triangle.
    ///
    /// ```
    /// use gslicer::{Triangle, Vec3};
    /// let tri = Triangle::new(
    ///     Vec3::default(),
    ///     Vec3::new(3.0, 0.0, 0.0),
    ///     Vec3::new(0.0, 4.0, 0.0),
    /// );
    /// assert!((tri.area() - 6.0).abs() < 1.0e-9);
    /// ```
    pub fn area(&self) -> f64 {
        let e1 = self.v1.sub(self.v0);
        let e2 = self.v2.sub(self.v0);
        0.5 * e1.cross(e2).length()
    }
}

/// Triangle mesh representing a 3D model.
///
/// ```
/// use gslicer::{Mesh, Triangle, Vec3};
/// let mut mesh = Mesh::new("cube");
/// assert_eq!(mesh.name, "cube");
/// assert_eq!(mesh.triangle_count(), 0);
/// mesh.add_triangle(Triangle::new(
///     Vec3::default(),
///     Vec3::new(1.0, 0.0, 0.0),
///     Vec3::new(0.0, 1.0, 0.0),
/// ));
/// assert_eq!(mesh.triangle_count(), 1);
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct Mesh {
    pub name: String,
    pub triangles: Vec<Triangle>,
    /// Optional per-triangle extruder index (`0..=7`). When empty, `settings.model_tool` applies to all triangles.
    pub triangle_tools: Vec<u8>,
}

impl Default for Mesh {
    fn default() -> Self {
        Self::new("model")
    }
}

impl Mesh {
    /// Creates an empty mesh with the given name.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            triangles: Vec::new(),
            triangle_tools: Vec::new(),
        }
    }

    /// Appends a triangle to the mesh.
    pub fn add_triangle(&mut self, tri: Triangle) {
        if !self.triangle_tools.is_empty() {
            self.triangle_tools.push(0);
        }
        self.triangles.push(tri);
    }

    /// Appends a triangle assigned to a specific extruder tool index (`0..=7`).
    ///
    /// ```
    /// use gslicer::{Mesh, Triangle, Vec3};
    /// let mut mesh = Mesh::new("dual");
    /// let t = Triangle::new(Vec3::default(), Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0));
    /// mesh.add_triangle_with_tool(t, 0);
    /// mesh.add_triangle_with_tool(t, 1);
    /// assert_eq!(mesh.distinct_tools(), vec![0, 1]);
    /// ```
    pub fn add_triangle_with_tool(&mut self, tri: Triangle, tool: u8) {
        if tool != 0 || !self.triangle_tools.is_empty() {
            if self.triangle_tools.len() < self.triangles.len() {
                self.triangle_tools.resize(self.triangles.len(), 0);
            }
            self.triangle_tools.push(tool);
        }
        self.triangles.push(tri);
    }

    /// Returns sorted distinct tool indices when per-triangle tools are present.
    pub fn distinct_tools(&self) -> Vec<u8> {
        if self.triangle_tools.len() != self.triangles.len() || self.triangle_tools.is_empty() {
            return Vec::new();
        }
        let mut tools = self.triangle_tools.clone();
        tools.sort_unstable();
        tools.dedup();
        tools
    }

    /// Returns the number of triangles in the mesh.
    pub fn triangle_count(&self) -> usize {
        self.triangles.len()
    }

    /// Computes the axis-aligned bounding box of all triangle vertices.
    ///
    /// ```
    /// use gslicer::{Mesh, Triangle, Vec3};
    /// let mut mesh = Mesh::default();
    /// assert!(!mesh.bounds().valid);
    /// mesh.add_triangle(Triangle::new(
    ///     Vec3::new(1.0, 2.0, 3.0),
    ///     Vec3::new(4.0, 2.0, 3.0),
    ///     Vec3::new(1.0, 6.0, 8.0),
    /// ));
    /// let b = mesh.bounds();
    /// assert!(b.valid);
    /// assert!(b.min.approx_eq(Vec3::new(1.0, 2.0, 3.0), 1.0e-6));
    /// assert!(b.max.approx_eq(Vec3::new(4.0, 6.0, 8.0), 1.0e-6));
    /// ```
    pub fn bounds(&self) -> Bounds3 {
        let mut b = Bounds3::empty();
        for tri in &self.triangles {
            b = b.expanded_with(tri.v0);
            b = b.expanded_with(tri.v1);
            b = b.expanded_with(tri.v2);
        }
        b
    }

    /// Translates all vertices in the mesh by `delta`.
    ///
    /// ```
    /// use gslicer::{Mesh, Triangle, Vec3};
    /// let mut mesh = Mesh::default();
    /// mesh.add_triangle(Triangle::new(
    ///     Vec3::default(),
    ///     Vec3::new(1.0, 0.0, 0.0),
    ///     Vec3::new(0.0, 1.0, 0.0),
    /// ));
    /// mesh.translate(Vec3::new(10.0, 20.0, 5.0));
    /// let b = mesh.bounds();
    /// assert!(b.min.approx_eq(Vec3::new(10.0, 20.0, 5.0), 1.0e-6));
    /// assert!(b.max.approx_eq(Vec3::new(11.0, 21.0, 5.0), 1.0e-6));
    /// ```
    pub fn translate(&mut self, delta: Vec3) {
        for tri in &mut self.triangles {
            tri.v0 = tri.v0.add(delta);
            tri.v1 = tri.v1.add(delta);
            tri.v2 = tri.v2.add(delta);
        }
    }

    /// Lowers or raises the mesh so its lowest vertex (`min.z`) rests at `Z = 0.0`.
    ///
    /// ```
    /// use gslicer::{Mesh, Triangle, Vec3};
    /// let mut mesh = Mesh::default();
    /// mesh.add_triangle(Triangle::new(
    ///     Vec3::new(0.0, 0.0, 5.0),
    ///     Vec3::new(2.0, 0.0, 5.0),
    ///     Vec3::new(0.0, 2.0, 9.0),
    /// ));
    /// mesh.drop_to_bed();
    /// assert!(mesh.bounds().min.z.abs() < 1.0e-6);
    /// assert!((mesh.bounds().max.z - 4.0).abs() < 1.0e-6);
    /// ```
    pub fn drop_to_bed(&mut self) {
        let b = self.bounds();
        if b.valid && b.min.z.abs() > 1.0e-9 {
            self.translate(Vec3::new(0.0, 0.0, -b.min.z));
        }
    }

    /// Rotates the mesh around its bounding-box center by `(rot_x_deg, rot_y_deg, rot_z_deg)` and floors `min.z` at `0.0`.
    ///
    /// Recomputes triangle normals so overhang detection stays accurate after tilting.
    ///
    /// ```
    /// use gslicer::{SliceSettings, StlParser};
    /// let mut cube = StlParser::build_unit_cube(20.0);
    /// cube.rotate_euler_deg(45.0, 45.0, 0.0);
    /// let b = cube.bounds();
    /// assert!(b.min.z.abs() < 1.0e-6);
    /// assert!(b.size().z > 25.0);
    /// ```
    pub fn rotate_euler_deg(&mut self, rot_x_deg: f64, rot_y_deg: f64, rot_z_deg: f64) {
        if self.triangles.is_empty() {
            return;
        }
        let b = self.bounds();
        if !b.valid {
            return;
        }
        let c = b.center();
        for tri in &mut self.triangles {
            tri.v0 = tri.v0.sub(c).rotate_euler_xyz(rot_x_deg, rot_y_deg, rot_z_deg).add(c);
            tri.v1 = tri.v1.sub(c).rotate_euler_xyz(rot_x_deg, rot_y_deg, rot_z_deg).add(c);
            tri.v2 = tri.v2.sub(c).rotate_euler_xyz(rot_x_deg, rot_y_deg, rot_z_deg).add(c);
            tri.normal = tri.compute_normal();
        }
        self.drop_to_bed();
    }

    /// Places the mesh at `(offset_x, offset_y)` relative to the bed center and rests `min.z` at `0.0`.
    ///
    /// ```
    /// use gslicer::StlParser;
    /// let mut cube = StlParser::build_unit_cube(10.0);
    /// cube.place_on_bed(150.0, 150.0, true, 15.0, -10.0);
    /// let b = cube.bounds();
    /// assert!((b.center().x - 15.0).abs() < 1.0e-6);
    /// assert!((b.center().y - (-10.0)).abs() < 1.0e-6);
    /// assert!(b.min.z.abs() < 1.0e-6);
    /// ```
    pub fn place_on_bed(
        &mut self,
        bed_width: f64,
        bed_depth: f64,
        center_origin: bool,
        offset_x: f64,
        offset_y: f64,
    ) {
        if self.triangles.is_empty() {
            return;
        }
        let b = self.bounds();
        if !b.valid {
            return;
        }
        let c = b.center();
        let target_x = (if center_origin { 0.0 } else { bed_width * 0.5 }) + offset_x;
        let target_y = (if center_origin { 0.0 } else { bed_depth * 0.5 }) + offset_y;
        self.translate(Vec3::new(target_x - c.x, target_y - c.y, -b.min.z));
    }

    /// Centers the mesh horizontally on a corner-origin print bed and rests Z min at 0.
    ///
    /// ```
    /// use gslicer::{Mesh, Triangle, Vec3};
    /// let mut mesh = Mesh::default();
    /// mesh.add_triangle(Triangle::new(
    ///     Vec3::new(0.0, 0.0, 5.0),
    ///     Vec3::new(10.0, 0.0, 5.0),
    ///     Vec3::new(0.0, 20.0, 15.0),
    /// ));
    /// mesh.center_on_bed(150.0, 150.0);
    /// let b = mesh.bounds();
    /// assert!((b.center().x - 75.0).abs() < 1.0e-6);
    /// assert!((b.center().y - 75.0).abs() < 1.0e-6);
    /// assert!(b.min.z.abs() < 1.0e-6);
    /// ```
    pub fn center_on_bed(&mut self, bed_width: f64, bed_depth: f64) {
        self.center_on_bed_with_origin(bed_width, bed_depth, false);
    }

    /// Centers the mesh on a corner-origin or center-origin print bed and rests Z min at 0.
    ///
    /// ```
    /// use gslicer::{Mesh, Triangle, Vec3};
    /// let mut mesh = Mesh::default();
    /// mesh.add_triangle(Triangle::new(
    ///     Vec3::new(0.0, 0.0, 5.0),
    ///     Vec3::new(10.0, 0.0, 5.0),
    ///     Vec3::new(0.0, 20.0, 15.0),
    /// ));
    /// mesh.center_on_bed_with_origin(150.0, 150.0, true);
    /// let b = mesh.bounds();
    /// assert!(b.center().x.abs() < 1.0e-6);
    /// assert!(b.center().y.abs() < 1.0e-6);
    /// assert!(b.min.z.abs() < 1.0e-6);
    /// ```
    pub fn center_on_bed_with_origin(
        &mut self,
        bed_width: f64,
        bed_depth: f64,
        center_origin: bool,
    ) {
        self.place_on_bed(bed_width, bed_depth, center_origin, 0.0, 0.0);
    }

    /// Exports interleaved vertex positions and normals `(px, py, pz, nx, ny, nz)` as 18 floats per triangle.
    ///
    /// ```
    /// use gslicer::{Mesh, Triangle, Vec3};
    /// let mut mesh = Mesh::default();
    /// assert!(mesh.to_vertex_normal_buffer().is_empty());
    /// mesh.add_triangle(Triangle::with_normal(
    ///     Vec3::default(),
    ///     Vec3::new(1.0, 0.0, 0.0),
    ///     Vec3::new(0.0, 1.0, 0.0),
    ///     Vec3::default(),
    /// ));
    /// let buf = mesh.to_vertex_normal_buffer();
    /// assert_eq!(buf.len(), 18);
    /// assert!((buf[5] - 1.0).abs() < 1.0e-6);
    /// assert!((buf[6] - 1.0).abs() < 1.0e-6);
    /// assert!((buf[17] - 1.0).abs() < 1.0e-6);
    /// ```
    pub fn to_vertex_normal_buffer(&self) -> Vec<f32> {
        let mut buf = Vec::with_capacity(self.triangles.len() * 18);
        for tri in &self.triangles {
            let n = if tri.normal.length() <= 1.0e-12 {
                tri.compute_normal()
            } else {
                tri.normal
            };
            push_vertex_normal(&mut buf, tri.v0, n);
            push_vertex_normal(&mut buf, tri.v1, n);
            push_vertex_normal(&mut buf, tri.v2, n);
        }
        buf
    }

    /// Exports interleaved vertex positions, normals, and tool colors
    /// `(px, py, pz, nx, ny, nz, r, g, b)` as 27 floats per triangle.
    ///
    /// ```
    /// use gslicer::{Mesh, Triangle, Vec3, tool_rgb};
    /// let mut mesh = Mesh::default();
    /// mesh.add_triangle_with_tool(
    ///     Triangle::new(Vec3::default(), Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0)),
    ///     1,
    /// );
    /// let buf = mesh.to_vertex_normal_color_buffer(0);
    /// assert_eq!(buf.len(), 27);
    /// let (r, g, b) = tool_rgb(1);
    /// assert!((buf[6] - r).abs() < 1.0e-6 && (buf[7] - g).abs() < 1.0e-6 && (buf[8] - b).abs() < 1.0e-6);
    /// ```
    pub fn to_vertex_normal_color_buffer(&self, default_tool: u8) -> Vec<f32> {
        let mut buf = Vec::with_capacity(self.triangles.len() * 27);
        let has_tools = self.triangle_tools.len() == self.triangles.len();
        for (idx, tri) in self.triangles.iter().enumerate() {
            let n = if tri.normal.length() <= 1.0e-12 {
                tri.compute_normal()
            } else {
                tri.normal
            };
            let tool = if has_tools {
                self.triangle_tools[idx]
            } else {
                default_tool
            };
            let rgb = tool_rgb(tool);
            push_vertex_normal_color(&mut buf, tri.v0, n, rgb);
            push_vertex_normal_color(&mut buf, tri.v1, n, rgb);
            push_vertex_normal_color(&mut buf, tri.v2, n, rgb);
        }
        buf
    }
}

/// Canonical 8-tool RGB palette (`T0`..=`T7`) shared by 3D mesh preview, toolpaths, and legend.
///
/// ```
/// use gslicer::tool_rgb;
/// assert_ne!(tool_rgb(0), tool_rgb(1));
/// ```
pub fn tool_rgb(tool: u8) -> (f32, f32, f32) {
    match tool {
        0 => (1.00, 0.55, 0.10), // #ff8c1a T0 Orange
        1 => (0.20, 0.71, 1.00), // #33b5ff T1 Sky Blue
        2 => (0.29, 0.87, 0.50), // #4ade80 T2 Green
        3 => (0.96, 0.45, 0.71), // #f472b6 T3 Pink
        4 => (0.98, 0.80, 0.08), // #facc15 T4 Yellow
        5 => (0.75, 0.52, 0.99), // #c084fc T5 Purple
        6 => (0.18, 0.83, 0.75), // #2dd4bf T6 Teal
        _ => (0.97, 0.44, 0.44), // #f87171 T7 Coral Red
    }
}

fn push_vertex_normal(buf: &mut Vec<f32>, v: Vec3, n: Vec3) {
    buf.push(v.x as f32);
    buf.push(v.y as f32);
    buf.push(v.z as f32);
    buf.push(n.x as f32);
    buf.push(n.y as f32);
    buf.push(n.z as f32);
}

fn push_vertex_normal_color(buf: &mut Vec<f32>, v: Vec3, n: Vec3, rgb: (f32, f32, f32)) {
    push_vertex_normal(buf, v, n);
    buf.push(rgb.0);
    buf.push(rgb.1);
    buf.push(rgb.2);
}

/// Orbit/pan/zoom camera state for a Z-up 3D viewport.
///
/// ```
/// use gslicer::{CameraState, Vec3};
/// let cam = CameraState::new(200.0, 100.0);
/// assert!(cam.target.approx_eq(Vec3::new(100.0, 50.0, 0.0), 1.0e-6));
/// assert!((cam.distance - 360.0).abs() < 1.0e-6);
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct CameraState {
    pub target: Vec3,
    pub yaw: f64,
    pub pitch: f64,
    pub distance: f64,
    pub fov_deg: f64,
    pub near_plane: f64,
    pub far_plane: f64,
}

impl Default for CameraState {
    fn default() -> Self {
        Self::new(150.0, 150.0)
    }
}

impl CameraState {
    /// Creates a camera centered on the given bed dimensions.
    pub fn new(bed_width: f64, bed_depth: f64) -> Self {
        let mut cam = Self {
            target: Vec3::default(),
            yaw: -PI / 4.0,
            pitch: 0.61,
            distance: 270.0,
            fov_deg: 45.0,
            near_plane: 0.5,
            far_plane: 2000.0,
        };
        cam.reset(bed_width, bed_depth);
        cam
    }

    /// Resets camera target, angles, and distance for corner-origin bed dimensions.
    pub fn reset(&mut self, bed_width: f64, bed_depth: f64) {
        self.reset_with_origin(bed_width, bed_depth, false);
    }

    /// Resets camera target, angles, and distance for corner-origin or center-origin beds.
    ///
    /// ```
    /// use gslicer::{CameraState, Vec3};
    /// let mut cam = CameraState::default();
    /// cam.reset_with_origin(150.0, 150.0, true);
    /// assert!(cam.target.approx_eq(Vec3::default(), 1.0e-6));
    /// cam.reset_with_origin(150.0, 150.0, false);
    /// assert!(cam.target.approx_eq(Vec3::new(75.0, 75.0, 0.0), 1.0e-6));
    /// ```
    pub fn reset_with_origin(&mut self, bed_width: f64, bed_depth: f64, center_origin: bool) {
        self.target = if center_origin {
            Vec3::default()
        } else {
            Vec3::new(bed_width * 0.5, bed_depth * 0.5, 0.0)
        };
        self.yaw = -PI / 4.0;
        self.pitch = 0.61;
        self.distance = bed_width.max(bed_depth) * 1.8;
    }

    /// Orbits the camera by pixel deltas, clamping pitch to `[-1.50, 1.50]` radians.
    ///
    /// ```
    /// use gslicer::CameraState;
    /// let mut cam = CameraState::default();
    /// let y0 = cam.yaw;
    /// cam.orbit(10.0, 10000.0);
    /// assert_ne!(cam.yaw, y0);
    /// assert!((cam.pitch - 1.50).abs() < 1.0e-9);
    /// cam.orbit(0.0, -20000.0);
    /// assert!((cam.pitch - (-1.50)).abs() < 1.0e-9);
    /// ```
    pub fn orbit(&mut self, delta_x: f64, delta_y: f64) {
        let sensitivity = 0.008;
        self.yaw -= delta_x * sensitivity;
        self.pitch = (self.pitch + delta_y * sensitivity).clamp(-1.50, 1.50);
    }

    /// Pans the camera target along camera right and up vectors scaled by distance.
    ///
    /// ```
    /// use gslicer::CameraState;
    /// let mut cam = CameraState::new(150.0, 150.0);
    /// let t0 = cam.target;
    /// cam.pan(20.0, -10.0);
    /// assert!(!cam.target.approx_eq(t0, 1.0e-6));
    /// ```
    pub fn pan(&mut self, delta_x: f64, delta_y: f64) {
        let eye = self.eye_position();
        let forward = self.target.sub(eye).normalized();
        let mut right = forward.cross(Vec3::new(0.0, 0.0, 1.0)).normalized();
        if right.length() <= 1.0e-12 {
            right = Vec3::new(1.0, 0.0, 0.0);
        }
        let up = right.cross(forward).normalized();
        let pan_scale = self.distance * 0.0015;
        let shift = right
            .scale(-delta_x * pan_scale)
            .add(up.scale(delta_y * pan_scale));
        self.target = self.target.add(shift);
    }

    /// Applies multiplicative zoom from scroll delta, clamped to `[10.0, 1500.0]`.
    ///
    /// ```
    /// use gslicer::CameraState;
    /// let mut cam = CameraState::new(150.0, 150.0);
    /// let d0 = cam.distance;
    /// cam.zoom(-1.0);
    /// assert!(cam.distance < d0);
    /// cam.zoom(-1000.0);
    /// assert!((cam.distance - 10.0).abs() < 1.0e-9);
    /// cam.zoom(1000.0);
    /// assert!((cam.distance - 1500.0).abs() < 1.0e-9);
    /// ```
    pub fn zoom(&mut self, scroll_dy: f64) {
        let factor = 1.1_f64.powf(scroll_dy);
        self.distance = (self.distance * factor).clamp(10.0, 1500.0);
    }

    /// Returns the camera eye position in Z-up spherical coordinates around `target`.
    ///
    /// ```
    /// use gslicer::{CameraState, Vec3};
    /// let mut cam = CameraState::new(0.0, 0.0);
    /// cam.yaw = 0.0;
    /// cam.pitch = 0.0;
    /// cam.distance = 100.0;
    /// assert!(cam.eye_position().approx_eq(Vec3::new(100.0, 0.0, 0.0), 1.0e-6));
    /// ```
    pub fn eye_position(&self) -> Vec3 {
        let cos_p = self.pitch.cos();
        let offset = Vec3::new(
            self.distance * cos_p * self.yaw.cos(),
            self.distance * cos_p * self.yaw.sin(),
            self.distance * self.pitch.sin(),
        );
        self.target.add(offset)
    }

    /// Returns the 16-float column-major OpenGL look-at view matrix (Z-up).
    ///
    /// ```
    /// use gslicer::CameraState;
    /// let mut cam = CameraState::new(0.0, 0.0);
    /// cam.yaw = 0.0;
    /// cam.pitch = 0.0;
    /// cam.distance = 10.0;
    /// let v = cam.view_matrix();
    /// assert!((v[14] - (-10.0)).abs() < 1.0e-5);
    /// assert!((v[15] - 1.0).abs() < 1.0e-6);
    /// ```
    pub fn view_matrix(&self) -> [f32; 16] {
        let eye = self.eye_position();
        let f = self.target.sub(eye).normalized();
        let mut s = f.cross(Vec3::new(0.0, 0.0, 1.0)).normalized();
        if s.length() <= 1.0e-12 {
            s = Vec3::new(1.0, 0.0, 0.0);
        }
        let u = s.cross(f).normalized();
        [
            s.x as f32,
            u.x as f32,
            (-f.x) as f32,
            0.0,
            s.y as f32,
            u.y as f32,
            (-f.y) as f32,
            0.0,
            s.z as f32,
            u.z as f32,
            (-f.z) as f32,
            0.0,
            (-s.dot(eye)) as f32,
            (-u.dot(eye)) as f32,
            f.dot(eye) as f32,
            1.0,
        ]
    }
}
