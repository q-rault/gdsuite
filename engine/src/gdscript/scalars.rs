//! The functions of Godot's `math_funcs.h`, in both precisions. Each follows
//! the steps of the original, so that rounding is the same.

use super::libm::{self, Libm};

pub fn acosh(x: f64) -> f64 {
    if x < 1. { 0. } else { libm::inverse_cosh(x) }
}
pub fn atanh(x: f64) -> f64 {
    if x <= -1. {
        f64::NEG_INFINITY
    } else if x >= 1. {
        f64::INFINITY
    } else {
        libm::inverse_tanh(x)
    }
}

/// Conversions to integers. What C++ leaves undefined, out of range, is what
/// the processor does: x86 gives the lowest integer, and others the nearest.
macro_rules! conversion {
    ($name:ident, $t:ident) => {
        pub fn $name(v: f64) -> $t {
            let fits = v > $t::MIN as f64 - 1. && v < -($t::MIN as f64) || v == $t::MIN as f64;
            if cfg!(target_arch = "x86_64") && !fits {
                $t::MIN
            } else {
                v as $t
            }
        }
    };
}
conversion!(to_i32, i32);
conversion!(to_i64, i64);

/// `Math::snapped`, which has no single precision.
pub fn snapped(value: f64, step: f64) -> f64 {
    if step == 0. {
        value
    } else {
        (value / step + 0.5).floor() * step
    }
}

pub fn step_decimals(step: f64) -> i64 {
    let whole = step.abs();
    let decimals = whole - f64::from(whole as i32);
    let limits = [
        0.9999,
        0.09999,
        0.009999,
        0.0009999,
        0.00009999,
        0.000009999,
        0.0000009999,
        0.00000009999,
        0.000000009999,
        0.0000000009999,
    ];
    limits.iter().position(|l| decimals >= *l).unwrap_or(0) as i64
}

pub fn ease(x: f64, curve: f64) -> f64 {
    let x = double::clamp(x, 0., 1.);
    if curve > 0. {
        if curve < 1. {
            1. - (1. - x).power(1. / curve)
        } else {
            x.power(curve)
        }
    } else if curve < 0. {
        if x < 0.5 {
            (x * 2.).power(-curve) * 0.5
        } else {
            (1. - (1. - (x - 0.5) * 2.).power(-curve)) * 0.5 + 0.5
        }
    } else {
        0.
    }
}

pub fn wrapi(value: i64, low: i64, high: i64) -> i64 {
    let range = high.wrapping_sub(low);
    if range == 0 {
        return low;
    }
    let from = value.wrapping_sub(low).wrapping_rem(range);
    low.wrapping_add(from.wrapping_add(range).wrapping_rem(range))
}

pub fn nearest_po2(value: i64) -> i64 {
    let mut x = (value as u64).wrapping_sub(1);
    for shift in [1, 2, 4, 8, 16, 32] {
        x |= x >> shift;
    }
    x.wrapping_add(1) as i64
}

macro_rules! scalars {
    ($name:ident, $t:ident) => {
        pub mod $name {
            use super::super::libm::Libm;
            use std::$t::consts::{PI, TAU};
            pub const EPSILON: $t = 0.00001;

            /// `MIN`, `MAX`, `CLAMP` and `SIGN`, which see NaN in their own way.
            pub fn min(a: $t, b: $t) -> $t {
                if a < b { a } else { b }
            }
            pub fn max(a: $t, b: $t) -> $t {
                if a > b { a } else { b }
            }
            #[allow(clippy::manual_clamp)]
            pub fn clamp(v: $t, low: $t, high: $t) -> $t {
                if v < low {
                    low
                } else if v > high {
                    high
                } else {
                    v
                }
            }
            pub fn sign(v: $t) -> $t {
                if v > 0. {
                    1.
                } else if v < 0. {
                    -1.
                } else {
                    0.
                }
            }

            pub fn fposmod(x: $t, by: $t) -> $t {
                let m = x % by;
                let m = if (m < 0. && by > 0.) || (m > 0. && by < 0.) {
                    m + by
                } else {
                    m
                };
                m + 0.
            }
            pub fn acos(v: $t) -> $t {
                if v < -1. {
                    PI
                } else if v > 1. {
                    0.
                } else {
                    v.arccosine()
                }
            }
            pub fn asin(v: $t) -> $t {
                if v < -1. {
                    -PI / 2.
                } else if v > 1. {
                    PI / 2.
                } else {
                    v.arcsine()
                }
            }
            pub fn is_equal_approx(a: $t, b: $t) -> bool {
                a == b || (a - b).abs() < max(EPSILON * a.abs(), EPSILON)
            }
            pub fn is_zero_approx(v: $t) -> bool {
                v.abs() < EPSILON
            }
            pub fn lerp(from: $t, to: $t, weight: $t) -> $t {
                from + (to - from) * weight
            }

            pub fn cubic_interpolate(from: $t, to: $t, pre: $t, post: $t, weight: $t) -> $t {
                0.5 * ((from * 2.)
                    + (-pre + to) * weight
                    + (2. * pre - 5. * from + 4. * to - post) * (weight * weight)
                    + (-pre + 3. * from - 3. * to + post) * (weight * weight * weight))
            }
            /// The Barry-Goldman method.
            #[allow(clippy::too_many_arguments)]
            pub fn cubic_interpolate_in_time(
                from: $t,
                to: $t,
                pre: $t,
                post: $t,
                weight: $t,
                to_t: $t,
                pre_t: $t,
                post_t: $t,
            ) -> $t {
                let share = |zero: $t, a: $t, b: $t| if b == 0. { zero } else { a / b };
                let t = lerp(0., to_t, weight);
                let a1 = lerp(pre, from, share(0., t - pre_t, -pre_t));
                let a2 = lerp(from, to, share(0.5, t, to_t));
                let a3 = lerp(to, post, share(1., t - to_t, post_t - to_t));
                let b1 = lerp(a1, a2, share(0., t - pre_t, to_t - pre_t));
                let b2 = lerp(a2, a3, share(1., t, post_t));
                lerp(b1, b2, share(0.5, t, to_t))
            }
            pub fn bezier_interpolate(start: $t, a: $t, b: $t, end: $t, t: $t) -> $t {
                let omt = 1. - t;
                let omt2 = omt * omt;
                let omt3 = omt2 * omt;
                let t2 = t * t;
                let t3 = t2 * t;
                start * omt3 + a * omt2 * t * 3. + b * omt * t2 * 3. + end * t3
            }
            pub fn bezier_derivative(start: $t, a: $t, b: $t, end: $t, t: $t) -> $t {
                let omt = 1. - t;
                let omt2 = omt * omt;
                let t2 = t * t;
                (a - start) * 3. * omt2 + (b - a) * 6. * omt * t + (end - b) * 3. * t2
            }
            pub fn angle_difference(from: $t, to: $t) -> $t {
                let difference = (to - from) % TAU;
                (2. * difference) % TAU - difference
            }
            pub fn lerp_angle(from: $t, to: $t, weight: $t) -> $t {
                from + angle_difference(from, to) * weight
            }
        }
    };
}
scalars!(single, f32);
scalars!(double, f64);

/// A global function of real numbers, or `None` when it isn't one.
pub fn real_function(name: &str, n: &[f64]) -> Option<f64> {
    use double::*;
    use std::f64::consts::{PI, TAU};
    // The same angle, less than half a turn from another.
    let near = |to: f64, from: f64| {
        let difference = (to - from) % TAU;
        from + (2. * difference) % TAU - difference
    };
    Some(match (name, n) {
        ("asinh", [x]) => libm::inverse_sinh(*x),
        ("acosh", [x]) => acosh(*x),
        ("atanh", [x]) => atanh(*x),
        ("ease", [x, curve]) => ease(*x, *curve),
        ("cubic_interpolate", [from, to, pre, post, weight]) => {
            cubic_interpolate(*from, *to, *pre, *post, *weight)
        }
        ("cubic_interpolate_angle", [from, to, pre, post, weight]) => {
            let from = from % TAU;
            let to = near(*to, from);
            cubic_interpolate(from, to, near(*pre, from), near(*post, to), *weight)
        }
        ("cubic_interpolate_in_time", [from, to, pre, post, weight, to_t, pre_t, post_t]) => {
            cubic_interpolate_in_time(*from, *to, *pre, *post, *weight, *to_t, *pre_t, *post_t)
        }
        ("cubic_interpolate_angle_in_time", [from, to, pre, post, weight, to_t, pre_t, post_t]) => {
            let from = from % TAU;
            let to = near(*to, from);
            let (pre, post) = (near(*pre, from), near(*post, to));
            cubic_interpolate_in_time(from, to, pre, post, *weight, *to_t, *pre_t, *post_t)
        }
        ("bezier_interpolate", [start, a, b, end, t]) => {
            bezier_interpolate(*start, *a, *b, *end, *t)
        }
        ("bezier_derivative", [start, a, b, end, t]) => bezier_derivative(*start, *a, *b, *end, *t),
        ("angle_difference", [from, to]) => angle_difference(*from, *to),
        ("lerp_angle", [from, to, weight]) => lerp_angle(*from, *to, *weight),
        ("rotate_toward", [from, to, by]) => {
            let difference = angle_difference(*from, *to);
            let size = difference.abs();
            let way = if difference >= 0. { 1. } else { -1. };
            from + clamp(*by, size - PI, size) * way
        }
        ("linear_to_db", [v]) => libm::logarithm(*v) * 8.685_889_638_065_037,
        ("db_to_linear", [v]) => libm::exponential(v * 0.115_129_254_649_702_28),
        ("wrapf" | "wrap", [v, low, high]) => {
            let range = high - low;
            if is_zero_approx(range) {
                return Some(*low);
            }
            let wrapped = v - range * ((v - low) / range).floor();
            if is_equal_approx(wrapped, *high) {
                *low
            } else {
                wrapped
            }
        }
        ("pingpong", [v, length]) => {
            if *length == 0. {
                return Some(0.);
            }
            let part = (v - length) / (length * 2.);
            ((part - part.floor()) * length * 2. - length).abs()
        }
        ("smoothstep", [from, to, x]) => {
            if is_equal_approx(*from, *to) {
                let after = if from <= to { x > from } else { x <= to };
                return Some(f64::from(u8::from(after)));
            }
            let s = clamp((x - from) / (to - from), 0., 1.);
            s * s * (3. - 2. * s)
        }
        ("move_toward", [from, to, by]) => {
            if (to - from).abs() <= *by {
                *to
            } else {
                from + sign(to - from) * by
            }
        }
        ("fposmod", [x, by]) => fposmod(*x, *by),
        ("signf", [x]) => sign(*x),
        ("minf", [a, b]) => min(*a, *b),
        ("maxf", [a, b]) => max(*a, *b),
        ("clampf", [v, low, high]) => clamp(*v, *low, *high),
        ("snappedf", [v, step]) => snapped(*v, *step),
        _ => return None,
    })
}
