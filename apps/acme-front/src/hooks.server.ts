import type { Handle } from "@sveltejs/kit/hooks";
import {
  applySecurityHeaders,
  createSecurityHeadersConfig,
} from "@inflatable-cookie/underlay/server";
import { resolvePublicApiConfig } from "#lib/config/public-api.js";

import { configureAcmeClient } from "@api-client/utils/client-factory.js";

const apiConfig = resolvePublicApiConfig();

configureAcmeClient({
  baseUrl: apiConfig.baseUrl,
  apiVersion: apiConfig.apiVersion,
});

// The script policy lives in kit.csp (vite.config.ts), not here.
const securityHeaders = createSecurityHeadersConfig();

export const handle: Handle = async ({ event, resolve }) => {
  const response = await resolve(event, {
    filterSerializedResponseHeaders: (name: string) => name === "content-type",
  });

  applySecurityHeaders(response, securityHeaders);

  return response;
};
