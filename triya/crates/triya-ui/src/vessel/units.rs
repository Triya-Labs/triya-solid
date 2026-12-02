// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya CAD 3D contributors
//! Display units (Plan-2 T11): the vessel stores millimetres; the workspace shows and reads
//! lengths in the vessel's `units.display` (mm or inch). Only what a person sees and types is
//! converted, at the field: every command still gets millimetres.

use triya_vessel::model::LengthUnit;

use super::edits::{fmt_num, parse_mm};

const MM_PER_INCH: f64 = 25.4;

/// The unit lengths are shown in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Units(pub LengthUnit);

impl Units {
    pub fn suffix(self) -> &'static str {
        match self.0 {
            LengthUnit::Mm => "mm",
            LengthUnit::Inch => "in",
        }
    }

    /// Millimetres as shown: `1600` or `62.992`.
    pub fn show(self, mm: f64) -> String {
        match self.0 {
            LengthUnit::Mm => fmt_num(mm),
            LengthUnit::Inch => fmt_num(mm / MM_PER_INCH),
        }
    }

    /// Millimetres with the unit: `1600 mm`, `62.992 in`.
    pub fn show_with(self, mm: f64) -> String {
        format!("{} {}", self.show(mm), self.suffix())
    }

    /// A typed length in millimetres. A number reads in the display unit; `mm`, `in` or `"`
    /// after it says which (`2 in` in a millimetre vessel is 50.8).
    pub fn parse(self, text: &str) -> Option<f64> {
        // To the micrometre: 3 in is 76.2, not 76.19999….
        self.parse_raw(text).map(|x| (x * 1e6).round() / 1e6)
    }

    fn parse_raw(self, text: &str) -> Option<f64> {
        let t = text.trim();
        let inch_suffix = ["in", "\"", "″", "inch"].iter().find(|s| t.ends_with(**s));
        if let Some(s) = inch_suffix {
            return parse_mm(t.trim_end_matches(*s)).map(|x| x * MM_PER_INCH);
        }
        if t.ends_with("mm") {
            return parse_mm(t);
        }
        let x = parse_mm(t)?;
        Some(match self.0 {
            LengthUnit::Mm => x,
            LengthUnit::Inch => x * MM_PER_INCH,
        })
    }

    /// The snap step for drags (mm): 10 mm, or ½ in; `coarse` (Shift): 50 mm or 2 in.
    pub fn snap_mm(self, coarse: bool) -> f64 {
        match (self.0, coarse) {
            (LengthUnit::Mm, false) => 10.0,
            (LengthUnit::Mm, true) => 50.0,
            (LengthUnit::Inch, false) => MM_PER_INCH / 2.0,
            (LengthUnit::Inch, true) => 2.0 * MM_PER_INCH,
        }
    }
}

/// `x` to the nearest multiple of `step` (> 0).
pub fn snap_to(x: f64, step: f64) -> f64 {
    if step > 0.0 { ((x / step).round() * step * 1000.0).round() / 1000.0 } else { x }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_show_and_read_in_the_display_unit() {
        let mm = Units(LengthUnit::Mm);
        let inch = Units(LengthUnit::Inch);
        assert_eq!(mm.show(1600.0), "1600");
        assert_eq!(inch.show(1600.0), "62.992");
        assert_eq!(inch.show_with(25.4), "1 in");
        assert_eq!(mm.parse("1200"), Some(1200.0));
        assert_eq!(inch.parse("2"), Some(50.8));
        assert_eq!(mm.parse("2 in"), Some(50.8));
        assert_eq!(inch.parse("100 mm"), Some(100.0));
        assert_eq!(inch.parse("3\""), Some(76.2));
        assert_eq!(mm.parse("x"), None);
        assert_eq!(snap_to(1234.0, 10.0), 1230.0);
        assert_eq!(snap_to(1234.0, 50.0), 1250.0);
        assert_eq!(mm.snap_mm(true), 50.0);
    }
}
