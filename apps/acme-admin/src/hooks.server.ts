import {
  applyCspHeaders,
  createCspConfig,
  createCspResolveOptions,
  generateNonce,
} from "@inflatable-cookie/underlay/server";
import { UnderlayHttpError } from "@inflatable-cookie/underlay/client/errors";
import { dev } from "$app/env";
import type { Handle, HandleServerError } from "@sveltejs/kit/hooks";
import { CSP_REPORT_ONLY } from "$app/env/private";

import { configureAcmeClient } from "@api-client";
import { resolvePublicApiConfig } from "#lib/config/public-api.js";

const config = resolvePublicApiConfig();

configureAcmeClient(config);

const cspReportOnly = CSP_REPORT_ONLY
  ? CSP_REPORT_ONLY === "true"
  : dev;

const cspConfig = createCspConfig({
  connectSrc: [config.baseUrl],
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

  // Apply CSP headers only in production (Vite's HMR needs inline scripts)
  if (!dev) {
    applyCspHeaders(response, cspConfig, nonce);
  }

  return response;
};

export const handleError: HandleServerError = async ({ error: err }) => {
  if (err instanceof UnderlayHttpError) {
    return {
      message: err.message,
      status: err.status,
      code: err.code,
    };
  }

  if (err instanceof Error && "status" in err && "code" in err) {
    const apiError = err as Error & { status: number; code: string };
    return {
      message: apiError.message,
      status: apiError.status,
      code: apiError.code,
    };
  }

  console.error("Unexpected error:", err);
  return { message: "An unexpected error occurred" };
};
