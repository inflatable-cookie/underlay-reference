# Move to Underlay 0.19.2 and Poodle 0.6.4

- Move Underlay to `rust-v0.19.2` and `ts-v0.19.2`, and both Poodle packages to
  `0.6.4`.
- Fixes keyboard and focus faults: Enter or Space on a button in a list card no
  longer opens the card, card menus and drawers return focus, and focus stays in
  a row whose button goes.
- A new migration renames the old `lastCounter`, `memoryKb` and `googleUserId`
  credential metadata keys.
- Passkey registration, sign-in and step-up no longer fail on the server:
  `acme-client` now sends the WebAuthn credential unchanged instead of
  renaming its fields to `snake_case`.
