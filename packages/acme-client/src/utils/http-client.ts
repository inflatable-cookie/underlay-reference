import {
  createHttpClient as createUnderlayHttpClient,
  type HttpClient as UnderlayHttpClient,
  type HttpClientOptions,
} from "@inflatable-cookie/underlay/client/http";
import type { SessionCoordinator } from "@inflatable-cookie/underlay/client/session";
import {
  UnderlayHttpError,
} from "@inflatable-cookie/underlay/client/errors";

import { getCsrfHeaders, clearCsrfToken } from "./csrf-manager.js";

export interface AcmeClientConfig {
  baseUrl: string;
  apiVersion: string;
  timeoutMs?: number;
  maxRetries?: number;
  fetchFn?: typeof fetch;
  credentials?: RequestCredentials;
  /**
   * Explicit session coordinator for this client (e.g. per-request on the
   * server), or `false` to opt out of the browser-bound coordinator for
   * public/auth endpoints.
   */
  session?: SessionCoordinator<any> | false;
  /**
   * Explicit per-call bearer token (for server/non-coordinator paths).
   * When set, sends the Authorization header directly and opts out of the
   * browser-bound session coordinator.
   */
  accessToken?: string | null;
  /**
   * Whether to automatically inject CSRF tokens for mutating requests.
   * Default: true when credentials are 'include'.
   */
  enableCsrf?: boolean;
}

export interface HttpResponseMeta<T> {
  status: number;
  headers: Record<string, string>;
  body: T | null;
}

function isPlainObject(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && value.constructor === Object;
}

function isNightfireBlockLike(value: unknown): value is Record<string, unknown> {
  return isPlainObject(value) && typeof value.type === "string" && "data" in value;
}

function isNightfireValueLike(value: unknown): value is Record<string, unknown> {
  return (
    isPlainObject(value) &&
    typeof value.schema === "string" &&
    ("block" in value || "blocks" in value)
  );
}

/** A WebAuthn credential keeps the W3C member names, such as `clientDataJSON`. */
function isWebAuthnCredential(value: Record<string, unknown>): boolean {
  return value.type === "public-key" && isPlainObject(value.response);
}

function camelToSnake(key: string): string {
  return key.replace(/([a-z0-9])([A-Z])/g, "$1_$2").toLowerCase();
}

function snakeToCamel(key: string): string {
  return key.replace(/_([a-z])/g, (_, c: string) => c.toUpperCase());
}

function toSnakeCaseValue<T>(value: T): T {
  if (Array.isArray(value)) {
    return value.map((item) => toSnakeCaseValue(item)) as T;
  }
  if (!isPlainObject(value)) {
    return value;
  }
  if (isNightfireValueLike(value) || isNightfireBlockLike(value) || isWebAuthnCredential(value)) {
    return value;
  }

  const result: Record<string, unknown> = {};
  for (const [key, nestedValue] of Object.entries(value)) {
    result[camelToSnake(key)] = toSnakeCaseValue(nestedValue);
  }
  return result as T;
}

function toCamelCaseValue<T>(value: T): T {
  if (Array.isArray(value)) {
    return value.map((item) => toCamelCaseValue(item)) as T;
  }
  if (!isPlainObject(value)) {
    return value;
  }

  const result: Record<string, unknown> = {};
  for (const [key, nestedValue] of Object.entries(value)) {
    result[snakeToCamel(key)] = toCamelCaseValue(nestedValue);
  }
  return result as T;
}

export class HttpClient {
  private underlayClient: UnderlayHttpClient;
  private fetchFn: typeof fetch;
  private enableCsrf: boolean;

  constructor(config: AcmeClientConfig) {
    const defaultHeaders: Record<string, string> = {
      "X-Api-Version": config.apiVersion,
    };
    if (config.accessToken) {
      defaultHeaders.Authorization = `Bearer ${config.accessToken}`;
    }

    const underlayOptions: HttpClientOptions = {
      baseUrl: config.baseUrl.replace(/\/+$/, ""),
      defaultHeaders,
      fetch: config.fetchFn,
      timeoutMs: config.timeoutMs ?? 8000,
      maxRetries: config.maxRetries ?? 3,
      retryStatuses: [502, 503, 504],
      session: config.accessToken ? false : config.session,
      credentials: config.credentials,
      debug: false,
    };

    this.underlayClient = createUnderlayHttpClient(underlayOptions);
    this.fetchFn = config.fetchFn ?? globalThis.fetch;
    // Enable CSRF by default when using cookies
    this.enableCsrf = config.enableCsrf ?? (config.credentials === "include");
  }

  async get<T>(path: string, headers?: Record<string, string>): Promise<T> {
    const response = await this.underlayClient.get<unknown>(path, headers);
    return toCamelCaseValue(response) as T;
  }

  async getWithMeta<T>(
    path: string,
    headers?: Record<string, string>
  ): Promise<HttpResponseMeta<T>> {
    const response = await this.underlayClient.getWithMeta<unknown>(path, headers);
    return {
      status: response.status,
      headers: response.headers,
      body: response.body ? (toCamelCaseValue(response.body) as T) : null,
    };
  }

  async post<T>(path: string, body: unknown, headers?: Record<string, string>): Promise<T> {
    try {
      // Auto-inject CSRF token for mutating requests when using cookies
      const csrfHeaders = this.enableCsrf ? await getCsrfHeaders(this.fetchFn) : {};
      const mergedHeaders = { ...csrfHeaders, ...headers };
      
      const response = await this.underlayClient.post<unknown>(
        path,
        toSnakeCaseValue(body),
        mergedHeaders,
      );
      return toCamelCaseValue(response) as T;
    } catch (error) {
      // Clear CSRF token on auth errors (session might be invalid)
      if (error instanceof UnderlayHttpError && error.status === 401) {
        clearCsrfToken();
      }
      throw error;
    }
  }

  async put<T>(path: string, body: unknown, headers?: Record<string, string>): Promise<T> {
    try {
      const csrfHeaders = this.enableCsrf ? await getCsrfHeaders(this.fetchFn) : {};
      const mergedHeaders = { ...csrfHeaders, ...headers };
      
      const response = await this.underlayClient.put<unknown>(
        path,
        toSnakeCaseValue(body),
        mergedHeaders,
      );
      return toCamelCaseValue(response) as T;
    } catch (error) {
      if (error instanceof UnderlayHttpError && error.status === 401) {
        clearCsrfToken();
      }
      throw error;
    }
  }

  async putWithMeta<T>(
    path: string,
    body: unknown,
    headers?: Record<string, string>
  ): Promise<HttpResponseMeta<T>> {
    try {
      const csrfHeaders = this.enableCsrf ? await getCsrfHeaders(this.fetchFn) : {};
      const mergedHeaders = { ...csrfHeaders, ...headers };

      const response = await this.underlayClient.requestWithMeta<unknown>({
        method: "PUT",
        path,
        body: toSnakeCaseValue(body),
        headers: mergedHeaders,
      });
      return {
        status: response.status,
        headers: response.headers,
        body: response.body ? (toCamelCaseValue(response.body) as T) : null,
      };
    } catch (error) {
      if (error instanceof UnderlayHttpError && error.status === 401) {
        clearCsrfToken();
      }
      throw error;
    }
  }

  async patch<T>(path: string, body: unknown, headers?: Record<string, string>): Promise<T> {
    try {
      const csrfHeaders = this.enableCsrf ? await getCsrfHeaders(this.fetchFn) : {};
      const mergedHeaders = { ...csrfHeaders, ...headers };
      
      const response = await this.underlayClient.patch<unknown>(
        path,
        toSnakeCaseValue(body),
        mergedHeaders,
      );
      return toCamelCaseValue(response) as T;
    } catch (error) {
      if (error instanceof UnderlayHttpError && error.status === 401) {
        clearCsrfToken();
      }
      throw error;
    }
  }

  async patchWithMeta<T>(
    path: string,
    body: unknown,
    headers?: Record<string, string>
  ): Promise<HttpResponseMeta<T>> {
    try {
      const csrfHeaders = this.enableCsrf ? await getCsrfHeaders(this.fetchFn) : {};
      const mergedHeaders = { ...csrfHeaders, ...headers };

      const response = await this.underlayClient.requestWithMeta<unknown>({
        method: "PATCH",
        path,
        body: toSnakeCaseValue(body),
        headers: mergedHeaders,
      });
      return {
        status: response.status,
        headers: response.headers,
        body: response.body ? (toCamelCaseValue(response.body) as T) : null,
      };
    } catch (error) {
      if (error instanceof UnderlayHttpError && error.status === 401) {
        clearCsrfToken();
      }
      throw error;
    }
  }

  async delete<T>(path: string, headers?: Record<string, string>): Promise<T> {
    try {
      const csrfHeaders = this.enableCsrf ? await getCsrfHeaders(this.fetchFn) : {};
      const mergedHeaders = { ...csrfHeaders, ...headers };
      
      const response = await this.underlayClient.delete<unknown>(path, mergedHeaders);
      return toCamelCaseValue(response) as T;
    } catch (error) {
      if (error instanceof UnderlayHttpError && error.status === 401) {
        clearCsrfToken();
      }
      throw error;
    }
  }
}

export { clearCsrfToken };
export * from "./csrf-manager.js";
