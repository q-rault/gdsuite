//! Godot's random numbers: PCG32, with its seeds and its conversions.
use super::libm::{self, Libm};
use super::{
    faults::refused,
    lists, strings,
    value::{Arr, Value},
};
use anyhow::{Result, ensure};
use gdanalyzer::types::VariantType as T;
use std::{cell::RefCell, time::SystemTime};

const DEFAULT_SEED: u64 = 12_047_754_176_567_800_795;
const INCREMENT: u64 = 1_442_695_040_888_963_407;

pub struct Random {
    seed: u64,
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
            seed,
            state: 0,
            inc: INCREMENT << 1 | 1,
        };
        random.bits();
        random.state = random.state.wrapping_add(seed);
        random.bits();
        random
    }

    /// A generator with a seed of its own, as an object makes it.
    pub fn any() -> Self {
        let mut random = Self::new(DEFAULT_SEED);
        // Two objects made in the same microsecond don't give the same numbers.
        random.state ^= u64::from(bits()) << 32 | u64::from(bits());
        random.randomize();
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

    /// As `double`, with the bits that a smaller number holds.
    fn single(&mut self) -> f32 {
        let zeros = self.bits();
        if zeros == 0 {
            return 0.;
        }
        let significand = self.bits() | 1 << 31 | 1;
        significand as f32 * 2f32.powi(-32 - zeros.leading_zeros() as i32)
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

/// `RandomNumberGenerator`, whose numbers are of single precision.
pub struct Generator(RefCell<Random>);
impl Default for Generator {
    fn default() -> Self {
        Self(Random::any().into())
    }
}
impl Generator {
    pub fn property(&self, name: &str) -> Option<Value> {
        let random = self.0.borrow();
        Some(Value::Int(match name {
            "seed" => random.seed as i64,
            "state" => random.state as i64,
            _ => return None,
        }))
    }
    pub fn set_property(&self, name: &str, value: &Value) -> Result<bool> {
        let value = value.to_int()? as u64;
        let mut random = self.0.borrow_mut();
        match name {
            "seed" => *random = Random::new(value),
            "state" => random.state = value,
            _ => return Ok(false),
        }
        Ok(true)
    }

    pub fn call(&self, name: &str, args: &[Value]) -> Result<Option<Value>> {
        let real = |at: usize, default: f32| {
            let given = args.get(at).map(Value::to_float);
            given.map_or(Ok(default), |value| Ok::<_, anyhow::Error>(value? as f32))
        };
        let mut random = self.0.borrow_mut();
        Ok(Some(match (name, args) {
            ("randomize", []) => {
                random.randomize();
                Value::Nil
            }
            ("randi", []) => Value::Int(random.bits().into()),
            ("randf", []) => Value::Float(random.single().into()),
            ("randi_range", [_, _]) => {
                let (from, to) = (lists::narrow(args, 0, 0)?, lists::narrow(args, 1, 0)?);
                Value::Int(random.between(from as i32, to as i32))
            }
            ("randf_range", [_, _]) => {
                let (from, to) = (real(0, 0.)?, real(1, 0.)?);
                Value::Float((random.single() * (to - from) + from).into())
            }
            ("randfn", _) => {
                let (mean, deviation) = (real(0, 0.)?, real(1, 1.)?);
                let mut first = random.single();
                if f64::from(first) < 0.00001 {
                    first = (f64::from(first) + 0.00001) as f32;
                }
                let angle = (std::f32::consts::TAU * random.single()).cosine();
                let logarithm = libm::logarithm(first.into()) as f32;
                let far = f64::from(angle) * (-2. * f64::from(logarithm)).sqrt();
                let value = f64::from(mean) + f64::from(deviation) * far;
                Value::Float((value as f32).into())
            }
            ("rand_weighted", [weights]) => {
                let Value::Packed(_, weights) = weights.clone().cast(T::PackedFloat32Array)? else {
                    return Ok(None);
                };
                let weights = weights.items.borrow();
                let weights = weights.iter().map(|w| Ok(w.to_float()? as f32));
                weighted(&mut random, &weights.collect::<Result<Vec<f32>>>()?)?
            }
            _ => return Ok(None),
        }))
    }
}

/// `RandomPCG::rand_weighted`: the index of a weight, the larger the likelier.
fn weighted(random: &mut Random, weights: &[f32]) -> Result<Value> {
    let none = Value::Int(-1);
    if weights.is_empty() {
        return refused(
            none,
            "Condition \"p_weights.is_empty()\" is true. Returning: -1",
            "Weights array is empty.",
        );
    }
    let mut sum = 0f32;
    for (at, weight) in weights.iter().enumerate() {
        if *weight < 0. {
            let args = [Value::Float((*weight).into()), Value::Int(at as i64)];
            let why = "Weight array contains the negative value %f at index %d.";
            return refused(
                none,
                "Condition \"weights[i] < 0.0\" is true. Returning: -1",
                &strings::format(why, &args)?,
            );
        }
        sum += weight;
    }
    let mut left = random.single() * sum;
    for (at, weight) in weights.iter().enumerate() {
        left -= weight;
        if left < 0. {
            return Ok(Value::Int(at as i64));
        }
    }
    let last = weights.iter().rposition(|weight| *weight > 0.);
    Ok(last.map_or(none, |at| Value::Int(at as i64)))
}
