# Dagger quickstart (warp-agent)

[Official quickstart](https://docs.dagger.io/getting-started/quickstart/).

macOS `.app` builds: [`dagger-macos-build.md`](dagger-macos-build.md) — **GHA `macos-15`** or local Mac, module **`warp-macos`** for checks, host Xcode for compile.

```bash
dagger check --warp-macos
./script/build_warp_macos.sh   # macOS only
```

| Module | SDK | Purpose |
| --- | --- | --- |
| `warp-macos` | Go | `workspaceLayout` |