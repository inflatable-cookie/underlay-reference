# Move to Underlay 0.18.4; saves survive an expired token and keep category status

- Pin the Rust and TypeScript packages to Underlay 0.18.4.
- Parse category status (`isActive`) through a shared form-contract helper for
  both create and edit, and persist `is_active` on category creation so edits
  preserve status and toggling active/inactive works in both directions.
- Configure session auth once in `acme-client` (`configureAcmeClient`) with a
  single-flight 401 refresh and retry, removing redundant per-call token
  plumbing across admin and front pages while preserving 412 conflict handling,
  sign-out on failed refresh, and session retention on 429.
- Mark form `intent` and `returnTo` hidden inputs with
  `data-underlay-ignore-dirty` so 0.18.4 unsaved-changes prompts stay silent on
  untouched forms and after saves.
- Update the session-refresh rate-limit notice to reflect the hourly window and
  align `routes/admin/projects.rs` filter doc comments with `filter[owner_id]`.
