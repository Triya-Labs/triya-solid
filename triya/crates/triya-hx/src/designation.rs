// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya CAD 3D contributors
//! The TEMA designation: three letters (front head, shell, rear head) and a size.
//!
//! The letters are the industry's common shorthand; what each one builds here is described in
//! words of our own (`triya/docs/exchanger-model.md`). The size is `<shell ID>-<tube length>` in
//! millimetres (`600-6000`), or `<port ID>/<kettle ID>-<tube length>` for a kettle (`K` shell).
//! The tube length is the nominal straight length: from the stationary tubesheet's outer face
//! to the other tubesheet's outer face, or to the bends' tangent line for U-tubes.

use std::fmt;

use crate::{HxError, Result};

/// The front (stationary) head.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Front {
    /// Channel with a removable cover.
    A,
    /// Bonnet: a channel closed by a formed head.
    B,
    /// Channel welded to the tubesheet, removable cover (removable bundle).
    C,
    /// Channel welded to the tubesheet and the shell, removable cover.
    N,
    /// Special high-pressure closure: a forged barrel and a closure plate (simplified).
    D,
}

/// The shell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shell {
    /// One-pass shell.
    E,
    /// Two-pass shell with a longitudinal baffle.
    F,
    /// Split flow.
    G,
    /// Double split flow.
    H,
    /// Divided flow.
    J,
    /// Kettle: a port, an eccentric cone up to a larger shell, a weir.
    K,
    /// Cross flow.
    X,
}

/// The rear head.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rear {
    /// Fixed tubesheet with a channel and removable cover.
    L,
    /// Fixed tubesheet with a bonnet.
    M,
    /// Fixed tubesheet, channel welded to it, removable cover.
    N,
    /// Outside packed floating head.
    P,
    /// Floating head with a split backing ring.
    S,
    /// Pull-through floating head.
    T,
    /// U-tube bundle.
    U,
    /// Externally sealed floating tubesheet (lantern ring).
    W,
}

impl Rear {
    /// A fixed tubesheet at the rear (the shell carries both tubesheets).
    pub fn fixed(self) -> bool {
        matches!(self, Rear::L | Rear::M | Rear::N)
    }

    /// A floating tubesheet at the rear.
    pub fn floating(self) -> bool {
        matches!(self, Rear::P | Rear::S | Rear::T | Rear::W)
    }

    /// The bundle can be pulled out of the shell.
    pub fn removable(self) -> bool {
        matches!(self, Rear::P | Rear::S | Rear::T | Rear::U | Rear::W)
    }
}

/// A parsed designation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Designation {
    pub front: Front,
    pub shell: Shell,
    pub rear: Rear,
}

impl fmt::Display for Designation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}{:?}{:?}", self.front, self.shell, self.rear)
    }
}

/// A parsed size (mm).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Size {
    /// Shell inside diameter (a kettle's port).
    pub shell_id: f64,
    /// A kettle's larger shell, inside diameter.
    pub kettle_id: Option<f64>,
    pub tube_length: f64,
}

fn bad(msg: impl Into<String>) -> HxError {
    HxError::Invalid(msg.into())
}

/// `AES`, `bem`, `AKT 600/1000-6000` (letters, then an optional size).
pub fn parse(text: &str) -> Result<(Designation, Option<Size>)> {
    let text = text.trim();
    if text.len() > 64 {
        return Err(bad("a designation is three letters and a size"));
    }
    let mut chars = text.chars();
    let letters: Vec<char> = chars.by_ref().take(3).map(|c| c.to_ascii_uppercase()).collect();
    let (Some(f), Some(s), Some(r)) = (letters.first(), letters.get(1), letters.get(2)) else {
        return Err(bad("a designation starts with three letters: front head, shell, rear head (e.g. AES)"));
    };
    let front = match f {
        'A' => Front::A,
        'B' => Front::B,
        'C' => Front::C,
        'N' => Front::N,
        'D' => Front::D,
        _ => return Err(bad(format!("front head `{f}`: one of A, B, C, N, D"))),
    };
    let shell = match s {
        'E' => Shell::E,
        'F' => Shell::F,
        'G' => Shell::G,
        'H' => Shell::H,
        'J' => Shell::J,
        'K' => Shell::K,
        'X' => Shell::X,
        _ => return Err(bad(format!("shell `{s}`: one of E, F, G, H, J, K, X"))),
    };
    let rear = match r {
        'L' => Rear::L,
        'M' => Rear::M,
        'N' => Rear::N,
        'P' => Rear::P,
        'S' => Rear::S,
        'T' => Rear::T,
        'U' => Rear::U,
        'W' => Rear::W,
        _ => return Err(bad(format!("rear head `{r}`: one of L, M, N, P, S, T, U, W"))),
    };
    let d = Designation { front, shell, rear };
    let rest: String = chars.collect();
    let rest = rest.trim().trim_start_matches(['-', ' ']).trim();
    let size = if rest.is_empty() { None } else { Some(parse_size(rest)?) };
    Ok((d, size))
}

fn number(s: &str, what: &str) -> Result<f64> {
    let v: f64 = s.trim().parse().map_err(|_| bad(format!("{what} `{}` is not a number of millimetres", s.chars().take(20).collect::<String>())))?;
    if v.is_finite() && v > 0.0 && v <= 1e5 { Ok(v) } else { Err(bad(format!("{what} must be 0 … 100000 mm"))) }
}

/// `600-6000` or `600/1000-6000`.
pub fn parse_size(text: &str) -> Result<Size> {
    let (d, l) = text.split_once('-').ok_or_else(|| bad("a size is `<shell ID>-<tube length>` in mm, e.g. 600-6000"))?;
    let (shell_id, kettle_id) = match d.split_once('/') {
        Some((p, k)) => (number(p, "the port ID")?, Some(number(k, "the kettle ID")?)),
        None => (number(d, "the shell ID")?, None),
    };
    Ok(Size { shell_id, kettle_id, tube_length: number(l, "the tube length")? })
}

impl Designation {
    /// Combinations this modeller builds; others are refused with the reason.
    pub fn check(&self, passes: u32) -> Result<()> {
        let Designation { front, shell, rear } = *self;
        if shell == Shell::K && !matches!(rear, Rear::T | Rear::U) {
            return Err(bad(format!("{self}: a kettle's bundle comes out through its port: rear head T or U")));
        }
        if front == Front::C && rear.fixed() {
            return Err(bad(format!("{self}: a C channel comes off with the bundle; a fixed tubesheet with a welded channel is N")));
        }
        if matches!(front, Front::N | Front::D) && rear.floating() {
            return Err(bad(format!("{self}: an {front:?} front welds the tubesheet to the shell, so the floating bundle could not come out")));
        }
        if !matches!(passes, 1 | 2 | 4 | 6 | 8) {
            return Err(bad(format!("{passes} tube passes: 1, 2, 4, 6 or 8")));
        }
        if rear == Rear::U && !matches!(passes, 2 | 4) {
            return Err(bad(format!("{self}: a U-bundle has 2 or 4 tube passes here (more come with the tube layout engine)")));
        }
        if matches!(rear, Rear::P | Rear::S | Rear::T) && passes % 2 == 1 {
            return Err(bad(format!("{self}: one tube pass through a floating head needs a packed nozzle in its cover, not modelled")));
        }
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn letters_and_sizes() {
        let (d, s) = parse("aes 600-6000").unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(d.to_string(), "AES");
        assert_eq!(s, Some(Size { shell_id: 600.0, kettle_id: None, tube_length: 6000.0 }));
        let (d, s) = parse("AKT 600/1000-4877").unwrap_or_else(|e| panic!("{e}"));
        assert_eq!((d.shell, d.rear), (Shell::K, Rear::T));
        assert_eq!(s.and_then(|s| s.kettle_id), Some(1000.0));
        assert_eq!(parse("BEU").map(|(_, s)| s).ok(), Some(None));
        for bad in ["", "A", "AE", "QES", "AQS", "AEQ", "AES 600", "AES x-6000", "AES 600-NaN", "AES 0-6000", "AES 600-1e9", "AES 600--5"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
        assert!(parse("AKL").and_then(|(d, _)| d.check(2)).is_err());
        assert!(parse("CEM").and_then(|(d, _)| d.check(2)).is_err());
        assert!(parse("NES").and_then(|(d, _)| d.check(2)).is_err());
        assert!(parse("BEU").and_then(|(d, _)| d.check(1)).is_err());
        assert!(parse("AES").and_then(|(d, _)| d.check(1)).is_err());
        assert!(parse("AEW").and_then(|(d, _)| d.check(1)).is_ok());
        assert!(parse("BEM").and_then(|(d, _)| d.check(1)).is_ok());
    }
}
