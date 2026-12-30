# dbos-tursopg-integration

End-to-end proof that **`dbos-rust`** runs against **embedded tursopg** in warp-agent:

1. Start in-process `TursoPgServer` on loopback (local `.db` file).
2. Connect with `sqlx` / `PostgresSystemDatabase` (same path production glue uses).
3. Apply full DBOS schema migrations.
4. `DBOS::launch()` and run a trivial workflow.

```bash
cd dbos-tursopg-integration
cargo test
```

Or from repo root: `./script/check_dbos_turso_compat.sh e2e`.

This crate is a **standalone workspace** (listed in the root `exclude` array) so it can path-depend on both `dbos-rust` and `turso` without conflicting with the `gateway` workspace manifest.