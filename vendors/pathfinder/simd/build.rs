// pathfinder/simd/build.rs
//
// Copyright © 2019 The Pathfinder Project Developers.
//
// Licensed under the Apache License, Version 2.0 <LICENSE-APACHE or
// http://www.apache.org/licenses/LICENSE-2.0> or the MIT license
// <LICENSE-MIT or http://opensource.org/licenses/MIT>, at your
// option. This file may not be copied, modified, or distributed
// except according to those terms.

extern crate rustc_version;

use rustc_version::Channel;

fn main() {
    // Assert we haven't travelled back in time
    assert!(rustc_version::version().unwrap().major >= 1);

    // Blaze (and other nightly-capable non-Rustc backends) do not support the
    // AArch64 SIMD intrinsics in simd/src/arm yet (simd_fmin/simd_fmax).
    // Force the scalar backend on Apple silicon so `./script/blaze check` works.
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("aarch64") {
        return;
    }

    // Set cfg flags depending on release channel
    match rustc_version::version_meta().unwrap().channel {
        Channel::Nightly => {
            println!("cargo:rustc-cfg=pf_rustc_nightly");
        }
        _ => {}
    }
}
