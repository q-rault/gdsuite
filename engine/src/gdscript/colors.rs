//! The color names of Godot 4.8 (`core/math/color_names.inc`), as RGBA.
use super::{
    faults::refused,
    libm::Libm,
    ok_color,
    scalars::{
        single::{clamp, is_equal_approx as near},
        to_i32,
    },
    value::{Value, text},
    vectors::{self, Args, parts, real, value},
};
use anyhow::Result;
use gdanalyzer::types::VariantType as T;

const COLORS: &[(&str, u32)] = &[
    ("ALICE_BLUE", 0xf0f8ffff),
    ("ANTIQUE_WHITE", 0xfaebd7ff),
    ("AQUA", 0x00ffffff),
    ("AQUAMARINE", 0x7fffd4ff),
    ("AZURE", 0xf0ffffff),
    ("BEIGE", 0xf5f5dcff),
    ("BISQUE", 0xffe4c4ff),
    ("BLACK", 0x000000ff),
    ("BLANCHED_ALMOND", 0xffebcdff),
    ("BLUE", 0x0000ffff),
    ("BLUE_VIOLET", 0x8a2be2ff),
    ("BROWN", 0xa52a2aff),
    ("BURLYWOOD", 0xdeb887ff),
    ("CADET_BLUE", 0x5f9ea0ff),
    ("CHARTREUSE", 0x7fff00ff),
    ("CHOCOLATE", 0xd2691eff),
    ("CORAL", 0xff7f50ff),
    ("CORNFLOWER_BLUE", 0x6495edff),
    ("CORNSILK", 0xfff8dcff),
    ("CRIMSON", 0xdc143cff),
    ("CYAN", 0x00ffffff),
    ("DARK_BLUE", 0x00008bff),
    ("DARK_CYAN", 0x008b8bff),
    ("DARK_GOLDENROD", 0xb8860bff),
    ("DARK_GRAY", 0xa9a9a9ff),
    ("DARK_GREEN", 0x006400ff),
    ("DARK_KHAKI", 0xbdb76bff),
    ("DARK_MAGENTA", 0x8b008bff),
    ("DARK_OLIVE_GREEN", 0x556b2fff),
    ("DARK_ORANGE", 0xff8c00ff),
    ("DARK_ORCHID", 0x9932ccff),
    ("DARK_RED", 0x8b0000ff),
    ("DARK_SALMON", 0xe9967aff),
    ("DARK_SEA_GREEN", 0x8fbc8fff),
    ("DARK_SLATE_BLUE", 0x483d8bff),
    ("DARK_SLATE_GRAY", 0x2f4f4fff),
    ("DARK_TURQUOISE", 0x00ced1ff),
    ("DARK_VIOLET", 0x9400d3ff),
    ("DEEP_PINK", 0xff1493ff),
    ("DEEP_SKY_BLUE", 0x00bfffff),
    ("DIM_GRAY", 0x696969ff),
    ("DODGER_BLUE", 0x1e90ffff),
    ("FIREBRICK", 0xb22222ff),
    ("FLORAL_WHITE", 0xfffaf0ff),
    ("FOREST_GREEN", 0x228b22ff),
    ("FUCHSIA", 0xff00ffff),
    ("GAINSBORO", 0xdcdcdcff),
    ("GHOST_WHITE", 0xf8f8ffff),
    ("GOLD", 0xffd700ff),
    ("GOLDENROD", 0xdaa520ff),
    ("GRAY", 0xbebebeff),
    ("GREEN", 0x00ff00ff),
    ("GREEN_YELLOW", 0xadff2fff),
    ("HONEYDEW", 0xf0fff0ff),
    ("HOT_PINK", 0xff69b4ff),
    ("INDIAN_RED", 0xcd5c5cff),
    ("INDIGO", 0x4b0082ff),
    ("IVORY", 0xfffff0ff),
    ("KHAKI", 0xf0e68cff),
    ("LAVENDER", 0xe6e6faff),
    ("LAVENDER_BLUSH", 0xfff0f5ff),
    ("LAWN_GREEN", 0x7cfc00ff),
    ("LEMON_CHIFFON", 0xfffacdff),
    ("LIGHT_BLUE", 0xadd8e6ff),
    ("LIGHT_CORAL", 0xf08080ff),
    ("LIGHT_CYAN", 0xe0ffffff),
    ("LIGHT_GOLDENROD", 0xfafad2ff),
    ("LIGHT_GRAY", 0xd3d3d3ff),
    ("LIGHT_GREEN", 0x90ee90ff),
    ("LIGHT_PINK", 0xffb6c1ff),
    ("LIGHT_SALMON", 0xffa07aff),
    ("LIGHT_SEA_GREEN", 0x20b2aaff),
    ("LIGHT_SKY_BLUE", 0x87cefaff),
    ("LIGHT_SLATE_GRAY", 0x778899ff),
    ("LIGHT_STEEL_BLUE", 0xb0c4deff),
    ("LIGHT_YELLOW", 0xffffe0ff),
    ("LIME", 0x00ff00ff),
    ("LIME_GREEN", 0x32cd32ff),
    ("LINEN", 0xfaf0e6ff),
    ("MAGENTA", 0xff00ffff),
    ("MAROON", 0xb03060ff),
    ("MEDIUM_AQUAMARINE", 0x66cdaaff),
    ("MEDIUM_BLUE", 0x0000cdff),
    ("MEDIUM_ORCHID", 0xba55d3ff),
    ("MEDIUM_PURPLE", 0x9370dbff),
    ("MEDIUM_SEA_GREEN", 0x3cb371ff),
    ("MEDIUM_SLATE_BLUE", 0x7b68eeff),
    ("MEDIUM_SPRING_GREEN", 0x00fa9aff),
    ("MEDIUM_TURQUOISE", 0x48d1ccff),
    ("MEDIUM_VIOLET_RED", 0xc71585ff),
    ("MIDNIGHT_BLUE", 0x191970ff),
    ("MINT_CREAM", 0xf5fffaff),
    ("MISTY_ROSE", 0xffe4e1ff),
    ("MOCCASIN", 0xffe4b5ff),
    ("NAVAJO_WHITE", 0xffdeadff),
    ("NAVY_BLUE", 0x000080ff),
    ("OLD_LACE", 0xfdf5e6ff),
    ("OLIVE", 0x808000ff),
    ("OLIVE_DRAB", 0x6b8e23ff),
    ("ORANGE", 0xffa500ff),
    ("ORANGE_RED", 0xff4500ff),
    ("ORCHID", 0xda70d6ff),
    ("PALE_GOLDENROD", 0xeee8aaff),
    ("PALE_GREEN", 0x98fb98ff),
    ("PALE_TURQUOISE", 0xafeeeeff),
    ("PALE_VIOLET_RED", 0xdb7093ff),
    ("PAPAYA_WHIP", 0xffefd5ff),
    ("PEACH_PUFF", 0xffdab9ff),
    ("PERU", 0xcd853fff),
    ("PINK", 0xffc0cbff),
    ("PLUM", 0xdda0ddff),
    ("POWDER_BLUE", 0xb0e0e6ff),
    ("PURPLE", 0xa020f0ff),
    ("REBECCA_PURPLE", 0x663399ff),
    ("RED", 0xff0000ff),
    ("ROSY_BROWN", 0xbc8f8fff),
    ("ROYAL_BLUE", 0x4169e1ff),
    ("SADDLE_BROWN", 0x8b4513ff),
    ("SALMON", 0xfa8072ff),
    ("SANDY_BROWN", 0xf4a460ff),
    ("SEA_GREEN", 0x2e8b57ff),
    ("SEASHELL", 0xfff5eeff),
    ("SIENNA", 0xa0522dff),
    ("SILVER", 0xc0c0c0ff),
    ("SKY_BLUE", 0x87ceebff),
    ("SLATE_BLUE", 0x6a5acdff),
    ("SLATE_GRAY", 0x708090ff),
    ("SNOW", 0xfffafaff),
    ("SPRING_GREEN", 0x00ff7fff),
    ("STEEL_BLUE", 0x4682b4ff),
    ("TAN", 0xd2b48cff),
    ("TEAL", 0x008080ff),
    ("THISTLE", 0xd8bfd8ff),
    ("TOMATO", 0xff6347ff),
    ("TRANSPARENT", 0xffffff00),
    ("TURQUOISE", 0x40e0d0ff),
    ("VIOLET", 0xee82eeff),
    ("WEB_GRAY", 0x808080ff),
    ("WEB_GREEN", 0x008000ff),
    ("WEB_MAROON", 0x800000ff),
    ("WEB_PURPLE", 0x800080ff),
    ("WHEAT", 0xf5deb3ff),
    ("WHITE", 0xffffffff),
    ("WHITE_SMOKE", 0xf5f5f5ff),
    ("YELLOW", 0xffff00ff),
    ("YELLOW_GREEN", 0x9acd32ff),
];

pub fn named(name: &str) -> Option<u32> {
    COLORS.iter().find(|(n, _)| *n == name).map(|(_, hex)| *hex)
}

/// A name in capitals without its separators.
pub fn find(name: &str) -> Option<u32> {
    COLORS
        .iter()
        .find(|(n, _)| n.replace('_', "") == name)
        .map(|(_, hex)| *hex)
}

// ---- The methods of colors ----

type V4 = [f32; 4];
const OPAQUE_BLACK: V4 = [0., 0., 0., 1.];

fn rgb([r, g, b, _]: V4) -> [f32; 3] {
    [r, g, b]
}
fn with([r, g, b]: [f32; 3], a: f32) -> V4 {
    [r, g, b, a]
}
fn color(c: V4) -> Value {
    value(T::Color, c)
}
pub fn hex([r, g, b, a]: [u8; 4]) -> V4 {
    [r, g, b, a].map(|c| f32::from(c) / 255.)
}

fn is_valid(code: &str) -> bool {
    let digits = code.strip_prefix('#').unwrap_or(code);
    matches!(digits.chars().count(), 3 | 4 | 6 | 8) && digits.chars().all(|c| c.is_ascii_hexdigit())
}
/// A color by its code. Godot reads a wrong digit as -1, and only refuses what
/// becomes negative.
pub fn html(code: &str) -> Result<V4> {
    if code.is_empty() {
        return Ok(OPAQUE_BLACK);
    }
    let digits = code.strip_prefix('#').unwrap_or(code).chars();
    let digits: Vec<f32> = digits
        .map(|c| match c as u32 as u8 as char {
            c @ ('0'..='9' | 'a'..='f' | 'A'..='F') => c.to_digit(16).unwrap_or(0) as f32,
            _ => -1.,
        })
        .collect();
    let why = format!("Invalid color code: {code}.");
    let found: Vec<f32> = match digits.len() {
        3 | 4 => digits.iter().map(|d| d / 15.).collect(),
        6 | 8 => digits
            .chunks(2)
            .map(|d| (d[0] * 16. + d[1]) / 255.)
            .collect(),
        _ => {
            let code = "Method/function failed. Returning: Color()";
            return refused(OPAQUE_BLACK, code, &why);
        }
    };
    if let Some(wrong) = found.iter().position(|c| *c < 0.) {
        let name = ["r", "g", "b", "a"][wrong];
        let code = format!("Condition \"{name} < 0.0f\" is true. Returning: Color()");
        return refused(OPAQUE_BLACK, &code, &why);
    }
    let alpha = found.get(3).copied().unwrap_or(1.);
    Ok([found[0], found[1], found[2], alpha])
}
fn by_name(name: &str) -> Option<V4> {
    let name = name.replace([' ', '-', '_', '\'', '.'], "").to_uppercase();
    find(&name).map(|c| hex(c.to_be_bytes()))
}
/// `Color::from_string`.
pub fn named_or(s: &str, default: V4) -> Result<V4> {
    match is_valid(s) {
        true => html(s),
        false => Ok(by_name(s).unwrap_or(default)),
    }
}
/// What `Color("...")` makes.
pub fn from_text(s: &str) -> Result<V4> {
    if is_valid(s) {
        return html(s);
    }
    match by_name(s) {
        Some(found) => Ok(found),
        None => refused(
            OPAQUE_BLACK,
            "Method/function failed. Returning: Color()",
            &format!("Invalid color name: {s}."),
        ),
    }
}

fn from_hsv(h: f32, s: f32, v: f32, a: f32) -> V4 {
    if s == 0. {
        return [v, v, v, a];
    }
    let h = (h * 6.) % 6.;
    let i = h.floor();
    let f = h - i;
    let p = v * (1. - s);
    let q = v * (1. - s * f);
    let t = v * (1. - s * (1. - f));
    let rgb = match to_i32(i.into()) {
        0 => [v, t, p],
        1 => [q, v, p],
        2 => [p, v, t],
        3 => [p, q, v],
        4 => [t, p, v],
        _ => [v, p, q],
    };
    with(rgb, a)
}
fn to_hsv([r, g, b, _]: V4) -> [f32; 3] {
    use super::scalars::single::{max, min};
    let (low, v) = (min(min(r, g), b), max(max(r, g), b));
    let delta = v - low;
    let h = if delta == 0. {
        0.
    } else {
        let h = if r == v {
            (g - b) / delta
        } else if g == v {
            2. + (b - r) / delta
        } else {
            4. + (r - g) / delta
        } / 6.;
        if h < 0. { h + 1. } else { h }
    };
    [h, if v != 0. { delta / v } else { 0. }, v]
}
fn from_ok_hsl(h: f32, s: f32, l: f32, a: f32) -> V4 {
    with(ok_color::from_hsl([h, s, l]), a).map(|c| clamp(c, 0., 1.))
}
fn to_ok_hsl(c: V4) -> [f32; 3] {
    ok_color::to_hsl(rgb(c)).map(|c| if c.is_nan() { 0. } else { clamp(c, 0., 1.) })
}
/// The members a color computes, and the place of each among its three.
fn computed(name: &str) -> Option<(bool, usize)> {
    Some(match name {
        "h" => (false, 0),
        "s" => (false, 1),
        "v" => (false, 2),
        "ok_hsl_h" => (true, 0),
        "ok_hsl_s" => (true, 1),
        "ok_hsl_l" => (true, 2),
        _ => return None,
    })
}
/// Reads a member that isn't one of the components.
pub fn get(c: V4, name: &str) -> Option<Value> {
    if let Some(at) = ["r8", "g8", "b8", "a8"].iter().position(|n| *n == name) {
        let byte = clamp((c[at] * 255.).round(), 0., 255.);
        return Some(Value::Int(to_i32(byte.into()).into()));
    }
    let (ok, at) = computed(name)?;
    Some(real(if ok { to_ok_hsl(c) } else { to_hsv(c) }[at]))
}
pub fn set(mut c: V4, name: &str, v: &Value) -> Result<Option<V4>> {
    if let Some(at) = ["r8", "g8", "b8", "a8"].iter().position(|n| *n == name) {
        c[at] = (v.to_int()? as i32).clamp(0, 255) as f32 / 255.;
        return Ok(Some(c));
    }
    let Some((ok, at)) = computed(name) else {
        return Ok(None);
    };
    let mut all = if ok { to_ok_hsl(c) } else { to_hsv(c) };
    let make = if ok { from_ok_hsl } else { from_hsv };
    all[at] = v.to_float()? as f32;
    Ok(Some(make(all[0], all[1], all[2], c[3])))
}

/// The components in an order, each in some bits.
fn packed(c: V4, order: [usize; 4], bits: u32) -> Value {
    let most = ((1u32 << bits) - 1) as f32;
    let all = order.iter().fold(0u64, |all, i| {
        let part = to_i32((c[*i] * most).round().into()) as u32 & ((1 << bits) - 1);
        all << bits | u64::from(part)
    });
    Value::Int(all as i64)
}

pub fn method(v: &Value, name: &str, a: Args) -> Result<Option<Value>> {
    let c: V4 = parts(v)?;
    let (argb, abgr, rgba) = ([3, 0, 1, 2], [3, 2, 1, 0], [0, 1, 2, 3]);
    let each = |f: &dyn Fn(f32) -> f32| color(with(rgb(c).map(f), c[3]));
    Ok(Some(match name {
        "to_argb32" => packed(c, argb, 8),
        "to_abgr32" => packed(c, abgr, 8),
        "to_rgba32" => packed(c, rgba, 8),
        "to_argb64" => packed(c, argb, 16),
        "to_abgr64" => packed(c, abgr, 16),
        "to_rgba64" => packed(c, rgba, 16),
        "to_html" => {
            let count = if a.0.is_empty() || a.flag(0) { 4 } else { 3 };
            let byte = |c: &f32| to_i32((c * 255.).round().into()).clamp(0, 255);
            text(
                c[..count]
                    .iter()
                    .map(|c| format!("{:02x}", byte(c)))
                    .collect::<String>(),
            )
        }
        "clamp" => {
            let low = if a.0.is_empty() { [0.; 4] } else { a.parts(0)? };
            let high: V4 = if a.0.len() < 2 { [1.; 4] } else { a.parts(1)? };
            color(std::array::from_fn(|i| clamp(c[i], low[i], high[i])))
        }
        "inverted" => each(&|c| 1. - c),
        "lerp" => color(vectors::lerp(c, a.parts(0)?, a.real(1)?)),
        "lightened" => {
            let by = a.real(0)?;
            each(&|c| c + (1. - c) * by)
        }
        "darkened" => {
            let by = a.real(0)?;
            each(&|c| c * (1. - by))
        }
        "blend" => {
            let over: V4 = a.parts(0)?;
            let left = 1. - over[3];
            let alpha = c[3] * left + over[3];
            color(match alpha == 0. {
                true => [0.; 4],
                false => std::array::from_fn(|i| match i {
                    3 => alpha,
                    _ => (c[i] * c[3] * left + over[i] * over[3]) / alpha,
                }),
            })
        }
        "get_luminance" => real(0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]),
        "srgb_to_linear" => each(&|c| match c < 0.04045 {
            true => c * (1. / 12.92),
            false => (((f64::from(c) + 0.055) * (1. / (1. + 0.055))) as f32).power(2.4),
        }),
        "linear_to_srgb" => each(&|c| match c < 0.003_130_8 {
            true => 12.92 * c,
            false => ((1. + 0.055) * f64::from(c.power(1. / 2.4)) - 0.055) as f32,
        }),
        "is_equal_approx" => {
            let to: V4 = a.parts(0)?;
            Value::Bool((0..4).all(|i| near(c[i], to[i])))
        }
        _ => return Ok(None),
    }))
}

pub fn static_method(name: &str, a: Args) -> Result<Option<Value>> {
    let bytes = |v: u64| v.to_be_bytes();
    Ok(Some(color(match name {
        "html_is_valid" => return Ok(Some(Value::Bool(is_valid(&a.0[0].to_text()?)))),
        "html" => html(&a.0[0].to_text()?)?,
        "hex" => {
            let [.., r, g, b, alpha] = bytes(a.int(0)? as u64);
            hex([r, g, b, alpha])
        }
        "hex64" => {
            let b = bytes(a.int(0)? as u64);
            std::array::from_fn(|i| {
                f32::from(u16::from_be_bytes([b[2 * i], b[2 * i + 1]])) / 65535.
            })
        }
        "from_string" => {
            let code = a.0[0].to_text()?;
            named_or(&code, a.parts(1)?)?
        }
        "from_hsv" => from_hsv(a.real(0)?, a.real(1)?, a.real(2)?, a.real_or(3, 1.)?),
        "from_ok_hsl" => from_ok_hsl(a.real(0)?, a.real(1)?, a.real(2)?, a.real_or(3, 1.)?),
        "from_rgbe9995" => {
            let all = a.int(0)? as u32;
            let by = 2f32.power((all >> 27) as f32 - 15. - 9.);
            let part = |shift: u32| (all >> shift & 0x1ff) as f32 * by;
            [part(0), part(9), part(18), 1.]
        }
        "from_rgba8" => {
            let part = |v: i64| v as f32 / 255.;
            let [r, g, b] = [a.int(0)?, a.int(1)?, a.int(2)?].map(part);
            [r, g, b, part(a.int_or(3, 255)?)]
        }
        _ => return Ok(None),
    })))
}
