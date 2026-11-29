import type { Handle } from "@sveltejs/kit/hooks";
import { dev } from "$app/env";
import {
  createCspConfig,
  generateNonce,
  applyCspHeaders,
  createCspResolveOptions,
} from "@inflatable-cookie/underlay/server";
import { CSP_REPORT_ONLY } from "$app/env/private";
import { resolvePublicApiConfig } from "#lib/config/public-api.js";

import { configureAcmeClient } from "@api-client/utils/client-factory.js";

const apiConfig = resolvePublicApiConfig();

configureAcmeClient({
  baseUrl: apiConfig.baseUrl,
  apiVersion: apiConfig.apiVersion,
});

const cspReportOnly = CSP_REPORT_ONLY
  ? CSP_REPORT_ONLY === "true"
  : dev;

const cspConfig = createCspConfig({
  connectSrc: [apiConfig.baseUrl],
  reportOnly: cspReportOnly,
});

export const handle: Handle = async ({ event, resolve }) => {
  const nonce = generateNonce();

  const response = await resolve(
    event,
    createCspResolveOptions(nonce, {
      filterSerializedResponseHeaders: (name: string) => name === "content-type",
    }),
  );

  if (!dev) {
    applyCspHeaders(response, cspConfig, nonce);
  }

  return response;
};
