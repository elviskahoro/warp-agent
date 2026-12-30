"""Deploy the Warp server on Modal (all Rust: warp-core + warp-gateway).

  modal deploy deploy/modal_app.py

Secret `warp-server`: WARP_SERVER_TOKEN, RWX_ACCESS_TOKEN, WARP_PUBLIC_URL,
WARP_RWX_REPO (optional: WARP_RWX_REF, WARP_RWX_HARNESS, WARP_RWX_DISPATCH_KEY).
"""

from __future__ import annotations

import os
import subprocess
import threading
import time

import modal

RUST_TOOLCHAIN = "stable"

image = (
    modal.Image.debian_slim(python_version="3.12")
    # clang/libclang + cmake: turso_pg_parser's build script runs bindgen/cmake
    # for libpg_query; without them the image build fails ("Unable to find libclang").
    .apt_install(
        "curl", "ca-certificates", "build-essential", "pkg-config", "libssl-dev",
        "clang", "libclang-dev", "cmake",
    )
    .run_commands(
        f"curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --default-toolchain {RUST_TOOLCHAIN}",
        "echo 'source $HOME/.cargo/env' >> /root/.bashrc",
    )
    # server/ is its own workspace (excluded from the root one) and path-depends
    # on turso/ + dbos-rust/, so those must be copied and the build run in server/.
    .add_local_dir(
        ".",
        "/warp-agent",
        copy=True,
        ignore=[".git", "warp", ".context", "target", "vendors", "script/linear/.venv"],
    )
    .run_commands(
        ". $HOME/.cargo/env && cd /warp-agent/server && cargo build --release",
    )
)

app = modal.App("warp-server", image=image)
runs_volume = modal.Volume.from_name("warp-runs", create_if_missing=True)


@app.function(
    secrets=[modal.Secret.from_name("warp-server")],
    volumes={"/data": runs_volume},
    # No min_containers: scale to zero when idle (MSG-3419 — Modal warned the
    # pinned warm container in warp-server (main) was inactive and costing).
    # Tradeoff: first request after idle pays a cold start (image + server boot).
    max_containers=1,
    timeout=24 * 3600,
)
@modal.concurrent(max_inputs=100)
@modal.web_server(8080, startup_timeout=180)
def web():
    env = os.environ.copy()
    os.makedirs("/work", exist_ok=True)
    subprocess.run(["git", "init", "-q"], cwd="/work", check=True)
    subprocess.run(
        [
            "git",
            "remote",
            "add",
            "origin",
            env.get("WARP_DISPATCH_REPO", "https://github.com/elviskahoro/warp-agent.git"),
        ],
        cwd="/work",
        check=False,
    )
    runs_volume.reload()

    server_env = {
        **env,
        "PORT": "8080",
        "CORE_PORT": "8081",
        "WARP_WS_PORT": "8082",
        "WARP_DATA_DIR": "/data/runs",
        "CORE_URL": "http://127.0.0.1:8081",
    }

    def commit_forever():
        while True:
            time.sleep(5)
            try:
                runs_volume.commit()
            except Exception as err:  # noqa: BLE001
                print("volume commit failed:", err, flush=True)

    threading.Thread(target=commit_forever, daemon=True).start()

    subprocess.Popen(
        ["/warp-agent/target/release/warp-server"],
        cwd="/work",
        env=server_env,
    )
    while True:
        time.sleep(3600)