# Move to Nightfire 0.7.1 and Poodle 0.6.2

- Move `@inflatable-cookie/nightfire` to `0.7.1` and raise the dependency floor
  across all workspace manifests to `>=0.7.1 <0.8`. Keep the Rust `nightfire`
  crate pinned at `v0.7.0` to match Underlay `rust-v0.18.5` so Cargo builds a
  single copy.
- Move `@inflatable-cookie/poodle-core` and `@inflatable-cookie/poodle-svelte`
  to `0.6.2` in the same change for the embed allow-list fix and menu trigger
  focus restoration. Keep one installed copy of each package with no new
  overrides.
- Pin `jsdom` at `31.0.1` in `acme-admin` because Nightfire rendering fails on
  Bun below `1.5.0` with `jsdom` `31.1.0` or later.
