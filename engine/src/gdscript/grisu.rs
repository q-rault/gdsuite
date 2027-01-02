//! `String::num_scientific`: the Grisu2 algorithm, as Godot has it in
//! `thirdparty/grisu2/grisu2.h`. It gives a text that reads back as the same
//! number, but not always the shortest one.

/// An unsigned number `f * 2^e`.
#[derive(Clone, Copy)]
struct Parts {
    f: u64,
    e: i32,
}

impl Parts {
    /// The upper half of the product, rounded.
    fn times(self, other: Self) -> Self {
        let product = u128::from(self.f) * u128::from(other.f) + (1 << 63);
        Self {
            f: (product >> 64) as u64,
            e: self.e + other.e + 64,
        }
    }
    fn normalized(self) -> Self {
        let shift = self.f.leading_zeros();
        Self {
            f: self.f << shift,
            e: self.e - shift as i32,
        }
    }
}

/// How many bits the exponent of a scaled number keeps, at most.
const ALPHA: i32 = -60;
/// From this exponent on, and below the other one, a number has an exponent.
const MOST: i32 = 15;
const LEAST: i32 = -4;

/// Powers of ten `10^k`, as `(f, e, k)`: one in eight.
#[rustfmt::skip]
const POWERS: [(u64, i32, i32); 79] = [
    (0xAB70FE17C79AC6CA, -1060, -300),
    (0xFF77B1FCBEBCDC4F, -1034, -292),
    (0xBE5691EF416BD60C, -1007, -284),
    (0x8DD01FAD907FFC3C, -980, -276),
    (0xD3515C2831559A83, -954, -268),
    (0x9D71AC8FADA6C9B5, -927, -260),
    (0xEA9C227723EE8BCB, -901, -252),
    (0xAECC49914078536D, -874, -244),
    (0x823C12795DB6CE57, -847, -236),
    (0xC21094364DFB5637, -821, -228),
    (0x9096EA6F3848984F, -794, -220),
    (0xD77485CB25823AC7, -768, -212),
    (0xA086CFCD97BF97F4, -741, -204),
    (0xEF340A98172AACE5, -715, -196),
    (0xB23867FB2A35B28E, -688, -188),
    (0x84C8D4DFD2C63F3B, -661, -180),
    (0xC5DD44271AD3CDBA, -635, -172),
    (0x936B9FCEBB25C996, -608, -164),
    (0xDBAC6C247D62A584, -582, -156),
    (0xA3AB66580D5FDAF6, -555, -148),
    (0xF3E2F893DEC3F126, -529, -140),
    (0xB5B5ADA8AAFF80B8, -502, -132),
    (0x87625F056C7C4A8B, -475, -124),
    (0xC9BCFF6034C13053, -449, -116),
    (0x964E858C91BA2655, -422, -108),
    (0xDFF9772470297EBD, -396, -100),
    (0xA6DFBD9FB8E5B88F, -369, -92),
    (0xF8A95FCF88747D94, -343, -84),
    (0xB94470938FA89BCF, -316, -76),
    (0x8A08F0F8BF0F156B, -289, -68),
    (0xCDB02555653131B6, -263, -60),
    (0x993FE2C6D07B7FAC, -236, -52),
    (0xE45C10C42A2B3B06, -210, -44),
    (0xAA242499697392D3, -183, -36),
    (0xFD87B5F28300CA0E, -157, -28),
    (0xBCE5086492111AEB, -130, -20),
    (0x8CBCCC096F5088CC, -103, -12),
    (0xD1B71758E219652C, -77, -4),
    (0x9C40000000000000, -50, 4),
    (0xE8D4A51000000000, -24, 12),
    (0xAD78EBC5AC620000, 3, 20),
    (0x813F3978F8940984, 30, 28),
    (0xC097CE7BC90715B3, 56, 36),
    (0x8F7E32CE7BEA5C70, 83, 44),
    (0xD5D238A4ABE98068, 109, 52),
    (0x9F4F2726179A2245, 136, 60),
    (0xED63A231D4C4FB27, 162, 68),
    (0xB0DE65388CC8ADA8, 189, 76),
    (0x83C7088E1AAB65DB, 216, 84),
    (0xC45D1DF942711D9A, 242, 92),
    (0x924D692CA61BE758, 269, 100),
    (0xDA01EE641A708DEA, 295, 108),
    (0xA26DA3999AEF774A, 322, 116),
    (0xF209787BB47D6B85, 348, 124),
    (0xB454E4A179DD1877, 375, 132),
    (0x865B86925B9BC5C2, 402, 140),
    (0xC83553C5C8965D3D, 428, 148),
    (0x952AB45CFA97A0B3, 455, 156),
    (0xDE469FBD99A05FE3, 481, 164),
    (0xA59BC234DB398C25, 508, 172),
    (0xF6C69A72A3989F5C, 534, 180),
    (0xB7DCBF5354E9BECE, 561, 188),
    (0x88FCF317F22241E2, 588, 196),
    (0xCC20CE9BD35C78A5, 614, 204),
    (0x98165AF37B2153DF, 641, 212),
    (0xE2A0B5DC971F303A, 667, 220),
    (0xA8D9D1535CE3B396, 694, 228),
    (0xFB9B7CD9A4A7443C, 720, 236),
    (0xBB764C4CA7A44410, 747, 244),
    (0x8BAB8EEFB6409C1A, 774, 252),
    (0xD01FEF10A657842C, 800, 260),
    (0x9B10A4E5E9913129, 827, 268),
    (0xE7109BFBA19C0C9D, 853, 276),
    (0xAC2820D9623BF429, 880, 284),
    (0x80444B5E7AA7CF85, 907, 292),
    (0xBF21E44003ACDD2D, 933, 300),
    (0x8E679C2F5E44FF8F, 960, 308),
    (0xD433179D9C8CB841, 986, 316),
    (0x9E19DB92B4E31BA9, 1013, 324),
];

fn power(e: i32) -> (Parts, i32) {
    let f = ALPHA - e - 1;
    let k = (f * 78913) / (1 << 18) + i32::from(f > 0);
    let (f, e, k) = POWERS[((300 + k + 7) / 8) as usize];
    (Parts { f, e }, k)
}

/// Brings the last digit closer to the number.
fn round(digits: &mut [u8], dist: u64, delta: u64, mut rest: u64, unit: u64) {
    while rest < dist
        && delta - rest >= unit
        && (rest + unit < dist || dist - rest > rest + unit - dist)
    {
        if let Some(last) = digits.last_mut() {
            *last -= 1;
        }
        rest += unit;
    }
}

/// The digits of a number between two others, and the exponent of the last.
fn digits(low: Parts, number: Parts, high: Parts, mut exponent: i32) -> (Vec<u8>, i32) {
    let mut found = vec![];
    let mut delta = high.f - low.f;
    let mut dist = high.f - number.f;
    let shift = -high.e as u32;
    let one = 1u64 << shift;
    let mut whole = (high.f >> shift) as u32;
    let mut part = high.f & (one - 1);
    let mut unit = 10u32.pow(whole.checked_ilog10().unwrap_or(0));
    loop {
        found.push(b'0' + (whole / unit) as u8);
        whole %= unit;
        let rest = (u64::from(whole) << shift) + part;
        if rest <= delta {
            exponent += unit.ilog10() as i32;
            round(&mut found, dist, delta, rest, u64::from(unit) << shift);
            return (found, exponent);
        }
        if unit == 1 {
            break;
        }
        unit /= 10;
    }
    loop {
        part *= 10;
        found.push(b'0' + (part >> shift) as u8);
        part &= one - 1;
        exponent -= 1;
        delta *= 10;
        dist *= 10;
        if part <= delta {
            break;
        }
    }
    round(&mut found, dist, delta, part, one);
    (found, exponent)
}

/// The text of a finite number, as a `float` when it is exactly one.
pub fn text(n: f64) -> String {
    text_of(n, f64::from(n as f32) == n)
}
/// The text of a finite number, as a `float` or as a `double`.
pub fn text_of(n: f64, single: bool) -> String {
    // The bits of the mantissa that are written, and the bias of the exponent.
    let (bits, size, bias) = match single {
        true => (u64::from((n as f32).abs().to_bits()), 23, 127 + 23),
        false => (n.abs().to_bits(), 52, 1023 + 52),
    };
    let sign = if n.is_sign_negative() { "-" } else { "" };
    if n == 0. {
        return format!("{sign}0");
    }
    let hidden = 1 << size;
    let (e, f) = ((bits >> size) as i32, bits & (hidden - 1));
    let v = match e {
        0 => Parts { f, e: 1 - bias },
        e => Parts {
            f: f + hidden,
            e: e - bias,
        },
    };
    let high = Parts {
        f: 2 * v.f + 1,
        e: v.e - 1,
    }
    .normalized();
    let low = match f == 0 && e > 1 {
        true => Parts {
            f: 4 * v.f - 1,
            e: v.e - 2,
        },
        false => Parts {
            f: 2 * v.f - 1,
            e: v.e - 1,
        },
    };
    let low = Parts {
        f: low.f << (low.e - high.e),
        e: high.e,
    };
    let (scale, k) = power(high.e);
    let (mut low, mut high) = (low.times(scale), high.times(scale));
    low.f += 1;
    high.f -= 1;
    let (found, exponent) = digits(low, v.normalized().times(scale), high, -k);

    let mut digits: String = found.iter().map(|d| char::from(*d)).collect();
    let len = digits.len() as i32;
    let point = len + exponent;
    let body = if len <= point && point <= MOST {
        digits + &"0".repeat((point - len) as usize)
    } else if 0 < point && point <= MOST {
        digits.insert(point as usize, '.');
        digits
    } else if LEAST < point && point <= 0 {
        format!("0.{}{digits}", "0".repeat(-point as usize))
    } else {
        if len > 1 {
            digits.insert(1, '.');
        }
        let e = point - 1;
        format!("{digits}e{}{:02}", if e < 0 { '-' } else { '+' }, e.abs())
    };
    format!("{sign}{body}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_have_the_text_godot_gives_them() {
        for (n, expected) in [
            (1e15, "1e+15"),
            (1e16, "1e+16"),
            (123_456_789., "123456789"),
            (1e9, "1000000000"),
            (1e-5, "1e-05"),
            (0.0001, "0.0001"),
            (1e10, "10000000000"),
            (16_777_216., "16777216"),
            (0.1 + 0.2, "0.30000000000000004"),
            (f64::from(0.1f32), "0.1"),
            (-2.5, "-2.5"),
            (5e-324, "5e-324"),
            (f64::MAX, "1.7976931348623157e+308"),
        ] {
            assert_eq!(text(n), expected);
        }
    }

    #[test]
    fn a_text_reads_back_as_the_same_number() {
        let mut random = crate::gdscript::random::Random::new(7);
        for _ in 0..100_000 {
            let bits = u64::from(random.bits()) << 32 | u64::from(random.bits());
            let double = f64::from_bits(bits);
            let single = f64::from(f32::from_bits(random.bits()));
            for n in [double, single].into_iter().filter(|n| n.is_finite()) {
                let read = text(n).parse::<f64>().unwrap();
                match f64::from(n as f32) == n {
                    true => assert_eq!(read as f32, n as f32),
                    false => assert_eq!(read, n),
                }
            }
        }
    }
}
