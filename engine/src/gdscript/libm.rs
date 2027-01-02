//! The functions of the C library, as Godot gets them.
//!
//! Rust and Godot use the same library on Linux and on macOS. The official
//! builds for 64-bit Windows are made with MinGW-w64: a part of these functions
//! comes from its runtime, which computes them with the x87 instructions, and
//! the others from `msvcrt.dll`. Their last digit is often not that of the
//! library Rust links.

/// The functions whose result depends on the library.
pub trait Libm: Sized {
    fn sine(self) -> Self;
    fn cosine(self) -> Self;
    fn tangent(self) -> Self;
    fn arcsine(self) -> Self;
    fn arccosine(self) -> Self;
    fn arctangent2(self, x: Self) -> Self;
    fn power(self, by: Self) -> Self;
}

pub use library::{
    arctangent, cosh, cube_root, exponential, inverse_cosh, inverse_sinh, inverse_tanh, logarithm,
    single_logarithm, sinh, tanh,
};

#[cfg(not(all(windows, target_arch = "x86_64")))]
mod library {
    use super::Libm;

    mod c {
        unsafe extern "C" {
            pub safe fn asinh(x: f64) -> f64;
            pub safe fn acosh(x: f64) -> f64;
            pub safe fn atanh(x: f64) -> f64;
        }
    }
    pub use c::{acosh as inverse_cosh, asinh as inverse_sinh, atanh as inverse_tanh};

    macro_rules! same {
        ($t:ident) => {
            impl Libm for $t {
                fn sine(self) -> Self {
                    self.sin()
                }
                fn cosine(self) -> Self {
                    self.cos()
                }
                fn tangent(self) -> Self {
                    self.tan()
                }
                fn arcsine(self) -> Self {
                    self.asin()
                }
                fn arccosine(self) -> Self {
                    self.acos()
                }
                fn arctangent2(self, x: Self) -> Self {
                    self.atan2(x)
                }
                fn power(self, by: Self) -> Self {
                    self.powf(by)
                }
            }
        };
    }
    same!(f32);
    same!(f64);

    pub fn arctangent(x: f64) -> f64 {
        x.atan()
    }
    pub fn sinh(x: f64) -> f64 {
        x.sinh()
    }
    pub fn cosh(x: f64) -> f64 {
        x.cosh()
    }
    pub fn tanh(x: f64) -> f64 {
        x.tanh()
    }
    pub fn exponential(x: f64) -> f64 {
        x.exp()
    }
    pub fn logarithm(x: f64) -> f64 {
        x.ln()
    }
    pub fn single_logarithm(x: f32) -> f32 {
        x.ln()
    }
    pub fn cube_root(x: f32) -> f32 {
        x.cbrt()
    }
}

/// What MinGW-w64 computes. The steps of `exp`, `log` and `pow` follow its
/// files of the same names, under this licence. The others are in the public
/// domain.
///
/// This Software is provided under the Zope Public License (ZPL) Version 2.1.
///
/// Copyright (c) 2009, 2010 by the mingw-w64 project
///
/// Redistribution and use in source and binary forms, with or without
/// modification, are permitted provided that the following conditions are met:
///
/// 1. Redistributions in source code must retain the accompanying copyright
///    notice, this list of conditions, and the following disclaimer.
/// 2. Redistributions in binary form must reproduce the accompanying copyright
///    notice, this list of conditions, and the following disclaimer in the
///    documentation and/or other materials provided with the distribution.
/// 3. Names of the copyright holders must not be used to endorse or promote
///    products derived from this software without prior written permission from
///    the copyright holders.
/// 4. The right to distribute this software or to use it for any purpose does
///    not give you the right to use Servicemarks (sm) or Trademarks (tm) of the
///    copyright holders. Use of them is covered by separate agreement with the
///    copyright holders.
/// 5. If any files are modified, you must cause the modified files to carry
///    prominent notices stating that you changed the files and the date of any
///    change.
///
/// THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS ``AS IS'' AND ANY
/// EXPRESSED OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
/// WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
/// DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDERS BE LIABLE FOR ANY DIRECT,
/// INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
/// (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
/// LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
/// ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
/// (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
/// SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
///
/// Translated to Rust for GDSuite Engine in January 2027.
#[cfg(all(windows, target_arch = "x86_64"))]
#[allow(clippy::excessive_precision)]
mod library {
    use super::Libm;
    use std::{
        arch::asm,
        ffi::{CStr, c_char, c_void},
        sync::LazyLock,
    };

    // ---- From msvcrt.dll ----

    type Real = extern "C" fn(f64) -> f64;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryExA(name: *const c_char, file: *mut c_void, flags: u32) -> *mut c_void;
        fn GetProcAddress(library: *mut c_void, name: *const c_char) -> *const c_void;
    }
    /// Only from the folder of Windows, and not from the project's.
    const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x800;

    fn find(name: &CStr) -> Real {
        // SAFETY: Windows comes with this library, whose functions have this type.
        unsafe {
            let library = LoadLibraryExA(
                c"msvcrt.dll".as_ptr(),
                std::ptr::null_mut(),
                LOAD_LIBRARY_SEARCH_SYSTEM32,
            );
            assert!(!library.is_null(), "Windows has no msvcrt.dll");
            let found = GetProcAddress(library, name.as_ptr());
            assert!(!found.is_null(), "msvcrt.dll has no {name:?}");
            std::mem::transmute::<*const c_void, Real>(found)
        }
    }
    macro_rules! msvcrt {
        ($($name:ident = $c:literal),+) => {
            $(pub fn $name(x: f64) -> f64 {
                static FOUND: LazyLock<Real> = LazyLock::new(|| find($c));
                FOUND(x)
            })+
        };
    }
    msvcrt!(
        tan = c"tan",
        asin = c"asin",
        acos = c"acos",
        arctangent = c"atan",
        sinh = c"sinh",
        cosh = c"cosh",
        tanh = c"tanh"
    );

    // ---- From the MinGW-w64 runtime ----

    /// Runs x87 instructions in their full precision, with the addresses of
    /// numbers, and gives the top of their stack.
    macro_rules! x87 {
        ($t:ty, $size:literal, [$($name:ident),*], $($step:expr),+ $(,)?) => {{
            let (full, chopped): (u16, u16) = (0x37f, 0xf7f);
            let (mut before, mut result): (u16, $t) = (0, 0.);
            // SAFETY: the steps leave one number on the stack, which is stored
            // in the result, and only read the addresses of the local numbers.
            unsafe {
                asm!(
                    "fnstcw word ptr [{before}]",
                    "fldcw word ptr [{full}]",
                    $($step,)+
                    concat!("fstp ", $size, " ptr [{result}]"),
                    "fldcw word ptr [{before}]",
                    "# {chopped}",
                    $($name = in(reg) &raw const $name,)*
                    full = in(reg) &raw const full,
                    chopped = in(reg) &raw const chopped,
                    before = in(reg) &raw mut before,
                    result = in(reg) &raw mut result,
                    out("ax") _,
                    out("st(0)") _, out("st(1)") _, out("st(2)") _, out("st(3)") _,
                    out("st(4)") _, out("st(5)") _, out("st(6)") _, out("st(7)") _,
                    options(nostack),
                );
            }
            result
        }};
    }
    /// What the instructions for angles take at most.
    const LARGEST: f64 = 9_223_372_036_854_775_808.;

    /// An angle beyond what the instructions take, brought back near zero.
    macro_rules! turn {
        ($x:ident, $step:literal) => {
            if $x.abs() < LARGEST {
                x87!(
                    f64,
                    "qword",
                    [$x],
                    concat!("fld qword ptr [{", stringify!($x), "}]"),
                    $step
                )
            } else if $x.is_finite() {
                x87!(
                    f64,
                    "qword",
                    [$x],
                    "fldpi",
                    "fadd st(0), st(0)",
                    concat!("fld qword ptr [{", stringify!($x), "}]"),
                    "2: fprem1",
                    "fnstsw ax",
                    "test ax, 0x400",
                    "jnz 2b",
                    "fstp st(1)",
                    $step,
                )
            } else {
                f64::NAN
            }
        };
    }
    fn sin(x: f64) -> f64 {
        turn!(x, "fsin")
    }
    fn cos(x: f64) -> f64 {
        turn!(x, "fcos")
    }
    fn atan2(y: f64, x: f64) -> f64 {
        x87!(
            f64,
            "qword",
            [x, y],
            "fld qword ptr [{y}]",
            "fld qword ptr [{x}]",
            "fpatan"
        )
    }

    /// How near to one a logarithm has an instruction of its own.
    const NEAR: f64 = 0.29;

    pub fn logarithm(x: f64) -> f64 {
        if x == 0. {
            f64::NEG_INFINITY
        } else if x.is_nan() || x < 0. {
            f64::NAN
        } else if x.is_infinite() {
            x
        } else if (x - 1.).abs() <= NEAR {
            let less = x - 1.;
            x87!(
                f64,
                "qword",
                [less],
                "fldln2",
                "fld qword ptr [{less}]",
                "fyl2xp1"
            )
        } else {
            fast_log(x)
        }
    }
    fn fast_log(x: f64) -> f64 {
        x87!(f64, "qword", [x], "fldln2", "fld qword ptr [{x}]", "fyl2x")
    }
    fn fast_log1p(x: f64) -> f64 {
        if x.abs() >= 1. - 0.5 * std::f64::consts::SQRT_2 {
            fast_log(1. + x)
        } else {
            x87!(
                f64,
                "qword",
                [x],
                "fldln2",
                "fld qword ptr [{x}]",
                "fyl2xp1"
            )
        }
    }

    pub fn single_logarithm(x: f32) -> f32 {
        logarithm(x.into()) as f32
    }

    pub fn exponential(x: f64) -> f64 {
        if x.is_nan() {
            return x;
        }
        if x == 0. {
            return 1.;
        }
        if x > 7.097_827_128_933_839_967_3e2 {
            return f64::INFINITY;
        }
        if x < -7.451_332_191_019_412_108_7e2 {
            return 0.;
        }
        // The logarithm of two, in two parts. The second has 64 bits.
        let first = 1.442_687_988_281_25f64;
        let second: [u16; 5] = [0xfa20, 0xc2ee, 0x705f, 0xeca5, 0x3fed];
        x87!(
            f64,
            "qword",
            [x, first, second],
            "fld qword ptr [{x}]",
            "fldl2e",
            "fmul st(0), st(1)",
            "fldcw word ptr [{chopped}]",
            "frndint",
            "fld st(1)",
            "frndint",
            "fldcw word ptr [{full}]",
            "fld st(1)",
            "fld qword ptr [{first}]",
            "fld st(2)",
            "fmul st(0), st(1)",
            "fsubrp st(2), st(0)",
            "fld st(4)",
            "fsub st(0), st(3)",
            "fmulp st(1), st(0)",
            "faddp st(1), st(0)",
            "fld tbyte ptr [{second}]",
            "fmul st(0), st(4)",
            "faddp st(1), st(0)",
            "f2xm1",
            "fld1",
            "faddp st(1), st(0)",
            "fstp st(1)",
            "fscale",
            "fstp st(1)",
            "fstp st(1)",
        )
    }

    fn whole_power(base: f64, times: u32) -> f64 {
        let (mut base, mut left) = (base, times >> 1);
        let mut result = if times & 1 == 1 { base } else { 1. };
        loop {
            base *= base;
            if left & 1 == 1 {
                result *= base;
            }
            left >>= 1;
            if left == 0 {
                return result;
            }
        }
    }
    fn pow(x: f64, y: f64) -> f64 {
        // What isn't a computation is the same in every library.
        if x == 0. || x == 1. || y == 0. || !x.is_finite() || !y.is_finite() {
            return x.powf(y);
        }
        let size = x.abs();
        let sign = if x < 0. && (y * 0.5).fract() != 0. {
            -1.
        } else {
            1.
        };
        if y.fract() != 0. {
            if x < 0. {
                return f64::NAN;
            }
            if y == 0.5 {
                return x.sqrt();
            }
        } else if y.abs() <= f64::from(i32::MAX) {
            let times = y.abs() as u32;
            if times == 1 {
                return sign * if y < 0. { 1. / size } else { size };
            }
            let found = whole_power(size, times);
            return sign
                * match y < 0. {
                    true if found.is_infinite() && size > 1. => whole_power(1. / size, times),
                    true => 1. / found,
                    false => found,
                };
        }
        macro_rules! power {
            ($($log:literal),+) => {
                x87!(
                    f64, "qword", [size, y],
                    "fld1",
                    "fld qword ptr [{size}]",
                    $($log,)+
                    "fld qword ptr [{y}]",
                    "fmulp st(1), st(0)",
                    "fld st(0)",
                    "fldcw word ptr [{chopped}]",
                    "frndint",
                    "fldcw word ptr [{full}]",
                    "fsub st(1), st(0)",
                    "fxch st(1)",
                    "f2xm1",
                    "fld1",
                    "faddp st(1), st(0)",
                    "fscale",
                    "fstp st(1)",
                )
            };
        }
        sign * if (size - 1.).abs() <= NEAR {
            power!("fld1", "fsubp st(1), st(0)", "fyl2xp1")
        } else {
            power!("fyl2x")
        }
    }

    pub fn inverse_sinh(x: f64) -> f64 {
        if !x.is_finite() {
            return x;
        }
        let z = x.abs();
        let z = if z < 2f64.powi(512) {
            fast_log1p(z + z * (z / ((z * z + 1.).sqrt() + 1.)))
        } else {
            fast_log(2.) + fast_log(z)
        };
        z.copysign(x)
    }
    pub fn inverse_cosh(x: f64) -> f64 {
        if x.is_nan() || x < 1. {
            f64::NAN
        } else if x.is_infinite() {
            x
        } else if x > 4_294_967_296. {
            fast_log(x) + std::f64::consts::LN_2
        } else {
            fast_log(x + ((x + 1.) * (x - 1.)).sqrt())
        }
    }
    pub fn inverse_tanh(x: f64) -> f64 {
        let z = x.abs();
        if z.is_nan() || z > 1. {
            f64::NAN
        } else if z == 1. {
            f64::INFINITY.copysign(x)
        } else {
            (0.5 * fast_log1p((z + z) / (1. - z))).copysign(x)
        }
    }

    pub fn cube_root(x: f32) -> f32 {
        if !x.is_finite() || x == 0. {
            return x;
        }
        let size = x.abs();
        // The fraction is between 0.5 and 1.
        let (mut fraction, mut shift) = (size, 0);
        if fraction < f32::MIN_POSITIVE {
            fraction *= 16_777_216.;
            shift = -24;
        }
        let exponent = (fraction.to_bits() >> 23) as i32 - 126 + shift;
        let fraction = f32::from_bits(fraction.to_bits() & 0x7f_ffff | 126 << 23);
        let f = f64::from(fraction);
        let mut root =
            ((((-0.134_661_104_733_595_206_550_53 * f + 0.546_646_013_663_955_245_034_40) * f
                - 0.954_382_247_715_094_465_250_43)
                * f
                + 1.139_998_335_471_729_327_373_8)
                * f
                + 0.402_389_795_645_447_521_269_24) as f32;
        let by = [1., 1.259_921_049_894_873_2, 1.587_401_051_968_199_4]
            [exponent.unsigned_abs() as usize % 3];
        if exponent >= 0 {
            root *= by;
        } else {
            root /= by;
        }
        root *= 2f32.powi(exponent / 3);
        let less = f64::from(root - size / (root * root)) * 0.333_333_333_333;
        root = (f64::from(root) - less) as f32;
        root.copysign(x)
    }

    impl Libm for f64 {
        fn sine(self) -> Self {
            sin(self)
        }
        fn cosine(self) -> Self {
            cos(self)
        }
        fn tangent(self) -> Self {
            tan(self)
        }
        fn arcsine(self) -> Self {
            asin(self)
        }
        fn arccosine(self) -> Self {
            acos(self)
        }
        fn arctangent2(self, x: Self) -> Self {
            atan2(self, x)
        }
        fn power(self, by: Self) -> Self {
            pow(self, by)
        }
    }
    impl Libm for f32 {
        fn sine(self) -> Self {
            sin(self.into()) as f32
        }
        fn cosine(self) -> Self {
            cos(self.into()) as f32
        }
        fn tangent(self) -> Self {
            tan(self.into()) as f32
        }
        fn arcsine(self) -> Self {
            let x = f64::from(self);
            x87!(
                f32,
                "dword",
                [x],
                "fld qword ptr [{x}]",
                "fld st(0)",
                "fmul st(0), st(0)",
                "fld1",
                "fsubrp st(1), st(0)",
                "fsqrt",
                "fpatan",
            )
        }
        fn arccosine(self) -> Self {
            let x = f64::from(self);
            x87!(
                f32,
                "dword",
                [x],
                "fld qword ptr [{x}]",
                "fld st(0)",
                "fmul st(0), st(0)",
                "fld1",
                "fsubrp st(1), st(0)",
                "fsqrt",
                "fxch st(1)",
                "fpatan",
            )
        }
        fn arctangent2(self, x: Self) -> Self {
            let (y, x) = (f64::from(self), f64::from(x));
            x87!(
                f32,
                "dword",
                [x, y],
                "fld qword ptr [{y}]",
                "fld qword ptr [{x}]",
                "fpatan"
            )
        }
        fn power(self, by: Self) -> Self {
            pow(self.into(), by.into()) as f32
        }
    }
}
