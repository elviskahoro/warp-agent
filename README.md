# warp-agent

I'm [Elvis Kahoro](https://www.linkedin.com/in/elviskahoro/) a Warp alum and huge believer!
IMO, Warp is one of the best developer tools in existence and products ever made (democratizing the terminal is huge!),
full stop. This repo is my **experimental fork**: a playground to prototype
product ideas I care about, not something Warp the company ships or endorses.

**Disclaimer:** This project is **not** official, **not** endorsed by
[warp.dev](https://www.warp.dev), **not** a replacement for Warp, and **not**
competing with it. There is **no** hosted service here — just source and builds
you run yourself if you want to explore the same hypotheses.

I also maintain a fork of Turso and of DBOS's Rust SDK in this monorepo
(`turso/`, `dbos-rust/`) to unlock the durability and embedded-Postgres
affordances I'm ideating on here + to make this fully embeddable

## What I'm building toward

Most coding-agent stacks today meet the model through **TUI harnesses** —
terminal panes and stdin/stdout loops that approximate an IDE. I want agents
that operate against **real GUI primitives**: a proper editor and terminal
client with the same surfaces a human uses, not a stripped-down harness
wrapped around a shell.

You can fork this to **quickly iterate on ideas and user experiences** on top of
a serious terminal — a real editor and client, not yet another CLI agent
framework.

## Ideas I'm testing

- **GUI-native agents** — Drive and observe agents through Warp's real editor and
  terminal UI instead of TUI-only harnesses.
- **Durable sessions** — Long-lived agent identity and state using [DBOS durable
  objects](https://www.dbos.dev/blog/intro-durable-objects) (brand new, cutting
  edge). Durable objects keep entity state in Postgres while each turn runs as a
  short durable workflow — a better fit for agents that live a long time than
  one endless workflow. To run that **without hosted Postgres**, I had to put
  Postgres support on top of [Turso](https://turso.tech/) (`tursopg` in this
  tree) so DBOS can run embedded beside the client.
- **Fast cold starts** — [Dagger](https://dagger.io/)-cached builds and CI so
  iterating on a heavy GUI client doesn't mean paying full compile cost every
  time.
- **Bring your own compute** — [RWX](https://www.rwx.com/)'s
  [container runtime](https://www.rwx.com/blog/we-deleted-our-dockerfiles) (OCI-compatible,
  content-based caching, no Dockerfile churn) for cloud agent workspaces that
  cold-start in seconds — the same machinery they use instead of `docker build`.

## Try it

Prebuilt macOS app (when published):

**[Latest release — `warp.dmg`](https://github.com/elviskahoro/warp-agent/releases/latest)**

Clone and build paths for maintainers: [docs/maintainer.md](docs/maintainer.md).
