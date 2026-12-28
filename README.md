# warp-agent

Private, fully embedded Warp agent stack: three forks as git subtrees in
one repo, so the whole thing builds offline with path dependencies and
no external services except LLM API calls.

| Prefix | Fork | Source branch |
| --- | --- | --- |
| `warp/` | Warp fork | `elviskahoro/warp@master` |
| `turso/` | Turso fork (Postgres frontend `tursopg` passes the DBOS Rust probe) | `elviskahoro/turso@dbos-support` |
| `dbos-rust/` | DBOS Rust SDK fork | `elviskahoro/dbos-transact-rust@main` (fork of `dbos-inc/dbos-transact-rust`) |

Imported with `git subtree add --squash` (LFS smudge skipped; Windows
binaries under `warp/` stay LFS pointers, as in the monorepo).

Update a fork:

```bash
git fetch <remote> <branch>
git subtree pull --prefix=<dir> --squash <remote> <branch>
```

Remotes: `warpfork` = elviskahoro/warp, `tursofork` = elviskahoro/turso,
`dbosfork` = elviskahoro/dbos-transact-rust.

The `bristol-ventures` monorepo carries the same `warp/` fork at
`main-projects/warp-agent/warp` plus project glue (RWX configs, Mojo
server, CI). This repo is the self-contained fork bundle for embedded
builds: `warp/crates/agent-session` can depend on `../turso/postgres/*`
and `../dbos-rust` by path.

## Gateway (Rust GraphQL front)

`gateway/` — Poem + async-graphql replacement for the Python Strawberry gateway
([framework choice](docs/rust-graphql-framework-choice.md), [bristol-ventures#141](https://github.com/SanhedrinTech/bristol-ventures/issues/141)).

```bash
cargo run -p warp-gateway
```

Blaze dev loop (Conductor → RWX when Landlock is missing): see [`AGENTS.md`](AGENTS.md).
