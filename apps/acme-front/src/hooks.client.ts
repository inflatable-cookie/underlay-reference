import { configureAcmeClient } from "@api-client/utils/client-factory.js";
import { resolvePublicApiConfig } from "#lib/config/public-api.js";
import { auth } from "#lib/stores/auth.js";

const apiConfig = resolvePublicApiConfig();

configureAcmeClient({
  baseUrl: apiConfig.baseUrl,
  apiVersion: apiConfig.apiVersion,
  auth: {
    getToken: () => auth.getToken(),
    onRefresh: auth.getRefreshHandler(),
  },
});
