# branches (vendored)

Vendored copy of [branches](https://crates.io/crates/branches) 0.4.3 with a
`build.rs` tweak so [Blaze](https://ix.dev/blaze/) uses the stable `abort`
path. Upstream `build.rs` selects `branches_nightly` when `rustc` reports the
nightly channel; Blaze does that but its checker does not resolve
`core::intrinsics::abort`, which breaks `blaze build` for this workspace.

License: MIT (see `LICENSE`).