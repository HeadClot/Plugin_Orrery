//! Reading typed numbers: `1.5 AU`, `400,000 km`, `2 earth`, `1 AU + 500 km`,
//! and changes to the old value such as `*1.2`, `/2`, `+500 km` or `- 500 km`.
//!
//! A plain `-5` is the number minus five. With a space, `- 5` takes five away
//! from the old value.

use crate::constants::*;

/// What a number measures. It decides which units may be typed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quantity {
    /// Kilometres.
    Length,
    /// Kilograms.
    Mass,
    /// Days.
    Time,
    /// Degrees.
    Angle,
    /// Kilometres a second.
    Speed,
    /// Times the Earth's pull at its surface.
    Gravity,
    /// Grams a cubic centimetre.
    Density,
    /// Kelvin.
    Temperature,
    /// A plain number, or a share such as `40%`.
    Plain,
}

/// Why typed text was not understood. The old value is kept.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum TypingError {
    #[error("Type a number, such as 1.5 AU, 2 earth or *1.2.")]
    Empty,
    #[error("\"{0}\" is not a number. Try 1.5 AU, 2 earth or *1.2.")]
    NotANumber(String),
    #[error("\"{unit}\" is not a unit for this value. It takes {known}.")]
    UnknownUnit { unit: String, known: String },
    #[error("Something is missing at the end.")]
    Unfinished,
    #[error("\"{0}\" does not belong there.")]
    Unexpected(String),
    #[error("Multiply or divide by a plain number, without a unit.")]
    TwoUnits,
    #[error("That divides by zero.")]
    DividesByZero,
    #[error("That number is too big.")]
    TooBig,
}

const LENGTHS: &[(&str, f64)] = &[
    ("km", 1.0),
    ("m", 0.001),
    ("au", AU_KM),
    ("earth", EARTH_RADIUS_KM),
    ("moon", MOON_RADIUS_KM),
    ("jupiter", JUPITER_RADIUS_KM),
    ("sun", SUN_RADIUS_KM),
];
const MASSES: &[(&str, f64)] = &[
    ("kg", 1.0),
    ("t", 1000.0),
    ("earth", EARTH_MASS_KG),
    ("moon", MOON_MASS_KG),
    ("jupiter", JUPITER_MASS_KG),
    ("sun", SUN_MASS_KG),
];
const TIMES: &[(&str, f64)] = &[
    ("days", 1.0),
    ("day", 1.0),
    ("d", 1.0),
    ("hours", 1.0 / 24.0),
    ("hour", 1.0 / 24.0),
    ("h", 1.0 / 24.0),
    ("min", 1.0 / 1440.0),
    ("s", 1.0 / SECONDS_PER_DAY),
    ("years", DAYS_PER_YEAR),
    ("year", DAYS_PER_YEAR),
    ("y", DAYS_PER_YEAR),
];
const ANGLES: &[(&str, f64)] = &[
    ("deg", 1.0),
    ("\u{b0}", 1.0),
    ("turns", 360.0),
    ("turn", 360.0),
];
const SPEEDS: &[(&str, f64)] = &[("km/s", 1.0), ("m/s", 0.001), ("c", 299_792.458)];
const GRAVITIES: &[(&str, f64)] = &[("g", 1.0), ("m/s2", 1.0 / STANDARD_GRAVITY)];
const DENSITIES: &[(&str, f64)] = &[("g/cm3", 1.0), ("kg/m3", 0.001)];
const TEMPERATURES: &[(&str, f64)] = &[("k", 1.0)];
const SHARES: &[(&str, f64)] = &[("%", 0.01)];

impl Quantity {
    /// The units that may be typed, with the size of each in the saved unit.
    pub fn units(self) -> &'static [(&'static str, f64)] {
        match self {
            Self::Length => LENGTHS,
            Self::Mass => MASSES,
            Self::Time => TIMES,
            Self::Angle => ANGLES,
            Self::Speed => SPEEDS,
            Self::Gravity => GRAVITIES,
            Self::Density => DENSITIES,
            Self::Temperature => TEMPERATURES,
            Self::Plain => SHARES,
        }
    }

    fn unit(self, name: &str) -> Result<f64, TypingError> {
        let wanted = name.to_lowercase();
        let known = self.units();
        match known.iter().find(|(unit, _)| *unit == wanted) {
            Some((_, size)) => Ok(*size),
            None => Err(TypingError::UnknownUnit {
                unit: name.to_owned(),
                known: known
                    .iter()
                    .map(|(unit, _)| *unit)
                    .collect::<Vec<_>>()
                    .join(", "),
            }),
        }
    }
}

/// Reads `text` typed over the value `old`. A number without a unit is in
/// `shown_unit`: the size, in the saved unit, of the unit the field shows.
pub fn read(text: &str, quantity: Quantity, old: f64, shown_unit: f64) -> Result<f64, TypingError> {
    let text = text.trim();
    let Some(first) = text.chars().next() else {
        return Err(TypingError::Empty);
    };
    let rest = &text[first.len_utf8()..];
    let changes_old = match first {
        '*' | '/' | '+' => true,
        '-' => rest.starts_with(char::is_whitespace),
        _ => false,
    };
    let mut reader = Reader {
        tokens: split(if changes_old { rest } else { text })?,
        next: 0,
        quantity,
    };
    let typed = reader.sum(shown_unit)?;
    if let Some(token) = reader.peek() {
        return Err(TypingError::Unexpected(token.shown()));
    }
    let value = match (changes_old, first) {
        (true, '*' | '/') if typed.has_unit => return Err(TypingError::TwoUnits),
        (true, '*') => old * typed.number,
        (true, '/') if typed.number == 0.0 => return Err(TypingError::DividesByZero),
        (true, '/') => old / typed.number,
        (true, '+') => old + typed.in_saved_unit(shown_unit),
        (true, _) => old - typed.in_saved_unit(shown_unit),
        (false, _) => typed.in_saved_unit(shown_unit),
    };
    if value.is_finite() {
        Ok(value)
    } else {
        Err(TypingError::TooBig)
    }
}

/// A number on its way: already in the saved unit once it has a unit.
#[derive(Clone, Copy)]
struct Typed {
    number: f64,
    has_unit: bool,
}

impl Typed {
    fn in_saved_unit(self, shown_unit: f64) -> f64 {
        if self.has_unit {
            self.number
        } else {
            self.number * shown_unit
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Number(f64),
    Unit(String),
    Sign(char),
}

impl Token {
    fn shown(&self) -> String {
        match self {
            Self::Number(number) => number.to_string(),
            Self::Unit(unit) => unit.clone(),
            Self::Sign(sign) => sign.to_string(),
        }
    }
}

/// Cuts the text into numbers, units and signs.
fn split(text: &str) -> Result<Vec<Token>, TypingError> {
    let mut tokens = Vec::new();
    let mut rest = text.trim_start();
    while let Some(first) = rest.chars().next() {
        let length = if first.is_ascii_digit() || first == '.' {
            let length = number_length(rest);
            tokens.push(Token::Number(number(&rest[..length])?));
            length
        } else if "+-*/()".contains(first) {
            tokens.push(Token::Sign(first));
            1
        } else {
            let length = unit_length(rest);
            if length == 0 {
                return Err(TypingError::Unexpected(first.to_string()));
            }
            tokens.push(Token::Unit(rest[..length].to_owned()));
            length
        };
        rest = rest[length..].trim_start();
    }
    Ok(tokens)
}

/// How much of the start of `text` is one number, such as `1,500.5e24`.
fn number_length(text: &str) -> usize {
    let bytes = text.as_bytes();
    let is_digit = |at: usize| bytes.get(at).is_some_and(u8::is_ascii_digit);
    let mut end = 0;
    while end < bytes.len() && (is_digit(end) || b".,".contains(&bytes[end])) {
        end += 1;
    }
    // "e" is part of the number only with digits after it: not in "2 earth".
    if matches!(bytes.get(end), Some(b'e' | b'E')) {
        let sign = usize::from(matches!(bytes.get(end + 1), Some(b'+' | b'-')));
        if is_digit(end + 1 + sign) {
            end += 1 + sign;
            while is_digit(end) {
                end += 1;
            }
        }
    }
    end
}

/// Reads a number. Commas may only stand between groups of three digits:
/// `1,5` could mean 1.5 or 15, so it is refused instead of guessed.
fn number(text: &str) -> Result<f64, TypingError> {
    let bad = || TypingError::NotANumber(text.to_owned());
    let whole = text.split(['.', 'e', 'E']).next().unwrap_or_default();
    let mut groups = whole.split(',');
    let first = groups.next().unwrap_or_default();
    if whole.contains(',')
        && !((1..=3).contains(&first.len()) && groups.all(|group| group.len() == 3))
    {
        return Err(bad());
    }
    if text[whole.len()..].contains(',') {
        return Err(bad());
    }
    text.replace(',', "").parse().map_err(|_| bad())
}

/// How much of the start of `text` is one unit, such as `km/s` or `g/cm3`.
fn unit_length(text: &str) -> usize {
    let letters = |text: &str| {
        text.find(|c: char| !(c.is_alphanumeric() || c == '%' || c == '\u{b0}'))
            .unwrap_or(text.len())
    };
    let first = letters(text);
    // "/" belongs to the unit only straight before a letter: not in "4 km / 2".
    match text[first..].strip_prefix('/') {
        Some(rest) if first > 0 && rest.starts_with(char::is_alphabetic) => {
            first + 1 + letters(rest)
        }
        _ => first,
    }
}

struct Reader {
    tokens: Vec<Token>,
    next: usize,
    quantity: Quantity,
}

impl Reader {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.next)
    }

    /// Takes the next token when it is one of `signs`.
    fn sign(&mut self, signs: &[char]) -> Option<char> {
        match self.peek() {
            Some(Token::Sign(sign)) if signs.contains(sign) => {
                let sign = *sign;
                self.next += 1;
                Some(sign)
            }
            _ => None,
        }
    }

    /// Parts added together. A part without a unit takes the shown one as soon
    /// as another part has a unit.
    fn sum(&mut self, shown_unit: f64) -> Result<Typed, TypingError> {
        let mut total = self.product(shown_unit)?;
        while let Some(sign) = self.sign(&['+', '-']) {
            let mut part = self.product(shown_unit)?;
            if total.has_unit != part.has_unit {
                total.number = total.in_saved_unit(shown_unit);
                part.number = part.in_saved_unit(shown_unit);
                total.has_unit = true;
            }
            total.number += if sign == '+' {
                part.number
            } else {
                -part.number
            };
        }
        Ok(total)
    }

    fn product(&mut self, shown_unit: f64) -> Result<Typed, TypingError> {
        let mut total = self.factor(shown_unit)?;
        while let Some(sign) = self.sign(&['*', '/']) {
            let part = self.factor(shown_unit)?;
            if part.has_unit && (sign == '/' || total.has_unit) {
                return Err(TypingError::TwoUnits);
            }
            if sign == '/' && part.number == 0.0 {
                return Err(TypingError::DividesByZero);
            }
            total.number = match sign {
                '*' => total.number * part.number,
                _ => total.number / part.number,
            };
            total.has_unit |= part.has_unit;
        }
        Ok(total)
    }

    /// One number, or a sum in brackets, with its unit.
    fn factor(&mut self, shown_unit: f64) -> Result<Typed, TypingError> {
        if self.sign(&['-']).is_some() {
            let mut value = self.factor(shown_unit)?;
            value.number = -value.number;
            return Ok(value);
        }
        let mut value = if self.sign(&['(']).is_some() {
            let value = self.sum(shown_unit)?;
            if self.sign(&[')']).is_none() {
                return Err(TypingError::Unfinished);
            }
            value
        } else {
            match self.peek() {
                Some(Token::Number(number)) => {
                    let number = *number;
                    self.next += 1;
                    Typed {
                        number,
                        has_unit: false,
                    }
                }
                Some(Token::Unit(text)) => return Err(TypingError::NotANumber(text.clone())),
                Some(token) => return Err(TypingError::Unexpected(token.shown())),
                None => return Err(TypingError::Unfinished),
            }
        };
        if let Some(Token::Unit(name)) = self.peek() {
            let size = self.quantity.unit(name)?;
            if value.has_unit {
                return Err(TypingError::TwoUnits);
            }
            self.next += 1;
            value = Typed {
                number: value.number * size,
                has_unit: true,
            };
        }
        Ok(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads a length typed over 1,000 km, in a field that shows km.
    fn length(text: &str) -> Result<f64, TypingError> {
        read(text, Quantity::Length, 1000.0, 1.0)
    }

    #[test]
    fn the_examples_of_the_spec_are_understood() {
        assert_eq!(length("1.5 AU"), Ok(1.5 * AU_KM));
        assert_eq!(length("400000 km"), Ok(400_000.0));
        assert_eq!(length("400,000km"), Ok(400_000.0));
        assert_eq!(length("2 earth"), Ok(2.0 * EARTH_RADIUS_KM));
        assert_eq!(length("*1.2"), Ok(1200.0));
        assert_eq!(
            read("2 Earth", Quantity::Mass, 0.0, 1.0),
            Ok(2.0 * EARTH_MASS_KG)
        );
    }

    #[test]
    fn a_leading_sign_changes_the_old_value() {
        assert_eq!(length("+500 m"), Ok(1000.5));
        assert_eq!(length("- 200"), Ok(800.0));
        assert_eq!(length("-200"), Ok(-200.0));
        assert_eq!(length("/4"), Ok(250.0));
        assert_eq!(length("*(1+1)"), Ok(2000.0));
    }

    #[test]
    fn simple_sums_work() {
        assert_eq!(length("1 AU + 500 km"), Ok(AU_KM + 500.0));
        assert_eq!(length("(1 + 2) * 3"), Ok(9.0));
        assert_eq!(length("2 * 3 km"), Ok(6.0));
        assert_eq!(length("6 km / 2"), Ok(3.0));
        assert_eq!(length("10 - 2 - 3"), Ok(5.0));
        assert_eq!(length("1e3"), Ok(1000.0));
        assert_eq!(length("1.5E-1 km"), Ok(0.15));
        assert_eq!(length("-(2 + 3) km"), Ok(-5.0));
    }

    #[test]
    fn a_bare_number_is_in_the_unit_shown() {
        assert_eq!(read("2", Quantity::Length, 0.0, AU_KM), Ok(2.0 * AU_KM));
        let mixed = read("1 + 500 km", Quantity::Length, 0.0, AU_KM);
        assert_eq!(mixed, Ok(AU_KM + 500.0));
        assert_eq!(read("*2", Quantity::Length, AU_KM, AU_KM), Ok(2.0 * AU_KM));
    }

    #[test]
    fn units_with_a_slash_work() {
        assert_eq!(read("5 m/s", Quantity::Speed, 0.0, 1.0), Ok(0.005));
        assert_eq!(read("5500 kg/m3", Quantity::Density, 0.0, 1.0), Ok(5.5));
        assert_eq!(read("40%", Quantity::Plain, 0.0, 1.0), Ok(0.4));
        assert_eq!(read("90\u{b0}", Quantity::Angle, 0.0, 1.0), Ok(90.0));
    }

    #[test]
    fn what_cannot_be_read_says_why() {
        use TypingError::*;
        assert_eq!(length("  "), Err(Empty));
        assert_eq!(length("1,5 AU"), Err(NotANumber("1,5".into())));
        assert_eq!(length("1.2.3"), Err(NotANumber("1.2.3".into())));
        assert_eq!(length("big"), Err(NotANumber("big".into())));
        assert_eq!(length("2 +"), Err(Unfinished));
        assert_eq!(length("*"), Err(Unfinished));
        assert_eq!(length("(2"), Err(Unfinished));
        assert_eq!(length("2 3"), Err(Unexpected("3".into())));
        assert_eq!(length("2 km km"), Err(Unexpected("km".into())));
        assert_eq!(length("2 # 3"), Err(Unexpected("#".into())));
        assert_eq!(length("2 km * 3 km"), Err(TwoUnits));
        assert_eq!(length("*2 km"), Err(TwoUnits));
        assert_eq!(length("4 / 0"), Err(DividesByZero));
        assert_eq!(length("/0"), Err(DividesByZero));
        assert_eq!(length("1e999"), Err(TooBig));
        assert!(matches!(length("2 kg"), Err(UnknownUnit { .. })));
    }

    #[test]
    fn any_text_ends_without_a_crash() {
        let mut random = crate::Random::new(3);
        let letters: Vec<char> = "0159.,eE+-*/() kmAUg%\u{b0}\u{3bc}\u{1f319}"
            .chars()
            .collect();
        for _ in 0..50_000 {
            let length = random.next() % 12;
            let text: String = (0..length)
                .map(|_| letters[(random.next() % letters.len() as u64) as usize])
                .collect();
            if let Ok(value) = read(&text, Quantity::Length, 1.0, 1.0) {
                assert!(value.is_finite(), "{text}");
            }
        }
    }
}
