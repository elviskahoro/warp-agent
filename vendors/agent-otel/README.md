# Agent observability & memory vendors

Git submodules for cross-harness agent telemetry, local-first observability,
and memory layers (Beacon and Rust alternatives). Fetch one:

```bash
git submodule update --init --depth 1 vendors/agent-otel/<name>
```

Bump all to latest default branch:

```bash
git submodule update --remote vendors/agent-otel
```

| Directory | Upstream |
| --- | --- |
| `agent-beacon` | [Asymptote-Labs/agent-beacon](https://github.com/Asymptote-Labs/agent-beacon) |
| `agent-memory` | [hakulab/agent-memory](https://github.com/hakulab/agent-memory) |
| `heald` | [rover-001/heald](https://github.com/rover-001/heald) |
| `brain-mcp` | [yash1648/brain-mcp](https://github.com/yash1648/brain-mcp) |
| `ruagent` | [hfldqwe/ruagent](https://github.com/hfldqwe/ruagent) |
| `dukememory` | [danilkryachko/dukememory](https://github.com/danilkryachko/dukememory) |
| `harness-useful-memory` | [MSpiechowicz/harness-useful-memory](https://github.com/MSpiechowicz/harness-useful-memory) |
| `noema` | [ZSeven-W/noema](https://github.com/ZSeven-W/noema) |
| `traka` | [deeflect/traka](https://github.com/deeflect/traka) |
| `agent-top` | [kannandreams/agent-top](https://github.com/kannandreams/agent-top) |
| `realtime-agent-monitor` | [MohammadNaimDahee/realtime-agent-monitor](https://github.com/MohammadNaimDahee/realtime-agent-monitor) |
| `cetra` | [cetra-ai/cetra](https://github.com/cetra-ai/cetra) |
| `agent-watcher` | [alexgorbatchev/agent-watcher](https://github.com/alexgorbatchev/agent-watcher) |
| `agent-status-rust` | [alexgorbatchev/agent-status-rust](https://github.com/alexgorbatchev/agent-status-rust) |
| `chorust` | [chorust/chorust](https://github.com/chorust/chorust) |
| `aten` | [Antonlovesdnb/aten](https://github.com/Antonlovesdnb/aten) |
| `agentsight` | [eunomia-bpf/agentsight](https://github.com/eunomia-bpf/agentsight) |
| `project-telescope` | [microsoft/project-telescope](https://github.com/microsoft/project-telescope) |