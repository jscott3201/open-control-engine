//! Checked, closed engineering settings. One budget per import or emission.
//! The codec consumes the inner JSON text, before CXF string quoting. Pass
//! original numeric tokens to preserve decimal range checks before rounding.
//! Only explicit fields are written. Neither installation nor sampling is
//! determined here.
//!
//! ```
//! use oce_semantics::engineering::{Dir, IoBudget, Physical};
//! let mut reader = IoBudget::default();
//! let root = reader.decode_root(r#"{"controlledDevice":"AHU"}"#).unwrap();
//! assert_eq!(root.generate_pointlist, None);
//! let text = r#"{"physical":"sensor","trend":{"interval":0.125,"enable":false}}"#;
//! let port = reader.decode_port(text, Dir::In).unwrap();
//! assert_eq!(port.physical, Some(Physical::Sensor));
//! assert_eq!(IoBudget::default().encode_port(port, Dir::In).unwrap(), text);
//! ```
pub use oce_model::{
    Dir,
    interface::{Physical, PortSettings, RootSettings, TrendCadence, TrendRequest},
};

/// Literal CXF extension, never a context alias.
pub const PROPERTY: &str = "urn:oce:io";
/// Maximum written bytes between the outer JSON quotes per subject.
pub const MAX_SUBJECT: usize = 4096;
/// Maximum written bytes across all subjects.
pub const MAX_TOTAL: usize = 1024 * 1024;

/// Stable refusal categories.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Fault {
    /// Unsupported subject or misplaced key.
    Placement,
    /// Repeated decoded key.
    Duplicate,
    /// Invalid JSON shape or unknown key.
    Shape,
    /// Invalid field value.
    Value,
    /// Inconsistent requests.
    Conflict,
    /// A byte ceiling was exceeded.
    Limit,
}

/// Bounded diagnostic, with no authored payload.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[error("urn:oce:io {kind:?} at {field}")]
#[non_exhaustive]
pub struct IoError {
    /// Refusal category.
    pub kind: Fault,
    /// Schema field.
    pub field: &'static str,
}

impl IoError {
    /// The refusal of `field`, for a reader that finds a fault before these checks see the text.
    #[must_use]
    pub const fn new(kind: Fault, field: &'static str) -> Self {
        Self { kind, field }
    }
}

type Result<T> = std::result::Result<T, IoError>;
fn error(kind: Fault, field: &'static str) -> IoError {
    IoError::new(kind, field)
}
fn shape() -> IoError {
    error(Fault::Shape, "object")
}

/// Written-size budget. Failed operations leave it unchanged. CXF additionally
/// charges the original outer escapes before decoding any strings.
#[derive(Clone, Debug, Default)]
pub struct IoBudget(usize);
impl IoBudget {
    fn charge(&mut self, text: &str) -> Result<()> {
        let n = text.len()
            + text
                .bytes()
                .map(|b| match b {
                    b'"' | b'\\' | b'\n' | b'\r' | b'\t' => 1,
                    0..=31 => 5,
                    _ => 0,
                })
                .sum::<usize>();
        if n > MAX_SUBJECT || n > MAX_TOTAL - self.0 {
            return Err(error(Fault::Limit, "bytes"));
        }
        self.0 += n;
        Ok(())
    }

    /// Decode a root JSON object.
    /// # Errors
    /// Rejects malformed, misplaced or over-budget settings.
    pub fn decode_root(&mut self, text: &str) -> Result<RootSettings> {
        let mut root = RootSettings::default();
        let mut r = Reader::new(text)?;
        r.object(&["generatePointlist", "controlledDevice"], |r, key| {
            match key {
                "generatePointlist" => root.generate_pointlist = Some(r.flag()?),
                _ => root.controlled_device = Some(r.string()?),
            }
            Ok(())
        })?;
        r.end()?;
        check_root(&root)?;
        self.charge(text)?;
        Ok(root)
    }

    /// Decode a scalar port JSON object using its declared direction.
    /// # Errors
    /// Rejects malformed, conflicting, misplaced or over-budget settings.
    pub fn decode_port(&mut self, text: &str, dir: Dir) -> Result<PortSettings> {
        let mut port = PortSettings::default();
        let mut r = Reader::new(text)?;
        r.object(&["physical", "hardwired", "trend"], |r, key| {
            match key {
                "physical" => {
                    port.physical = Some(match r.string()?.as_str() {
                        "sensor" => Physical::Sensor,
                        "actuator" => Physical::Actuator,
                        "software" => Physical::Software,
                        _ => return Err(error(Fault::Value, "physical")),
                    })
                }
                "hardwired" => port.hardwired = Some(r.flag()?),
                _ => {
                    let mut interval = None;
                    let mut enable = None;
                    r.object(&["interval", "enable"], |r, key| {
                        if key == "interval" {
                            interval = Some(r.interval()?);
                        } else {
                            enable = Some(r.flag()?);
                        }
                        Ok(())
                    })?;
                    port.trend = Some(TrendRequest {
                        interval: interval.ok_or_else(|| error(Fault::Shape, "interval"))?,
                        enable,
                    });
                }
            }
            Ok(())
        })?;
        r.end()?;
        check_port(port, dir)?;
        self.charge(text)?;
        Ok(port)
    }

    /// Emit only explicitly supplied fields in canonical order.
    /// # Errors
    /// Rejects empty, invalid or over-budget root settings.
    pub fn encode_root(&mut self, root: &RootSettings) -> Result<String> {
        check_root(root)?;
        let mut fields = Vec::new();
        if let Some(on) = root.generate_pointlist {
            fields.push(format!("\"generatePointlist\":{on}"));
        }
        if let Some(label) = &root.controlled_device {
            let label = serde_json::to_string(label).map_err(|_| shape())?;
            fields.push(format!("\"controlledDevice\":{label}"));
        }
        self.emit(fields)
    }

    /// Emit only explicitly supplied fields in canonical order.
    /// # Errors
    /// Rejects empty, invalid, conflicting or over-budget port settings.
    pub fn encode_port(&mut self, port: PortSettings, dir: Dir) -> Result<String> {
        check_port(port, dir)?;
        let mut fields = Vec::new();
        if let Some(p) = port.physical {
            let name = match p {
                Physical::Sensor => "sensor",
                Physical::Actuator => "actuator",
                Physical::Software => "software",
            };
            fields.push(format!("\"physical\":\"{name}\""));
        }
        if let Some(on) = port.hardwired {
            fields.push(format!("\"hardwired\":{on}"));
        }
        if let Some(t) = port.trend {
            let num = serde_json::to_string(&t.interval).map_err(|_| shape())?;
            let num = num.strip_suffix(".0").unwrap_or(&num);
            let flag = t
                .enable
                .map_or_else(String::new, |v| format!(",\"enable\":{v}"));
            fields.push(format!("\"trend\":{{\"interval\":{num}{flag}}}"));
        }
        self.emit(fields)
    }
    fn emit(&mut self, fields: Vec<String>) -> Result<String> {
        let text = format!("{{{}}}", fields.join(","));
        self.charge(&text)?;
        Ok(text)
    }
}

fn check_root(root: &RootSettings) -> Result<()> {
    if root.generate_pointlist.is_none() && root.controlled_device.is_none() {
        return Err(shape());
    }
    if let Some(s) = &root.controlled_device {
        if s.len() > 256 {
            return Err(error(Fault::Limit, "controlledDevice"));
        }
        if s.trim().is_empty() || s.chars().any(char::is_control) {
            return Err(error(Fault::Value, "controlledDevice"));
        }
    }
    Ok(())
}
fn check_port(port: PortSettings, dir: Dir) -> Result<()> {
    if port == PortSettings::default() {
        return Err(shape());
    }
    if matches!(
        (dir, port.physical),
        (Dir::Out, Some(Physical::Sensor)) | (Dir::In, Some(Physical::Actuator))
    ) {
        return Err(error(Fault::Conflict, "physical"));
    }
    if port.physical == Some(Physical::Software) && port.hardwired == Some(true) {
        return Err(error(Fault::Conflict, "hardwired"));
    }
    if let Some(t) = port.trend
        && (t.interval.is_sign_negative() || !(0.0..=f64::from(u32::MAX)).contains(&t.interval))
    {
        return Err(error(Fault::Value, "interval"));
    }
    Ok(())
}

// Fixed grammar: no recursion through arbitrary input, no numeric conversion
// before checking the written decimal, no map that could fold duplicate keys.
struct Reader<'a>(&'a str);
impl<'a> Reader<'a> {
    fn new(text: &'a str) -> Result<Self> {
        if text.len() > MAX_SUBJECT {
            return Err(error(Fault::Limit, "bytes"));
        }
        Ok(Self(text))
    }
    fn eat(&mut self, s: &str) -> bool {
        self.0 = self.0.trim_start_matches([' ', '\n', '\r', '\t']);
        if let Some(rest) = self.0.strip_prefix(s) {
            self.0 = rest;
            true
        } else {
            false
        }
    }
    fn end(&mut self) -> Result<()> {
        self.eat("");
        if self.0.is_empty() {
            Ok(())
        } else {
            Err(shape())
        }
    }
    fn string(&mut self) -> Result<String> {
        self.eat("");
        let start = self.0;
        if !self.eat("\"") {
            return Err(shape());
        }
        let mut escaped = false;
        for (i, b) in self.0.bytes().enumerate() {
            if !escaped && b == b'"' {
                self.0 = &self.0[i + 1..];
                return serde_json::from_str(&start[..i + 2]).map_err(|_| shape());
            }
            escaped = !escaped && b == b'\\';
        }
        Err(shape())
    }
    fn flag(&mut self) -> Result<bool> {
        if self.eat("true") {
            Ok(true)
        } else if self.eat("false") {
            Ok(false)
        } else {
            Err(shape())
        }
    }
    fn object(
        &mut self,
        keys: &[&'static str],
        mut read: impl FnMut(&mut Self, &'static str) -> Result<()>,
    ) -> Result<()> {
        if !self.eat("{") {
            return Err(shape());
        }
        let mut seen = 0;
        loop {
            let key = self.string()?;
            let Some(i) = keys.iter().position(|&k| k == key) else {
                return Err(match key.as_str() {
                    "generatePointlist" | "controlledDevice" | "physical" | "hardwired"
                    | "trend" | "interval" | "enable" => error(Fault::Placement, "key"),
                    _ => shape(),
                });
            };
            if seen & (1 << i) != 0 {
                return Err(error(Fault::Duplicate, keys[i]));
            }
            seen |= 1 << i;
            if !self.eat(":") {
                return Err(shape());
            }
            read(self, keys[i])?;
            if self.eat("}") {
                return Ok(());
            }
            if !self.eat(",") {
                return Err(shape());
            }
        }
    }
    fn interval(&mut self) -> Result<f64> {
        self.eat("");
        let n = self
            .0
            .find([',', '}', ' ', '\t', '\r', '\n'])
            .unwrap_or(self.0.len());
        let (token, rest) = self.0.split_at(n);
        self.0 = rest;
        if n > 32 {
            return Err(error(Fault::Limit, "interval"));
        }
        let invalid = || error(Fault::Value, "interval");
        if token.starts_with('-') {
            return Err(invalid());
        }
        let (mantissa, exponent) = token.split_once(['e', 'E']).unwrap_or((token, "0"));
        let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
        let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
        if !digits(whole)
            || (whole.len() > 1 && whole.starts_with('0'))
            || (mantissa.contains('.') && !digits(fraction))
            || !digits(exponent.strip_prefix(['+', '-']).unwrap_or(exponent))
        {
            return Err(shape());
        }
        let sig = format!("{whole}{fraction}");
        let sig = sig.trim_start_matches('0');
        if sig.is_empty() {
            return Ok(0.0);
        }
        let exp = exponent.parse::<i32>().map_err(|_| invalid())?;
        let width = |s: &str| i32::try_from(s.len()).map_err(|_| invalid());
        let places = exp.saturating_add(width(sig)? - width(fraction)?);
        // At equal decimal magnitude compare significands padded with zeroes,
        // so a fractional excess smaller than one binary64 ulp still fails.
        if places > 10 || (places == 10 && format!("{sig:0<32}") > format!("{:0<32}", "4294967295"))
        {
            return Err(invalid());
        }
        token
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite() && *v > 0.0)
            .ok_or_else(invalid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_decimal_admission_precedes_rounding_and_preserves_subnormals() {
        let parse = |token: &str| {
            IoBudget::default()
                .decode_port(&format!(r#"{{"trend":{{"interval":{token}}}}}"#), Dir::Out)
        };
        for (token, want) in [
            ("0e+999", 0.0),
            ("5e-324", f64::from_bits(1)),
            ("1.25e-1", 0.125),
            ("429496729500e-2", 4294967295.0),
            ("4.294967295e9", 4294967295.0),
        ] {
            let settings = parse(token).unwrap();
            let t = settings.trend.unwrap();
            assert_eq!(t.interval.to_bits(), want.to_bits());
            assert_eq!(t.enable, None);
            let text = IoBudget::default().encode_port(settings, Dir::Out).unwrap();
            assert_eq!(
                IoBudget::default().decode_port(&text, Dir::Out).unwrap(),
                settings
            );
        }
        for token in [
            "-0",
            "-1",
            "1e-324",
            "4294967295.0000000001",
            "42949672950001e-4",
            "1e100",
            "01",
            "0.",
            "+1",
            "null",
            "NaN",
            "1e",
            "2e++1",
            "1.0.0",
            "[]",
        ] {
            assert!(parse(token).is_err(), "{token}");
        }
        assert!(parse(&format!("1.{}", "0".repeat(30))).is_ok());
        assert_eq!(
            parse(&format!("1.{}", "0".repeat(31))).unwrap_err().kind,
            Fault::Limit
        );
    }

    #[test]
    fn label_bytes_and_budget_are_transactional() {
        let root = |s: &str| RootSettings {
            generate_pointlist: None,
            controlled_device: Some(s.to_owned()),
        };
        let mut budget = IoBudget::default();
        for label in ["", " \t", "abc\u{7f}", &"é".repeat(129)] {
            assert!(budget.encode_root(&root(label)).is_err());
        }
        assert_eq!(budget.0, 0);
        let label = root(&"é".repeat(128));
        let text = budget.encode_root(&label).unwrap();
        assert_eq!(budget.decode_root(&text).unwrap(), label);
        let text = r#"{"generatePointlist":false}"#;
        let padded = format!("{text}{}", " ".repeat(MAX_SUBJECT - text.len() - 2));
        let mut budget = IoBudget::default();
        for _ in 0..MAX_TOTAL / MAX_SUBJECT {
            assert_eq!(
                budget.decode_root(&padded).unwrap().generate_pointlist,
                Some(false)
            );
        }
        assert_eq!(budget.decode_root(text).unwrap_err().kind, Fault::Limit);
        assert_eq!(budget.0, MAX_TOTAL);
    }
}
