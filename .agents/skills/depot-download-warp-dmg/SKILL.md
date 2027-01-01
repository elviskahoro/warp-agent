---
name: depot-download-warp-dmg
description: >-
  Check Depot CI status and download unsigned WarpOss.dmg artifacts from
  warp-dagger-depot. Use when the user asks about Depot deploy, CI status,
  downloading warp.dmg, running CI builds on a local Mac, or "corrupted disk
  image" after a Depot artifact download.
---

# Depot CI — status and downloading `warp.dmg`

**Read first:** [`docs/dagger-depot.md`](../../../docs/dagger-depot.md), [`docs/dagger-macos-build.md`](../../../docs/dagger-macos-build.md).

**Pipeline:** workflow **`warp-dagger-depot`** (`.depot/workflows/warp-dagger-depot.yml` ≡ `.github/workflows/warp-dagger-depot.yml`).

| Job | Runner (default) | Output |
| --- | --- | --- |
| `dagger-check` | `depot-ubuntu-24.04-4` | validation only |
| `build-warp-dmg` | `depot-macos-26` | `.context/out/warp.dmg` + `warp-oss-macos.tar.gz` |

## Auth

| Environment | Token |
| --- | --- |
| Conductor cloud (`elviskahoro` org) | `DEPOT_API_KEY` injected; CLI expects **`DEPOT_TOKEN`** |
| Developer Mac | `depot login` once, or `export DEPOT_TOKEN=…` |

```bash
export PATH="$HOME/.depot/bin:$PATH"   # if CLI not on PATH
export DEPOT_TOKEN="${DEPOT_API_KEY:-$DEPOT_TOKEN}"
```

Org ID (only if CLI requires `--org`): **`7lbwrdrg5z`**.

## Where truth lives (do not confuse with GitHub Actions)

For **`elviskahoro/warp-agent`** on a **personal** GitHub account:

- **Canonical execution** is **Depot CI** (`depot ci run`, push hooks into Depot).
- **GitHub Actions** copies of the same workflow often stay **`queued` forever** on `depot-ubuntu-*` / `depot-macos-*` labels — personal repos do not get Depot GHA runners on github.com.
- Use **`depot ci workflow list`**, not `gh run list`, to see real pass/fail.
- **`depot jobs --repo elviskahoro/warp-agent`** may be empty even while GHA shows queued runs.

## Check status (agents in cloud)

```bash
export PATH="$HOME/.depot/bin:$PATH"
export DEPOT_TOKEN="${DEPOT_API_KEY:-$DEPOT_TOKEN}"

# Recent runs for this repo
depot ci workflow list --repo elviskahoro/warp-agent --output json -n 10

# Only in progress
depot ci workflow list --repo elviskahoro/warp-agent --status running --output json
depot ci workflow list --repo elviskahoro/warp-agent --status queued --output json

# Details for one run
depot ci status <run-id> --output json

# Failed job root cause
depot ci diagnose --attempt <attempt-id> --output json
```

Successful **`main`** push runs expose artifacts named **`warp-dmg`** and **`warp-oss-macos`**.

## Find the latest green run on `main`

```bash
depot ci workflow list \
  --repo elviskahoro/warp-agent \
  --status finished \
  --trigger push \
  -n 5 \
  --output json
```

Pick the newest entry whose `name` is `warp-dagger-depot` and `job_counts.failed` is 0. Use its `run_id`.

## List artifacts

```bash
depot ci artifacts list <run-id>
```

Example columns: `ARTIFACT ID`, `NAME` (`warp-dmg` | `warp-oss-macos`), `SIZE`.

JSON output (note flag placement):

```bash
depot ci workflow list --repo elviskahoro/warp-agent --output json
```

There is **no** `depot ci artifacts list -o json` shorthand — use `workflow list --output json` or parse the table from `artifacts list`.

## Download for a local Mac (critical: artifacts are ZIP files)

`actions/upload-artifact@v4` wraps each file in a **ZIP**. The Depot download is that ZIP blob.

**Wrong:** save as `WarpOss.dmg` and `open` it → macOS says **“The disk image is corrupted”** (it is not a DMG; it is a zip).

**Right:**

```bash
# 1) List artifacts and copy the warp-dmg ARTIFACT ID
depot ci artifacts list <run-id>

# 2) Download as .zip
depot ci artifacts download <artifact-id> --output-file ~/Downloads/warp-dmg.zip

# 3) Unzip — contains warp.dmg (single member)
unzip -o ~/Downloads/warp-dmg.zip -d ~/Downloads

# 4) Mount
open ~/Downloads/warp.dmg
```

Verify before unzip:

```bash
file ~/Downloads/warp-dmg.zip   # expect: Zip archive data
```

After unzip:

```bash
file ~/Downloads/warp.dmg       # expect Apple disk image / UDIF, not Zip
```

### Tarball artifact (optional)

```bash
depot ci artifacts download <warp-oss-macos-artifact-id> \
  --output-file ~/Downloads/warp-oss-macos.zip
unzip -o ~/Downloads/warp-oss-macos.zip -d ~/Downloads
tar -xzf ~/Downloads/warp-oss-macos.tar.gz -C ~/Downloads
# Inspect layout: tar -tzf ~/Downloads/warp-oss-macos.tar.gz | head
```

### Agent verification in cloud (no Mac)

```bash
depot ci artifacts download <artifact-id> --output-file /tmp/warp-dmg.zip
file /tmp/warp-dmg.zip          # Zip archive
unzip -l /tmp/warp-dmg.zip      # lists warp.dmg
```

## Install on a local Mac

After step 3 above (unzipped `warp.dmg` in `~/Downloads`). Replacing
`/Applications/WarpOss.app` and mounting the DMG need to run **outside an
agent sandbox** (sandboxed shells cannot write `/Applications` or attach
images) — escalate/approve, or give the user these commands.

```bash
# 1) Quit the running GUI and its embedded server first. The GUI only kills
#    its sidecar on a clean exit, so a crash/SIGKILL orphans warp-server
#    (PPID 1) holding port 8080; the next GUI then "adopts" it instead of
#    spawning a fresh one. Verify each pid's command line before killing.
osascript -e 'quit app "WarpOss"'   # may pop a confirm dialog; if it hangs
                                     # with error -128, kill verified pids:
pgrep -f "Contents/MacOS/warp-oss$"
pgrep -f "Resources/warp-server"
kill <gui-pid> <server-pid>

# 2) Mount read-only, find the mountpoint under /Volumes (usually WarpOss)
hdiutil attach ~/Downloads/warp.dmg -nobrowse -readonly
ls /Volumes/

# 3) Replace the app, detach, clear quarantine (unsigned bundle)
rm -rf /Applications/WarpOss.app
cp -R /Volumes/WarpOss/WarpOss.app /Applications/WarpOss.app
hdiutil detach /Volumes/WarpOss
xattr -dr com.apple.quarantine /Applications/WarpOss.app

# 4) Relaunch only after the copy has fully finished
open -a WarpOss
```

Verify the **new** binary is actually running (an exec during the copy, or a
still-adopted orphan server, silently runs the old inode):

```bash
SERVER_PID=$(pgrep -f "Resources/warp-server" | head -1)
ps -p "$SERVER_PID" -o pid,%cpu,time,ppid   # expect ~0% CPU, PPID = GUI pid

# Running txt inode must equal the installed file's inode
lsof -p "$SERVER_PID" | awk '/txt.*warp-server/ {print $8}'
stat -f %i /Applications/WarpOss.app/Contents/Resources/warp-server

# New supervisor (fix(battery) 91b381c4+) writes this on spawn; its content
# must equal the live server pid. Absent pidfile = old binary still in play,
# or an orphan from before the upgrade was adopted (kill it, relaunch).
cat "$HOME/Library/Application Support/WarpOss/embedded-server/warp-server.pid"
```

## What you are handing users

- **Unsigned debug** OSS bundle (`WARP_BUILD_FEATURES` default `fast_dev` in CI scripts).
- First launch on macOS may need **Right-click → Open** or **Privacy & Security → Open Anyway**.
- This download flow is unrelated to Homebrew `dyld` errors (e.g. `libllhttp` / `eza`) on the user's machine.

## Trigger a fresh build

```bash
depot ci run --workflow .depot/workflows/warp-dagger-depot.yml --follow
```

Keep `.depot/workflows/` in sync with `.github/workflows/` when editing the pipeline.

## Report to the user

Include:

1. **Depot run status** (`finished` / `failed` / none running) and `run_id`.
2. **Link** to Depot workflow UI when `depot ci status` JSON includes `view_url`.
3. **Download commands** with the **zip → unzip → open** sequence.
4. If they only looked at GitHub Actions: explain queued GHA vs green Depot CI.

Do not paste API tokens or full artifact UUIDs unless the user needs a one-off download; prefer teaching `artifacts list` + download by ID from that table.