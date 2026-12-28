"""Deploy the Warp server on Modal with the Rust GraphQL gateway (replaces Strawberry).

  modal deploy deploy/modal_app.py

Expects a checkout of `mojo-warp-server` (Mojo core) alongside this repo, or set
`MOJO_BUILD_ROOT` to its path when deploying.

Secret `warp-server`: WARP_SERVER_TOKEN, RWX_ACCESS_TOKEN, WARP_PUBLIC_URL,
WARP_RWX_REPO (optional: WARP_RWX_REF, WARP_RWX_HARNESS, WARP_RWX_DISPATCH_KEY).
"""

from __future__ import annotations

import os
import subprocess
import threading
import time

import modal

PIXI_URL = "https://github.com/prefix-dev/pixi/releases/download/v0.84.2/pixi-x86_64-unknown-linux-musl.tar.gz"
PIXI_SHA256 = "6d2a576bde0a7b26533a068fec0aea6e4ee21c36668efc1dc73fce90110906ae"
RWX_URL = "https://github.com/rwx-cloud/rwx/releases/download/latest/rwx-linux-x86_64"
RUST_TOOLCHAIN = "stable"

mojo_root = os.environ.get("MOJO_BUILD_ROOT", "mojo-warp-server")

image = (
    modal.Image.debian_slim(python_version="3.12")
    .apt_install("curl", "ca-certificates", "build-essential", "git", "pkg-config", "libssl-dev")
    .run_commands(
        f"curl -fsSL -o /tmp/pixi.tgz {PIXI_URL}",
        f"echo '{PIXI_SHA256}  /tmp/pixi.tgz' | sha256sum -c -",
        "tar xzf /tmp/pixi.tgz -C /usr/local/bin pixi",
        f"curl -fsSL -o /usr/local/bin/rwx {RWX_URL} && chmod +x /usr/local/bin/rwx",
        f"curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --default-toolchain {RUST_TOOLCHAIN}",
        "echo 'source $HOME/.cargo/env' >> /root/.bashrc",
    )
    .add_local_dir(".", "/warp-agent", copy=True, ignore=[".git", "warp", "turso", "dbos-rust", ".context"])
    .add_local_dir(mojo_root, "/mojo", copy=True, ignore=[".git", "build", ".pixi", "**/.venv", "**/__pycache__"])
    .run_commands(
        "source $HOME/.cargo/env && cd /warp-agent && cargo build --release -p warp-gateway",
        "cd /mojo && pixi install",
        "cd /mojo && mkdir -p build && ln -sfn ../vendor/mojo-otel/src build/mojo_otel || true",
        "cd /mojo && pixi run mojo build --target-cpu x86-64-v2 -I src -I build -I . cmd/server.mojo -o build/server",
    )
)

app = modal.App("warp-server", image=image)
runs_volume = modal.Volume.from_name("warp-runs", create_if_missing=True)


@app.function(
    secrets=[modal.Secret.from_name("warp-server")],
    volumes={"/data": runs_volume},
    min_containers=1,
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
            env.get("WARP_DISPATCH_REPO", "https://github.com/SanhedrinTech/bristol-ventures.git"),
        ],
        cwd="/work",
        check=False,
    )
    runs_volume.reload()
    subprocess.Popen(
        ["pixi", "run", "--manifest-path", "/mojo/pixi.toml", "/mojo/build/server"],
        cwd="/work",
        env={**env, "PORT": "8081", "WARP_WS_PORT": "8082", "WARP_DATA_DIR": "/data/runs"},
    )

    def commit_forever():
        while True:
            time.sleep(5)
            try:
                runs_volume.commit()
            except Exception as err:  # noqa: BLE001
                print("volume commit failed:", err, flush=True)

    threading.Thread(target=commit_forever, daemon=True).start()

    gateway_env = {
        **env,
        "MOJO_URL": "http://127.0.0.1:8081",
        "PORT": "8080",
    }
    subprocess.Popen(
        ["/warp-agent/target/release/warp-gateway"],
        cwd="/warp-agent",
        env=gateway_env,
    )