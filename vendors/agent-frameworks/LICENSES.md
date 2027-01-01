# Agent framework licenses

Audit of root licenses for each git submodule under `vendors/agent-frameworks/`.
Checked out with `git submodule update --init --depth 1 vendors/agent-frameworks`
on 2026-12-29.

This is engineering guidance, not legal advice. For redistribution of copied
code into `warp/` or other subtrees, preserve copyright notices, Apache
`NOTICE` files where present, and follow the copyleft terms of the combined
work (the main Warp tree is **AGPL-3.0** with an **MIT** alternative — see
`warp/LICENSE-AGPL` and `warp/LICENSE-MIT`).

## Summary

| Framework | Root license(s) | Copy into public `warp-agent`? |
| --- | --- | --- |
| `goose` | Apache-2.0 | Yes — attribution / NOTICE as required by Apache-2.0 |
| `pi` | MIT | Yes — preserve copyright notice |
| `Codewhale` | MIT | Yes — preserve copyright notice |
| `jcode` | MIT | Yes — preserve copyright notice |
| `openwarp` | AGPL-3.0 + MIT (dual, same as upstream Warp) | Yes — AGPL aligns with `warp/`; or use MIT alternative per upstream terms |
| `amazon-q-developer-cli` | Apache-2.0 + MIT (dual) | Yes — preserve notices; AWS trademarks / service terms are separate from the code license |
| `ante` | Apache-2.0 | Yes — attribution / NOTICE |
| `thClaws` | MIT + Apache-2.0 (dual) | Yes — satisfy both licenses’ notice requirements where both apply |
| `alphacode` | MIT | Yes — preserve copyright notice |
| `octomind` | Apache-2.0 | Yes — attribution / NOTICE |
| `aichat` | MIT + Apache-2.0 (dual) | Yes — notice requirements for both where applicable |
| `gascity` | MIT | Yes — preserve copyright notice |
| `adk-python` | Apache-2.0 | Yes — attribution / NOTICE |
| `amber` | MIT | Yes — preserve copyright notice |
| `gritql` | MIT | Yes — preserve copyright notice |
| `ripgrep` | Unlicense + MIT (`UNLICENSE` / `LICENSE-MIT`) | Yes — preserve notices |
| `xerj` | Apache-2.0 | Yes — attribution / NOTICE |
| `infigraph` | Apache-2.0 (`LICENSE` + `NOTICE`) | Yes — attribution / NOTICE |
| `difftastic` | MIT | Yes — preserve copyright notice |
| `graphify` | Apache-2.0 + MIT (`LICENSE` / `LICENSE-MIT`) | Yes — preserve notices |
| `ck` | Apache-2.0 + MIT (`LICENSE-APACHE` / `LICENSE-MIT`) | Yes — preserve notices |

**Verdict:** All twenty-one frameworks ship with **MIT and/or Apache-2.0** at the
repository root, except **`openwarp`** which is the Warp fork under **AGPL-3.0
+ MIT**. None use a proprietary or “no redistribution” root license. Copying
their **source** into this public monorepo is allowed under those terms if you
keep license texts and required notices.

## Copy / combine notes

- **Permissive (MIT, Apache-2.0):** You may copy, modify, and publish. When
  merging into the AGPL-licensed Warp application, the combined distributed
  work is governed by AGPL for the AGPL-covered parts; MIT/Apache components
  still require their copyright and (for Apache) NOTICE preservation in
  distributions.
- **AGPL (`openwarp`):** Safe to reuse patterns or code into `warp/` because
  that subtree is already AGPL-licensed. Network use of AGPL software may
  trigger source-offer obligations for the AGPL-covered program.
- **Submodules only:** Pointing at these repos as submodules does not by itself
  copy their code into the parent repo; license obligations apply when you
  vendor or merge source.

## Automated check

From the repo root (submodules must be initialized):

```bash
./script/check_agent_framework_licenses.sh
```

The script fails if any framework is missing a recognized root license file or
if a root license text matches a known non-redistributable pattern.