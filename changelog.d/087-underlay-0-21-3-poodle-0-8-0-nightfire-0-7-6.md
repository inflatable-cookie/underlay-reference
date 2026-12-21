### Changed

- Move Underlay to `rust-v0.21.3` and `ts-v0.21.3` together everywhere the
  tags appear. Underlay 0.21.3 accepts Poodle 0.8 and has no API change.
- Move `@inflatable-cookie/poodle-core` and `@inflatable-cookie/poodle-svelte`
  to `0.8.0` in all workspace manifests, and raise the
  `@inflatable-cookie/nightfire` npm range to `>=0.7.6 <0.8`. Keep the Rust
  `nightfire` crate pinned at `v0.7.2` to match Underlay.
- Poodle 0.8 flattens buttons, pills, switches, checkboxes, radios, tabs and
  toggle groups, and makes an `IconButton` with no `variant` ghost instead of
  primary. The app has no CSS that re-adds borders, fills or shadows to those
  controls, so no style change is needed. Set `variant="ghost"` explicitly on
  the user-actions `IconButton` in the admin user detail header: it is a small
  helper action beside other header content, not the main action. The media
  actions `IconButton` already sets `variant="secondary"`.
