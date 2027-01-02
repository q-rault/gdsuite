//! The perceptual color space of Björn Ottosson, as Godot has it in
//! `thirdparty/misc/ok_color.h`. This is a port of the parts it uses, with the
//! same steps in the same single precision. Its licence follows.
//!
//! Copyright(c) 2021 Björn Ottosson
//!
//! Permission is hereby granted, free of charge, to any person obtaining a copy of
//! this software and associated documentation files(the "Software"), to deal in
//! the Software without restriction, including without limitation the rights to
//! use, copy, modify, merge, publish, distribute, sublicense, and /or sell copies
//! of the Software, and to permit persons to whom the Software is furnished to do
//! so, subject to the following conditions :
//! The above copyright notice and this permission notice shall be included in all
//! copies or substantial portions of the Software.
//! THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
//! IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
//! FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT.IN NO EVENT SHALL THE
//! AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
//! LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
//! OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
//! SOFTWARE.
#![allow(clippy::excessive_precision, clippy::many_single_char_names)]
use super::libm::{self, Libm};
use std::f32::consts::PI;

type V3 = [f32; 3];

const TO_L: V3 = [0.412_221_470_8, 0.536_332_536_3, 0.051_445_992_9];
const TO_M: V3 = [0.211_903_498_2, 0.680_699_545_1, 0.107_396_956_6];
const TO_S: V3 = [0.088_302_461_9, 0.281_718_837_6, 0.629_978_700_5];
const RED: V3 = [4.076_741_662_1, -3.307_711_591_3, 0.230_969_929_2];
const GREEN: V3 = [-1.268_438_004_6, 2.609_757_401_1, -0.341_319_396_5];
const BLUE: V3 = [-0.004_196_086_3, -0.703_418_614_7, 1.707_614_701];

fn sum(by: V3, v: V3) -> f32 {
    by[0] * v[0] + by[1] * v[1] + by[2] * v[2]
}
fn cubes(v: V3) -> V3 {
    v.map(|c| c * c * c)
}

fn transfer(a: f32) -> f32 {
    if 0.003_130_8 >= a {
        12.92 * a
    } else {
        1.055 * a.power(0.416_666_666_666_666_7) - 0.055
    }
}
fn transfer_inverse(a: f32) -> f32 {
    if 0.04045 < a {
        ((a + 0.055) / 1.055).power(2.4)
    } else {
        a / 12.92
    }
}

fn to_lab(rgb: V3) -> V3 {
    let v = [TO_L, TO_M, TO_S].map(|by| libm::cube_root(sum(by, rgb)));
    [
        0.210_454_255_3 * v[0] + 0.793_617_785 * v[1] - 0.004_072_046_8 * v[2],
        1.977_998_495_1 * v[0] - 2.428_592_205 * v[1] + 0.450_593_709_9 * v[2],
        0.025_904_037_1 * v[0] + 0.782_771_766_2 * v[1] - 0.808_675_766 * v[2],
    ]
}
fn to_linear([l, a, b]: V3) -> V3 {
    let v = cubes([
        l + 0.396_337_777_4 * a + 0.215_803_757_3 * b,
        l - 0.105_561_345_8 * a - 0.063_854_172_8 * b,
        l - 0.089_484_177_5 * a - 1.291_485_548 * b,
    ]);
    [RED, GREEN, BLUE].map(|by| sum(by, v))
}
/// How each cone answers to a hue.
fn slopes(a: f32, b: f32) -> V3 {
    [
        0.396_337_777_4 * a + 0.215_803_757_3 * b,
        -0.105_561_345_8 * a - 0.063_854_172_8 * b,
        -0.089_484_177_5 * a - 1.291_485_548 * b,
    ]
}

/// The most saturation a hue has in sRGB.
fn max_saturation(a: f32, b: f32) -> f32 {
    let (k, w) = if -1.881_703_28 * a - 0.809_364_93 * b > 1. {
        let k = [
            1.190_862_77,
            1.765_767_28,
            0.596_626_41,
            0.755_151_97,
            0.567_712_45,
        ];
        (k, RED)
    } else if 1.814_441_04 * a - 1.194_452_76 * b > 1. {
        let k = [
            0.739_565_15,
            -0.459_544_04,
            0.082_854_27,
            0.125_410_7,
            0.145_032_04,
        ];
        (k, GREEN)
    } else {
        let k = [
            1.357_336_52,
            -0.009_157_99,
            -1.151_302_1,
            -0.505_596_06,
            0.006_921_67,
        ];
        (k, BLUE)
    };
    let s: f32 = k[0] + k[1] * a + k[2] * b + k[3] * a * a + k[4] * a * b;
    // One step of Halley's method.
    let by = slopes(a, b);
    let v = by.map(|k| 1. + s * k);
    let first = [0, 1, 2].map(|i| 3. * by[i] * v[i] * v[i]);
    let second = [0, 1, 2].map(|i| 6. * by[i] * by[i] * v[i]);
    let (f, f1, f2) = (sum(w, cubes(v)), sum(w, first), sum(w, second));
    s - f * f1 / (f1 * f1 - 0.5 * f * f2)
}

/// The lightness and the chroma of the most saturated color of a hue.
fn find_cusp(a: f32, b: f32) -> [f32; 2] {
    let s = max_saturation(a, b);
    let [r, g, b] = to_linear([1., s * a, s * b]);
    let l = libm::cube_root(1. / r.max(g).max(b));
    [l, l * s]
}

/// Where a line from a grey leaves the colors sRGB has.
fn intersection(a: f32, b: f32, l1: f32, c1: f32, l0: f32, cusp: [f32; 2]) -> f32 {
    let [cusp_l, cusp_c] = cusp;
    if (l1 - l0) * cusp_c - (cusp_l - l0) * c1 <= 0. {
        return cusp_c * l0 / (c1 * cusp_l + cusp_c * (l0 - l1));
    }
    let t = cusp_c * (l0 - 1.) / (c1 * (cusp_l - 1.) + cusp_c * (l0 - l1));
    let by = slopes(a, b);
    let (dl, dc) = (l1 - l0, c1);
    let step = by.map(|k| dl + dc * k);
    let l = l0 * (1. - t) + t * l1;
    let c = t * c1;
    let v = by.map(|k| l + c * k);
    let first = [0, 1, 2].map(|i| 3. * step[i] * v[i] * v[i]);
    let second = [0, 1, 2].map(|i| 6. * step[i] * step[i] * v[i]);
    let [r, g, b] = [RED, GREEN, BLUE].map(|w| {
        let (f, f1, f2) = (sum(w, cubes(v)) - 1., sum(w, first), sum(w, second));
        let u = f1 / (f1 * f1 - 0.5 * f * f2);
        if u >= 0. { -f * u } else { f32::MAX }
    });
    t + r.min(g.min(b))
}

const K1: f32 = 0.206;
const K2: f32 = 0.03;
const K3: f32 = (1. + K1) / (1. + K2);

fn toe(x: f32) -> f32 {
    0.5 * (K3 * x - K1 + ((K3 * x - K1) * (K3 * x - K1) + 4. * K2 * K3 * x).sqrt())
}
fn toe_inverse(x: f32) -> f32 {
    (x * x + K1 * x) / (K3 * (x + K2))
}

/// The chromas the saturation is measured with.
fn chromas(l: f32, a: f32, b: f32) -> V3 {
    let cusp = find_cusp(a, b);
    let max = intersection(a, b, l, 1., l, cusp);
    let (s_max, t_max) = (cusp[1] / cusp[0], cusp[1] / (1. - cusp[0]));
    let k = max / (l * s_max).min((1. - l) * t_max);
    let s_mid = 0.115_169_93
        + 1. / (7.447_789_7
            + 4.159_012_4 * b
            + a * (-2.195_573_47
                + 1.751_984_01 * b
                + a * (-2.137_049_48 - 10.023_010_43 * b
                    + a * (-4.248_945_61 + 5.387_708_19 * b + 4.698_910_13 * a))));
    let t_mid = 0.112_396_42
        + 1. / (1.613_203_2 - 0.681_243_79 * b
            + a * (0.403_706_12
                + 0.901_481_23 * b
                + a * (-0.270_879_43
                    + 0.612_239_9 * b
                    + a * (0.002_992_15 - 0.453_995_68 * b - 0.146_618_72 * a))));
    let (c_a, c_b) = (l * s_mid, (1. - l) * t_mid);
    let soft = 1. / (1. / (c_a * c_a * c_a * c_a) + 1. / (c_b * c_b * c_b * c_b));
    let mid = 0.9 * k * soft.sqrt().sqrt();
    let (c_a, c_b) = (l * 0.4, (1. - l) * 0.8);
    let zero = (1. / (1. / (c_a * c_a) + 1. / (c_b * c_b))).sqrt();
    [zero, mid, max]
}

const MID: f32 = 0.8;
const MID_INVERSE: f32 = 1.25;

/// From a hue, a saturation and a lightness.
pub fn from_hsl([h, s, l]: V3) -> V3 {
    if l == 1. {
        return [1.; 3];
    }
    if l == 0. {
        return [0.; 3];
    }
    let (a, b) = ((2. * PI * h).cosine(), (2. * PI * h).sine());
    let l = toe_inverse(l);
    let [zero, mid, max] = chromas(l, a, b);
    let c = if s < MID {
        let t = MID_INVERSE * s;
        let k1 = MID * zero;
        let k2 = 1. - k1 / mid;
        t * k1 / (1. - k2 * t)
    } else {
        let t = (s - MID) / (1. - MID);
        let k1 = (1. - MID) * mid * mid * MID_INVERSE * MID_INVERSE / zero;
        let k2 = 1. - k1 / (max - mid);
        mid + t * k1 / (1. - k2 * t)
    };
    to_linear([l, c * a, c * b]).map(transfer)
}

/// The hue, the saturation and the lightness of a color.
pub fn to_hsl(rgb: V3) -> V3 {
    if rgb == [0.; 3] {
        return [0.; 3];
    }
    let [l, a, b] = to_lab(rgb.map(transfer_inverse));
    let c = (a * a + b * b).sqrt();
    let h = 0.5 + 0.5 * (-b).arctangent2(-a) / PI;
    let [zero, mid, max] = chromas(l, a / c, b / c);
    let s = if c < mid {
        let k1 = MID * zero;
        let k2 = 1. - k1 / mid;
        c / (k1 + k2 * c) * MID
    } else {
        let k1 = (1. - MID) * mid * mid * MID_INVERSE * MID_INVERSE / zero;
        let k2 = 1. - k1 / (max - mid);
        MID + (1. - MID) * ((c - mid) / (k1 + k2 * (c - mid)))
    };
    [h, s, toe(l)]
}
