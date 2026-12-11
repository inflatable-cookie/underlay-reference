# Adopt Underlay rust-v0.14.2 and ts-v0.15.0

- Pins Underlay to `rust-v0.14.2` for the Cargo crates and `ts-v0.15.0` for
  `@inflatable-cookie/underlay`. Its embedded TypeScript config is used; no
  standalone `config-v*` train is pinned.
- Moves the front and admin CSP to `kit.csp` in each `vite.config.ts`, with the
  same directives as before. SvelteKit emits the policy as a meta tag with
  hashes for the prerendered bootstrap. `static/_headers` now keeps only
  `frame-ancestors 'none'`, since the host policy and the meta policy both
  apply. The hooks no longer call the deprecated nonce helpers.
- Removes the `CSP_REPORT_ONLY` toggle. Nothing read it on the static hosts.
- Email TOTP code sends reserve their slot in one statement before the code is
  stored or sent, so concurrent requests cannot exceed `max_codes_per_hour`
  and a failed send still counts.
