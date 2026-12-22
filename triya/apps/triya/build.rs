// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Triya Solid contributors
//! Stamps the commit and build date the app reports in About, diagnostics and crash reports.

#[path = "../triya-web/build_stamp.rs"]
mod build_stamp;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../triya-web/build_stamp.rs");
    build_stamp::stamp();
}
