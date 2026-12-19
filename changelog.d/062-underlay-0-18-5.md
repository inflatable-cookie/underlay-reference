# Move to Underlay 0.18.5 and Poodle 0.5.3

- Pin the Rust and TypeScript packages to Underlay 0.18.5. Job, user and error
  log rows now open their detail page as real links.
- Move Poodle from 0.5.1 to 0.5.3, which fixes pale error text in light themes.
- Stop category and project list cards logging a Svelte `derived_inert` warning
  when a delete is confirmed.
- Install a single copy of the ProseMirror model, view and transform packages,
  which stops the rich text editor warning about duplicates.
