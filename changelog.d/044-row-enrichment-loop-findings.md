# Resolve the row-enrichment-loop findings the 0.18 checker reports

- Project batch delete clears description media usage for every removed project
  in one `ANY($1)` statement, instead of a list-and-remove round trip per
  project. `media::clear_media_usage_edges_for_owners` is the batch counterpart
  of the canonical per-record sync; single-record callers still use the shared
  sync seam.
- Two remaining row loops keep a rule-scoped conformance allowance: media purge
  blob cleanup (a bounded per-item version set, every delete attempted so the
  first failure is retained) and the `tasks.cleanup_completed` job (one
  transaction and reorder lock per project, failures counted without aborting
  the rest).
- The repo passes Underlay main's `row-enrichment-loop` checker, which from
  `ts-v0.17.1` also sees loops over `&xs`, `&mut xs`, `xs.iter()` and
  `xs.iter_mut()` that contain an `.await`.
