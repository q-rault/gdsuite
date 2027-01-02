//! Quaternions, planes, boxes and projections, and the methods of transforms.
//! They follow `quaternion.cpp`, `plane.cpp`, `aabb.cpp`, `projection.cpp`,
//! `basis.cpp` and the two `transform_*.cpp` of Godot step by step, in single
//! precision, so that rounding is the same.
#![allow(clippy::neg_cmp_op_on_partial_ord)] // Godot compares this way, which decides what NaN does.
use super::{
    faults::{refused, report, warn},
    libm::{self, Libm},
    scalars::{
        single::{self, acos, is_equal_approx as near, is_zero_approx as none},
        to_i32,
    },
    space::{Basis, Transform2, Transform3, V2, V3, YXZ, vector2, vector3},
    value::{Arr, Value, array},
    vectors::{
        self, Args, add, cross, dot, is_finite, is_normalized, length, lerp, negated, normalized,
        over, parts, real, sub, times, value,
    },
};
use anyhow::Result;
use gdanalyzer::types::VariantType as T;
use std::{array::from_fn, f32::consts::PI};

pub type V4 = [f32; 4];
const EPSILON: f64 = 0.00001;

fn all_near<const N: usize>(a: [f32; N], b: [f32; N]) -> Value {
    Value::Bool(vectors::is_equal_approx(a, b))
}

// ---- Quaternions ----

const UNTURNED: V4 = [0., 0., 0., 1.];

/// Tells that a quaternion isn't normalized, and whether it is.
fn check_quaternion(q: V4, code: &str, what: &str) -> bool {
    if is_normalized(q) {
        return true;
    }
    let text = vectors::show(q, false);
    report(
        &format!("Condition \"!{code}is_normalized()\" is true."),
        &format!("The {what}quaternion {text} must be normalized."),
    );
    false
}
fn vector_part(q: V4) -> V3 {
    [q[0], q[1], q[2]]
}
fn divided(q: V4, by: f32) -> V4 {
    times(q, 1. / by)
}
pub fn multiplied(a: V4, b: V4) -> V4 {
    [
        a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
        a[3] * b[1] + a[1] * b[3] + a[2] * b[0] - a[0] * b[2],
        a[3] * b[2] + a[2] * b[3] + a[0] * b[1] - a[1] * b[0],
        a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
    ]
}
fn inverse(q: V4) -> V4 {
    match check_quaternion(q, "", "") {
        true => [-q[0], -q[1], -q[2], q[3]],
        false => UNTURNED,
    }
}
fn turned(q: V4, v: V3) -> V3 {
    if !check_quaternion(q, "", "") {
        return v;
    }
    let u = vector_part(q);
    let uv = cross(u, v);
    add(v, times(add(times(uv, q[3]), cross(u, uv)), 2.))
}
fn axis(q: V4) -> V3 {
    if f64::from(q[3].abs()) > 1. - EPSILON {
        return vector_part(q);
    }
    let r = 1. / (1. - q[3] * q[3]).sqrt();
    times(vector_part(q), r)
}
/// From an axis and an angle. Godot leaves the identity when it refuses them.
pub fn quaternion_from_axis(axis: V3, angle: f32) -> V4 {
    if !is_normalized(axis) {
        let axis = vectors::show(axis, true);
        report(
            "Condition \"!p_axis.is_normalized()\" is true.",
            &format!("The axis Vector3 {axis} must be normalized."),
        );
        return UNTURNED;
    }
    let (sin, cos) = ((angle * 0.5).sine(), (angle * 0.5).cosine());
    let s = sin / length(axis);
    [axis[0] * s, axis[1] * s, axis[2] * s, cos]
}
/// The shortest arc between two directions.
pub fn quaternion_between(from: V3, to: V3) -> Result<V4> {
    if vectors::is_zero_approx(from) || vectors::is_zero_approx(to) {
        return refused(
            UNTURNED,
            "Condition \"p_v0.is_zero_approx() || p_v1.is_zero_approx()\" is true.",
            "The vectors must not be zero.",
        );
    }
    let (from, to) = (normalized(from), normalized(to));
    let d = dot(from, to);
    let q = if d.abs() > 0.999_999_75 {
        if d >= 0. {
            return Ok(UNTURNED);
        }
        let [x, y, z] = vectors::any_perpendicular(from)?;
        [x, y, z, 0.]
    } else {
        let c = cross(from, to);
        let s = ((1. + d) * 2.).sqrt();
        let [x, y, z] = times(c, 1. / s);
        [x, y, z, s * 0.5]
    };
    Ok(divided(q, length(q)))
}
fn quaternion_from_euler(angles: V3) -> V4 {
    let [x, y, z] = angles.map(|a| a * 0.5);
    let (c1, s1) = (y.cosine(), y.sine());
    let (c2, s2) = (x.cosine(), x.sine());
    let (c3, s3) = (z.cosine(), z.sine());
    [
        s1 * c2 * s3 + c1 * s2 * c3,
        s1 * c2 * c3 - c1 * s2 * s3,
        -s1 * s2 * c3 + c1 * c2 * s3,
        s1 * s2 * s3 + c1 * c2 * c3,
    ]
}
pub fn quaternion_of(basis: &Basis) -> V4 {
    if !basis.is_rotation() {
        let text = basis.to_value().show().unwrap_or_default();
        report(
            "Condition \"!is_rotation()\" is true. Returning: Quaternion()",
            &format!(
                "Basis {text} must be normalized in order to be casted to a Quaternion. Use \
                 get_rotation_quaternion() or call orthonormalized() if the Basis contains \
                 linearly independent vectors."
            ),
        );
        return UNTURNED;
    }
    let m = &basis.0;
    let trace = m[0][0] + m[1][1] + m[2][2];
    if trace > 0. {
        let s = (trace + 1.).sqrt();
        let half = 0.5 / s;
        return [
            (m[2][1] - m[1][2]) * half,
            (m[0][2] - m[2][0]) * half,
            (m[1][0] - m[0][1]) * half,
            s * 0.5,
        ];
    }
    let i = match m[0][0] < m[1][1] {
        true => 1 + usize::from(m[1][1] < m[2][2]),
        false => 2 * usize::from(m[0][0] < m[2][2]),
    };
    let (j, k) = ((i + 1) % 3, (i + 2) % 3);
    let s = (m[i][i] - m[j][j] - m[k][k] + 1.).sqrt();
    let half = 0.5 / s;
    let mut q = [0.; 4];
    q[i] = s * 0.5;
    q[3] = (m[k][j] - m[j][k]) * half;
    q[j] = (m[j][i] + m[i][j]) * half;
    q[k] = (m[k][i] + m[i][k]) * half;
    q
}
pub fn basis_of(q: V4) -> Basis {
    let s = 2. / dot(q, q);
    let [xs, ys, zs] = times(vector_part(q), s);
    let [x, y, z, w] = q;
    let (wx, wy, wz) = (w * xs, w * ys, w * zs);
    let (xx, xy, xz) = (x * xs, x * ys, x * zs);
    let (yy, yz, zz) = (y * ys, y * zs, z * zs);
    Basis([
        [1. - (yy + zz), xy - wz, xz + wy],
        [xy + wz, 1. - (xx + zz), yz - wx],
        [xz - wy, yz + wx, 1. - (xx + yy)],
    ])
}
fn rotation_of(basis: &Basis) -> V4 {
    quaternion_of(&basis.rotation())
}
/// Whether two ends of an interpolation are normalized.
fn check_ends(from: V4, to: V4, name: &str) -> bool {
    check_quaternion(from, "", "start ") && check_quaternion(to, name, "end ")
}
fn slerp(from: V4, to: V4, weight: f32) -> V4 {
    if !check_ends(from, to, "p_to.") {
        return UNTURNED;
    }
    let cosine = dot(from, to);
    let (cosine, to) = match cosine < 0. {
        true => (-cosine, negated(to)),
        false => (cosine, to),
    };
    let (a, b) = if 1. - cosine > single::EPSILON {
        let omega = acos(cosine);
        let sin = omega.sine();
        // Godot computes the first one in double precision.
        let first = ((1. - f64::from(weight)) * f64::from(omega)).sine() / f64::from(sin);
        (first as f32, (weight * omega).sine() / sin)
    } else {
        (1. - weight, weight)
    };
    from_fn(|i| a * from[i] + b * to[i])
}
fn log(q: V4) -> V4 {
    let [x, y, z] = match f64::from(q[3].abs()) > 1. - EPSILON {
        true => vector_part(q).map(|c| c * 2.),
        false => times(axis(q), 2. * acos(q[3])),
    };
    [x, y, z, 0.]
}
fn exp(q: V4) -> V4 {
    let v = vector_part(q);
    let theta = length(v);
    let v = normalized(v);
    if f64::from(theta) < EPSILON || !is_normalized(v) {
        return UNTURNED;
    }
    quaternion_from_axis(v, theta)
}

fn quaternion(q: V4, name: &str, a: Args) -> Result<Option<Value>> {
    let t = T::Quaternion;
    Ok(Some(match name {
        "length" => real(length(q)),
        "length_squared" => real(dot(q, q)),
        "normalized" => value(t, divided(q, length(q))),
        "is_normalized" => Value::Bool(is_normalized(q)),
        "is_equal_approx" => all_near(q, a.parts(0)?),
        "is_finite" => Value::Bool(is_finite(q)),
        "inverse" => value(t, inverse(q)),
        "log" => value(t, log(q)),
        "exp" => value(t, exp(q)),
        "dot" => real(dot(q, a.parts(0)?)),
        "angle_to" => {
            let d = dot(q, a.parts(0)?);
            real(acos(d * d * 2. - 1.))
        }
        "get_axis" => vector3(axis(q)),
        "get_angle" => real(2. * acos(q[3])),
        "get_euler" => vector3(match check_quaternion(q, "", "") {
            true => basis_of(q).to_euler(a.int_or(0, YXZ)?)?,
            false => [0.; 3],
        }),
        "slerp" => value(t, slerp(q, a.parts(0)?, a.real(1)?)),
        "slerpni" => {
            let (to, weight) = (a.parts(0)?, a.real(1)?);
            if !check_ends(q, to, "p_to.") {
                return Ok(Some(value(t, UNTURNED)));
            }
            let d = dot(q, to);
            if d.abs() > 0.9999 {
                return Ok(Some(value(t, q)));
            }
            let theta = acos(d);
            let s = 1. / theta.sine();
            let new = (weight * theta).sine() * s;
            let old = ((1. - weight) * theta).sine() * s;
            value(t, from_fn::<_, 4, _>(|i| old * q[i] + new * to[i]))
        }
        "spherical_cubic_interpolate" | "spherical_cubic_interpolate_in_time" => {
            let to: V4 = a.parts(0)?;
            let weight = a.real(3)?;
            if !check_ends(q, to, "p_b.") {
                return Ok(Some(value(t, UNTURNED)));
            }
            // Each on the side of the sphere that is the nearest.
            let [from, pre, to, post] =
                [q, a.parts(1)?, to, a.parts(2)?].map(|q| rotation_of(&basis_of(q)));
            let flip = |q: V4, flips: bool| if flips { negated(q) } else { q };
            let pre = flip(pre, dot(from, pre).is_sign_negative());
            let flipped = dot(from, to).is_sign_negative();
            let to = flip(to, flipped);
            let d = dot(to, post);
            let post = flip(
                post,
                if flipped {
                    d <= 0.
                } else {
                    d.is_sign_negative()
                },
            );
            let blend = slerp(from, to, weight);
            let blend = divided(blend, length(blend));
            let [from, to, pre, post] =
                [from, to, pre, post].map(|q| log(multiplied(inverse(blend), q)));
            let times = match name.ends_with("in_time") {
                true => Some([a.real(4)?, a.real(5)?, a.real(6)?]),
                false => None,
            };
            let between = |i: usize| match times {
                Some([to_t, pre_t, post_t]) => single::cubic_interpolate_in_time(
                    from[i], to[i], pre[i], post[i], weight, to_t, pre_t, post_t,
                ),
                None => single::cubic_interpolate(from[i], to[i], pre[i], post[i], weight),
            };
            let between = [between(0), between(1), between(2), 0.];
            value(t, multiplied(blend, exp(between)))
        }
        _ => return Ok(None),
    }))
}

// ---- Planes ----

/// A normal, then a distance.
fn split_plane(p: V4) -> (V3, f32) {
    ([p[0], p[1], p[2]], p[3])
}
fn join_plane(normal: V3, d: f32) -> V4 {
    [normal[0], normal[1], normal[2], d]
}
fn normalized_plane(p: V4) -> V4 {
    if !is_finite(p) {
        warn("Plane cannot be normalized, the distance and the normal should be finite.");
    }
    let l = length(split_plane(p).0);
    if l == 0. { [0.; 4] } else { over(p, l) }
}
pub fn plane_through(normal: V3, point: V3) -> V4 {
    join_plane(normal, dot(normal, point))
}
pub fn plane_of_points(a: V3, b: V3, c: V3) -> V4 {
    plane_through(normalized(cross(sub(a, c), sub(a, b))), a)
}
fn distance(p: V4, point: V3) -> f32 {
    let (normal, d) = split_plane(p);
    dot(normal, point) - d
}

fn plane(p: V4, name: &str, a: Args) -> Result<Option<Value>> {
    let (normal, d) = split_plane(p);
    let found = |at: Option<V3>| at.map_or(Value::Nil, vector3);
    Ok(Some(match name {
        "normalized" => value(T::Plane, normalized_plane(p)),
        "get_center" => vector3(times(normal, d)),
        "is_equal_approx" => all_near(p, a.parts(0)?),
        "is_finite" => Value::Bool(is_finite(p)),
        "is_point_over" => Value::Bool(dot(normal, a.parts(0)?) > d),
        "distance_to" => real(distance(p, a.parts(0)?)),
        "has_point" => {
            Value::Bool(distance(p, a.parts(0)?).abs() <= a.real_or(1, single::EPSILON)?)
        }
        "project" => {
            let point = a.parts(0)?;
            vector3(sub(point, times(normal, distance(p, point))))
        }
        "intersect_3" => {
            let (second, d2) = split_plane(a.parts(0)?);
            let (third, d3) = split_plane(a.parts(1)?);
            let turn = cross(normal, second);
            let by = dot(turn, third);
            let at = || {
                let sum = add(
                    times(cross(second, third), d),
                    times(cross(third, normal), d2),
                );
                over(add(sum, times(turn, d3)), by)
            };
            found((!none(by)).then(at))
        }
        "intersects_ray" | "intersects_segment" => {
            let ray = name == "intersects_ray";
            let (from, to): (V3, V3) = (a.parts(0)?, a.parts(1)?);
            let way = if ray { to } else { sub(from, to) };
            let by = dot(normal, way);
            if none(by) {
                return Ok(Some(Value::Nil));
            }
            let at = (dot(normal, from) - d) / by;
            let outside = match ray {
                true => at > single::EPSILON,
                false => at < -single::EPSILON || at > 1. + single::EPSILON,
            };
            found((!outside).then(|| add(from, times(way, -at))))
        }
        _ => return Ok(None),
    }))
}

// ---- Boxes ----

type Box3 = [V3; 2];

fn split_box(c: [f32; 6]) -> Box3 {
    [[c[0], c[1], c[2]], [c[3], c[4], c[5]]]
}
fn box_value([at, size]: Box3) -> Value {
    value(T::Aabb, at.into_iter().chain(size))
}
fn expand_box([at, size]: Box3, to: V3) -> Box3 {
    vectors::check_box(&[&size]);
    vectors::expanded(at, size, to)
}
/// The corner whose place has a bit for each axis, x being the highest.
fn corner([at, size]: Box3, place: usize) -> V3 {
    from_fn(|i| match place >> (2 - i) & 1 {
        0 => at[i],
        _ => at[i] + size[i],
    })
}
/// The place of the longest or the shortest side.
fn side(size: V3, longest: bool) -> usize {
    (1..3).fold(0, |best, i| {
        let better = match longest {
            true => size[i] > size[best],
            false => size[i] < size[best],
        };
        if better { i } else { best }
    })
}
/// Where a segment enters a box.
fn enter([at, size]: Box3, from: V3, to: V3) -> Option<V3> {
    vectors::check_box(&[&size]);
    let (mut min, mut max) = (0f32, 1f32);
    for i in 0..3 {
        let (begin, end) = (at[i], at[i] + size[i]);
        let length = to[i] - from[i];
        let (low, high) = if from[i] < to[i] {
            if from[i] > end || to[i] < begin {
                return None;
            }
            (
                (from[i] < begin).then(|| (begin - from[i]) / length),
                (to[i] > end).then(|| (end - from[i]) / length),
            )
        } else {
            if to[i] > end || from[i] < begin {
                return None;
            }
            (
                (from[i] > end).then(|| (end - from[i]) / length),
                (to[i] < begin).then(|| (begin - from[i]) / length),
            )
        };
        min = single::max(low.unwrap_or(0.), min);
        max = single::min(high.unwrap_or(1.), max);
        if max < min {
            return None;
        }
    }
    Some(add(from, times(sub(to, from), min)))
}
/// Where a ray enters a box, or its start when it is inside.
fn hit([at, size]: Box3, from: V3, way: V3) -> Option<V3> {
    vectors::check_box(&[&size]);
    let end = add(at, size);
    let (mut min, mut max) = (-1e20f32, 1e20f32);
    let mut axis = 0;
    for i in 0..3 {
        if way[i] == 0. {
            if from[i] < at[i] || from[i] > end[i] {
                return None;
            }
            continue;
        }
        let (t1, t2) = ((at[i] - from[i]) / way[i], (end[i] - from[i]) / way[i]);
        let (t1, t2) = if t1 > t2 { (t2, t1) } else { (t1, t2) };
        if t1 >= min {
            min = t1;
            axis = i;
        }
        if t2 < max {
            if t2 < 0. {
                return None;
            }
            max = t2;
        }
        if min > max {
            return None;
        }
    }
    if min < 0. {
        return Some(from);
    }
    let mut point = add(from, times(way, min));
    point[axis] = if way[axis] >= 0. { at[axis] } else { end[axis] };
    Some(point)
}

fn aabb(c: [f32; 6], name: &str, a: Args) -> Result<Option<Value>> {
    let whole = split_box(c);
    let [at, size] = whole;
    let end = add(at, size);
    let low = |a: V3, b: V3| -> V3 { from_fn(|i| if a[i] < b[i] { a[i] } else { b[i] }) };
    let high = |a: V3, b: V3| -> V3 { from_fn(|i| if a[i] > b[i] { a[i] } else { b[i] }) };
    // Another box, by its two ends.
    let other = || -> Result<Box3> {
        let [from, by] = split_box(a.parts(0)?);
        vectors::check_box(&[&size, &by]);
        Ok([from, add(from, by)])
    };
    let found = |at: Option<V3>| at.map_or(Value::Nil, vector3);
    Ok(Some(match name {
        "abs" => box_value([
            add(at, size.map(|c| single::min(c, 0.))),
            size.map(f32::abs),
        ]),
        "get_center" => vector3(add(at, times(size, 0.5))),
        "get_volume" => real(size[0] * size[1] * size[2]),
        "has_volume" => Value::Bool(size.iter().all(|c| *c > 0.)),
        "has_surface" => Value::Bool(size.iter().any(|c| *c > 0.)),
        "has_point" => {
            vectors::check_box(&[&size]);
            let p: V3 = a.parts(0)?;
            Value::Bool((0..3).all(|i| !(p[i] < at[i]) && !(p[i] > end[i])))
        }
        "is_equal_approx" => all_near(c, a.parts(0)?),
        "is_finite" => Value::Bool(is_finite(c)),
        "intersects" => {
            let [from, to] = other()?;
            Value::Bool((0..3).all(|i| !(at[i] >= to[i]) && !(end[i] <= from[i])))
        }
        "encloses" => {
            let [from, to] = other()?;
            Value::Bool((0..3).all(|i| at[i] <= from[i] && end[i] >= to[i]))
        }
        "intersects_plane" => {
            let plane = a.parts(0)?;
            let over = (0..8).filter(|i| distance(plane, corner(whole, *i)) > 0.);
            Value::Bool((1..8).contains(&over.count()))
        }
        "intersection" => {
            let [from, to] = other()?;
            if (0..3).any(|i| at[i] > to[i] || end[i] < from[i]) {
                return Ok(Some(box_value([[0.; 3]; 2])));
            }
            let begin = high(at, from);
            box_value([begin, sub(low(end, to), begin)])
        }
        "merge" => {
            let [from, to] = other()?;
            let begin = low(at, from);
            box_value([begin, sub(high(end, to), begin)])
        }
        "expand" => box_value(expand_box(whole, a.parts(0)?)),
        "grow" => {
            let by = a.real(0)?;
            box_value([at.map(|c| c - by), size.map(|c| c + 2. * by)])
        }
        "get_support" => {
            let towards: V3 = a.parts(0)?;
            vector3(from_fn(|i| if towards[i] > 0. { end[i] } else { at[i] }))
        }
        "get_endpoint" => vector3(match usize::try_from(a.int(0)?) {
            Ok(place @ 0..8) => corner(whole, place),
            _ => refused([0.; 3], "Method/function failed. Returning: Vector3()", "")?,
        }),
        _ if name.starts_with("get_longest_axis") || name.starts_with("get_shortest_axis") => {
            let place = side(size, name.starts_with("get_longest"));
            match name {
                _ if name.ends_with("_index") => Value::Int(place as i64),
                _ if name.ends_with("_size") => real(size[place]),
                _ => vector3(from_fn(|i| if i == place { 1. } else { 0. })),
            }
        }
        "intersects_segment" => found(enter(whole, a.parts(0)?, a.parts(1)?)),
        "intersects_ray" => found(hit(whole, a.parts(0)?, a.parts(1)?)),
        _ => return Ok(None),
    }))
}

// ---- Transforms ----

fn basis(b: Basis, name: &str, a: Args) -> Result<Option<Value>> {
    let rows = |b: &Basis| -> [f32; 9] { from_fn(|i| b.0[i / 3][i % 3]) };
    let column = |c: usize| -> Result<Value> { Ok(real(dot(b.column(c), a.parts(0)?))) };
    let b = match name {
        "inverse" => b.inverse()?,
        "transposed" => b.transposed(),
        "orthonormalized" => b.orthonormalized(),
        "rotated" => Basis::from_axis(a.parts(0)?, a.real(1)?)?.times(&b),
        "scaled" => b.scaled(a.parts(0)?),
        "scaled_local" => b.scaled_local(a.parts(0)?),
        "slerp" => {
            let (to, weight) = (Basis::from_value(&a.0[0])?, a.real(1)?);
            let mut turned = basis_of(slerp(quaternion_of(&b), quaternion_of(&to), weight));
            for (i, row) in turned.0.iter_mut().enumerate() {
                *row = times(*row, single::lerp(length(b.0[i]), length(to.0[i]), weight));
            }
            turned
        }
        _ => {
            return Ok(Some(match name {
                "determinant" => real(b.determinant()),
                "get_scale" => vector3(b.scale()),
                "get_euler" => vector3(b.to_euler(a.int_or(0, YXZ)?)?),
                "get_rotation_quaternion" => value(T::Quaternion, rotation_of(&b)),
                "tdotx" => column(0)?,
                "tdoty" => column(1)?,
                "tdotz" => column(2)?,
                "is_conformal" => Value::Bool(b.is_conformal()),
                "is_orthonormal" => Value::Bool(b.is_orthonormal()),
                "is_finite" => Value::Bool(is_finite(rows(&b))),
                "is_equal_approx" => all_near(rows(&b), rows(&Basis::from_value(&a.0[0])?)),
                _ => return Ok(None),
            }));
        }
    };
    Ok(Some(b.to_value()))
}

fn transform2(t: Transform2, name: &str, a: Args) -> Result<Option<Value>> {
    let [x, y, origin] = t.0;
    let turned = |angle: f32| {
        Transform2([
            [angle.cosine(), angle.sine()],
            [-angle.sine(), angle.cosine()],
            [0.; 2],
        ])
    };
    let t = match name {
        "affine_inverse" => t.inverse()?,
        "inverse" => {
            let mut flat = Transform2([[x[0], y[0]], [x[1], y[1]], [0.; 2]]);
            flat.0[2] = flat.basis(negated(origin));
            flat
        }
        "orthonormalized" => {
            let x = normalized(x);
            Transform2([x, normalized(sub(y, times(x, dot(x, y)))), origin])
        }
        "rotated" => turned(a.real(0)?).times(&t),
        "rotated_local" => t.times(&turned(a.real(0)?)),
        "scaled" => {
            let by: V2 = a.parts(0)?;
            Transform2(t.0.map(|c| [c[0] * by[0], c[1] * by[1]]))
        }
        "scaled_local" => {
            let by: V2 = a.parts(0)?;
            Transform2([times(x, by[0]), times(y, by[1]), origin])
        }
        "translated" => Transform2([x, y, add(origin, a.parts(0)?)]),
        "translated_local" => Transform2([x, y, add(origin, t.basis(a.parts(0)?))]),
        "looking_at" => {
            let target = match a.0 {
                [] => [0.; 2],
                _ => a.parts(0)?,
            };
            let mut looking = turned(t.rotation());
            looking.0[2] = origin;
            let seen = t.inverse()?.apply(target);
            let scale = t.scale();
            let [x, y] = [seen[0] * scale[0], seen[1] * scale[1]];
            looking.set_rotation(looking.rotation() + y.arctangent2(x));
            looking
        }
        "interpolate_with" => {
            let (to, weight) = (Transform2::from_value(&a.0[0])?, a.real(1)?);
            let angle = single::lerp_angle(t.rotation(), to.rotation(), weight);
            let scale = lerp(t.scale(), to.scale(), weight);
            let skew = single::lerp_angle(t.skew(), to.skew(), weight);
            Transform2::from_parts(angle, scale, skew, lerp(origin, to.0[2], weight))
        }
        _ => {
            return Ok(Some(match name {
                "get_rotation" => real(t.rotation()),
                "get_origin" => vector2(origin),
                "get_scale" => vector2(t.scale()),
                "get_skew" => real(t.skew()),
                "determinant" => real(t.determinant()),
                "basis_xform" => vector2(t.basis(a.parts(0)?)),
                "basis_xform_inv" => {
                    let v = a.parts(0)?;
                    vector2([dot(x, v), dot(y, v)])
                }
                "is_conformal" => Value::Bool(
                    (near(x[0], y[1]) && near(x[1], -y[0]))
                        || (near(x[0], -y[1]) && near(x[1], y[0])),
                ),
                "is_finite" => Value::Bool(t.0.iter().all(|c| is_finite(*c))),
                "is_equal_approx" => {
                    let to = Transform2::from_value(&a.0[0])?;
                    Value::Bool((0..3).all(|i| vectors::is_equal_approx(t.0[i], to.0[i])))
                }
                _ => return Ok(None),
            }));
        }
    };
    Ok(Some(t.to_value()))
}

fn transform3(t: Transform3, name: &str, a: Args) -> Result<Option<Value>> {
    let Transform3 { basis: b, origin } = t;
    let axis = || Basis::from_axis(a.parts(0)?, a.real(1)?);
    let (basis, origin) = match name {
        "affine_inverse" => return Ok(Some(t.inverse()?.to_value())),
        "inverse" => {
            let b = b.transposed();
            (b, b.apply(negated(origin)))
        }
        "orthonormalized" => (b.orthonormalized(), origin),
        "rotated" => {
            let by = axis()?;
            (by.times(&b), by.apply(origin))
        }
        "rotated_local" => (b.times(&axis()?), origin),
        "scaled" => {
            let by: V3 = a.parts(0)?;
            (b.scaled(by), from_fn(|i| origin[i] * by[i]))
        }
        "scaled_local" => (b.scaled_local(a.parts(0)?), origin),
        "translated" => (b, add(origin, a.parts(0)?)),
        "translated_local" => (b, add(origin, b.apply(a.parts(0)?))),
        "looking_at" => {
            let target = a.parts(0)?;
            let up = match a.0 {
                [_] => [0., 1., 0.],
                _ => a.parts(1)?,
            };
            if vectors::is_equal_approx(origin, target) {
                return refused(
                    Some(Transform3::IDENTITY.to_value()),
                    "Condition \"origin.is_equal_approx(p_target)\" is true. Returning: Transform3D()",
                    "The transform's origin and target can't be equal.",
                );
            }
            (
                Basis::looking_at(sub(target, origin), up, a.flag(2))?,
                origin,
            )
        }
        "interpolate_with" => {
            let (to, weight) = (Transform3::from_value(&a.0[0])?, a.real(1)?);
            let turned = slerp(rotation_of(&b), rotation_of(&to.basis), weight);
            let scale = lerp(b.scale(), to.basis.scale(), weight);
            let turned = basis_of(divided(turned, length(turned)));
            (
                turned.times(&Basis::diagonal(scale)),
                lerp(origin, to.origin, weight),
            )
        }
        "is_finite" => {
            let finite = b.0.iter().all(|r| is_finite(*r)) && is_finite(origin);
            return Ok(Some(Value::Bool(finite)));
        }
        "is_equal_approx" => {
            let to = Transform3::from_value(&a.0[0])?;
            let rows = (0..3).all(|i| vectors::is_equal_approx(b.0[i], to.basis.0[i]));
            let same = rows && vectors::is_equal_approx(origin, to.origin);
            return Ok(Some(Value::Bool(same)));
        }
        _ => return Ok(None),
    };
    Ok(Some(Transform3 { basis, origin }.to_value()))
}

// ---- Projections ----

type Columns = [V4; 4];

const IDENTITY: Columns = [
    [1., 0., 0., 0.],
    [0., 1., 0., 0.],
    [0., 0., 1., 0.],
    [0., 0., 0., 1.],
];

fn split_projection(c: [f32; 16]) -> Columns {
    from_fn(|i| from_fn(|j| c[i * 4 + j]))
}
fn projection_value(c: Columns) -> Value {
    value(T::Projection, c.into_iter().flatten())
}
fn project(c: &Columns, v: V4) -> V4 {
    from_fn(|r| c[0][r] * v[0] + c[1][r] * v[1] + c[2][r] * v[2] + c[3][r] * v[3])
}
fn projections(a: &Columns, b: &Columns) -> Columns {
    b.map(|column| project(a, column))
}
fn far(c: &Columns) -> f32 {
    (c[3][3] - c[3][2]) / (c[2][3] - c[2][2])
}
fn near_end(c: &Columns) -> f32 {
    (c[3][3] + c[3][2]) / (c[2][3] + c[2][2])
}
fn fovy(fovx: f32, aspect: f32) -> f32 {
    let half = (f64::from(fovx.to_radians_as_godot()) * 0.5).tangent();
    (libm::arctangent(f64::from(aspect) * half) * 2. * (180. / std::f64::consts::PI)) as f32
}

/// Angles in the precision and with the rounding Godot has.
trait Angle {
    fn to_radians_as_godot(self) -> f32;
    fn to_degrees_as_godot(self) -> f32;
}
impl Angle for f32 {
    fn to_radians_as_godot(self) -> f32 {
        self * (PI / 180.)
    }
    fn to_degrees_as_godot(self) -> f32 {
        self * (180. / PI)
    }
}

/// `set_frustum`, which leaves the identity when it refuses its sides.
fn frustum(x: [f32; 2], y: [f32; 2], z: [f32; 2]) -> Columns {
    for (code, wrong) in [
        ("p_right <= p_left", x[1] <= x[0]),
        ("p_top <= p_bottom", y[1] <= y[0]),
        ("p_far <= p_near", z[1] <= z[0]),
    ] {
        if wrong {
            report(&format!("Condition \"{code}\" is true."), "");
            return IDENTITY;
        }
    }
    let ([left, right], [bottom, top], [near, far]) = (x, y, z);
    let (width, height, depth) = (right - left, top - bottom, far - near);
    [
        [2. * near / width, 0., 0., 0.],
        [0., 2. * near / height, 0., 0.],
        [
            (right + left) / width,
            (top + bottom) / height,
            -(far + near) / depth,
            -1.,
        ],
        [0., 0., -2. * far * near / depth, 0.],
    ]
}
fn orthogonal(x: [f32; 2], y: [f32; 2], z: [f32; 2]) -> Columns {
    let ([left, right], [bottom, top], [near, far]) = (x, y, z);
    let mut c = IDENTITY;
    c[0][0] = 2. / (right - left);
    c[1][1] = 2. / (top - bottom);
    c[2][2] = -2. / (far - near);
    c[3] = [
        -((right + left) / (right - left)),
        -((top + bottom) / (top - bottom)),
        -((far + near) / (far - near)),
        1.,
    ];
    c
}

/// The inverse by elimination, with the order of operations of Godot.
fn invert(c: &Columns) -> Result<Columns> {
    let mut rows: [[f32; 8]; 4] = from_fn(|r| {
        from_fn(|i| match i {
            0..4 => c[i][r],
            _ => f32::from(u8::from(i - 4 == r)),
        })
    });
    for k in 0..4 {
        for r in (k + 1..4).rev() {
            if rows[r][k].abs() > rows[r - 1][k].abs() {
                rows.swap(r, r - 1);
            }
        }
        if rows[k][k] == 0. {
            let code = format!("Condition \"0.0 == r{k}[{k}]\" is true.");
            return refused(*c, &code, "");
        }
        let pivot = rows[k];
        for row in rows.iter_mut().skip(k + 1) {
            let m = row[k] / pivot[k];
            for i in k + 1..8 {
                // Godot skips the zeros of the right half, but not for the last.
                if i < 4 || k == 2 || pivot[i] != 0. {
                    row[i] -= m * pivot[i];
                }
            }
        }
    }
    let s = 1. / rows[3][3];
    for v in &mut rows[3][4..] {
        *v *= s;
    }
    for k in (1..4).rev() {
        let below = rows[k];
        // The row above is complete, and the others only lose this unknown.
        let m = rows[k - 1][k];
        let s = 1. / rows[k - 1][k - 1];
        for (v, b) in rows[k - 1][4..].iter_mut().zip(&below[4..]) {
            *v = s * (*v - b * m);
        }
        for row in rows.iter_mut().take(k - 1) {
            let m = row[k];
            for (v, b) in row[4..].iter_mut().zip(&below[4..]) {
                *v -= b * m;
            }
        }
    }
    Ok(from_fn(|column| from_fn(|r| rows[r][4 + column])))
}

fn projection(c: Columns, name: &str, a: Args) -> Result<Option<Value>> {
    let extents = |depth: f32| {
        let w = -depth * c[2][3] + c[3][3];
        vector2([w / c[0][0], w / c[1][1]])
    };
    let mut made = c;
    match name {
        "inverse" => made = invert(&c)?,
        "flipped_y" => made[1] = negated(c[1]),
        "jitter_offseted" => {
            let by: V2 = a.parts(0)?;
            made[3][0] += by[0];
            made[3][1] += by[1];
        }
        "perspective_znear_adjusted" => {
            let (far, near) = (far(&c), a.real(0)?);
            made[2][2] = -(far + near) / (far - near);
            made[3][2] = -2. * near * far / (far - near);
        }
        _ => {
            return Ok(Some(match name {
                "determinant" => real(determinant(&c)),
                "get_projection_plane" => {
                    let (axis, sign) = match a.int(0)? {
                        0 => (2, 1.),
                        1 => (2, -1.),
                        2 => (0, 1.),
                        3 => (1, -1.),
                        4 => (0, -1.),
                        5 => (1, 1.),
                        _ => return Ok(Some(value(T::Plane, [0.; 4]))),
                    };
                    let [x, y, z, d] = c.map(|column| column[3] + sign * column[axis]);
                    value(T::Plane, normalized_plane([-x, -y, -z, d]))
                }
                "get_z_far" => real(far(&c)),
                "get_z_near" => real(near_end(&c)),
                "get_aspect" => real(c[1][1] / c[0][0]),
                "get_fov" => {
                    let turn = |by: f32| (c[2][0] + by).arctangent2(c[0][0]);
                    let angle = match c[2][0] == 0. {
                        true => 2. * 1f32.arctangent2(c[0][0]),
                        false => turn(1.) - turn(-1.),
                    };
                    real(angle.to_degrees_as_godot())
                }
                "is_orthogonal" => Value::Bool(c[2][3] == 0.),
                "get_viewport_half_extents" => extents(near_end(&c)),
                "get_far_plane_half_extents" => extents(far(&c)),
                "get_pixels_per_meter" => {
                    let width = 2. * (-near_end(&c) * c[2][3] + c[3][3]) / c[0][0];
                    Value::Int(to_i32((a.int(0)? as i32 as f32 / width).into()).into())
                }
                "get_lod_multiplier" => real(2. / c[0][0]),
                _ => return Ok(None),
            }));
        }
    }
    Ok(Some(projection_value(made)))
}
fn determinant(c: &Columns) -> f32 {
    // The products Godot adds and subtracts in turn.
    let terms = [
        [3, 2, 1, 0],
        [2, 3, 1, 0],
        [3, 1, 2, 0],
        [1, 3, 2, 0],
        [2, 1, 3, 0],
        [1, 2, 3, 0],
        [3, 2, 0, 1],
        [2, 3, 0, 1],
        [3, 0, 2, 1],
        [0, 3, 2, 1],
        [2, 0, 3, 1],
        [0, 2, 3, 1],
        [3, 1, 0, 2],
        [1, 3, 0, 2],
        [3, 0, 1, 2],
        [0, 3, 1, 2],
        [1, 0, 3, 2],
        [0, 1, 3, 2],
        [2, 1, 0, 3],
        [1, 2, 0, 3],
        [2, 0, 1, 3],
        [0, 2, 1, 3],
        [1, 0, 2, 3],
        [0, 1, 2, 3],
    ];
    let product = |p: [usize; 4]| c[0][p[0]] * c[1][p[1]] * c[2][p[2]] * c[3][p[3]];
    let mut sum = product(terms[0]);
    for (i, term) in terms.into_iter().enumerate().skip(1) {
        // + - - + + - then the opposite, and again.
        match (i % 6, i / 6 % 2) {
            (0 | 3 | 4, 0) | (1 | 2 | 5, 1) => sum += product(term),
            _ => sum -= product(term),
        }
    }
    sum
}

fn make_projection(name: &str, a: Args) -> Result<Option<Value>> {
    let double = f64::from;
    Ok(Some(projection_value(match name {
        "get_fovy" => return Ok(Some(real(fovy(a.real(0)?, a.real(1)?)))),
        "create_depth_correction" => {
            let mut c = IDENTITY;
            c[1][1] = if a.flag(0) { -1. } else { 1. };
            // Depth goes from 1 to 0 instead of -1 to 1.
            c[2][2] = -0.5;
            c[3][2] = 0.5;
            c
        }
        "create_light_atlas_rect" => {
            let r: V4 = a.parts(0)?;
            let mut c = IDENTITY;
            c[0][0] = r[2];
            c[1][1] = r[3];
            c[3][0] = r[0];
            c[3][1] = r[1];
            c
        }
        "create_perspective" | "create_perspective_hmd" => {
            let (mut fov, aspect, z_near, z_far) = (a.real(0)?, a.real(1)?, a.real(2)?, a.real(3)?);
            if a.flag(4) {
                fov = fovy(fov, 1. / aspect);
            }
            let radians = double(fov) / 2. * (std::f64::consts::PI / 180.);
            if name == "create_perspective" {
                let radians = radians as f32;
                let (depth, sine) = (z_far - z_near, radians.sine());
                if depth == 0. || sine == 0. || aspect == 0. {
                    return Ok(Some(projection_value(IDENTITY)));
                }
                let cotangent = radians.cosine() / sine;
                let mut c = IDENTITY;
                c[0][0] = cotangent / aspect;
                c[1][1] = cotangent;
                c[2][2] = -(z_far + z_near) / depth;
                c[2][3] = -1.;
                c[3][2] = -2. * z_near * z_far / depth;
                c[3][3] = 0.;
                c
            } else {
                let (eye, apart, converge) = (a.int(5)? as i32, a.real(6)?, a.real(7)?);
                let top = (double(z_near) * radians.tangent()) as f32;
                let right = top * aspect;
                let shift = (double(apart) / 2. * double(z_near) / double(converge)) as f32;
                let (x, moved) = match eye {
                    1 => ([-right + shift, right + shift], apart / 2.),
                    2 => ([-right - shift, right - shift], -apart / 2.),
                    _ => ([-right, right], 0.),
                };
                let mut eye = IDENTITY;
                eye[3][0] = moved;
                projections(&frustum(x, [-top, top], [z_near, z_far]), &eye)
            }
        }
        "create_for_hmd" => {
            let eye = a.int(0)? as i32;
            let [aspect, apart, width, lens, oversample, z_near, z_far] = [
                a.real(1)?,
                a.real(2)?,
                a.real(3)?,
                a.real(4)?,
                a.real(5)?,
                a.real(6)?,
                a.real(7)?,
            ];
            let lens = double(lens);
            let f1 = (double(apart) * 0.5 / lens) as f32;
            let f2 = (double(width - apart) * 0.5 / lens) as f32;
            let f3 = (double(width) / 4. / lens) as f32;
            let more = (double(f1 + f2) * (double(oversample) - 1.) / 2.) as f32;
            let (f1, f2) = (f1 + more, f2 + more);
            let f3 = f3 * oversample / aspect;
            let (left, right) = match eye {
                1 => (f2, f1),
                2 => (f1, f2),
                _ => return Ok(Some(projection_value(IDENTITY))),
            };
            frustum(
                [-left * z_near, right * z_near],
                [-f3 * z_near, f3 * z_near],
                [z_near, z_far],
            )
        }
        "create_orthogonal" | "create_frustum" => {
            let make = match name {
                "create_orthogonal" => orthogonal,
                _ => frustum,
            };
            make(
                [a.real(0)?, a.real(1)?],
                [a.real(2)?, a.real(3)?],
                [a.real(4)?, a.real(5)?],
            )
        }
        "create_orthogonal_aspect" | "create_frustum_aspect" => {
            let (mut size, aspect) = (a.real(0)?, a.real(1)?);
            let flat = name == "create_orthogonal_aspect";
            let at = if flat { 2 } else { 3 };
            let depth = [a.real(at)?, a.real(at + 1)?];
            if !a.flag(at + 2) {
                size *= aspect;
            }
            let (x, y) = (size / 2., size / aspect / 2.);
            if flat {
                orthogonal([-x, x], [-y, y], depth)
            } else {
                let by: V2 = a.parts(2)?;
                frustum([-x + by[0], x + by[0]], [-y + by[1], y + by[1]], depth)
            }
        }
        "create_fit_aabb" => {
            let [low, size] = split_box(a.parts(0)?);
            let high = add(low, size);
            let mut c = IDENTITY;
            for i in 0..3 {
                c[i][i] = 2. / (high[i] - low[i]);
                c[3][i] = -(high[i] + low[i]) / (high[i] - low[i]);
            }
            c
        }
        _ => return Ok(None),
    })))
}

// ---- Operators ----

/// A matrix times a vector, a box, a plane, a rectangle or another matrix, or
/// one of them times the inverse of a matrix. `None` without such a product.
pub fn product(left: &Value, right: &Value) -> Result<Option<Value>> {
    let (t, u) = (left.kind(), right.kind());
    let each = |points: &Arr, by: &dyn Fn(&Value) -> Result<Option<Value>>| {
        let mut moved = vec![];
        for point in points.items.borrow().iter() {
            moved.extend(by(point)?);
        }
        Ok::<_, anyhow::Error>(array(moved))
    };
    match (left, right) {
        (_, Value::Packed(_, points))
            if let (T::Transform2D, T::PackedVector2Array)
            | (T::Transform3D, T::PackedVector3Array) = (t, u) =>
        {
            return each(points, &|p| product(left, p))?.cast(u).map(Some);
        }
        (Value::Packed(_, points), _)
            if let (T::PackedVector2Array, T::Transform2D)
            | (T::PackedVector3Array, T::Transform3D) = (t, u) =>
        {
            return each(points, &|p| product(p, right))?.cast(t).map(Some);
        }
        _ => {}
    }
    Ok(Some(match (t, u) {
        (T::Transform2D, T::Transform2D) => Transform2::from_value(left)?
            .times(&Transform2::from_value(right)?)
            .to_value(),
        (T::Transform2D, T::Vector2) => vector2(Transform2::from_value(left)?.apply(parts(right)?)),
        (T::Vector2, T::Transform2D) => {
            vector2(Transform2::from_value(right)?.apply_inverse(parts(left)?))
        }
        (T::Transform2D, T::Rect2) => {
            let (m, r): (_, V4) = (Transform2::from_value(left)?, parts(right)?);
            let at = m.apply([r[0], r[1]]);
            let (x, y) = (times(m.0[0], r[2]), times(m.0[1], r[3]));
            rect_around(at, [add(at, x), add(at, y), add(add(at, x), y)])
        }
        (T::Rect2, T::Transform2D) => {
            let (m, r): (_, V4) = (Transform2::from_value(right)?, parts(left)?);
            let ends = [
                [r[0], r[1]],
                [r[0], r[1] + r[3]],
                [r[0] + r[2], r[1] + r[3]],
                [r[0] + r[2], r[1]],
            ];
            let [first, rest @ ..] = ends.map(|v| m.apply_inverse(v));
            rect_around(first, rest)
        }
        (T::Basis, T::Basis) => Basis::from_value(left)?
            .times(&Basis::from_value(right)?)
            .to_value(),
        (T::Basis, T::Vector3) => vector3(Basis::from_value(left)?.apply(parts(right)?)),
        (T::Vector3, T::Basis) => {
            vector3(Basis::from_value(right)?.transposed().apply(parts(left)?))
        }
        (T::Transform3D, T::Transform3D) => Transform3::from_value(left)?
            .times(&Transform3::from_value(right)?)
            .to_value(),
        (T::Transform3D, T::Vector3) => vector3(Transform3::from_value(left)?.apply(parts(right)?)),
        (T::Vector3, T::Transform3D) => {
            vector3(Transform3::from_value(right)?.apply_inverse(parts(left)?))
        }
        (T::Transform3D, T::Aabb) => {
            let m = Transform3::from_value(left)?;
            let [low, size] = split_box(parts(right)?);
            let high = add(low, size);
            let (mut from, mut to) = (m.origin, m.origin);
            for i in 0..3 {
                for j in 0..3 {
                    let (e, f) = (m.basis.0[i][j] * low[j], m.basis.0[i][j] * high[j]);
                    let (e, f) = if e < f { (e, f) } else { (f, e) };
                    from[i] += e;
                    to[i] += f;
                }
            }
            box_value([from, sub(to, from)])
        }
        (T::Aabb, T::Transform3D) => {
            let m = Transform3::from_value(right)?;
            let of = split_box(parts(left)?);
            let first = [m.apply_inverse(corner(of, 7)), [0.; 3]];
            let rest = (0..7).rev().map(|i| m.apply_inverse(corner(of, i)));
            box_value(rest.fold(first, expand_box))
        }
        (T::Transform3D, T::Plane) => {
            let m = Transform3::from_value(left)?;
            let turn = m.basis.inverse()?.transposed();
            value(u, moved_plane(parts(right)?, &m, &turn))
        }
        (T::Plane, T::Transform3D) => {
            let m = Transform3::from_value(right)?;
            value(
                t,
                moved_plane(parts(left)?, &m.inverse()?, &m.basis.transposed()),
            )
        }
        (T::Quaternion, T::Quaternion) => value(t, multiplied(parts(left)?, parts(right)?)),
        (T::Quaternion, T::Vector3) => vector3(turned(parts(left)?, parts(right)?)),
        (T::Vector3, T::Quaternion) => vector3(turned(inverse(parts(right)?), parts(left)?)),
        (T::Projection, T::Projection) => projection_value(projections(
            &split_projection(parts(left)?),
            &split_projection(parts(right)?),
        )),
        (T::Projection, T::Vector4) => {
            value(u, project(&split_projection(parts(left)?), parts(right)?))
        }
        (T::Vector4, T::Projection) => {
            let v = parts(left)?;
            value(t, split_projection(parts(right)?).map(|c| dot(c, v)))
        }
        _ => return Ok(None),
    }))
}
fn rect_around(first: V2, rest: [V2; 3]) -> Value {
    let [at, size] = rest
        .into_iter()
        .fold([first, [0.; 2]], vectors::expand_rect);
    value(T::Rect2, [at[0], at[1], size[0], size[1]])
}
fn moved_plane(p: V4, by: &Transform3, turn: &Basis) -> V4 {
    let (normal, d) = split_plane(p);
    plane_through(normalized(turn.apply(normal)), by.apply(times(normal, d)))
}

// ---- What scripts call ----

pub fn method(v: &Value, name: &str, a: Args) -> Result<Option<Value>> {
    match v.kind() {
        T::Quaternion => quaternion(parts(v)?, name, a),
        T::Plane => plane(parts(v)?, name, a),
        T::Aabb => aabb(parts(v)?, name, a),
        T::Basis => basis(Basis::from_value(v)?, name, a),
        T::Transform2D => transform2(Transform2::from_value(v)?, name, a),
        T::Transform3D => transform3(Transform3::from_value(v)?, name, a),
        T::Projection => projection(split_projection(parts(v)?), name, a),
        _ => Ok(None),
    }
}
pub fn static_method(class: &str, name: &str, a: Args) -> Result<Option<Value>> {
    Ok(Some(match (class, name) {
        ("Vector2", "from_angle") => {
            let angle = a.real(0)?;
            vector2([angle.cosine(), angle.sine()])
        }
        ("Vector3", "octahedron_decode") => vector3(vectors::octahedron_decode(a.parts(0)?)),
        ("Quaternion", "from_euler") => value(T::Quaternion, quaternion_from_euler(a.parts(0)?)),
        ("Basis", "from_euler") => Basis::from_euler(a.parts(0)?, a.int_or(1, YXZ)?)?.to_value(),
        ("Basis", "from_scale") => Basis::diagonal(a.parts(0)?).to_value(),
        ("Basis", "looking_at") => {
            let up = match a.0 {
                [_] => [0., 1., 0.],
                _ => a.parts(1)?,
            };
            Basis::looking_at(a.parts(0)?, up, a.flag(2))?.to_value()
        }
        ("Projection", _) => return make_projection(name, a),
        _ => return Ok(None),
    }))
}
