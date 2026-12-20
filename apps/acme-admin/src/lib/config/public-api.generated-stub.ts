// Fixed public config for the Vitest suite: URLs mirror config/effigy.toml
// and `apiVersion` mirrors config/default.toml. `vite.config.ts` redirects
// the generated module to this stub under Vitest, so tests need no
// ENVIRONMENT, no vault secret, and no prior `config:generate` run — and a
// test run never writes the generated file that dev and build load.
export const publicApiConfig = {
  environment: "test",
  baseUrl: "https://api.acme.test",
  apiVersion: "2025-01-01",
  frontUrl: "https://acme.test",
  adminUrl: "https://admin.acme.test",
  s3PresignUrlBase: "https://s3.acme.test",
  s3EndpointUrl: "https://s3.acme.test",
} as const;
