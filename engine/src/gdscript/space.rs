//! Transforms of Node2D and Node3D, in the single precision Godot uses.
//! The steps follow `transform_2d.cpp`, `basis.cpp`, `node_2d.cpp` and
//! `node_3d.cpp`, so that rounding is the same.
use super::{
    faults,
    libm::Libm,
    scalars::single::{acos, asin, is_equal_approx as near, is_zero_approx as none, sign},
    value::Value,
    vectors::{self, cross, dot, length, normalized, real, value},
};
use anyhow::Result;
use gdanalyzer::types::VariantType as T;
use std::f32::consts::PI;

pub type V2 = [f32; 2];
pub type V3 = [f32; 3];
const EPSILON: f32 = 0.00001;

fn floats<const N: usize>(value: &Value, t: T) -> Result<[f32; N]> {
    vectors::parts(&value.clone().cast(t)?)
}
pub fn vector2(v: V2) -> Value {
    value(T::Vector2, v)
}
pub fn to_vector2(v: &Value) -> Result<V2> {
    floats(v, T::Vector2)
}
pub fn to_vector3(v: &Value) -> Result<V3> {
    floats(v, T::Vector3)
}
pub fn vector3(v: V3) -> Value {
    value(T::Vector3, v)
}
fn to_degrees(v: f32) -> f32 {
    v * (180. / PI)
}
fn to_radians(v: f32) -> f32 {
    v * (PI / 180.)
}
// ---- 2D ----

/// Two columns and an origin.
#[derive(Clone, Copy, PartialEq)]
pub struct Transform2(pub [V2; 3]);

impl Transform2 {
    pub const IDENTITY: Self = Self([[1., 0.], [0., 1.], [0., 0.]]);

    pub fn from_value(v: &Value) -> Result<Self> {
        let [a, b, c, d, x, y] = floats(v, T::Transform2D)?;
        Ok(Self([[a, b], [c, d], [x, y]]))
    }
    pub fn to_value(self) -> Value {
        value(T::Transform2D, self.0.into_iter().flatten())
    }
    pub fn determinant(&self) -> f32 {
        self.0[0][0] * self.0[1][1] - self.0[0][1] * self.0[1][0]
    }
    pub fn new(scale: V2, origin: V2) -> Self {
        Self([[scale[0], 0.], [0., scale[1]], origin])
    }
    pub fn basis(&self, v: V2) -> V2 {
        let m = &self.0;
        [
            m[0][0] * v[0] + m[1][0] * v[1],
            m[0][1] * v[0] + m[1][1] * v[1],
        ]
    }
    pub fn apply(&self, v: V2) -> V2 {
        let [x, y] = self.basis(v);
        [x + self.0[2][0], y + self.0[2][1]]
    }
    pub fn times(&self, other: &Self) -> Self {
        Self([
            self.basis(other.0[0]),
            self.basis(other.0[1]),
            self.apply(other.0[2]),
        ])
    }
    /// From the parts a Node2D has.
    pub fn from_parts(angle: f32, scale: V2, skew: f32, origin: V2) -> Self {
        let other = angle + skew;
        Self([
            [angle.cosine() * scale[0], angle.sine() * scale[0]],
            [-other.sine() * scale[1], other.cosine() * scale[1]],
            origin,
        ])
    }
    /// The opposite, for a transform without scale.
    pub fn apply_inverse(&self, v: V2) -> V2 {
        let v = vectors::sub(v, self.0[2]);
        [dot(self.0[0], v), dot(self.0[1], v)]
    }
    pub fn inverse(&self) -> Result<Self> {
        let determinant = self.determinant();
        if determinant == 0. {
            // Godot leaves it as it was.
            return faults::refused(*self, "Condition \"det == 0\" is true.", "");
        }
        let i = 1. / determinant;
        let [[a, b], [c, d], [x, y]] = self.0;
        let mut inverse = Self([[d * i, b * -i], [c * -i, a * i], [0.; 2]]);
        inverse.0[2] = inverse.basis([-x, -y]);
        Ok(inverse)
    }
    pub fn rotation(&self) -> f32 {
        self.0[0][1].arctangent2(self.0[0][0])
    }
    pub fn scale(&self) -> V2 {
        [
            length(self.0[0]),
            sign(self.determinant()) * length(self.0[1]),
        ]
    }
    pub fn skew(&self) -> f32 {
        let (x, y) = (normalized(self.0[0]), normalized(self.0[1]));
        let s = sign(self.determinant());
        let dot = dot(x, y.map(|c| s * c));
        acos(dot) - PI * 0.5
    }
    fn set_scale(&mut self, scale: V2) {
        for (column, by) in self.0.iter_mut().zip(scale) {
            *column = normalized(*column).map(|v| v * by);
        }
    }
    pub fn set_rotation(&mut self, angle: f32) {
        let scale = self.scale();
        let (sin, cos) = (angle.sine(), angle.cosine());
        self.0[0] = [cos, sin];
        self.0[1] = [-sin, cos];
        self.set_scale(scale);
    }
    /// The translation, when the transform is only that.
    pub fn translation(&self) -> Option<V2> {
        (self.0[..2] == Self::IDENTITY.0[..2]).then_some(self.0[2])
    }
}

/// What a Node2D stores. `stale` says the parts have to be read again from
/// the transform.
pub struct Space2 {
    rotation: f32,
    scale: V2,
    skew: f32,
    position: V2,
    pub transform: Transform2,
    stale: bool,
}

impl Default for Space2 {
    fn default() -> Self {
        Self {
            rotation: 0.,
            scale: [1.; 2],
            skew: 0.,
            position: [0.; 2],
            transform: Transform2::IDENTITY,
            stale: false,
        }
    }
}

impl Space2 {
    fn refresh(&mut self) {
        if self.stale {
            self.rotation = self.transform.rotation();
            self.skew = self.transform.skew();
            self.position = self.transform.0[2];
            self.scale = self.transform.scale();
            self.stale = false;
        }
    }

    /// A property. The global ones are read from `global`.
    pub fn get(&mut self, name: &str, global: Option<Transform2>) -> Option<Value> {
        if global.is_none() && name != "transform" {
            self.refresh();
        }
        Some(match name {
            "position" => vector2(self.position),
            "rotation" => real(self.rotation),
            "rotation_degrees" => real(to_degrees(self.rotation)),
            "scale" => vector2(self.scale),
            "skew" => real(self.skew),
            "transform" => self.transform.to_value(),
            "global_transform" => global?.to_value(),
            "global_position" => vector2(global?.0[2]),
            "global_rotation" => real(global?.rotation()),
            "global_rotation_degrees" => real(to_degrees(global?.rotation())),
            "global_scale" => vector2(global?.scale()),
            "global_skew" => real(global?.skew()),
            _ => return None,
        })
    }

    pub fn set(&mut self, name: &str, v: &Value, parent: Option<Transform2>) -> Result<bool> {
        match name {
            "transform" => {
                self.transform = Transform2::from_value(v)?;
                self.stale = true;
                return Ok(true);
            }
            "global_transform" => {
                let wanted = Transform2::from_value(v)?;
                self.transform = match parent {
                    Some(parent) => parent.inverse()?.times(&wanted),
                    None => wanted,
                };
                self.stale = true;
                return Ok(true);
            }
            _ => {}
        }
        // What the global transform becomes, seen from the parent.
        let through = |change: &dyn Fn(&mut Transform2)| -> Result<Option<Transform2>> {
            parent
                .map(|parent| {
                    let mut wanted = parent.times(&self.transform);
                    change(&mut wanted);
                    Ok(parent.inverse()?.times(&wanted))
                })
                .transpose()
        };
        let number = || Ok::<_, anyhow::Error>(v.to_float()? as f32);
        let mut position = None;
        let mut rotation = None;
        let mut scale = None;
        let mut skew = None;
        match name {
            "position" => position = Some(floats(v, T::Vector2)?),
            "global_position" => {
                let wanted = floats(v, T::Vector2)?;
                position = Some(match parent {
                    Some(parent) => parent.inverse()?.apply(wanted),
                    None => wanted,
                });
            }
            "rotation" => rotation = Some(number()?),
            "rotation_degrees" => rotation = Some(to_radians(number()?)),
            "global_rotation" | "global_rotation_degrees" => {
                let angle = if name == "global_rotation" {
                    number()?
                } else {
                    to_radians(number()?)
                };
                let local = through(&|t| t.set_rotation(angle))?;
                rotation = Some(local.map_or(angle, |t| t.rotation()));
            }
            "scale" => scale = Some(floats(v, T::Vector2)?),
            "global_scale" => {
                let wanted = floats(v, T::Vector2)?;
                let local = through(&|t| t.set_scale(wanted))?;
                scale = Some(local.map_or(wanted, |t| t.scale()));
            }
            "skew" => skew = Some(number()?),
            _ => return Ok(false),
        }
        self.refresh();
        self.position = position.unwrap_or(self.position);
        self.rotation = rotation.unwrap_or(self.rotation);
        self.skew = skew.unwrap_or(self.skew);
        if let Some(scale) = scale {
            self.scale = scale.map(|s| if s.abs() < EPSILON { EPSILON } else { s });
        }
        self.transform =
            Transform2::from_parts(self.rotation, self.scale, self.skew, self.position);
        Ok(true)
    }
}

// ---- 3D ----

/// The rows of a basis.
#[derive(Clone, Copy, PartialEq)]
pub struct Basis(pub [V3; 3]);

/// The order of the axes of Euler angles, as scripts number them.
pub const YXZ: i64 = 2;

impl Basis {
    pub const IDENTITY: Self = Self([[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]]);

    pub fn diagonal([x, y, z]: V3) -> Self {
        Self([[x, 0., 0.], [0., y, 0.], [0., 0., z]])
    }
    pub fn column(&self, c: usize) -> V3 {
        [self.0[0][c], self.0[1][c], self.0[2][c]]
    }
    pub fn from_columns(c: [V3; 3]) -> Self {
        Self(c).transposed()
    }
    pub fn transposed(&self) -> Self {
        Self([self.column(0), self.column(1), self.column(2)])
    }
    pub fn apply(&self, v: V3) -> V3 {
        self.0.map(|row| dot(row, v))
    }
    pub fn times(&self, other: &Self) -> Self {
        Self(
            self.0
                .map(|row| [0, 1, 2].map(|c| dot(other.column(c), row))),
        )
    }
    fn cofactor(&self, r1: usize, c1: usize, r2: usize, c2: usize) -> f32 {
        self.0[r1][c1] * self.0[r2][c2] - self.0[r1][c2] * self.0[r2][c1]
    }
    pub fn determinant(&self) -> f32 {
        let m = &self.0;
        m[0][0] * (m[1][1] * m[2][2] - m[2][1] * m[1][2])
            - m[1][0] * (m[0][1] * m[2][2] - m[2][1] * m[0][2])
            + m[2][0] * (m[0][1] * m[1][2] - m[1][1] * m[0][2])
    }
    pub fn inverse(&self) -> Result<Self> {
        let f = |a, b, c, d| self.cofactor(a, b, c, d);
        let first = [f(1, 1, 2, 2), f(1, 2, 2, 0), f(1, 0, 2, 1)];
        let determinant = dot(self.0[0], first);
        if determinant == 0. {
            // Godot leaves it as it was.
            return faults::refused(*self, "Condition \"det == 0\" is true.", "");
        }
        let s = 1. / determinant;
        Ok(Self([
            [first[0] * s, f(0, 2, 2, 1) * s, f(0, 1, 1, 2) * s],
            [first[1] * s, f(0, 0, 2, 2) * s, f(0, 2, 1, 0) * s],
            [first[2] * s, f(0, 1, 2, 0) * s, f(0, 0, 1, 1) * s],
        ]))
    }
    pub fn scale(&self) -> V3 {
        let s = sign(self.determinant());
        [0, 1, 2].map(|c| s * length(self.column(c)))
    }
    /// A rotation around three axes, in one of the six orders.
    pub fn from_euler(angles: V3, order: i64) -> Result<Self> {
        let (sin, cos) = (angles.map(f32::sine), angles.map(f32::cosine));
        let x = Self([[1., 0., 0.], [0., cos[0], -sin[0]], [0., sin[0], cos[0]]]);
        let y = Self([[cos[1], 0., sin[1]], [0., 1., 0.], [-sin[1], 0., cos[1]]]);
        let z = Self([[cos[2], -sin[2], 0.], [sin[2], cos[2], 0.], [0., 0., 1.]]);
        Ok(match order {
            0 => x.times(&y.times(&z)),
            1 => x.times(&z).times(&y),
            2 => y.times(&x).times(&z),
            3 => y.times(&z).times(&x),
            4 => z.times(&x).times(&y),
            5 => z.times(&y).times(&x),
            _ => {
                let why = "Invalid Euler order parameter.";
                return faults::refused(Self::IDENTITY, "Method/function failed.", why);
            }
        })
    }
    /// A rotation around an axis. Godot keeps the identity when it refuses one.
    pub fn from_axis(axis: V3, angle: f32) -> Result<Self> {
        if !vectors::is_normalized(axis) {
            let axis = vectors::show(axis, true);
            return faults::refused(
                Self::IDENTITY,
                "Condition \"!p_axis.is_normalized()\" is true.",
                &format!("The axis Vector3 {axis} must be normalized."),
            );
        }
        let squared = axis.map(|c| c * c);
        let (cosine, sine) = (angle.cosine(), angle.sine());
        let t = 1. - cosine;
        let mut b = Self::diagonal(squared.map(|s| s + cosine * (1. - s)));
        for (row, column, other) in [(0, 1, 2), (2, 0, 1), (1, 2, 0)] {
            let (both, turn) = (
                axis[row.min(column)] * axis[row.max(column)] * t,
                axis[other] * sine,
            );
            b.0[row][column] = both - turn;
            b.0[column][row] = both + turn;
        }
        Ok(b)
    }
    pub fn orthonormalized(&self) -> Self {
        let less = |v: V3, by: V3, d: f32| [0, 1, 2].map(|i| v[i] - by[i] * d);
        let x = normalized(self.column(0));
        let y = self.column(1);
        let y = normalized(less(y, x, dot(x, y)));
        let z = self.column(2);
        let (dx, dy) = (dot(x, z), dot(y, z));
        let z = normalized(less(less(z, x, dx), y, dy));
        Self::from_columns([x, y, z])
    }
    /// The rotation alone, without scale nor reflection.
    pub fn rotation(&self) -> Self {
        let b = self.orthonormalized();
        match b.determinant() < 0. {
            true => Self(b.0.map(|row| row.map(|c| -c))),
            false => b,
        }
    }
    fn euler(&self) -> Result<V3> {
        self.rotation().to_euler(YXZ)
    }
    /// The angles of a basis that is a rotation.
    pub fn to_euler(self, order: i64) -> Result<V3> {
        const HALF: f32 = PI / 2.;
        let m = &self.0;
        let limit = 1. - 0.000_000_25;
        // Which side of a half turn an angle is at, if it is at one.
        let side = |v: f32| match v < limit {
            true if v > -limit => 0,
            true => -1,
            false => 1,
        };
        let turn = |a: f32, b: f32| a.arctangent2(b);
        Ok(match order {
            0 => match side(m[0][2]) {
                0 if m[1][0] == 0.
                    && m[0][1] == 0.
                    && m[1][2] == 0.
                    && m[2][1] == 0.
                    && m[1][1] == 1. =>
                {
                    [0., turn(m[0][2], m[0][0]), 0.]
                }
                0 => [
                    turn(-m[1][2], m[2][2]),
                    asin(m[0][2]),
                    turn(-m[0][1], m[0][0]),
                ],
                s => [turn(m[2][1], m[1][1]), HALF * s as f32, 0.],
            },
            1 => match side(m[0][1]) {
                0 => [
                    turn(m[2][1], m[1][1]),
                    turn(m[0][2], m[0][0]),
                    asin(-m[0][1]),
                ],
                s => [-turn(m[1][2], m[2][2]), 0., -HALF * s as f32],
            },
            2 => match side(m[1][2]) {
                0 if m[1][0] == 0.
                    && m[0][1] == 0.
                    && m[0][2] == 0.
                    && m[2][0] == 0.
                    && m[0][0] == 1. =>
                {
                    [turn(-m[1][2], m[1][1]), 0., 0.]
                }
                0 => [
                    (-m[1][2]).arcsine(),
                    turn(m[0][2], m[2][2]),
                    turn(m[1][0], m[1][1]),
                ],
                -1 => [HALF, turn(m[0][1], m[0][0]), 0.],
                _ => [-HALF, -turn(m[0][1], m[0][0]), 0.],
            },
            3 => match side(m[1][0]) {
                0 => [
                    turn(-m[1][2], m[1][1]),
                    turn(-m[2][0], m[0][0]),
                    asin(m[1][0]),
                ],
                s => [turn(m[2][1], m[2][2]), 0., HALF * s as f32],
            },
            4 => match side(m[2][1]) {
                0 => [
                    asin(m[2][1]),
                    turn(-m[2][0], m[2][2]),
                    turn(-m[0][1], m[1][1]),
                ],
                s => [HALF * s as f32, turn(m[0][2], m[0][0]), 0.],
            },
            5 => match side(m[2][0]) {
                0 => [
                    turn(m[2][1], m[2][2]),
                    asin(-m[2][0]),
                    turn(m[1][0], m[0][0]),
                ],
                s => [0., -HALF * s as f32, -turn(m[0][1], m[1][1])],
            },
            _ => {
                let why = "Invalid parameter for get_euler(order)";
                let code = "Method/function failed. Returning: Vector3()";
                return faults::refused([0.; 3], code, why);
            }
        })
    }
    /// Multiplies each row, as a scale applied after the rotation does.
    pub fn scaled(&self, by: V3) -> Self {
        Self([0, 1, 2].map(|i| self.0[i].map(|c| c * by[i])))
    }
    pub fn scaled_local(&self, by: V3) -> Self {
        Self(self.0.map(|row| [0, 1, 2].map(|i| row[i] * by[i])))
    }
    fn skews(&self) -> [f32; 3] {
        let (x, y, z) = (self.column(0), self.column(1), self.column(2));
        [dot(x, y), dot(x, z), dot(y, z)]
    }
    fn squares(&self) -> [f32; 3] {
        [0, 1, 2].map(|i| dot(self.column(i), self.column(i)))
    }
    pub fn is_conformal(&self) -> bool {
        let [x, y, z] = self.squares();
        near(x, y) && near(x, z) && self.skews().iter().all(|s| none(*s))
    }
    pub fn is_orthonormal(&self) -> bool {
        self.squares().iter().all(|s| near(*s, 1.)) && self.skews().iter().all(|s| none(*s))
    }
    pub fn is_rotation(&self) -> bool {
        let determinant = self.determinant();
        self.is_conformal() && (determinant == 1. || (determinant - 1.).abs() < 0.001)
    }
    pub fn looking_at(target: V3, up: V3, model_front: bool) -> Result<Self> {
        let refuse = |v: &str, name: &str| {
            faults::refused(
                Self::IDENTITY,
                &format!("Condition \"{v}.is_zero_approx()\" is true. Returning: Basis()"),
                &format!("The {name} vector can't be zero."),
            )
        };
        if vectors::is_zero_approx(target) {
            return refuse("p_target", "target");
        }
        if vectors::is_zero_approx(up) {
            return refuse("p_up", "up");
        }
        let z = normalized(target);
        let z = if model_front { z } else { z.map(|c| -c) };
        let mut x = cross(up, z);
        if vectors::is_zero_approx(x) {
            faults::warn(
                "Target and up vectors are colinear. This is not advised as it may cause \
                 unwanted rotation around local Z axis.",
            );
            x = vectors::any_perpendicular(up)?;
        }
        let x = normalized(x);
        Ok(Self::from_columns([x, cross(z, x), z]))
    }
    pub fn to_value(self) -> Value {
        value(T::Basis, self.parts())
    }
    pub fn from_value(v: &Value) -> Result<Self> {
        let c: [f32; 9] = floats(v, T::Basis)?;
        Ok(Self::from_columns([
            [c[0], c[1], c[2]],
            [c[3], c[4], c[5]],
            [c[6], c[7], c[8]],
        ]))
    }
    fn parts(&self) -> impl Iterator<Item = f32> {
        self.transposed().0.into_iter().flatten()
    }
}

#[derive(Clone, Copy)]
pub struct Transform3 {
    pub basis: Basis,
    pub origin: V3,
}

impl Transform3 {
    pub const IDENTITY: Self = Self {
        basis: Basis::IDENTITY,
        origin: [0.; 3],
    };

    pub fn apply(&self, v: V3) -> V3 {
        let p = self.basis.apply(v);
        [0, 1, 2].map(|i| p[i] + self.origin[i])
    }
    /// The opposite, for a transform without scale.
    pub fn apply_inverse(&self, v: V3) -> V3 {
        self.basis.transposed().apply(vectors::sub(v, self.origin))
    }
    pub fn times(&self, other: &Self) -> Self {
        Self {
            origin: self.apply(other.origin),
            basis: self.basis.times(&other.basis),
        }
    }
    pub fn inverse(&self) -> Result<Self> {
        let basis = self.basis.inverse()?;
        Ok(Self {
            basis,
            origin: basis.apply(self.origin.map(|c| -c)),
        })
    }
    pub fn from_value(v: &Value) -> Result<Self> {
        let c: [f32; 12] = floats(v, T::Transform3D)?;
        Ok(Self {
            basis: Basis::from_columns([
                [c[0], c[1], c[2]],
                [c[3], c[4], c[5]],
                [c[6], c[7], c[8]],
            ]),
            origin: [c[9], c[10], c[11]],
        })
    }
    pub fn to_value(self) -> Value {
        value(T::Transform3D, self.basis.parts().chain(self.origin))
    }
}

/// What a Node3D stores: a local transform, and angles and a scale. Writing
/// one makes the other stale.
pub struct Space3 {
    local: Transform3,
    angles: V3,
    scale: V3,
    stale_basis: bool,
    stale_angles: bool,
}

impl Default for Space3 {
    fn default() -> Self {
        Self {
            local: Transform3 {
                basis: Basis::IDENTITY,
                origin: [0.; 3],
            },
            angles: [0.; 3],
            scale: [1.; 3],
            stale_basis: false,
            stale_angles: false,
        }
    }
}

impl Space3 {
    pub fn local(&mut self) -> Result<Transform3> {
        if self.stale_basis {
            let scale = Basis::diagonal(self.scale);
            self.local.basis = Basis::from_euler(self.angles, YXZ)?.times(&scale);
            self.stale_basis = false;
        }
        Ok(self.local)
    }

    pub fn get(&mut self, name: &str, global: Option<Transform3>) -> Result<Option<Value>> {
        if matches!(name, "rotation" | "rotation_degrees" | "scale") && self.stale_angles {
            self.scale = self.local.basis.scale();
            self.angles = self.local.basis.euler()?;
            self.stale_angles = false;
        }
        let world = match global {
            None if name.starts_with("global_") => return Ok(None),
            global => global.unwrap_or(Transform3::IDENTITY),
        };
        Ok(Some(match name {
            "position" => vector3(self.local.origin),
            "rotation" => vector3(self.angles),
            "rotation_degrees" => vector3(self.angles.map(to_degrees)),
            "scale" => vector3(self.scale),
            "basis" => self.local()?.basis.to_value(),
            "transform" => self.local()?.to_value(),
            "global_transform" => world.to_value(),
            "global_basis" => world.basis.to_value(),
            "global_position" => vector3(world.origin),
            "global_rotation" => vector3(world.basis.euler()?),
            "global_rotation_degrees" => vector3(world.basis.euler()?.map(to_degrees)),
            _ => return Ok(None),
        }))
    }

    /// Writes a property. `parent` is the global transform of a Node3D parent.
    pub fn set(&mut self, name: &str, v: &Value, parent: Option<Transform3>) -> Result<bool> {
        let whole = match name {
            "position" => {
                self.local.origin = floats(v, T::Vector3)?;
                return Ok(true);
            }
            "rotation" | "rotation_degrees" => {
                if self.stale_angles {
                    self.scale = self.local.basis.scale();
                    self.stale_angles = false;
                }
                self.angles = floats(v, T::Vector3)?;
                if name == "rotation_degrees" {
                    self.angles = self.angles.map(to_radians);
                }
                self.stale_basis = true;
                return Ok(true);
            }
            "scale" => {
                if self.stale_angles {
                    self.angles = self.local.basis.euler()?;
                    self.stale_angles = false;
                }
                self.scale = floats(v, T::Vector3)?;
                self.stale_basis = true;
                return Ok(true);
            }
            "basis" => Transform3 {
                basis: Basis::from_value(v)?,
                origin: self.local.origin,
            },
            "transform" => Transform3::from_value(v)?,
            _ if name.starts_with("global_") => {
                let local = self.local()?;
                let mut wanted = parent.map_or(local, |p| p.times(&local));
                match name {
                    "global_transform" => wanted = Transform3::from_value(v)?,
                    "global_position" => wanted.origin = floats(v, T::Vector3)?,
                    "global_basis" => wanted.basis = Basis::from_value(v)?,
                    "global_rotation" | "global_rotation_degrees" => {
                        let mut angles: V3 = floats(v, T::Vector3)?;
                        if name == "global_rotation_degrees" {
                            angles = angles.map(to_radians);
                        }
                        let scale = Basis::diagonal(wanted.basis.scale());
                        wanted.basis = Basis::from_euler(angles, YXZ)?.times(&scale);
                    }
                    _ => return Ok(false),
                }
                match parent {
                    Some(parent) => parent.inverse()?.times(&wanted),
                    None => wanted,
                }
            }
            _ => return Ok(false),
        };
        self.local = whole;
        self.stale_basis = false;
        self.stale_angles = true;
        Ok(true)
    }
}
