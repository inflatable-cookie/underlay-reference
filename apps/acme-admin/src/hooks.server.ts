import {
  applySecurityHeaders,
  createSecurityHeadersConfig,
} from "@inflatable-cookie/underlay/server";
import { UnderlayHttpError } from "@inflatable-cookie/underlay/client/errors";
import type { Handle, HandleServerError } from "@sveltejs/kit/hooks";

import { configureAcmeClient } from "@api-client";
import { resolvePublicApiConfig } from "#lib/config/public-api.js";

const config = resolvePublicApiConfig();

configureAcmeClient(config);

// The script policy lives in kit.csp (vite.config.ts), not here.
const securityHeaders = createSecurityHeadersConfig();

export const handle: Handle = async ({ event, resolve }) => {
  const response = await resolve(event, {
    filterSerializedResponseHeaders: (name: string) => name === "content-type",
  });

  applySecurityHeaders(response, securityHeaders);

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
