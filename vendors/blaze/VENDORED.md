Vendored [Blaze](https://ix.dev/blaze) release binaries from
https://github.com/indexable-inc/blaze/releases/tag/v0.20261222.2

| Archive | Platform |
| --- | --- |
| `archives/blaze-v0.20261222.2-x86_64-unknown-linux-gnu.tar.gz` | Linux x86_64 (Conductor cloud, RWX) |
| `archives/blaze-v0.20261222.2-aarch64-unknown-linux-gnu.tar.gz` | Linux ARM64 |
| `archives/blaze-v0.20261222.2-aarch64-apple-darwin.tar.gz` | macOS Apple silicon |

Checksums: `SHA256SUMS`. Version pin: `VERSION`.

Primary install path is upstream: `script/install_blaze` runs
`curl -fsSL https://ix.dev/blaze | sh -s -- --version <VERSION>` (see
https://ix.dev/blaze/install) into `${BLAZE_HOME:-~/.blaze}/bin`. These archives
are only the offline fallback when the installer can't be reached; then
`script/install_blaze` extracts into `install/<triplet>/` (gitignored).
Refresh pin + archives: `./script/vendor_blaze` (requires network).