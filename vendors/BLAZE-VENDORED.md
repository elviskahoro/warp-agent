# Vendored git/patch deps (blaze-enabling)

Blaze refuses git-sourced dependencies (`GitDependency`, upstream
indexable-inc/blaze#5373) and `[patch.*]` tables
(`UnsupportedPatchSource`/`UnsupportedPatchRegistry`, upstream #5746).
So every git dep and every former `[patch.crates-io]` git pin in
`warp/Cargo.toml` is vendored here as a path dep at the exact pinned
rev. Cargo/Depot build the same code; versions are unchanged.

| Vendored dir | Upstream repo | Pinned rev | Consumed as |
|---|---|---|---|
| `command-corrections/` | warpdotdev/command-corrections.git | eae08c8c51d9bc9741fcb17eef2c21f696aebbeb | workspace dep |
| `font-kit/` | warpdotdev/font-kit | a04b225ecb639bb850f21d05212cfdc7465000f3 | workspace dep; its macOS core-*/pathfinder_simd deps rewritten to vendored paths |
| `mermaid-to-svg/` | warpdotdev/mermaid-to-svg.git | 8d3f789c2eb49335d7bf247a06bb649f59b6d4ed | workspace dep (`docs/` trimmed, test-only samples kept) |
| `notify/` | warpdotdev/notify | 91b719849bc04ef251bcb2cc61076b099204e970 | workspace dep `notify/notify-debouncer-full` |
| `session-sharing-protocol/` | warpdotdev/session-sharing-protocol.git | f86afe16e65a56ecb9c062c961fcd91167192e9f | workspace dep |
| `vte/` | warpdotdev/vte.git | 4b399c87b63ba88f45709edaa6383fc519f6c900 | workspace dep |
| `warp-proto-apis/` | warpdotdev/warp-proto-apis.git | c70916a6c1b491a5a430b1e9ae839ed14b30b99d | workspace dep `apis/multi_agent/v1/gen/rust` (protoc zip trimmed) |
| `command-signatures/` | warpdotdev/command-signatures.git | 48fd7aa5b7b4d99f5db57d1c5a25c47c05567fcf | workspace dep `command-signatures/` |
| `winit/` | warpdotdev/winit.git | 14db95a686387211d57cf2afd1d908b2d82a20fe | workspace dep (its core-foundation 0.9/core-graphics 0.23 registry deps intentionally untouched — duplicates predate this change) |
| `core-foundation-rs/` | servo/core-foundation-rs | 6f844cf1a1a18e25b70fcdf1bcdc458555bd2eff | former `[patch.crates-io]`: core-foundation (workspace), core-graphics/core-text (warpui) |
| `rust-objc/` | warpdotdev/rust-objc.git | 5b656827fa9f863ef0eb22e444a3fedac009e78a | former patch: objc (workspace) |
| `cocoa-0.26/` + `cocoa-foundation-0.2/` | crates.io cocoa 0.26.0 / cocoa-foundation 0.2.1 | — | workspace `cocoa`; `objc` path dep so macOS `cargo bundle` shares one `objc` with warpui |
| `pathfinder/` | warpdotdev/pathfinder.git | 34128a129ca6aee168fbc5060a4f21b4f7e486a9 | workspace `pathfinder_geometry` / `pathfinder_color` path deps + font-kit's `pathfinder_simd`; `simd/build.rs` skips AArch64 nightly SIMD so Blaze can typecheck on Apple silicon; `demo/` + root `[patch]` trimmed |
| `yaml-rust/` | warpdotdev/yaml-rust.git | 51684719d0102ca85ff4b21cec39877a0c669e19 | former patch: yaml-rust (workspace) |
| `tink-rust/` | warpdotdev/tink-rust | 54b9ac9af93b0c08b446a7bc0582836c9403a71b | former patch: tink-core/-proto/-hybrid (managed_secrets); sibling deps rewritten to paths, root `[patch]` removed, `wycheproof/` trimmed |
| `jemallocator/` | warpdotdev/jemallocator.git | 2ee30bfdf7059223b54810e4ea6c666f0a379e0b | former patch: tikv-jemallocator (warp app) |

| `cosmic-text/` | warpdotdev/cosmic-text.git | a7c7b71497542758e08f77390b8efce543b3181f | warpui direct git spec |
| `dwrote-rs/` | warpdotdev/dwrote-rs | a71ce6c0136f7d0954a9a8b181b5b2d8ace5eb9c | warpui direct + font-kit manifest git spec |
| `difflib/` | warpdotdev/difflib.git | 114177e7d8e1f8017baca397f943e11644b14d63 | warp app direct git spec |
| `rust-email_address/` | warpdotdev/rust-email_address | b3e5205b4efdc83832f230d8eb6894fd00a9ec32 (branch main) | warp app direct git spec |
| `uneval/` | warpdotdev/uneval | df4d9fad372aedc447e6f93ca0f930fabaf9dd1a | vendored warp-workflows manifest git spec |
| `jemalloc_pprof/` | crates.io jemalloc_pprof 0.8.2 | crate file 0.8.2 | warp app; vendored so its tikv-jemalloc-ctl dep resolves to vendored jemallocator (single `links="jemalloc"`) |

Refresh: re-copy the checkout dir for the new rev from
`~/.cargo/git/checkouts/<repo>-*/<short-rev>/` (after a cargo fetch),
re-apply the manifest rewrites noted above, regen `warp/Cargo.lock`.
