Vendored [Blaze](https://ix.dev/blaze) release binaries from
https://github.com/indexable-inc/blaze/releases/tag/v0.20261222.2

| Archive | Platform |
| --- | --- |
| `archives/blaze-v0.20261222.2-x86_64-unknown-linux-gnu.tar.gz` | Linux x86_64 (Conductor cloud, RWX) |
| `archives/blaze-v0.20261222.2-aarch64-unknown-linux-gnu.tar.gz` | Linux ARM64 |
| `archives/blaze-v0.20261222.2-aarch64-apple-darwin.tar.gz` | macOS Apple silicon |

Checksums: `SHA256SUMS`. Version pin: `VERSION`.

Refresh: `./script/vendor_blaze` (requires network). `script/install_blaze` extracts
into `install/<triplet>/` (gitignored) on first use.