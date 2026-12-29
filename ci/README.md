# warp-agent CI (Dagger)

Small Dagger SDK programs invoked from RWX (`docker: true` tasks). Local parity:

```bash
cd "$(git rev-parse --show-toplevel)"
curl -LsSf https://astral.sh/uv/install.sh | sh
# Install Dagger CLI 0.21.8 to match ci/uv.lock (see .rwx/dbos-upstream-sync.yml)
export DISPATCH_RUN=0
uv sync --directory ci
uv sync --directory ci
export PATH="$(pwd)/ci/.venv/bin:$PATH"
dagger run python ci/main.py dbos-upstream-sync
```

Run from the repo root so `dag.host().file(...)` paths resolve.

Secrets for a real Conductor create: `CONDUCTOR_API_KEY` when `DISPATCH_RUN=1`.