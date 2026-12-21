### Changed

- Move Underlay to `rust-v0.21.2` and `ts-v0.21.2` together everywhere the
  tags appear. The API is unchanged; Underlay's section titles, table
  headers and field labels are now in sentence case.
- Move `@inflatable-cookie/poodle-core` and `@inflatable-cookie/poodle-svelte`
  to `0.7.1` in all workspace manifests so Poodle's labels match. Keep the
  `@inflatable-cookie/nightfire` npm range at `>=0.7.5 <0.8` and the Rust
  `nightfire` crate pinned at `v0.7.2` to match Underlay.
- Put the apps' and `packages/acme-ui` section titles, field labels and
  detail labels in sentence case. Buttons, menus, tooltips and page titles
  keep their casing.
- Drop `text-transform: uppercase` and its letter spacing from the admin
  context-panel title and the account detail titles. The environment tags
  keep the uppercase treatment.
