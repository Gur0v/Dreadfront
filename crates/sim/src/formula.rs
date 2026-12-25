//! Numbers in the rules that depend on others, such as `125_000 * 2 ^ min(owned, 3)`.

use serde::Deserialize;

use crate::math;
use crate::rules::MOST;

/// What a formula can ask for. Each rule knows only some of these.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Var {
    Owned,
    Launched,
    Used,
    Level,
    Tiles,
    Troops,
    Most,
    Gold,
    Distance,
    Land,
    Time,
}

impl Var {
    const ALL: [(&'static str, Self); 11] = [
        ("owned", Self::Owned),
        ("launched", Self::Launched),
        ("used", Self::Used),
        ("level", Self::Level),
        ("tiles", Self::Tiles),
        ("troops", Self::Troops),
        ("most", Self::Most),
        ("gold", Self::Gold),
        ("distance", Self::Distance),
        ("land", Self::Land),
        ("time", Self::Time),
    ];
}

/// `<=` and `>=` as one sign.
const AT_MOST: u8 = b'[';
const AT_LEAST: u8 = b']';

#[derive(Clone, Debug)]
enum Expr {
    Number(f64),
    Var(Var),
    Negative(Box<Self>),
    Two(u8, Box<Self>, Box<Self>),
    Floor(Box<Self>),
    Exp(Box<Self>),
    Min(Box<Self>, Box<Self>),
    Max(Box<Self>, Box<Self>),
}

#[derive(Clone, Debug, Deserialize)]
#[serde(try_from = "Written")]
pub struct Formula(Expr);

#[derive(Deserialize)]
#[serde(untagged, expecting = "expected a number or a formula")]
enum Written {
    Number(f64),
    Text(String),
}

impl TryFrom<Written> for Formula {
    type Error = String;

    fn try_from(written: Written) -> Result<Self, String> {
        match written {
            Written::Number(n) => Ok(Self(Expr::Number(n))),
            Written::Text(text) => Self::read(&text),
        }
    }
}

impl Default for Formula {
    fn default() -> Self {
        Self(Expr::Number(0.0))
    }
}

impl Formula {
    pub(crate) fn read(text: &str) -> Result<Self, String> {
        // Some are worked out thousands of times a second.
        if text.len() > 300 {
            return Err("a formula is longer than 300 letters".into());
        }
        let mut parser = Parser { text, at: 0, depth: 0 };
        let expr = parser
            .comparison()
            .and_then(|e| if parser.peek().is_none() { Ok(e) } else { Err(parser.unexpected()) });
        expr.map(Self).map_err(|why| format!("{why} in the formula `{text}`"))
    }

    /// Whether it's anything but a plain 0.
    pub(crate) const fn is_set(&self) -> bool {
        !matches!(self.0, Expr::Number(0.0))
    }

    /// 0 for what has no value, such as 0 / 0.
    pub fn eval(&self, vars: &[(Var, f64)]) -> f64 {
        let value = self.0.eval(vars);
        // Never infinite, so that what's made of it is a number, too.
        if value.is_nan() { 0.0 } else { value.clamp(-1e18, 1e18) }
    }

    /// The same as a price or a count.
    pub fn whole(&self, vars: &[(Var, f64)]) -> u64 {
        self.eval(vars).clamp(0.0, MOST as f64) as u64
    }

    /// The first variable it uses that isn't one of these.
    pub(crate) fn stranger(&self, known: &[Var]) -> Option<&'static str> {
        let var = self.0.stranger(known)?;
        Var::ALL.iter().find(|v| v.1 == var).map(|v| v.0)
    }
}

impl Expr {
    fn eval(&self, vars: &[(Var, f64)]) -> f64 {
        match self {
            Self::Number(n) => *n,
            Self::Var(var) => vars.iter().find(|v| v.0 == *var).expect("checked when loading").1,
            Self::Negative(a) => -a.eval(vars),
            Self::Floor(a) => a.eval(vars).floor(),
            Self::Exp(a) => math::exp(a.eval(vars)),
            // Written out: the standard library's may pick either of 0 and -0.
            Self::Min(a, b) => {
                let (a, b) = (a.eval(vars), b.eval(vars));
                if a < b { a } else { b }
            }
            Self::Max(a, b) => {
                let (a, b) = (a.eval(vars), b.eval(vars));
                if a > b { a } else { b }
            }
            Self::Two(sign, a, b) => {
                let (a, b) = (a.eval(vars), b.eval(vars));
                match *sign {
                    b'+' => a + b,
                    b'-' => a - b,
                    b'*' => a * b,
                    b'/' => a / b,
                    b'<' => (a < b) as u8 as f64,
                    b'>' => (a > b) as u8 as f64,
                    AT_MOST => (a <= b) as u8 as f64,
                    AT_LEAST => (a >= b) as u8 as f64,
                    // Its bits differ between machines, and `math::pow` reads them.
                    _ if a.is_nan() || b.is_nan() => f64::NAN,
                    // Exact for whole powers, which `math::pow` isn't.
                    _ if b.fract() == 0.0 && (0.0..=64.0).contains(&b) => {
                        (0..b as u32).fold(1.0, |product, _| product * a)
                    }
                    _ => math::pow(a, b),
                }
            }
        }
    }

    fn stranger(&self, known: &[Var]) -> Option<Var> {
        match self {
            Self::Number(_) => None,
            Self::Var(var) => (!known.contains(var)).then_some(*var),
            Self::Negative(a) | Self::Floor(a) | Self::Exp(a) => a.stranger(known),
            Self::Two(_, a, b) | Self::Min(a, b) | Self::Max(a, b) => {
                a.stranger(known).or_else(|| b.stranger(known))
            }
        }
    }
}

struct Parser<'a> {
    text: &'a str,
    at: usize,
    depth: u32,
}

/// Mods are written by strangers: no formula gets deep enough to run out of stack.
fn count(terms: u32) -> Result<u32, String> {
    if terms < 50 { Ok(terms + 1) } else { Err("too many parts".into()) }
}

impl Parser<'_> {
    fn peek(&mut self) -> Option<u8> {
        let text = self.text.as_bytes();
        while text.get(self.at).is_some_and(u8::is_ascii_whitespace) {
            self.at += 1;
        }
        text.get(self.at).copied()
    }

    fn unexpected(&self) -> String {
        // Only whole characters are ever skipped.
        self.text[self.at..]
            .chars()
            .next()
            .map_or("something is missing at the end".into(), |c| format!("unexpected `{c}`"))
    }

    fn eat(&mut self, signs: &[u8]) -> Option<u8> {
        let sign = self.peek().filter(|c| signs.contains(c))?;
        self.at += 1;
        Some(sign)
    }

    fn expect(&mut self, sign: u8) -> Result<(), String> {
        self.eat(&[sign]).map(drop).ok_or_else(|| format!("missing `{}`", sign as char))
    }

    /// 1 if it's true, else 0.
    fn comparison(&mut self) -> Result<Expr, String> {
        let left = self.sum()?;
        let Some(sign) = self.eat(b"<>") else { return Ok(left) };
        let or_equal = self.text.as_bytes().get(self.at) == Some(&b'=');
        self.at += or_equal as usize;
        let sign = match (sign, or_equal) {
            (b'<', true) => AT_MOST,
            (_, true) => AT_LEAST,
            _ => sign,
        };
        Ok(Expr::Two(sign, Box::new(left), Box::new(self.sum()?)))
    }

    fn sum(&mut self) -> Result<Expr, String> {
        let mut left = self.product()?;
        let mut terms = 0;
        while let Some(sign) = self.eat(b"+-") {
            left = Expr::Two(sign, Box::new(left), Box::new(self.product()?));
            terms = count(terms)?;
        }
        Ok(left)
    }

    fn product(&mut self) -> Result<Expr, String> {
        let mut left = self.signed()?;
        let mut terms = 0;
        while let Some(sign) = self.eat(b"*/") {
            left = Expr::Two(sign, Box::new(left), Box::new(self.signed()?));
            terms = count(terms)?;
        }
        Ok(left)
    }

    /// A minus applies after a power: -2 ^ 2 is -4.
    fn signed(&mut self) -> Result<Expr, String> {
        self.depth = count(self.depth)?;
        let expr = if self.eat(b"-").is_some() {
            Expr::Negative(Box::new(self.signed()?))
        } else {
            let base = self.atom()?;
            if self.eat(b"^").is_some() {
                Expr::Two(b'^', Box::new(base), Box::new(self.signed()?))
            } else {
                base
            }
        };
        self.depth -= 1;
        Ok(expr)
    }

    fn word(&mut self, belongs: impl Fn(u8) -> bool) -> String {
        let start = self.at;
        while self.text.as_bytes().get(self.at).is_some_and(|c| belongs(*c)) {
            self.at += 1;
        }
        self.text[start..self.at].into()
    }

    fn atom(&mut self) -> Result<Expr, String> {
        match self.peek() {
            Some(b'(') => {
                self.at += 1;
                let inner = self.comparison()?;
                self.expect(b')')?;
                Ok(inner)
            }
            Some(b'0'..=b'9' | b'.') => {
                let digits = self.word(|c| c.is_ascii_digit() || c == b'.' || c == b'_').replace('_', "");
                digits.parse().map(Expr::Number).map_err(|_| format!("`{digits}` isn't a number"))
            }
            Some(b'a'..=b'z') => {
                let name = self.word(|c| c.is_ascii_lowercase() || c == b'_');
                if self.eat(b"(").is_none() {
                    let var = Var::ALL.iter().find(|v| v.0 == name).map(|v| Expr::Var(v.1));
                    return var.ok_or_else(|| format!("unknown name `{name}`"));
                }
                let first = Box::new(self.comparison()?);
                let expr = match &*name {
                    "floor" => Expr::Floor(first),
                    "exp" => Expr::Exp(first),
                    "min" | "max" => {
                        self.expect(b',')?;
                        let second = Box::new(self.comparison()?);
                        if name == "min" { Expr::Min(first, second) } else { Expr::Max(first, second) }
                    }
                    _ => return Err(format!("unknown function `{name}`")),
                };
                self.expect(b')')?;
                Ok(expr)
            }
            _ => Err(self.unexpected()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn formula(text: &str) -> Result<Formula, String> {
        Formula::read(text)
    }

    #[test]
    fn formulas_follow_the_usual_order() {
        let vars = [(Var::Owned, 2.0)];
        for (text, value) in [
            ("1 + 2 * 3", 7.0),
            ("(1 + 2) * 3", 9.0),
            ("10 - 4 - 3", 3.0),
            ("-2 ^ 2", -4.0),
            ("2 ^ 3 ^ 2", 512.0),
            ("125_000 * 2 ^ min(owned, 3)", 500_000.0),
            ("floor(7 / owned) + max(1, 0.5)", 4.0),
            ("0 / 0", 0.0),
            ("(0 / 0) ^ 0.5", 0.0),
            ("1 / 0 - 1 / 0", 0.0),
            ("1 + 1 >= owned", 1.0),
            ("owned < 2", 0.0),
            ("(owned <= 2) * (3 > 2) * 5", 5.0),
        ] {
            assert_eq!(formula(text).unwrap().eval(&vars), value, "{text}");
        }
        assert_eq!(formula("-5").unwrap().whole(&[]), 0);
        assert_eq!(formula("1 / 0").unwrap().whole(&[]), MOST);
    }

    #[test]
    fn broken_formulas_say_why() {
        for (text, why) in [
            ("1 +", "missing at the end"),
            ("(1", "missing `)`"),
            ("1 2", "unexpected `2`"),
            ("1 < 2 < 3", "unexpected `<`"),
            ("1 < = 2", "unexpected `=`"),
            ("silver * 2", "unknown name `silver`"),
            ("sin(1)", "unknown function `sin`"),
            ("1.2.3", "isn't a number"),
            ("é", "unexpected `é`"),
        ] {
            let error = formula(text).unwrap_err();
            assert!(error.contains(why), "{text}: {error}");
        }
        for deep in ["(".repeat(100_000), "-".repeat(100_000), "1+".repeat(100_000), "2^".repeat(100_000)] {
            assert!(formula(&deep).is_err());
            assert!(formula(&deep[..300]).is_err());
        }
        assert_eq!(formula("owned + tiles").unwrap().stranger(&[Var::Owned]), Some("tiles"));
    }
}
