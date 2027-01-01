#!/usr/bin/env python3
"""Invariants for the blaze dev-loop setup (script/blaze, vendored warp-workflows).

Fast, offline checks only — no `blaze check` (slow, and currently blocked
upstream on cynic-proc-macros; see AGENTS.md). Run directly.
"""

from __future__ import annotations

import os
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def check(cond: bool, message: str) -> None:
    if not cond:
        raise AssertionError(message)


def main() -> int:
    cargo_toml = open(os.path.join(ROOT, "warp", "Cargo.toml")).read()
    check(
        'warp-workflows = { path = "../vendors/warp-workflows/workflows" }' in cargo_toml,
        "workspace warp-workflows dep must be the vendored path dep",
    )
    check(
        "warpdotdev/workflows" not in cargo_toml.split("[workspace.dependencies]")[1].split("warp_multi_agent_api")[0],
        "git source for warp-workflows must be gone (blaze refuses it)",
    )

    vendored = os.path.join(ROOT, "vendors", "warp-workflows")
    check(os.path.isfile(os.path.join(vendored, "VENDORED.md")), "missing VENDORED.md")
    for rel in ("workflows/Cargo.toml", "workflow-types/Cargo.toml", "workflows/build.rs"):
        check(os.path.isfile(os.path.join(vendored, rel)), f"missing vendored file {rel}")
    # The case-colliding upstream dirs must be merged: both YAMLs present.
    macos_specs = os.path.join(vendored, "specs", "macos")
    if not os.path.isdir(macos_specs):
        # Linux checkout keeps upstream macOS/; mac merges both spellings.
        macos_specs = os.path.join(vendored, "specs", "macOS")
    for name in ("mac_mouse_acceleration.yaml", "spotlight-indexing.yaml"):
        check(os.path.isfile(os.path.join(macos_specs, name)), f"missing specs/macos/{name}")

    for script in (
        "script/blaze",
        "script/blaze_warp_incremental.sh",
        "script/ci_blaze_depot.sh",
        "script/ci_blaze_macos.sh",
        "script/ci_blaze_gateway_tests.sh",
        "script/ci_blaze_macos_preflight.sh",
        "script/blaze_core",
        "script/blaze_warp_incremental_sweep.sh",
        "script/install_blaze",
        "script/blaze_landlock_available",
        "script/blaze_rwx_exec",
        "script/blaze-tursopg",
    ):
        path = os.path.join(ROOT, script)
        check(os.path.isfile(path) and os.access(path, os.X_OK), f"{script} must exist and be executable")
    check(os.path.isfile(os.path.join(ROOT, ".rwx", "sandbox.yml")), "missing .rwx/sandbox.yml")

    # Local-only: blaze wrappers must never route to RWX (Depot is the
    # build of record on hosts blaze cannot run on). The Landlock probe
    # must treat non-Linux hosts (macOS) as local-capable.
    for script in ("script/blaze", "script/blaze-gateway", "script/blaze-tursopg"):
        body = open(os.path.join(ROOT, script)).read()
        check("blaze_rwx_exec" not in body, f"{script} must not route to RWX")
    probe = open(os.path.join(ROOT, "script/blaze_landlock_available")).read()
    check("uname -s" in probe, "landlock probe must handle non-Linux hosts (macOS) as local")
    if sys.platform == "darwin":
        out = subprocess.run(
            ["./script/blaze_landlock_available"], cwd=ROOT, capture_output=True, text=True, timeout=60
        )
        check(out.returncode == 0, "on macOS the landlock probe must pass (local blaze)")
    # Warp graph must stay blaze-acceptable: no git sources and no
    # [patch] tables in warp/Cargo.toml (vendored path deps instead;
    # see vendors/BLAZE-VENDORED.md).
    check("git = " not in cargo_toml, "warp/Cargo.toml must not declare git deps (blaze GitDependency)")
    import glob as _glob
    for _f in _glob.glob(os.path.join(ROOT, "warp", "crates", "*", "Cargo.toml")) + [
        os.path.join(ROOT, "warp", "app", "Cargo.toml")
    ]:
        check("git = " not in open(_f).read(), f"{os.path.basename(os.path.dirname(_f))}/Cargo.toml must not declare git deps")
    check("[patch." not in cargo_toml, "warp/Cargo.toml must not declare [patch] tables (blaze UnsupportedPatch*)")
    for vendored in (
        "core-foundation-rs",
        "tink-rust",
        "jemallocator",
        "vte",
        "winit",
        "font-kit",
        "pathfinder",
    ):
        check(os.path.isfile(os.path.join(ROOT, "vendors", vendored, "Cargo.toml")),
              f"missing vendored dep vendors/{vendored}")
    check(
        'pathfinder_geometry = { path = "../vendors/pathfinder/geometry" }' in cargo_toml,
        "pathfinder_geometry must be the vendored path dep (unified pathfinder_simd for Blaze)",
    )
    roboto = os.path.join(ROOT, "warp", "crates", "warpui_core", "assets", "roboto", "Roboto-Regular.ttf")
    check(os.path.isfile(roboto), "warpui_core must bundle Roboto for Blaze (include_bytes in-crate)")
    check(os.path.isfile(os.path.join(ROOT, "vendors", "BLAZE-VENDORED.md")),
          "missing vendors/BLAZE-VENDORED.md")

    # Primary install path is the upstream installer (https://ix.dev/blaze/install),
    # pinned to vendors/blaze/VERSION; vendored archives are the offline fallback.
    install_blaze = open(os.path.join(ROOT, "script", "install_blaze")).read()
    check("curl -fsSL https://ix.dev/blaze | sh" in install_blaze, "install_blaze must use the ix.dev installer")
    check("install_blaze_from_upstream" in install_blaze, "install_blaze must support upstream installer")
    check("install_blaze_from_vendor" in install_blaze, "install_blaze must support vendored fallback")
    check("BLAZE_PREFER_VENDOR" in install_blaze, "CI must prefer vendored blaze before network installer")
    # Dev default path: upstream (or ~/.blaze) before vendored archive.
    dev_branch = install_blaze.split("elif install_blaze_from_upstream", 1)[-1]
    check(
        dev_branch.index("install_blaze_from_upstream; then")
        < dev_branch.index("install_blaze_from_vendor; then"),
        "dev install path must try upstream before vendored fallback",
    )

    blaze_vendor = os.path.join(ROOT, "vendors", "blaze")
    check(os.path.isfile(os.path.join(blaze_vendor, "VENDORED.md")), "missing vendors/blaze/VENDORED.md")
    version = open(os.path.join(blaze_vendor, "VERSION")).read().strip()
    linux_archive = os.path.join(
        blaze_vendor, "archives", f"blaze-v{version}-x86_64-unknown-linux-gnu.tar.gz"
    )
    check(os.path.isfile(linux_archive), f"missing {linux_archive}")
    for script in ("script/vendor_blaze",):
        path = os.path.join(ROOT, script)
        check(os.path.isfile(path) and os.access(path, os.X_OK), f"{script} must exist and be executable")

    # Wrapper resolves vendored blaze and answers --version.
    out = subprocess.run(
        ["./script/blaze", "--version"], cwd=ROOT, capture_output=True, text=True, timeout=300
    )
    check(out.returncode == 0, f"./script/blaze --version failed: {out.stderr.strip()}")
    check("blaze" in out.stdout, f"unexpected blaze version output: {out.stdout.strip()!r}")

    # Warp dmg / cargo-bundle runs `cargo metadata` over the full app graph (incl. agent → dbos).
    import subprocess as _sp

    meta = _sp.run(
        ["cargo", "metadata", "--format-version", "1"],
        cwd=os.path.join(ROOT, "warp"),
        capture_output=True,
        text=True,
        timeout=300,
    )
    check(meta.returncode == 0, f"warp cargo metadata failed (dmg CI): {meta.stderr.strip()[:500]}")

    print("blaze setup checks passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
