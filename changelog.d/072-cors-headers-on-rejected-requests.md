# Send CORS headers on every rejected request

- The CORS layer now sits outside the API version and CSRF checks instead of
  underneath them, applied once through a shared policy builder.
- A CSRF or unsupported-version rejection from an allowed origin now carries
  CORS headers, so the browser app receives the real error instead of an
  opaque "Failed to fetch". Allowed origins, credentials, and headers are
  unchanged.
