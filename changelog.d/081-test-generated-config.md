### Fixed

- Make the `acme-admin` and `acme-front` test suites work on a fresh
  checkout. Each app's Vite config now loads fixed stub values
  (`src/lib/config/public-api.generated-stub.ts`; URLs mirror the non-secret
  `config/effigy.toml` overlay and `apiVersion` mirrors
  `config/default.toml`) under Vitest instead of importing the
  gitignored generated module, and redirects app-code imports of that module
  to the stub. Root `effigy test` passes after `effigy workspace:js:prepare`
  with `ENVIRONMENT` unset and no vault secret; test runs never write the
  generated file, so dev and build are unaffected and still require
  `ENVIRONMENT` through `config:generate`.
