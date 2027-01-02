//! Transforms of Node2D and Node3D, in the single precision Godot uses.
//! The steps follow `transform_2d.cpp`, `basis.cpp`, `node_2d.cpp` and
//! `node_3d.cpp`, so that rounding is the same.
use super::{
    faults,
    value::{Value, math},
};
use anyhow::{Result, bail, ensure};
use gdanalyzer::types::VariantType as T;
use std::f32::consts::PI;

pub type V2 = [f32; 2];
type V3 = [f32; 3];
const EPSILON: f32 = 0.00001;

fn floats<const N: usize>(value: &Value, t: T) -> Result<[f32; N]> {
    let Value::Math(_, parts) = value.clone().cast(t)? else {
        bail!("expected a {}", t.name())
    };
    let mut found = [0.; N];
    ensure!(parts.len() == N, "expected a {}", t.name());
    for (to, from) in found.iter_mut().zip(parts.iter()) {
        *to = *from as f32;
    }
    Ok(found)
}
fn value(t: T, parts: impl IntoIterator<Item = f32>) -> Value {
    math(t, parts.into_iter().map(f64::from))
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
fn real(v: f32) -> Value {
    Value::Float(f64::from(v))
}
fn to_degrees(v: f32) -> f32 {
    v * (180. / PI)
}
fn to_radians(v: f32) -> f32 {
    v * (PI / 180.)
}
/// `SIGN`, which is zero for zero.
fn sign(v: f32) -> f32 {
    if v == 0. { 0. } else { v.signum() }
}

// ---- 2D ----

/// Two columns and an origin.
#[derive(Clone, Copy, PartialEq)]
pub struct Transform2([V2; 3]);

fn length(v: V2) -> f32 {
    (v[0] * v[0] + v[1] * v[1]).sqrt()
}
fn normalized(v: V2) -> V2 {
    let squared = v[0] * v[0] + v[1] * v[1];
    if squared == 0. {
        return v;
    }
    let length = squared.sqrt();
    [v[0] / length, v[1] / length]
}

impl Transform2 {
    pub const IDENTITY: Self = Self([[1., 0.], [0., 1.], [0., 0.]]);

    pub fn from_value(v: &Value) -> Result<Self> {
        let [a, b, c, d, x, y] = floats(v, T::Transform2D)?;
        Ok(Self([[a, b], [c, d], [x, y]]))
    }
    pub fn to_value(self) -> Value {
        value(T::Transform2D, self.0.into_iter().flatten())
    }
    fn determinant(&self) -> f32 {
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
    fn rotation(&self) -> f32 {
        self.0[0][1].atan2(self.0[0][0])
    }
    fn scale(&self) -> V2 {
        [
            length(self.0[0]),
            sign(self.determinant()) * length(self.0[1]),
        ]
    }
    fn skew(&self) -> f32 {
        let (x, y) = (normalized(self.0[0]), normalized(self.0[1]));
        let s = sign(self.determinant());
        let dot = x[0] * (s * y[0]) + x[1] * (s * y[1]);
        dot.clamp(-1., 1.).acos() - PI * 0.5
    }
    fn set_scale(&mut self, scale: V2) {
        for (column, by) in self.0.iter_mut().zip(scale) {
            *column = normalized(*column).map(|v| v * by);
        }
    }
    fn set_rotation(&mut self, angle: f32) {
        let scale = self.scale();
        let (sin, cos) = angle.sin_cos();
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
        let (r, s, k) = (self.rotation, self.scale, self.skew);
        self.transform = Transform2([
            [r.cos() * s[0], r.sin() * s[0]],
            [-(r + k).sin() * s[1], (r + k).cos() * s[1]],
            self.position,
        ]);
        Ok(true)
    }
}

// ---- 3D ----

/// The rows of a basis.
#[derive(Clone, Copy, PartialEq)]
struct Basis([V3; 3]);

fn norm(v: V3) -> f32 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}
fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

impl Basis {
    const IDENTITY: Self = Self([[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]]);

    fn diagonal([x, y, z]: V3) -> Self {
        Self([[x, 0., 0.], [0., y, 0.], [0., 0., z]])
    }
    fn column(&self, c: usize) -> V3 {
        [self.0[0][c], self.0[1][c], self.0[2][c]]
    }
    fn from_columns(c: [V3; 3]) -> Self {
        Self(c).transposed()
    }
    fn transposed(&self) -> Self {
        Self([self.column(0), self.column(1), self.column(2)])
    }
    fn apply(&self, v: V3) -> V3 {
        self.0.map(|row| dot(row, v))
    }
    fn times(&self, other: &Self) -> Self {
        Self(
            self.0
                .map(|row| [0, 1, 2].map(|c| dot(other.column(c), row))),
        )
    }
    fn cofactor(&self, r1: usize, c1: usize, r2: usize, c2: usize) -> f32 {
        self.0[r1][c1] * self.0[r2][c2] - self.0[r1][c2] * self.0[r2][c1]
    }
    fn determinant(&self) -> f32 {
        let m = &self.0;
        m[0][0] * (m[1][1] * m[2][2] - m[2][1] * m[1][2])
            - m[1][0] * (m[0][1] * m[2][2] - m[2][1] * m[0][2])
            + m[2][0] * (m[0][1] * m[1][2] - m[1][1] * m[0][2])
    }
    fn inverse(&self) -> Result<Self> {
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
    fn scale(&self) -> V3 {
        let s = sign(self.determinant());
        [0, 1, 2].map(|c| s * norm(self.column(c)))
    }
    /// A rotation around Y, then X, then Z.
    fn from_euler(angles: V3) -> Self {
        let (sin, cos) = (angles.map(f32::sin), angles.map(f32::cos));
        let x = Self([[1., 0., 0.], [0., cos[0], -sin[0]], [0., sin[0], cos[0]]]);
        let y = Self([[cos[1], 0., sin[1]], [0., 1., 0.], [-sin[1], 0., cos[1]]]);
        let z = Self([[cos[2], -sin[2], 0.], [sin[2], cos[2], 0.], [0., 0., 1.]]);
        y.times(&x).times(&z)
    }
    fn euler(&self) -> V3 {
        let unit = |v: V3| {
            let n = norm(v);
            if n == 0. { v } else { v.map(|c| c / n) }
        };
        let less = |v: V3, by: V3, d: f32| [0, 1, 2].map(|i| v[i] - by[i] * d);
        let x = unit(self.column(0));
        let y = self.column(1);
        let y = unit(less(y, x, dot(x, y)));
        let z = self.column(2);
        let (dx, dy) = (dot(x, z), dot(y, z));
        let z = unit(less(less(z, x, dx), y, dy));
        let mut b = Self::from_columns([x, y, z]);
        if b.determinant() < 0. {
            b = Self(b.0.map(|row| row.map(|c| -c)));
        }
        let m = &b.0;
        let m12 = m[1][2];
        if m12 >= 1. - EPSILON {
            return [-PI * 0.5, -m[0][1].atan2(m[0][0]), 0.];
        }
        if m12 <= -(1. - EPSILON) {
            return [PI * 0.5, m[0][1].atan2(m[0][0]), 0.];
        }
        if m[1][0] == 0. && m[0][1] == 0. && m[0][2] == 0. && m[2][0] == 0. && m[0][0] == 1. {
            return [(-m12).atan2(m[1][1]), 0., 0.];
        }
        [
            (-m12).asin(),
            m[0][2].atan2(m[2][2]),
            m[1][0].atan2(m[1][1]),
        ]
    }
    fn from_value(v: &Value) -> Result<Self> {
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
    basis: Basis,
    origin: V3,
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
    fn from_value(v: &Value) -> Result<Self> {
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
    pub fn local(&mut self) -> Transform3 {
        if self.stale_basis {
            let scale = Basis::diagonal(self.scale);
            self.local.basis = Basis::from_euler(self.angles).times(&scale);
            self.stale_basis = false;
        }
        self.local
    }

    pub fn get(&mut self, name: &str, global: Option<Transform3>) -> Option<Value> {
        if matches!(name, "rotation" | "rotation_degrees" | "scale") && self.stale_angles {
            self.scale = self.local.basis.scale();
            self.angles = self.local.basis.euler();
            self.stale_angles = false;
        }
        let basis = |b: Basis| value(T::Basis, b.parts());
        Some(match name {
            "position" => vector3(self.local.origin),
            "rotation" => vector3(self.angles),
            "rotation_degrees" => vector3(self.angles.map(to_degrees)),
            "scale" => vector3(self.scale),
            "basis" => basis(self.local().basis),
            "transform" => self.local().to_value(),
            "global_transform" => global?.to_value(),
            "global_basis" => basis(global?.basis),
            "global_position" => vector3(global?.origin),
            "global_rotation" => vector3(global?.basis.euler()),
            "global_rotation_degrees" => vector3(global?.basis.euler().map(to_degrees)),
            _ => return None,
        })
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
                    self.angles = self.local.basis.euler();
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
                let local = self.local();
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
                        wanted.basis = Basis::from_euler(angles).times(&scale);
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
