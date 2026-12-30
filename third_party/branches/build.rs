use rustc_version::{version_meta, Version};

fn main() {
    // Blaze (ix.dev) reports a nightly channel but does not model
    // `core::intrinsics::abort` during its check phase. The stable abort path is
    // correct for every toolchain we build with (including real nightly).
    println!("cargo:rustc-cfg=branches_stable");
    if let Ok(meta) = version_meta() {
        if meta.semver >= Version::parse("1.81.0").unwrap() {
            println!("cargo:rustc-cfg=rustc_ge_1_81_0");
        }
    }
}