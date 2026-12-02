// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya CAD 3D contributors
//! Gaskets, ring-joint grooves, couplings and branch outlets (Plan-2 D1.7). Lengths in mm.
//!
//! - [`GasketRow`]: a spiral-wound gasket for a B16.5 flange (ASME B16.20 dimensions): the
//!   sealing element's inside and outside diameters, the centering (outer) ring's outside
//!   diameter and the inner ring's inside diameter.
//! - [`RingGrooveRow`]: the ring-joint groove a B16.5 RTJ flange carries for a ring number
//!   (`R45`): pitch diameter, depth and width; the octagonal ring's width and height.
//! - [`CouplingRow`]: a B16.11 forged socket-weld coupling: socket bore, bore, socket wall,
//!   socket depth, laying lengths of the full and the half coupling.
//! - [`OutletRow`]: a weld-on branch outlet (MSS SP-97 weldolet, size on size): height and base
//!   diameter.
//!
//! Every row carries its sources and how far it was checked (`docs/standards-library.md`).

use serde::{Deserialize, Serialize};

use crate::{Result, StdlibError, Verified, positive};

fn opt_positive(name: &str, x: Option<f64>) -> Result<()> {
    x.map_or(Ok(()), |x| positive(name, x).map(|_| ()))
}

/// A spiral-wound gasket for one B16.5 size and class.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GasketRow {
    pub nps: String,
    pub class: String,
    /// Sealing element (winding) inside diameter, without an inner ring.
    pub sealing_id: f64,
    /// Sealing element outside diameter.
    pub sealing_od: f64,
    /// Centering (outer) ring outside diameter.
    pub centering_od: f64,
    /// Inner ring inside diameter, when the table gives one.
    #[serde(default)]
    pub inner_ring_id: Option<f64>,
    /// Winding thickness (uncompressed).
    #[serde(default)]
    pub winding_thk: Option<f64>,
    /// Ring (centering and inner) thickness.
    #[serde(default)]
    pub ring_thk: Option<f64>,
    #[serde(default)]
    pub source: Vec<String>,
    #[serde(default)]
    pub verified: Verified,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

impl GasketRow {
    pub fn validate(&self) -> Result<()> {
        positive("sealing_id", self.sealing_id)?;
        positive("sealing_od", self.sealing_od)?;
        positive("centering_od", self.centering_od)?;
        opt_positive("inner_ring_id", self.inner_ring_id)?;
        opt_positive("winding_thk", self.winding_thk)?;
        opt_positive("ring_thk", self.ring_thk)?;
        if !(self.sealing_id < self.sealing_od && self.sealing_od < self.centering_od) {
            return Err(StdlibError::Invalid("sealing ID < sealing OD < centering ring OD".into()));
        }
        if self.inner_ring_id.is_some_and(|d| d >= self.sealing_id) {
            return Err(StdlibError::Invalid("the inner ring's ID must be below the sealing element's".into()));
        }
        Ok(())
    }

    pub fn size_key(&self) -> String {
        format!("{}/{}", self.nps, self.class)
    }
}

/// A B16.5 ring-joint groove (and its octagonal ring).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RingGrooveRow {
    /// `R45`.
    pub ring: String,
    pub nps: String,
    /// The classes this NPS uses this ring in (`["600", "900"]`).
    pub classes: Vec<String>,
    /// Groove pitch diameter.
    pub pitch_d: f64,
    /// Groove depth.
    pub depth: f64,
    /// Groove width at the face.
    pub width: f64,
    /// Octagonal ring width and height, when known.
    #[serde(default)]
    pub ring_width: Option<f64>,
    #[serde(default)]
    pub ring_height: Option<f64>,
    /// The raised portion's diameter K, when given.
    #[serde(default)]
    pub raised_d: Option<f64>,
    #[serde(default)]
    pub source: Vec<String>,
    #[serde(default)]
    pub verified: Verified,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

impl RingGrooveRow {
    pub fn validate(&self) -> Result<()> {
        positive("pitch_d", self.pitch_d)?;
        positive("depth", self.depth)?;
        positive("width", self.width)?;
        opt_positive("ring_width", self.ring_width)?;
        opt_positive("ring_height", self.ring_height)?;
        opt_positive("raised_d", self.raised_d)?;
        if self.width >= self.pitch_d || self.classes.is_empty() || self.classes.len() > 16 {
            return Err(StdlibError::Invalid("groove narrower than its pitch circle, 1 … 16 classes".into()));
        }
        Ok(())
    }

    pub fn size_key(&self) -> String {
        format!("{}/{}", self.nps, self.ring)
    }
}

/// A B16.11 socket-weld coupling.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CouplingRow {
    pub nps: String,
    /// `"3000"`, `"6000"`.
    pub class: String,
    /// Socket bore B (the nominal, mid tolerance).
    pub socket_bore: f64,
    /// Bore D through the middle.
    pub bore: f64,
    /// Socket wall C.
    pub socket_wall: f64,
    /// Socket depth J.
    pub socket_depth: f64,
    /// Full coupling laying length E (between the socket bottoms).
    pub laying_full: f64,
    /// Half coupling laying length F (socket bottom to the end on the vessel).
    pub laying_half: f64,
    #[serde(default)]
    pub source: Vec<String>,
    #[serde(default)]
    pub verified: Verified,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

impl CouplingRow {
    pub fn validate(&self) -> Result<()> {
        for (n, x) in [
            ("socket_bore", self.socket_bore),
            ("bore", self.bore),
            ("socket_wall", self.socket_wall),
            ("socket_depth", self.socket_depth),
            ("laying_full", self.laying_full),
            ("laying_half", self.laying_half),
        ] {
            positive(n, x)?;
        }
        if self.bore >= self.socket_bore {
            return Err(StdlibError::Invalid("the bore must be smaller than the socket".into()));
        }
        Ok(())
    }

    /// The body's outside diameter: the socket bore plus two socket walls.
    pub fn od(&self) -> f64 {
        self.socket_bore + 2.0 * self.socket_wall
    }

    /// Overall length of a full coupling: two sockets and the laying length.
    pub fn full_length(&self) -> f64 {
        self.laying_full + 2.0 * self.socket_depth
    }

    /// Overall length of a half coupling: one socket and its laying length.
    pub fn half_length(&self) -> f64 {
        self.laying_half + self.socket_depth
    }

    pub fn size_key(&self) -> String {
        format!("{}/{}", self.nps, self.class)
    }
}

/// A weld-on branch outlet, size on size.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OutletRow {
    /// Branch NPS.
    pub nps: String,
    /// `"STD"`, `"XS"`.
    pub weight: String,
    /// Height A (face of the fitting to the crotch on the run).
    pub height: f64,
    /// Base diameter B (the fitting's widest diameter at the run).
    pub base_d: f64,
    #[serde(default)]
    pub source: Vec<String>,
    #[serde(default)]
    pub verified: Verified,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

impl OutletRow {
    pub fn validate(&self) -> Result<()> {
        positive("height", self.height)?;
        positive("base_d", self.base_d).map(|_| ())
    }

    pub fn size_key(&self) -> String {
        format!("{}/{}", self.nps, self.weight)
    }
}
