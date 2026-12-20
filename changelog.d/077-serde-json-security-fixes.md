### Changed

- Move `serde_json` to 1.0.157 to fix a stack overflow when untrusted JSON is parsed into a free-form `Value` with the `raw_value` feature (RUSTSEC-2026-0650), and the related advisories RUSTSEC-2026-0649 and RUSTSEC-2026-0659. Raise the `acme-api` minimum to match.
- Move `serde`, `serde_core` and `serde_derive` from yanked 1.0.229 to 1.0.230, and `pin-project-lite` from yanked 0.2.18 to 0.2.19.
- Return an ordinary client error, not a crash, for deeply nested `$serde_json::private::RawValue` payloads in project create requests.
