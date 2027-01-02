//! The methods of vectors and rectangles, step by step as in Godot's
//! `vector2.cpp`, `vector3.h`, `vector4.cpp`, `rect2.h` and the integer ones.
#![allow(clippy::neg_cmp_op_on_partial_ord)] // Godot compares this way, which decides what NaN does.
use super::{
    faults::{refused, report, warn},
    libm::Libm,
    scalars::{self, single},
    space::{Basis, V3},
    value::{Value, math, num_real},
};
use anyhow::{Context, Result, bail, ensure};
use gdanalyzer::types::VariantType as T;
use std::array::from_fn;

/// The arguments of a method, already of the types it declares. Those left out
/// have the default value the reader gives.
#[derive(Clone, Copy)]
pub struct Args<'a>(pub &'a [Value]);

impl Args<'_> {
    fn at(&self, i: usize) -> Result<&Value> {
        self.0.get(i).context("missing argument")
    }
    pub fn real(&self, i: usize) -> Result<f32> {
        Ok(self.at(i)?.to_float()? as f32)
    }
    pub fn real_or(&self, i: usize, default: f32) -> Result<f32> {
        self.0.get(i).map_or(Ok(default), |_| self.real(i))
    }
    pub fn int(&self, i: usize) -> Result<i64> {
        self.at(i)?.to_int()
    }
    pub fn int_or(&self, i: usize, default: i64) -> Result<i64> {
        self.0.get(i).map_or(Ok(default), Value::to_int)
    }
    pub fn flag(&self, i: usize) -> bool {
        self.0.get(i).is_some_and(Value::truthy)
    }
    /// The components of a vector or of another math type.
    pub fn parts<const N: usize>(&self, i: usize) -> Result<[f32; N]> {
        parts(self.at(i)?)
    }
    fn ints<const N: usize>(&self, i: usize) -> Result<[i32; N]> {
        ints(self.at(i)?)
    }
}

pub fn parts<const N: usize>(v: &Value) -> Result<[f32; N]> {
    let Value::Math(_, c) = v else {
        bail!("expected {N} numbers, found {}", v.kind().name())
    };
    ensure!(c.len() == N, "expected {N} numbers, found {}", c.len());
    Ok(from_fn(|i| c[i] as f32))
}
fn ints<const N: usize>(v: &Value) -> Result<[i32; N]> {
    let Value::Math(_, c) = v else {
        bail!("expected {N} integers, found {}", v.kind().name())
    };
    ensure!(c.len() == N, "expected {N} integers, found {}", c.len());
    Ok(from_fn(|i| c[i] as i32))
}
pub fn value(t: T, parts: impl IntoIterator<Item = f32>) -> Value {
    math(t, parts.into_iter().map(f64::from))
}
pub fn real(v: f32) -> Value {
    Value::Float(f64::from(v))
}

// ---- What the math types are made of ----

pub fn add<const N: usize>(a: [f32; N], b: [f32; N]) -> [f32; N] {
    from_fn(|i| a[i] + b[i])
}
pub fn sub<const N: usize>(a: [f32; N], b: [f32; N]) -> [f32; N] {
    from_fn(|i| a[i] - b[i])
}
pub fn times<const N: usize>(a: [f32; N], by: f32) -> [f32; N] {
    a.map(|c| c * by)
}
pub fn over<const N: usize>(a: [f32; N], by: f32) -> [f32; N] {
    a.map(|c| c / by)
}
pub fn negated<const N: usize>(a: [f32; N]) -> [f32; N] {
    a.map(|c| -c)
}
pub fn dot<const N: usize>(a: [f32; N], b: [f32; N]) -> f32 {
    (1..N).fold(a[0] * b[0], |sum, i| sum + a[i] * b[i])
}
pub fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
pub fn length<const N: usize>(a: [f32; N]) -> f32 {
    dot(a, a).sqrt()
}
pub fn lerp<const N: usize>(a: [f32; N], b: [f32; N], weight: f32) -> [f32; N] {
    from_fn(|i| single::lerp(a[i], b[i], weight))
}
pub fn is_finite<const N: usize>(a: [f32; N]) -> bool {
    a.iter().all(|c| c.is_finite())
}
pub fn is_equal_approx<const N: usize>(a: [f32; N], b: [f32; N]) -> bool {
    (0..N).all(|i| single::is_equal_approx(a[i], b[i]))
}
pub fn is_zero_approx<const N: usize>(a: [f32; N]) -> bool {
    a.iter().all(|c| single::is_zero_approx(*c))
}
pub fn is_normalized<const N: usize>(a: [f32; N]) -> bool {
    let squared = dot(a, a);
    squared == 1. || (squared - 1.).abs() < 0.001
}
pub fn normalized<const N: usize>(a: [f32; N]) -> [f32; N] {
    if !is_finite(a) {
        warn(&format!(
            "Vector{N} cannot be normalized, the elements must be finite. Making ({}) as a fallback.",
            ["0"; N].join(", ")
        ));
        return [0.; N];
    }
    let squared = dot(a, a);
    if squared == 0. {
        return [0.; N];
    }
    over(a, squared.sqrt())
}
/// How Godot writes real components.
pub fn show<const N: usize>(a: [f32; N], trailing: bool) -> String {
    let parts = a.map(|c| num_real(f64::from(c), true, trailing));
    format!("({})", parts.join(", "))
}
fn snapped(v: f32, step: f32) -> f32 {
    scalars::snapped(v.into(), step.into()) as f32
}

/// Any vector perpendicular to this one.
pub fn any_perpendicular(v: V3) -> Result<V3> {
    if is_zero_approx(v) {
        return refused(
            [0.; 3],
            "Condition \"is_zero_approx()\" is true. Returning: Vector3(0, 0, 0)",
            "The Vector3 must not be zero.",
        );
    }
    let [x, y, z] = v.map(f32::abs);
    let along = if x <= y && x <= z {
        [1., 0., 0.]
    } else {
        [0., 1., 0.]
    };
    Ok(normalized(cross(v, along)))
}

pub fn octahedron_decode(f: [f32; 2]) -> V3 {
    let [x, y] = f.map(|c| c * 2. - 1.);
    let mut n = [x, y, 1. - x.abs() - y.abs()];
    let t = single::clamp(-n[2], 0., 1.);
    for c in &mut n[..2] {
        *c += if *c >= 0. { -t } else { t };
    }
    normalized(n)
}

// ---- The methods ----

/// The place of the smallest or the largest component, Godot's way when some
/// are equal.
fn axis<V: PartialOrd + Copy>(c: &[V], largest: bool) -> i64 {
    match *c {
        [x, y] => i64::from((x < y) == largest),
        [x, y, z] if largest => match x < y {
            true => 1 + i64::from(y < z),
            false => 2 * i64::from(x < z),
        },
        [x, y, z] => match x < y {
            true => 2 * i64::from(!(x < z)),
            false => 2 - i64::from(y < z),
        },
        _ => (1..c.len()).fold(0, |best, i| {
            let better = match largest {
                true => c[i] > c[best],
                false => c[i] <= c[best],
            };
            if better { i } else { best }
        }) as i64,
    }
}

/// The methods every vector of real numbers has.
fn common<const N: usize>(t: T, c: [f32; N], name: &str, a: Args) -> Result<Option<Value>> {
    let whole = |parts: [f32; N]| value(t, parts);
    // The same function of each component.
    let map = |f: &dyn Fn(f32) -> f32| value(t, c.map(f));
    let zip = |f: &dyn Fn(f32, f32) -> f32| -> Result<Value> {
        let other = a.parts::<N>(0)?;
        Ok(value(t, from_fn::<_, N, _>(|i| f(c[i], other[i]))))
    };
    Ok(Some(match name {
        "abs" => map(&f32::abs),
        "sign" => map(&single::sign),
        "floor" => map(&f32::floor),
        "ceil" => map(&f32::ceil),
        "round" => map(&f32::round),
        "inverse" => map(&|c| 1. / c),
        "min" => zip(&single::min)?,
        "max" => zip(&single::max)?,
        "posmodv" => zip(&single::fposmod)?,
        "snapped" => zip(&snapped)?,
        "minf" | "maxf" | "posmod" | "snappedf" => {
            let by = a.real(0)?;
            let f = match name {
                "minf" => single::min,
                "maxf" => single::max,
                "posmod" => single::fposmod,
                _ => snapped,
            };
            map(&|c| f(c, by))
        }
        "clampf" => {
            let (low, high) = (a.real(0)?, a.real(1)?);
            map(&|c| single::clamp(c, low, high))
        }
        "clamp" => {
            let (low, high) = (a.parts::<N>(0)?, a.parts::<N>(1)?);
            whole(from_fn(|i| single::clamp(c[i], low[i], high[i])))
        }
        "min_axis_index" | "max_axis_index" => Value::Int(axis(&c, name.starts_with("max"))),
        "length" => real(length(c)),
        "length_squared" => real(dot(c, c)),
        "normalized" => whole(normalized(c)),
        "is_normalized" => Value::Bool(is_normalized(c)),
        "is_finite" => Value::Bool(is_finite(c)),
        "is_zero_approx" => Value::Bool(is_zero_approx(c)),
        "is_equal_approx" => Value::Bool(is_equal_approx(c, a.parts(0)?)),
        "dot" => real(dot(c, a.parts(0)?)),
        "distance_to" => real(length(sub(a.parts(0)?, c))),
        "distance_squared_to" => {
            let gap = sub(a.parts(0)?, c);
            real(dot(gap, gap))
        }
        "direction_to" => whole(normalized(sub(a.parts(0)?, c))),
        "lerp" => whole(lerp(c, a.parts(0)?, a.real(1)?)),
        "cubic_interpolate" | "bezier_interpolate" | "bezier_derivative" => {
            let (x, y, z): ([f32; N], [f32; N], [f32; N]) = (a.parts(0)?, a.parts(1)?, a.parts(2)?);
            let t = a.real(3)?;
            let f = match name {
                "cubic_interpolate" => single::cubic_interpolate,
                "bezier_interpolate" => single::bezier_interpolate,
                _ => single::bezier_derivative,
            };
            whole(from_fn(|i| f(c[i], x[i], y[i], z[i], t)))
        }
        "cubic_interpolate_in_time" => {
            let (to, pre, post): ([f32; N], [f32; N], [f32; N]) =
                (a.parts(0)?, a.parts(1)?, a.parts(2)?);
            let (weight, to_t, pre_t, post_t) = (a.real(3)?, a.real(4)?, a.real(5)?, a.real(6)?);
            whole(from_fn(|i| {
                single::cubic_interpolate_in_time(
                    c[i], to[i], pre[i], post[i], weight, to_t, pre_t, post_t,
                )
            }))
        }
        "limit_length" => {
            let (length, limit) = (length(c), a.real_or(0, 1.)?);
            whole(match length > 0. && limit < length {
                true => times(over(c, length), limit),
                false => c,
            })
        }
        "move_toward" => {
            let (to, by) = (a.parts(0)?, a.real(1)?);
            let gap = sub(to, c);
            let length = length(gap);
            whole(match length <= by || length < single::EPSILON {
                true => to,
                false => add(c, times(over(gap, length), by)),
            })
        }
        "project" => {
            let to = a.parts(0)?;
            whole(times(to, dot(c, to) / dot(to, to)))
        }
        "slide" | "bounce" | "reflect" => {
            let normal = a.parts(0)?;
            let along = dot(c, normal);
            let sign = if name == "bounce" { -1. } else { 1. };
            if !is_normalized(normal) {
                // The text for Vector2 lacks a space.
                let space = if N == 2 { "" } else { " " };
                let text = show(normal, true);
                let none = [0. * sign; N];
                return refused(
                    Some(whole(none)),
                    &format!(
                        "Condition \"!p_normal.is_normalized()\" is true. Returning: Vector{N}()"
                    ),
                    &format!("The normal Vector{N} {text}{space}must be normalized."),
                );
            }
            whole(match name {
                "slide" => sub(c, times(normal, along)),
                _ => sub(times(times(normal, 2.), along), c).map(|c| match name {
                    "bounce" => -c,
                    _ => c,
                }),
            })
        }
        _ => return Ok(None),
    }))
}

pub fn rotated(v: [f32; 2], angle: f32) -> [f32; 2] {
    let (sin, cos) = (angle.sine(), angle.cosine());
    [v[0] * cos - v[1] * sin, v[0] * sin + v[1] * cos]
}
fn angle_to(v: [f32; 2], to: [f32; 2]) -> f32 {
    (v[0] * to[1] - v[1] * to[0]).arctangent2(dot(v, to))
}

fn vector2(c: [f32; 2], name: &str, a: Args) -> Result<Option<Value>> {
    let t = T::Vector2;
    Ok(Some(match name {
        "angle" => real(c[1].arctangent2(c[0])),
        "angle_to" => real(angle_to(c, a.parts(0)?)),
        "angle_to_point" => {
            let gap = sub(a.parts(0)?, c);
            real(gap[1].arctangent2(gap[0]))
        }
        "aspect" => real(c[0] / c[1]),
        "cross" => {
            let o: [f32; 2] = a.parts(0)?;
            real(c[0] * o[1] - c[1] * o[0])
        }
        "orthogonal" => value(t, [c[1], -c[0]]),
        "rotated" => value(t, rotated(c, a.real(0)?)),
        "slerp" => {
            let (to, weight) = (a.parts(0)?, a.real(1)?);
            let (from_squared, to_squared) = (dot(c, c), dot(to, to));
            if from_squared == 0. || to_squared == 0. {
                return Ok(Some(value(t, lerp(c, to, weight))));
            }
            let start = from_squared.sqrt();
            let result = single::lerp(start, to_squared.sqrt(), weight);
            value(
                t,
                times(rotated(c, angle_to(c, to) * weight), result / start),
            )
        }
        _ => return common(t, c, name, a),
    }))
}

fn vector3(c: V3, name: &str, a: Args) -> Result<Option<Value>> {
    let t = T::Vector3;
    let angle = |to: V3| length(cross(c, to)).arctangent2(dot(c, to));
    Ok(Some(match name {
        "cross" => value(t, cross(c, a.parts(0)?)),
        "angle_to" => real(angle(a.parts(0)?)),
        "signed_angle_to" => {
            let to = a.parts(0)?;
            let angle = angle(to);
            let sign = dot(cross(c, to), a.parts(1)?);
            real(if sign < 0. { -angle } else { angle })
        }
        "rotated" => value(t, Basis::from_axis(a.parts(0)?, a.real(1)?)?.apply(c)),
        "slerp" => {
            let (to, weight) = (a.parts(0)?, a.real(1)?);
            let (from_squared, to_squared) = (dot(c, c), dot(to, to));
            let axis = cross(c, to);
            let axis_squared = dot(axis, axis);
            if from_squared == 0. || to_squared == 0. || axis_squared == 0. {
                return Ok(Some(value(t, lerp(c, to, weight))));
            }
            let axis = over(axis, axis_squared.sqrt());
            let start = from_squared.sqrt();
            let result = single::lerp(start, to_squared.sqrt(), weight);
            let turned = Basis::from_axis(axis, angle(to) * weight)?.apply(c);
            value(t, times(turned, result / start))
        }
        "outer" => {
            let with = a.parts(0)?;
            Basis(c.map(|c| times(with, c))).to_value()
        }
        "octahedron_encode" => {
            let n = over(c, c[0].abs() + c[1].abs() + c[2].abs());
            let one = |c: f32| if c >= 0. { 1. } else { -1. };
            let o = match n[2] >= 0. {
                true => [n[0], n[1]],
                false => [(1. - n[1].abs()) * one(n[0]), (1. - n[0].abs()) * one(n[1])],
            };
            value(T::Vector2, o.map(|c| c * 0.5 + 0.5))
        }
        _ => return common(t, c, name, a),
    }))
}

/// The methods of vectors of integers.
fn integers<const N: usize>(t: T, c: [i32; N], name: &str, a: Args) -> Result<Option<Value>> {
    let whole = |parts: [i32; N]| math(t, parts.map(f64::from));
    let snap = |v: i32, step: i32| scalars::to_i32(scalars::snapped(v.into(), step.into()));
    let squared = |c: [i32; N]| {
        let squares = c.iter().map(|c| i64::from(*c) * i64::from(*c));
        squares.fold(0, i64::wrapping_add)
    };
    let gap = || -> Result<[i32; N]> {
        let to = a.ints::<N>(0)?;
        Ok(from_fn(|i| to[i].wrapping_sub(c[i])))
    };
    Ok(Some(match name {
        "abs" => whole(c.map(i32::wrapping_abs)),
        "sign" => whole(c.map(i32::signum)),
        "aspect" => real(c[0] as f32 / c[1] as f32),
        "min_axis_index" | "max_axis_index" => Value::Int(axis(&c, name.starts_with("max"))),
        "length_squared" => Value::Int(squared(c)),
        "length" => Value::Float((squared(c) as f64).sqrt()),
        "distance_squared_to" => Value::Int(squared(gap()?)),
        "distance_to" => Value::Float((squared(gap()?) as f64).sqrt()),
        "min" | "max" | "snapped" => {
            let f = match name {
                "min" => |a: i32, b: i32| a.min(b),
                "max" => |a: i32, b: i32| a.max(b),
                _ => snap,
            };
            let other = a.ints::<N>(0)?;
            whole(from_fn(|i| f(c[i], other[i])))
        }
        "mini" | "maxi" | "snappedi" => {
            let by = a.int(0)? as i32;
            whole(c.map(|c| match name {
                "mini" => c.min(by),
                "maxi" => c.max(by),
                _ => snap(c, by),
            }))
        }
        "clampi" => {
            let (low, high) = (a.int(0)? as i32, a.int(1)? as i32);
            whole(c.map(|c| if c < low { low } else { c.min(high) }))
        }
        "clamp" => {
            let (low, high) = (a.ints::<N>(0)?, a.ints::<N>(1)?);
            whole(from_fn(|i| {
                if c[i] < low[i] {
                    low[i]
                } else {
                    c[i].min(high[i])
                }
            }))
        }
        _ => return Ok(None),
    }))
}

/// Tells that a rectangle or a box has a negative size.
fn check_sizes<V: PartialOrd + Default>(kind: &str, article: &str, sizes: &[&[V]]) {
    if sizes.iter().any(|s| s.iter().any(|c| *c < V::default())) {
        report(
            &format!(
                "{kind} size is negative, this is not supported. Use {kind}.abs() to get \
                 {article} {kind} with a positive size."
            ),
            "",
        );
    }
}
pub fn check_box(sizes: &[&[f32]]) {
    check_sizes("AABB", "an", sizes);
}

/// `expand_to` of a rectangle and of a box.
pub fn expanded<const N: usize>(at: [f32; N], size: [f32; N], to: [f32; N]) -> [[f32; N]; 2] {
    let low: [f32; N] = from_fn(|i| if to[i] < at[i] { to[i] } else { at[i] });
    let end = add(at, size);
    let high = from_fn(|i| if to[i] > end[i] { to[i] } else { end[i] });
    [low, sub(high, low)]
}
pub fn expand_rect([at, size]: [[f32; 2]; 2], to: [f32; 2]) -> [[f32; 2]; 2] {
    check_sizes("Rect2", "a", &[&size]);
    expanded(at, size, to)
}

fn rect(c: [f32; 4], name: &str, a: Args) -> Result<Option<Value>> {
    let split = |c: [f32; 4]| [[c[0], c[1]], [c[2], c[3]]];
    let whole = |[at, size]: [[f32; 2]; 2]| value(T::Rect2, [at[0], at[1], size[0], size[1]]);
    let [at, size] = split(c);
    let end = add(at, size);
    let check = |sizes: &[&[f32]]| check_sizes("Rect2", "a", sizes);
    let other = || a.parts::<4>(0).map(split);
    let intersects = |[from, by]: [[f32; 2]; 2], borders: bool| {
        check(&[&size, &by]);
        let to = add(from, by);
        (0..2).all(|i| match borders {
            true => !(at[i] > to[i]) && !(end[i] < from[i]),
            false => !(at[i] >= to[i]) && !(end[i] <= from[i]),
        })
    };
    let low = |a: [f32; 2], b: [f32; 2]| from_fn(|i| single::min(a[i], b[i]));
    let high = |a: [f32; 2], b: [f32; 2]| from_fn(|i| single::max(a[i], b[i]));
    let grown = |left: f32, top: f32, right: f32, bottom: f32| {
        let size = [size[0] + (left + right), size[1] + (top + bottom)];
        whole([[at[0] - left, at[1] - top], size])
    };
    Ok(Some(match name {
        "get_center" => value(T::Vector2, add(at, times(size, 0.5))),
        "get_area" => real(size[0] * size[1]),
        "has_area" => Value::Bool(size[0] > 0. && size[1] > 0.),
        "has_point" => {
            check(&[&size]);
            let p: [f32; 2] = a.parts(0)?;
            Value::Bool((0..2).all(|i| !(p[i] < at[i]) && !(p[i] >= end[i])))
        }
        "is_equal_approx" => Value::Bool(is_equal_approx(c, a.parts(0)?)),
        "is_finite" => Value::Bool(is_finite(c)),
        "intersects" => Value::Bool(intersects(other()?, a.flag(1))),
        "encloses" => {
            let [from, by] = other()?;
            check(&[&size, &by]);
            let to = add(from, by);
            Value::Bool((0..2).all(|i| from[i] >= at[i] && to[i] <= end[i]))
        }
        "intersection" => {
            let [from, by] = other()?;
            if !intersects([from, by], false) {
                return Ok(Some(whole([[0.; 2]; 2])));
            }
            let begin = high(from, at);
            whole([begin, sub(low(add(from, by), end), begin)])
        }
        "merge" => {
            let [from, by] = other()?;
            check(&[&size, &by]);
            let begin = low(from, at);
            whole([begin, sub(high(add(from, by), end), begin)])
        }
        "expand" => whole(expand_rect([at, size], a.parts(0)?)),
        "get_support" => {
            let towards: [f32; 2] = a.parts(0)?;
            let side = |i: usize| if towards[i] > 0. { end[i] } else { at[i] };
            value(T::Vector2, from_fn::<_, 2, _>(side))
        }
        "grow" => {
            let by = a.real(0)?;
            whole([at.map(|c| c - by), size.map(|c| c + by * 2.)])
        }
        "grow_side" => {
            let (side, by) = (a.int(0)? as u32, a.real(1)?);
            let on = |s: u32| if s == side { by } else { 0. };
            grown(on(0), on(1), on(2), on(3))
        }
        "grow_individual" => grown(a.real(0)?, a.real(1)?, a.real(2)?, a.real(3)?),
        "abs" => whole([
            add(at, size.map(|c| single::min(c, 0.))),
            size.map(f32::abs),
        ]),
        _ => return Ok(None),
    }))
}

fn rect_of_integers(c: [i32; 4], name: &str, a: Args) -> Result<Option<Value>> {
    type I2 = [i32; 2];
    let split = |c: [i32; 4]| [[c[0], c[1]], [c[2], c[3]]];
    let whole = |[at, size]: [I2; 2]| {
        let parts = [at[0], at[1], size[0], size[1]];
        math(T::Rect2i, parts.map(f64::from))
    };
    let add = |a: I2, b: I2| -> I2 { from_fn(|i| a[i].wrapping_add(b[i])) };
    let sub = |a: I2, b: I2| -> I2 { from_fn(|i| a[i].wrapping_sub(b[i])) };
    let low = |a: I2, b: I2| -> I2 { from_fn(|i| a[i].min(b[i])) };
    let high = |a: I2, b: I2| -> I2 { from_fn(|i| a[i].max(b[i])) };
    let [at, size] = split(c);
    let end = add(at, size);
    let check = |sizes: &[&[i32]]| check_sizes("Rect2i", "a", sizes);
    let other = || a.ints::<4>(0).map(split);
    let intersects = |[from, by]: [I2; 2]| {
        check(&[&size, &by]);
        let to = add(from, by);
        (0..2).all(|i| at[i] < to[i] && end[i] > from[i])
    };
    let grown = |left: i32, top: i32, right: i32, bottom: i32| {
        let by = add([left, top], [right, bottom]);
        whole([sub(at, [left, top]), add(size, by)])
    };
    Ok(Some(match name {
        "get_center" => {
            let center: I2 = from_fn(|i| at[i].wrapping_add(size[i] / 2));
            math(T::Vector2i, center.map(f64::from))
        }
        "get_area" => Value::Int(size[0].wrapping_mul(size[1]).into()),
        "has_area" => Value::Bool(size[0] > 0 && size[1] > 0),
        "has_point" => {
            check(&[&size]);
            let p: I2 = a.ints(0)?;
            Value::Bool((0..2).all(|i| p[i] >= at[i] && p[i] < end[i]))
        }
        "intersects" => Value::Bool(intersects(other()?)),
        "encloses" => {
            let [from, by] = other()?;
            check(&[&size, &by]);
            let to = add(from, by);
            Value::Bool((0..2).all(|i| from[i] >= at[i] && to[i] <= end[i]))
        }
        "intersection" => {
            let [from, by] = other()?;
            if !intersects([from, by]) {
                return Ok(Some(whole([[0; 2]; 2])));
            }
            let begin = high(from, at);
            whole([begin, sub(low(add(from, by), end), begin)])
        }
        "merge" => {
            let [from, by] = other()?;
            check(&[&size, &by]);
            let begin = low(from, at);
            whole([begin, sub(high(add(from, by), end), begin)])
        }
        "expand" => {
            check(&[&size]);
            let to: I2 = a.ints(0)?;
            let begin = low(at, to);
            whole([begin, sub(high(end, to), begin)])
        }
        "grow" => {
            let by = a.int(0)? as i32;
            grown(by, by, by, by)
        }
        "grow_side" => {
            let (side, by) = (a.int(0)? as u32, a.int(1)? as i32);
            let on = |s: u32| if s == side { by } else { 0 };
            grown(on(0), on(1), on(2), on(3))
        }
        "grow_individual" => grown(
            a.int(0)? as i32,
            a.int(1)? as i32,
            a.int(2)? as i32,
            a.int(3)? as i32,
        ),
        "abs" => whole([add(at, size.map(|c| c.min(0))), size.map(i32::wrapping_abs)]),
        _ => return Ok(None),
    }))
}

/// A method of a vector or of a rectangle.
pub fn method(v: &Value, name: &str, a: Args) -> Result<Option<Value>> {
    let t = v.kind();
    match t {
        T::Vector2 => vector2(parts(v)?, name, a),
        T::Vector3 => vector3(parts(v)?, name, a),
        T::Vector4 => common(t, parts::<4>(v)?, name, a),
        T::Vector2i => integers(t, ints::<2>(v)?, name, a),
        T::Vector3i => integers(t, ints::<3>(v)?, name, a),
        T::Vector4i => integers(t, ints::<4>(v)?, name, a),
        T::Rect2 => rect(parts(v)?, name, a),
        T::Rect2i => rect_of_integers(ints(v)?, name, a),
        _ => Ok(None),
    }
}
