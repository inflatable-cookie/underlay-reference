### Changed

- Move `@inflatable-cookie/nightfire` to `0.7.8` and raise its workspace range
  to `>=0.7.8 <0.8` in all workspace manifests. Nightfire 0.7.8 restyles the
  editors with no API change. Keep the Rust `nightfire` crate pinned at
  `v0.7.2` to match Underlay.
- Render task notes blocks through Nightfire's `MarkdownEditorSurface`
  (`@inflatable-cookie/nightfire/markdown`) instead of Poodle's
  `MarkdownEditor` directly, so the notes editor gets the new frame and
  focus ring. The placeholder, edit-only view and stored `content` shape
  are unchanged.

### Fixed

- Exclude `@inflatable-cookie/nightfire` from Vite dependency pre-bundling
  in `acme-admin` (`optimizeDeps.exclude`), matching `acme-front`. Under
  `vite dev` the app otherwise loaded two registry copies and its custom
  notes blocks registered in the wrong one, leaving the project
  description with an empty type label and only the plain markdown block.
  Production builds are unaffected.
