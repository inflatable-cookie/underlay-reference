import { configureSessionCoordinator } from "@inflatable-cookie/underlay/client/session";
import { configureAcmeClient } from "@api-client";
import { resolvePublicApiConfig } from "#lib/config/public-api.js";
import { auth } from "#lib/stores/auth.js";

const config = resolvePublicApiConfig();

// `@api-client` and `acme-client` are both aliased to packages/acme-client/src in
// svelte.config.js and vite.config.ts, so they resolve to one module with one
// stored config. Configuring it once here is enough.
configureAcmeClient(config);
configureSessionCoordinator(auth.session, { origins: [config.baseUrl] });
