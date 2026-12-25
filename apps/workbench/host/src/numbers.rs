//! What a number field takes: a number, or a calculation as in Godot's
//! inspector, such as `2*3`, `(1,5+2)/4` or `sqrt(2)`. A division keeps its
//! decimals, a comma stands for a point, and a degree sign means nothing.

/// The longest calculation a field takes.
pub(crate) const LONGEST: usize = 64;

/// Whether a number field may hold this character.
pub(crate) fn takes(c: char) -> bool {
    c.is_ascii_alphanumeric() || " .,+-*/%()_°".contains(c)
}

/// The value of a calculation, when it has a finite one.
pub(crate) fn evaluate(text: &str) -> Option<f64> {
    let text: String = text.chars().filter(|c| !c.is_whitespace() && *c != '°').map(|c| if c == ',' { '.' } else { c }).collect();
    if text.len() > LONGEST {
        return None;
    }
    let mut reader = Reader { text: &text };
    let value = reader.sum()?;
    (reader.text.is_empty() && value.is_finite()).then_some(value)
}

struct Reader<'a> {
    /// What is left to read.
    text: &'a str,
}

impl Reader<'_> {
    fn take(&mut self, sign: &str) -> bool {
        match self.text.strip_prefix(sign) {
            Some(rest) => {
                self.text = rest;
                true
            }
            None => false,
        }
    }

    fn sum(&mut self) -> Option<f64> {
        let mut value = self.product()?;
        loop {
            if self.take("+") {
                value += self.product()?;
            } else if self.take("-") {
                value -= self.product()?;
            } else {
                return Some(value);
            }
        }
    }

    fn product(&mut self) -> Option<f64> {
        let mut value = self.signed()?;
        loop {
            if self.take("*") {
                value *= self.signed()?;
            } else if self.take("/") {
                value /= self.signed()?;
            } else if self.take("%") {
                value %= self.signed()?;
            } else {
                return Some(value);
            }
        }
    }

    fn signed(&mut self) -> Option<f64> {
        if self.take("-") {
            return Some(-self.signed()?);
        }
        if self.take("+") {
            return self.signed();
        }
        let value = self.single()?;
        // As in GDScript, -2**2 is -4.
        if self.take("**") { Some(value.powf(self.signed()?)) } else { Some(value) }
    }

    fn single(&mut self) -> Option<f64> {
        if self.take("(") {
            let value = self.sum()?;
            return self.take(")").then_some(value);
        }
        let name = self.text.len() - self.text.trim_start_matches(|c: char| c.is_ascii_alphabetic() || c == '_').len();
        if name > 0 {
            let (name, rest) = self.text.split_at(name);
            self.text = rest;
            return self.named(name);
        }
        let digits = |text: &str| text.bytes().take_while(u8::is_ascii_digit).count();
        let mut end = digits(self.text);
        if self.text[end..].starts_with('.') {
            end += 1 + digits(&self.text[end + 1..]);
        }
        if let Some(exponent) = self.text[end..].strip_prefix(['e', 'E']) {
            let unsigned = exponent.strip_prefix(['+', '-']).unwrap_or(exponent);
            if digits(unsigned) > 0 {
                end += 1 + exponent.len() - unsigned.len() + digits(unsigned);
            }
        }
        let (number, rest) = self.text.split_at(end);
        self.text = rest;
        number.parse().ok()
    }

    /// A constant, or a function of one number, by its name in GDScript.
    fn named(&mut self, name: &str) -> Option<f64> {
        match name {
            "PI" | "pi" => return Some(std::f64::consts::PI),
            "TAU" | "tau" => return Some(std::f64::consts::TAU),
            _ => {}
        }
        let function: fn(f64) -> f64 = match name {
            "sqrt" => f64::sqrt,
            "sin" => f64::sin,
            "cos" => f64::cos,
            "tan" => f64::tan,
            "abs" => f64::abs,
            "floor" => f64::floor,
            "ceil" => f64::ceil,
            "round" => f64::round,
            "deg_to_rad" => f64::to_radians,
            "rad_to_deg" => f64::to_degrees,
            _ => return None,
        };
        if !self.take("(") {
            return None;
        }
        let value = self.sum()?;
        self.take(")").then(|| function(value))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calculates_as_the_inspector_of_godot() {
        for (text, value) in [
            ("2*3", 6.),
            (" -0,25 ", -0.25),
            ("1 + 2 * 3 - 4", 3.),
            ("(1,5 + 2) / 4", 0.875),
            ("1/2", 0.5),
            ("7 % 4", 3.),
            ("-2**2", -4.),
            ("2**-1", 0.5),
            ("2 * -3", -6.),
            ("2e3 + 1E-1", 2000.1),
            (".5", 0.5),
            ("3.", 3.),
            ("45°*2", 90.),
            ("sqrt(16) + abs(-1)", 5.),
            ("rad_to_deg(PI)", 180.),
            ("round(TAU)", 6.),
        ] {
            let found = evaluate(text).unwrap_or_else(|| panic!("{text}"));
            assert!((found - value).abs() < 1e-9, "{text}: {found}");
        }
        for text in ["", ".", "2*", "(1", "1)", "1/0", "sqrt(-1)", "2 3 x", "sqrt 4", "exec(1)", "1..2", "--", "é"] {
            assert_eq!(evaluate(text), None, "{text}");
        }
        assert_eq!(evaluate(&"(".repeat(5000)), None);
    }
}
