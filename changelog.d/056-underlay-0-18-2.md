# Repin Underlay to 0.18.2 (rust-v0.18.2 and ts-v0.18.2, lockstep)

- Pins Underlay to `rust-v0.18.2` for the Cargo crates and `ts-v0.18.2` for
  `@inflatable-cookie/underlay`. Rust has no changes at 0.18.2; it moves in
  lockstep with TypeScript.
- Refreshes `Cargo.lock` (Underlay entries only) and `bun.lock` for the new
  pins. Wire contract 1.0 and config contract 3.0 are unchanged.
- Keeps the current defaults: the new optional empty-state props on the
  shared list wrappers and `canAdd` on `UsersListPage` are not adopted, and
  no page changes its empty-state or add behaviour.
- Updates the README pins, the Underlay guide links and the deployment note
  to the new train.
