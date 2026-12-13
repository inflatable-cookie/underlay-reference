# Adopt Underlay 0.18.0 (rust-v0.18.0 and ts-v0.18.0, lockstep)

- Pins Underlay to `rust-v0.18.0` for the Cargo crates and `ts-v0.18.0` for
  `@inflatable-cookie/underlay`. Rust and TypeScript now release in lockstep
  at the same version. Wire contract 1.0 and config contract 3.0 are
  unchanged.
- Refreshes `Cargo.lock` (Underlay entries only) and `bun.lock` for the new
  pins. No standalone `config-v*` train is pinned; the embedded TypeScript
  config is used.
- Declares `svelte` in `packages/acme-client`, matching the range other
  packages in this repo use. The TypeScript package's eight Svelte-layer
  peers are now optional (Bun no longer auto-installs them), and the
  reorder-conflict test imports `@inflatable-cookie/underlay/runtime/reorder`,
  which re-exports `.svelte` modules — so `acme-client` was the one consumer
  using a peer without declaring it.
- Updates the README pins, the Underlay guide links and the deployment note
  to the new train.
