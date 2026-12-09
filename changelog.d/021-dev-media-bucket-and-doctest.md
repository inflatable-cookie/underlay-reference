# Match the dev media bucket to the bundle, and repair the ignored doctest

- `config/effigy.toml` now names `underlay-reference-media` in
  `services.s3.bucket` and `public_base_url`. That is the bucket the Effigy
  bundle provisions (public-read, with the browser-upload CORS rule) from
  `project_name`; the app used to write to its own `acme-media`, so browser
  uploads missed the CORS rule.
- Under `effigy` the API no longer creates the bucket at startup. It probes it
  read-only and leaves provisioning and the CORS rule to the bundle, so a late
  or skipped bootstrap leaves a warning instead of a bucket the browser cannot
  upload to. Other environments keep the create-and-policy reconcile.
- `AcmeConfig`'s doc examples are compiled again: `with_media` was missing its
  `use` line, which the `--include-ignored` pass in `acme-api/test:db` caught
  as `effigy dev:test` failure. Both examples are now live doctests instead of
  `ignore`, so a plain `effigy validate` compiles them too.
