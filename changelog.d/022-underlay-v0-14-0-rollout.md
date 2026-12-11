# Upgrade to Underlay 0.14.0 train tags

- Pins Underlay to the 0.14.0 train tags: `rust-v0.14.0` for the Cargo crates
  and `ts-v0.14.0` for `@inflatable-cookie/underlay`. Wire contract 1.0 and
  config contract 1.2 pass `underlay-workspace-shape --check-contracts`.
- Applies the `underlay-migrate-0.14` codemod. It replaces the retired Rust
  crates (`underlay-blob`, `underlay-media`, `underlay-aws` and others) with
  `underlay-storage`, and moves the remaining crates to their consolidated
  paths and features. Its output needed no manual fix-ups.
- Refreshes `Cargo.lock` and `bun.lock` for the Underlay entries only.
- Deployed Dev now logs JSON by default in Underlay. Nothing in this repo reads
  pretty Dev logs, and the `init_tracing` doc comment now states the per-tier
  formats.
- Updates the Underlay guide links and the README pins to the 0.14 tags, and
  points the rollout check at the `security-alerts` feature of `underlay-db`.
