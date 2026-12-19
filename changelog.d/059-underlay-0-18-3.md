# Move to Underlay 0.18.3 and fix saving, filters and Back

- Pin the Rust and TypeScript packages to Underlay 0.18.3.
- Emit strong ETags for editable admin details so fresh saves succeed and
  stale edits receive a 412. Expose Edit media in the detail header.
- Apply the Users search, project category and owner filters, and task project
  filter as SQL expressions with bound values.
- Use Underlay's fixed scheduled-task navigation so one Back returns to the list.
- Skip anonymous session refreshes. A rate-limited refresh preserves the session
  and shows a retry action.
