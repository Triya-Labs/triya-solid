// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! Stamps the commit and build date the app reports in About, diagnostics and crash reports, and the
//! digest of the source that computes models, which keys the model cache (v0.78).

#[path = "../triya-web/build_stamp.rs"]
mod build_stamp;
#[path = "../../../apps/solidcraft-cli/evaluation_source.rs"]
mod evaluation_source;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../triya-web/build_stamp.rs");
    println!("cargo:rerun-if-changed=../../../apps/solidcraft-cli/evaluation_source.rs");
    build_stamp::stamp();
    evaluation_source::stamp();
}
