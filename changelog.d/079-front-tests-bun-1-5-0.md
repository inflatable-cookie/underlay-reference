### Changed

- Run the `acme-front` Vitest suite. Its Vitest config now includes
  `tests/**`, and the suite is no longer off by default, so root `effigy test`
  runs the three existing front test files.
- Move the pinned `packageManager` from `bun@1.4.5` to `bun@1.5.0`. The
  lockfile and other dependencies are unchanged.
