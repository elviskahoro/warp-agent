# Agent framework vendors

Git submodules tracking Elvis forks of coding-agent frameworks and harnesses.

```bash
git submodule update --init --depth 1 vendors/agent-frameworks/<name>
git submodule update --remote vendors/agent-frameworks
```

Frameworks: `goose`, `pi`, `Codewhale`, `jcode`, `openwarp`, `amazon-q-developer-cli`,
`ante`, `thClaws`, `alphacode`, `octomind`, `aichat`, `gascity`, `adk-python`,
`amber`, `gritql`, `ripgrep`, `xerj`, `infigraph`, `difftastic`, `graphify`, `ck`.

All submodules point at Elvis forks (`elviskahoro/*`).

Licenses (MIT / Apache-2.0 / AGPL for `openwarp`) and copy guidance:
[`LICENSES.md`](LICENSES.md). CI/local check:
`../../script/check_agent_framework_licenses.sh` (after submodule init).