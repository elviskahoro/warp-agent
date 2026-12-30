"""Dagger program: Conductor dispatch helpers for warp-agent.

  uv run dagger run python ci/main.py dbos-upstream-sync

Dagger does not run inside Conductor sandboxes; invoke from RWX (.rwx/dbos-upstream-sync.yml).
"""
from __future__ import annotations

import os
import sys

import anyio
import dagger
from dagger import dag

IMAGE = "python:3.12-slim"


async def dbos_upstream_sync() -> None:
    """Open a Conductor workspace on elviskahoro/dbos-transact-rust (dry-run unless DISPATCH_RUN=1)."""
    ctr = (
        dag.container()
        .from_(IMAGE)
        .with_file("/ci/dbos_upstream_sync.py", dag.host().file("ci/dbos_upstream_sync.py"))
        .with_file("/ci/prompt.md", dag.host().file("prompts/dbos-upstream-sync.md"))
        .with_env_variable("PROMPT_FILE", "/ci/prompt.md")
        .with_env_variable("FORK_REPO", os.environ.get("FORK_REPO", "https://github.com/elviskahoro/dbos-transact-rust"))
        .with_env_variable("WORKSPACE_AGENT", os.environ.get("WORKSPACE_AGENT", "cursor"))
        .with_env_variable("DISPATCH_RUN", os.environ.get("DISPATCH_RUN", "0"))
    )
    if os.environ.get("DISPATCH_RUN") == "1":
        key = dag.set_secret("conductor-api-key", os.environ["CONDUCTOR_API_KEY"])
        ctr = ctr.with_secret_variable("CONDUCTOR_API_KEY", key)
    print(await ctr.with_exec(["python", "/ci/dbos_upstream_sync.py"]).stdout())


COMMANDS = {"dbos-upstream-sync": dbos_upstream_sync}


async def main() -> int:
    if len(sys.argv) != 2 or sys.argv[1] not in COMMANDS:
        print(f"usage: main.py {{{'|'.join(COMMANDS)}}}", file=sys.stderr)
        return 2
    async with dagger.connection(dagger.Config(log_output=sys.stderr)):
        await COMMANDS[sys.argv[1]]()
        return 0


if __name__ == "__main__":
    sys.exit(anyio.run(main))