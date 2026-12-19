import { HttpClient } from "./http-client.js";

export interface AcmeClientAuthConfig {
  getToken: () => Promise<string | null> | string | null;
  onRefresh?: (fetchFn: typeof fetch) => Promise<string | null>;
}

export interface AcmeClientConfig {
  baseUrl: string;
  apiVersion: string;
  auth?: AcmeClientAuthConfig;
}

export interface HttpClientOptions {
  fetchFn?: typeof fetch;
  accessToken?: string | null;
  credentials?: RequestCredentials;
  onRefresh?: (fetchFn: typeof fetch) => Promise<string | null>;
  /**
   * Set to false for unauthenticated/public auth endpoints (login, register,
   * refresh, password reset, health) so they never attach the configured
   * session token or trigger 401 refresh loops.
   */
  auth?: boolean;
  /**
   * Whether to enable CSRF protection for mutating requests.
   * Defaults to true when credentials are 'include'.
   */
  enableCsrf?: boolean;
}

export type Audience = "admin" | "front" | "shared";

const AUDIENCE_PREFIXES: Record<Audience, string[]> = {
  admin: ["/v1/admin/"],
  front: ["/v1/"],
  shared: ["/v1/health", "/v1/auth/", "/v1/account/"],
};

function validatePath(path: string, audience: Audience): void {
  const allowedPrefixes = AUDIENCE_PREFIXES[audience];
  const isAllowed = allowedPrefixes.some((prefix) => path.startsWith(prefix));

  if (!isAllowed) {
    throw new Error(
      `Path "${path}" is not allowed for audience "${audience}". ` +
        `Allowed prefixes: ${allowedPrefixes.join(", ")}`,
    );
  }
}

interface GuardedHttpClient {
  get<T>(path: string, headers?: Record<string, string>): Promise<T>;
  getWithMeta<T>(
    path: string,
    headers?: Record<string, string>
  ): Promise<{ status: number; headers: Record<string, string>; body: T | null }>;
  post<T>(path: string, body: unknown, headers?: Record<string, string>): Promise<T>;
  put<T>(path: string, body: unknown, headers?: Record<string, string>): Promise<T>;
  putWithMeta<T>(
    path: string,
    body: unknown,
    headers?: Record<string, string>
  ): Promise<{ status: number; headers: Record<string, string>; body: T | null }>;
  patch<T>(path: string, body: unknown, headers?: Record<string, string>): Promise<T>;
  patchWithMeta<T>(
    path: string,
    body: unknown,
    headers?: Record<string, string>
  ): Promise<{ status: number; headers: Record<string, string>; body: T | null }>;
  delete<T>(path: string, headers?: Record<string, string>): Promise<T>;
}

let storedConfig: AcmeClientConfig | null = null;
let storedAuth: AcmeClientAuthConfig | null = null;
let sharedRefreshInFlight: Promise<string | null> | null = null;

export function configureAcmeClient(config: AcmeClientConfig): void {
  storedConfig = config;
  storedAuth = config.auth ?? null;
  sharedRefreshInFlight = null;
}

export function configureAcmeClientAuth(auth: AcmeClientAuthConfig | null): void {
  storedAuth = auth;
  sharedRefreshInFlight = null;
}

function getConfig(): AcmeClientConfig {
  if (!storedConfig) {
    throw new Error(
      "acme-client not configured. Call configureAcmeClient() before using commands.",
    );
  }
  return storedConfig;
}

export function getAcmeClientConfig(): AcmeClientConfig {
  return getConfig();
}

function runSharedRefresh(
  refreshFn: (fetchFn: typeof fetch) => Promise<string | null>,
  fetchFn: typeof fetch,
): Promise<string | null> {
  if (!sharedRefreshInFlight) {
    sharedRefreshInFlight = Promise.resolve(refreshFn(fetchFn)).finally(() => {
      sharedRefreshInFlight = null;
    });
  }
  return sharedRefreshInFlight;
}

export function getHttpClient(options?: HttpClientOptions): HttpClient {
  const config = getConfig();
  const useConfiguredAuth = options?.auth !== false;
  const authConfig = useConfiguredAuth ? storedAuth : null;
  const fetchFn = options?.fetchFn ?? fetch;

  const getToken = authConfig
    ? authConfig.getToken
    : options?.accessToken
      ? () => options.accessToken!
      : undefined;

  const refreshHandler =
    options?.auth === false
      ? undefined
      : (options?.onRefresh ?? authConfig?.onRefresh);

  return new HttpClient({
    baseUrl: config.baseUrl,
    apiVersion: config.apiVersion,
    fetchFn: options?.fetchFn,
    getToken,
    credentials: options?.credentials,
    enableCsrf: options?.enableCsrf,
    onRefresh: refreshHandler
      ? () => runSharedRefresh(refreshHandler, fetchFn)
      : undefined,
  });
}

function createGuardedClient(options: HttpClientOptions, audience: Audience): GuardedHttpClient {
  const baseClient = getHttpClient(options);

  return {
    async get<T>(path: string, headers?: Record<string, string>): Promise<T> {
      validatePath(path, audience);
      return baseClient.get<T>(path, headers);
    },
    async getWithMeta<T>(
      path: string,
      headers?: Record<string, string>
    ): Promise<{ status: number; headers: Record<string, string>; body: T | null }> {
      validatePath(path, audience);
      return baseClient.getWithMeta<T>(path, headers);
    },
    async post<T>(path: string, body: unknown, headers?: Record<string, string>): Promise<T> {
      validatePath(path, audience);
      return baseClient.post<T>(path, body, headers);
    },
    async put<T>(path: string, body: unknown, headers?: Record<string, string>): Promise<T> {
      validatePath(path, audience);
      return baseClient.put<T>(path, body, headers);
    },
    async putWithMeta<T>(
      path: string,
      body: unknown,
      headers?: Record<string, string>
    ): Promise<{ status: number; headers: Record<string, string>; body: T | null }> {
      validatePath(path, audience);
      return baseClient.putWithMeta<T>(path, body, headers);
    },
    async patch<T>(path: string, body: unknown, headers?: Record<string, string>): Promise<T> {
      validatePath(path, audience);
      return baseClient.patch<T>(path, body, headers);
    },
    async patchWithMeta<T>(
      path: string,
      body: unknown,
      headers?: Record<string, string>
    ): Promise<{ status: number; headers: Record<string, string>; body: T | null }> {
      validatePath(path, audience);
      return baseClient.patchWithMeta<T>(path, body, headers);
    },
    async delete<T>(path: string, headers?: Record<string, string>): Promise<T> {
      validatePath(path, audience);
      return baseClient.delete<T>(path, headers);
    },
  };
}

export function getAdminHttpClient(options?: HttpClientOptions): GuardedHttpClient {
  return createGuardedClient(options ?? {}, "admin");
}

export function getFrontHttpClient(options?: HttpClientOptions): GuardedHttpClient {
  return createGuardedClient(options ?? {}, "front");
}

export function getSharedHttpClient(options?: HttpClientOptions): GuardedHttpClient {
  return createGuardedClient(options ?? {}, "shared");
}
