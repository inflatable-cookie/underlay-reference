# Adopt Underlay rust-v0.15.1 and ts-v0.16.1

- Pins Underlay to `rust-v0.15.1` for the Cargo crates and `ts-v0.16.1` for
  `@inflatable-cookie/underlay`. Wire 1.0 and config 2.0 are unchanged.
- Task membership writes that know their parent project take the scoped
  reorder lock instead of the whole-table lock: single-item writes use
  `lock_reorder_scope_in_tx`, batch soft deletes and project deletion
  cascades use `lock_reorder_scopes_in_tx`. Projects and categories reorder
  in the global scope, so their writers keep the whole-table lock.
- The reorder race tests cover a batch writer spanning two parent scopes and
  prove writers to different parents no longer block each other.
