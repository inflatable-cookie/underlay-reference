### Changed

- Move Underlay to `rust-v0.20.3` and `ts-v0.20.3`.
- Move `@inflatable-cookie/nightfire` to `0.7.3` in the lockfile and raise the
  range across all workspace manifests to `>=0.7.3 <0.8` for the dark-text fix
  in dark themes. Keep the Rust `nightfire` crate pinned at `v0.7.2` to match
  Underlay, which shares Nightfire types with this app; the Rust code is the
  same in both versions. No `nightfire/styles.css` import or dark-theme editor
  override existed to remove.
