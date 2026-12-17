# Repin Underlay to 0.18.1 (rust-v0.18.1 and ts-v0.18.1, lockstep)

- Pins Underlay to `rust-v0.18.1` for the Cargo crates and `ts-v0.18.1` for
  `@inflatable-cookie/underlay`. Rust has no changes at 0.18.1; it moves in
  lockstep with TypeScript.
- Refreshes `Cargo.lock` (Underlay entries only) and `bun.lock` for the new
  pins. Wire contract 1.0 and config contract 3.0 are unchanged.
- Keeps the new TypeScript admin list defaults: `EntityListPage` and
  `MediaListPage` show filters by default, and filtered empty-state copy
  reads "add a new item" instead of "create a new item". No reference page
  opts back into collapsed filters, and no page adopts the new optional
  `emptyTitle`, `emptyMessage`, `emptyActions` or nav `endLabel` props.
- Updates the README pins, the Underlay guide links and the deployment note
  to the new train.
