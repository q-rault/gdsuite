//! Godot's global random numbers: PCG32, with its seeds and its conversions.
use super::libm::{self, Libm};
use super::value::{Arr, Value};
use anyhow::{Result, ensure};
use gdanalyzer::types::VariantType as T;
use std::{cell::RefCell, time::SystemTime};

const INCREMENT: u64 = 1_442_695_040_888_963_407;

pub struct Random {
    state: u64,
    inc: u64,
}

thread_local! {
    static GLOBAL: RefCell<Random> = {
        let mut random = Random::new(0);
        random.randomize();
        RefCell::new(random)
    };
}

impl Random {
    pub fn new(seed: u64) -> Self {
        let mut random = Self {
            state: 0,
            inc: INCREMENT << 1 | 1,
        };
        random.bits();
        random.state = random.state.wrapping_add(seed);
        random.bits();
        random
    }

    fn randomize(&mut self) {
        let now = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |d| d.as_micros() as u64);
        *self = Self::new(now.wrapping_mul(self.state).wrapping_add(INCREMENT));
    }

    pub fn bits(&mut self) -> u32 {
        let old = self.state;
        self.state = old
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(self.inc);
        ((((old >> 18) ^ old) >> 27) as u32).rotate_right((old >> 59) as u32)
    }

    fn below(&mut self, bound: u32) -> u32 {
        let threshold = bound.wrapping_neg() % bound;
        loop {
            let r = self.bits();
            if r >= threshold {
                return r % bound;
            }
        }
    }

    fn double(&mut self) -> f64 {
        let zeros = self.bits();
        if zeros == 0 {
            return 0.;
        }
        let high = u64::from(self.bits()) << 32;
        let significand = high | u64::from(self.bits()) | 1 << 63 | 1;
        significand as f64 * 2f64.powi(-64 - zeros.leading_zeros() as i32)
    }

    fn between(&mut self, from: i32, to: i32) -> i64 {
        if from == to {
            return from.into();
        }
        let low = i64::from(from.min(to));
        let gap = (i64::from(from.max(to)) - low) as u32;
        low + i64::from(match gap.checked_add(1) {
            Some(bound) => self.below(bound),
            None => self.bits(),
        })
    }
}

pub fn bits() -> u32 {
    GLOBAL.with_borrow_mut(Random::bits)
}

pub fn shuffle(items: &mut [Value]) {
    for i in (1..items.len()).rev() {
        items.swap(i, bits() as usize % (i + 1));
    }
}

/// The global functions on random numbers.
pub fn utility(name: &str, args: &[Value]) -> Result<Option<Value>> {
    GLOBAL.with_borrow_mut(|random| {
        Ok(Some(match (name, args) {
            ("randomize", []) => {
                random.randomize();
                Value::Nil
            }
            ("seed", [seed]) => {
                *random = Random::new(seed.to_int()? as u64);
                Value::Nil
            }
            ("rand_from_seed", [seed]) => {
                let first = Random::new(seed.to_int()? as u64).bits();
                let pair = Arr {
                    items: vec![Value::Int(first.into()), seed.clone()].into(),
                    ..Default::default()
                };
                Value::Packed(T::PackedInt64Array, pair.into())
            }
            ("randi", []) => Value::Int(random.bits().into()),
            // One draw, unlike `RandomNumberGenerator.randf`.
            ("randf", []) => Value::Float(f64::from(random.bits() as f32) / 2f64.powi(32)),
            ("randi_range", [from, to]) => {
                Value::Int(random.between(from.to_int()? as i32, to.to_int()? as i32))
            }
            ("randf_range", [from, to]) => {
                let (from, to) = (from.to_float()?, to.to_float()?);
                Value::Float(random.double() * (to - from) + from)
            }
            ("randfn", [mean, deviation]) => {
                let (mean, deviation) = (mean.to_float()?, deviation.to_float()?);
                ensure!(deviation.is_finite(), "the deviation must be finite");
                let mut first = random.double();
                if first < 0.00001 {
                    first += 0.00001;
                }
                let angle = (std::f64::consts::TAU * random.double()).cosine();
                Value::Float(mean + deviation * (angle * (-2. * libm::logarithm(first)).sqrt()))
            }
            _ => return Ok(None),
        }))
    })
}
