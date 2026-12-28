Vendored from https://github.com/warpdotdev/workflows @ 793a98ddda6ef19682aed66364faebd2829f0e01

Local change: specs/macOS/ and specs/macos/ merge into one directory on
case-insensitive filesystems (both YAMLs present). Blaze refuses the git
source because the tree has two paths differing only in case; workflows/
build.rs walks specs/ recursively and names modules by filename, so
generated output is unchanged. Everything else is byte-identical to upstream.
