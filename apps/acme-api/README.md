# acme-api

Rust backend reference implementation for the Underlay reference workspace.

## Effigy-First Repo Loop

Use Effigy as the default command surface inside `apps/acme-api/`:

```bash
effigy tasks
effigy health
effigy validate
```

Common repo commands:

```bash
effigy dev
effigy jobs
effigy migration:apply
effigy migration:reset
```

`health` checks formatting and types. `validate` lints all targets with warnings
denied, builds and runs the workspace tests, and checks formatting. Host Rust
goes through Oxide as described in the root `AGENTS.md`. Run
`effigy state:local` from the workspace root to reset the hybrid database and
apply its migrations and dev overlay. The API catalog owns the
`migration:*` commands.
