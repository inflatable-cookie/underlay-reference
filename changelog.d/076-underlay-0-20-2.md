### Changed

- Move Underlay to `rust-v0.20.2` and `ts-v0.20.2`.
- Remove the no-op `configureAuth` refresh handler; the shared session client handles refresh.
- Keep the original request error visible when a refresh request is refused.
