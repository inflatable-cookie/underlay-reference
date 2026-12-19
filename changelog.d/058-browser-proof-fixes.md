# Reference fixes from the F-176 browser proof

- **Admin media upload CSP (F2):** emits the configured `services.s3.presign_url_base`
  (falling back to `services.s3.endpoint_url`) into admin public config so
  `apps/acme-admin/vite.config.ts` derives the object-store origin for `connect-src`
  and allows `blob:` in `img-src` for local upload previews, while keeping
  `script-src` unchanged.
- **API field errors (F5):** propagates `UnderlayHttpError` directly from
  `acme-client`'s `HttpClient` instead of re-parsing the envelope locally,
  reads `error.fieldErrors` via Underlay's client helpers in `extractApiError`,
  and wires `extractApiError` into the task create/edit forms so server field
  errors render inline (with `aria-invalid` and `aria-describedby`) while
  non-field errors stay in the page banner.
- **Single `poodle-svelte` copy (F6):** aligns `@acme/ui`'s `marked` range to
  `^18.3.0` and refreshes `bun.lock` so Bun installs one `poodle-svelte@0.5.1`
  peer variant instead of two, restoring `IconProvider` resolution in shared
  Underlay screens. Adds a Vite build check in `acme-admin` and `acme-front`
  that fails the build if more than one copy of `@inflatable-cookie/poodle-svelte`
  is resolved.
- **Admin mobile navigation drawer (F9):** replaces the hand-rolled mobile menu
  overlay with Poodle's modal `Drawer` so Escape closes it, focus stays trapped
  inside while open, and focus returns to the trigger on close.
- **Front page titles (F10):** sets descriptive `<title>` elements across all
  `acme-front` routes.
- **Docs:** documents `effigy dev:hybrid:release` and headless
  `effigy secrets init` via `EFFIGY_SECRET_PASSPHRASE` in `README.md`.
