# Resolve the row-enrichment-loop findings the 0.18 checker reports

- Project batch delete clears description media usage for every removed project
  in one `ANY($1)` statement, instead of a list-and-remove round trip per
  project. `media::clear_media_usage_edges_for_owners` is the batch counterpart
  of the canonical per-record sync; single-record callers still use the shared
  sync seam.
- Media purge no longer awaits once per version row. It derives the staging and
  published keys for every version in one pass, deduplicated, and deletes them
  in a single cleanup pass. The blob adapter deletes one object key per request
  and has no bulk form, so that pass runs one delete at a time under a
  rule-scoped conformance allowance for the sequential constraint.
- The `tasks.cleanup_completed` job keeps its allowance: one transaction and
  reorder lock per project, and a failure is counted without aborting the
  remaining projects.
- The repo passes Underlay main's `row-enrichment-loop` checker with six
  reasoned allowances. From `ts-v0.17.1` the rule also sees loops over `&xs`,
  `&mut xs`, `xs.iter()` and `xs.iter_mut()` that contain an `.await`.
