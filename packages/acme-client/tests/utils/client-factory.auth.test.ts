import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { UnderlayHttpError } from "@inflatable-cookie/underlay/client/errors";
import {
  configureSessionCoordinator,
  getSessionCoordinator,
} from "@inflatable-cookie/underlay/client/session";

import {
  configureAcmeClient,
  createAuthManager,
  adminCommands,
  authCommands,
  healthCommands,
  getCsrfToken,
  clearCsrfToken,
  getHttpClient,
} from "../../src/index.js";

function jsonResponse(body: unknown, status = 200, headers: Record<string, string> = {}): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: {
      "content-type": "application/json",
      ...headers,
    },
  });
}

function makeUser(overrides: Partial<{ user_id: string; email: string; display_name: string; roles: string[] }> = {}) {
  return {
    user_id: "01900000-0000-7000-8000-000000000001",
    email: "admin@acme.test",
    display_name: "Admin",
    roles: ["admin"],
    ...overrides,
  };
}

function makeLoginUser(overrides: Partial<{ userId: string; email: string; displayName: string; roles: string[] }> = {}) {
  return {
    userId: "01900000-0000-7000-8000-000000000001",
    email: "admin@acme.test",
    displayName: "Admin",
    roles: ["admin"],
    ...overrides,
  };
}

describe("session coordinator integration and 401 refresh", () => {
  beforeEach(() => {
    vi.stubGlobal("window", {});
    clearCsrfToken();
  });

  afterEach(() => {
    vi.stubGlobal("window", {});
    configureSessionCoordinator(null);
    vi.unstubAllGlobals();
    clearCsrfToken();
  });

  it("refreshes an expired token once and retries the command", async () => {
    const onLogout = vi.fn();
    let refreshCalls = 0;
    const authHeaders: Array<string | null> = [];

    const mockFetch = vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = typeof input === "string" ? input : input.toString();
      const headers = new Headers(init?.headers);

      if (url.endsWith("/v1/auth/csrf-token")) {
        return jsonResponse({ data: { csrf_token: "csrf-1" } });
      }
      if (url.endsWith("/v1/auth/refresh")) {
        refreshCalls += 1;
        return jsonResponse({
          data: {
            session_id: "sess-1",
            access_token: "fresh-token",
            refresh_token: "refresh-2",
            user: makeUser(),
          },
        });
      }
      if (url.endsWith("/v1/admin/categories/cat-1")) {
        const authHeader = headers.get("Authorization");
        authHeaders.push(authHeader);
        if (authHeader === "Bearer expired-token") {
          return jsonResponse(
            { error: { code: "auth.token_expired", message: "Token expired" } },
            401,
          );
        }
        return jsonResponse(
          {
            data: {
              id: "cat-1",
              name: "Updated",
              slug: "updated",
              description: null,
              color: "#6366f1",
              weight: 0,
              is_active: true,
              created_at: "2026-01-01T00:00:00Z",
              updated_at: "2026-01-01T00:00:00Z",
            },
          },
          200,
          { ETag: '"etag-2"' },
        );
      }

      throw new Error(`Unexpected URL: ${url}`);
    }) as unknown as typeof fetch;

    const auth = createAuthManager({
      transport: "body",
      onLogout,
      fetchFn: mockFetch,
    });
    auth.setSession({
      sessionId: "sess-1",
      accessToken: "expired-token",
      refreshToken: "refresh-1",
      user: makeLoginUser(),
    });

    configureAcmeClient({
      baseUrl: "https://api.acme.test",
      apiVersion: "1",
    });
    configureSessionCoordinator(auth.session, { origins: ["https://api.acme.test"] });

    const result = await adminCommands.updateCategoryWithEtag(
      "cat-1",
      { name: "Updated", isActive: true },
      mockFetch,
      { ifMatch: '"etag-1"' },
    );

    expect(refreshCalls).toBe(1);
    expect(authHeaders).toEqual(["Bearer expired-token", "Bearer fresh-token"]);
    expect(result.data.name).toBe("Updated");
    expect(result.etag).toBe('"etag-2"');
    expect(onLogout).not.toHaveBeenCalled();
  });

  it("fetches a fresh CSRF token after a refresh refusal and keeps it for other 403s", async () => {
    const onLogout = vi.fn();
    let csrfTokenCalls = 0;
    let refreshCalls = 0;
    const refreshCsrfTokens: Array<string | null> = [];
    const otherRequestCsrfTokens: Array<string | null> = [];

    const mockFetch = vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = typeof input === "string" ? input : input.toString();
      const headers = new Headers(init?.headers);

      if (url.endsWith("/v1/auth/csrf-token")) {
        csrfTokenCalls += 1;
        return jsonResponse({ data: { csrf_token: `csrf-${csrfTokenCalls}` } });
      }
      if (url.endsWith("/v1/auth/refresh")) {
        refreshCalls += 1;
        refreshCsrfTokens.push(headers.get("X-CSRF-Token"));
        if (refreshCalls === 1) {
          return jsonResponse(
            { error: { code: "auth.csrf.invalid", message: "Invalid CSRF token" } },
            403,
          );
        }
        return jsonResponse({
          data: {
            session_id: "sess-1",
            access_token: "fresh-token",
            user: makeUser(),
          },
        });
      }
      if (url.endsWith("/v1/authenticated-resource")) {
        if (headers.get("Authorization") === "Bearer expired-token") {
          return jsonResponse(
            { error: { code: "auth.token_expired", message: "Token expired" } },
            401,
          );
        }
        return jsonResponse({ data: { ok: true } });
      }
      if (url.endsWith("/v1/forbidden")) {
        otherRequestCsrfTokens.push(headers.get("X-CSRF-Token"));
        return jsonResponse(
          { error: { code: "auth.permission_denied", message: "Forbidden" } },
          403,
        );
      }
      if (url.endsWith("/v1/items")) {
        otherRequestCsrfTokens.push(headers.get("X-CSRF-Token"));
        return jsonResponse({ data: { ok: true } });
      }

      throw new Error(`Unexpected URL: ${url}`);
    }) as unknown as typeof fetch;

    const auth = createAuthManager({ onLogout, fetchFn: mockFetch });
    auth.setSession({
      sessionId: "sess-1",
      accessToken: "expired-token",
      user: makeLoginUser(),
    });

    configureAcmeClient({
      baseUrl: "https://api.acme.test",
      apiVersion: "1",
    });
    configureSessionCoordinator(auth.session, { origins: ["https://api.acme.test"] });

    const client = getHttpClient({ fetchFn: mockFetch, credentials: "include" });
    await expect(client.get("/v1/authenticated-resource")).resolves.toEqual({ data: { ok: true } });

    expect(refreshCsrfTokens).toEqual(["csrf-1", "csrf-2"]);
    expect(csrfTokenCalls).toBe(2);
    expect(refreshCalls).toBe(2);
    expect(auth.getToken()).toBe("fresh-token");
    expect(auth.getState().user?.email).toBe("admin@acme.test");
    expect(onLogout).not.toHaveBeenCalled();

    await expect(client.post("/v1/forbidden", {})).rejects.toMatchObject({
      status: 403,
      code: "auth.permission_denied",
    });
    await expect(client.post("/v1/items", {})).resolves.toEqual({ data: { ok: true } });

    expect(otherRequestCsrfTokens).toEqual(["csrf-2", "csrf-2"]);
    expect(csrfTokenCalls).toBe(2);
  });

  it("shares a single refresh across parallel 401s", async () => {
    let refreshCalls = 0;

    const mockFetch = vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = typeof input === "string" ? input : input.toString();
      const authHeader = new Headers(init?.headers).get("Authorization");

      if (url.endsWith("/v1/auth/csrf-token")) {
        return jsonResponse({ data: { csrf_token: "csrf-1" } });
      }
      if (url.endsWith("/v1/auth/refresh")) {
        refreshCalls += 1;
        await new Promise((resolve) => setTimeout(resolve, 20));
        return jsonResponse({
          data: {
            session_id: "sess-1",
            access_token: "rotated-token",
            user: makeUser(),
          },
        });
      }

      if (authHeader === "Bearer stale-token") {
        return jsonResponse(
          { error: { code: "auth.token_expired", message: "Token expired" } },
          401,
        );
      }

      if (url.includes("/v1/admin/categories")) {
        return jsonResponse({ data: [], total: 0, has_more: false });
      }
      if (url.includes("/v1/admin/projects")) {
        return jsonResponse({ data: [], total: 0, has_more: false });
      }
      if (url.includes("/v1/admin/validate")) {
        return jsonResponse({ valid: true });
      }

      throw new Error(`Unexpected URL: ${url}`);
    }) as unknown as typeof fetch;

    const auth = createAuthManager({ fetchFn: mockFetch });
    auth.setSession({
      sessionId: "sess-1",
      accessToken: "stale-token",
      user: makeLoginUser(),
    });

    configureAcmeClient({
      baseUrl: "https://api.acme.test",
      apiVersion: "1",
    });
    configureSessionCoordinator(auth.session, { origins: ["https://api.acme.test"] });

    const [categories, projects, validation] = await Promise.all([
      adminCommands.listCategories(mockFetch),
      adminCommands.listProjects(mockFetch),
      adminCommands.validateField(
        { entity: "category", field: "slug", value: "demo" },
        mockFetch,
      ),
    ]);

    expect(refreshCalls).toBe(1);
    expect(categories.data).toEqual([]);
    expect(projects.data).toEqual([]);
    expect(validation.valid).toBe(true);
  });

  it.each([400, 401, 403])("refresh refusal %i preserves the request error", async (status) => {
    const onLogout = vi.fn();

    const mockFetch = vi.fn(async (input: RequestInfo | URL) => {
      const url = typeof input === "string" ? input : input.toString();
      if (url.endsWith("/v1/auth/csrf-token")) {
        return jsonResponse({ data: { csrf_token: "csrf-1" } });
      }
      if (url.endsWith("/v1/auth/refresh")) {
        return jsonResponse(
          { error: { code: "auth.session_expired", message: "Session ended" } },
          status,
        );
      }
      return jsonResponse(
        { error: { code: "auth.token_expired", message: "Token expired" } },
        401,
      );
    }) as unknown as typeof fetch;

    const auth = createAuthManager({ onLogout, fetchFn: mockFetch });
    auth.setSession({
      sessionId: "sess-1",
      accessToken: "expired-token",
      user: makeLoginUser(),
    });

    configureAcmeClient({
      baseUrl: "https://api.acme.test",
      apiVersion: "1",
    });
    configureSessionCoordinator(auth.session, { origins: ["https://api.acme.test"] });

    await expect(adminCommands.listCategories(mockFetch)).rejects.toMatchObject({
      status: 401,
      code: "auth.token_expired",
      message: "Token expired",
    });

    expect(onLogout).toHaveBeenCalledTimes(1);
    expect(auth.getToken()).toBeNull();
    expect(auth.getState().user).toBeNull();
    expect(auth.getState().refreshRateLimited).toBe(false);
  });

  it("keeps the session on network error and 503, then recovers on the next request", async () => {
    const onLogout = vi.fn();
    let refreshAttempt = 0;

    const mockFetch = vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = typeof input === "string" ? input : input.toString();
      const authHeader = new Headers(init?.headers).get("Authorization");

      if (url.endsWith("/v1/auth/csrf-token")) {
        return jsonResponse({ data: { csrf_token: "csrf-1" } });
      }
      if (url.endsWith("/v1/auth/refresh")) {
        refreshAttempt += 1;
        if (refreshAttempt === 1) {
          throw new TypeError("Failed to fetch");
        }
        if (refreshAttempt === 2) {
          return jsonResponse(
            { error: { code: "service_unavailable", message: "Temporarily unavailable" } },
            503,
          );
        }
        return jsonResponse({
          data: {
            session_id: "sess-1",
            access_token: "recovered-token",
            user: makeUser(),
          },
        });
      }
      if (authHeader === "Bearer expired-token") {
        return jsonResponse(
          { error: { code: "auth.token_expired", message: "Token expired" } },
          401,
        );
      }
      return jsonResponse({ data: [], total: 0, has_more: false });
    }) as unknown as typeof fetch;

    const auth = createAuthManager({ onLogout, fetchFn: mockFetch });
    auth.setSession({
      sessionId: "sess-1",
      accessToken: "expired-token",
      user: makeLoginUser(),
    });

    configureAcmeClient({
      baseUrl: "https://api.acme.test",
      apiVersion: "1",
    });
    configureSessionCoordinator(auth.session, { origins: ["https://api.acme.test"] });

    // Network error keeps session
    await expect(adminCommands.listCategories(mockFetch)).rejects.toBeDefined();
    expect(onLogout).not.toHaveBeenCalled();
    expect(auth.getToken()).toBe("expired-token");
    expect(auth.getState().user?.email).toBe("admin@acme.test");
    expect(auth.getState().refreshRateLimited).toBe(false);

    // 503 keeps session
    await expect(adminCommands.listCategories(mockFetch)).rejects.toMatchObject({ status: 503 });
    expect(onLogout).not.toHaveBeenCalled();
    expect(auth.getToken()).toBe("expired-token");
    expect(auth.getState().user?.email).toBe("admin@acme.test");
    expect(auth.getState().refreshRateLimited).toBe(false);

    // Next request recovers
    const res = await adminCommands.listCategories(mockFetch);
    expect(res.data).toEqual([]);
    expect(auth.getToken()).toBe("recovered-token");
    expect(onLogout).not.toHaveBeenCalled();
  });

  it("does not sign out when refresh is rate-limited with 429 and updates subscribers", async () => {
    const onLogout = vi.fn();
    let rateLimited = true;
    const seenRateLimited: boolean[] = [];

    const mockFetch = vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = typeof input === "string" ? input : input.toString();
      const authHeader = new Headers(init?.headers).get("Authorization");

      if (url.endsWith("/v1/auth/csrf-token")) {
        return jsonResponse({ data: { csrf_token: "csrf-1" } });
      }
      if (url.endsWith("/v1/auth/refresh")) {
        if (rateLimited) {
          return jsonResponse(
            { error: { code: "auth.rate_limited", message: "Too many requests" } },
            429,
          );
        }
        return jsonResponse({
          data: {
            session_id: "sess-1",
            access_token: "fresh-token",
            user: makeUser(),
          },
        });
      }
      if (authHeader === "Bearer expired-token") {
        return jsonResponse(
          { error: { code: "auth.token_expired", message: "Token expired" } },
          401,
        );
      }
      return jsonResponse({ data: [], total: 0, has_more: false });
    }) as unknown as typeof fetch;

    const auth = createAuthManager({ onLogout, fetchFn: mockFetch });
    auth.subscribe((s) => seenRateLimited.push(s.refreshRateLimited));
    auth.setSession({
      sessionId: "sess-1",
      accessToken: "expired-token",
      user: makeLoginUser(),
    });

    configureAcmeClient({
      baseUrl: "https://api.acme.test",
      apiVersion: "1",
    });
    configureSessionCoordinator(auth.session, { origins: ["https://api.acme.test"] });

    await expect(adminCommands.listCategories(mockFetch)).rejects.toMatchObject({
      status: 429,
    });

    expect(onLogout).not.toHaveBeenCalled();
    expect(auth.getToken()).toBe("expired-token");
    expect(auth.getState().user?.email).toBe("admin@acme.test");
    expect(auth.getState().refreshRateLimited).toBe(true);
    expect(seenRateLimited).toContain(true);

    // Later refresh clears rate-limited flag
    rateLimited = false;
    const recovered = await auth.refresh(mockFetch);
    expect(recovered?.email).toBe("admin@acme.test");
    expect(auth.getState().refreshRateLimited).toBe(false);
    expect(auth.getToken()).toBe("fresh-token");
  });

  it("rejects the request without replaying and calls onSessionReplaced when another session replaces it", async () => {
    const onSessionReplaced = vi.fn();
    let saveAttempts = 0;

    const mockFetch = vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = typeof input === "string" ? input : input.toString();
      const authHeader = new Headers(init?.headers).get("Authorization");

      if (url.endsWith("/v1/auth/csrf-token")) {
        return jsonResponse({ data: { csrf_token: "csrf-1" } });
      }
      if (url.endsWith("/v1/auth/refresh")) {
        return jsonResponse({
          data: {
            session_id: "sess-user-2",
            access_token: "user-2-token",
            user: makeUser({
              user_id: "01900000-0000-7000-8000-000000000002",
              email: "other@acme.test",
              display_name: "Other User",
            }),
          },
        });
      }
      if (url.endsWith("/v1/admin/categories/cat-1")) {
        saveAttempts += 1;
        if (authHeader === "Bearer user-1-token") {
          return jsonResponse(
            { error: { code: "auth.token_expired", message: "Token expired" } },
            401,
          );
        }
        return jsonResponse({ data: { id: "cat-1" } });
      }

      throw new Error(`Unexpected URL: ${url}`);
    }) as unknown as typeof fetch;

    const auth = createAuthManager({ onSessionReplaced, fetchFn: mockFetch });
    auth.setSession({
      sessionId: "sess-user-1",
      accessToken: "user-1-token",
      user: makeLoginUser(),
    });

    configureAcmeClient({
      baseUrl: "https://api.acme.test",
      apiVersion: "1",
    });
    configureSessionCoordinator(auth.session, { origins: ["https://api.acme.test"] });

    await expect(
      adminCommands.updateCategoryWithEtag(
        "cat-1",
        { name: "Should not save as user 2", isActive: true },
        mockFetch,
      ),
    ).rejects.toMatchObject({ status: 401 });

    // Only the initial attempt ran — never replayed with user-2-token!
    expect(saveAttempts).toBe(1);
    expect(onSessionReplaced).toHaveBeenCalledTimes(1);
    expect(onSessionReplaced.mock.calls[0]?.[0]).toMatchObject({
      previousSessionId: "sess-user-1",
      sessionId: "sess-user-2",
    });
  });

  it("opts login, refresh, logout, csrf, and public health clients out of the session coordinator", async () => {
    const authHeaders: Record<string, string | null> = {};

    const mockFetch = vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = typeof input === "string" ? input : input.toString();
      const pathname = new URL(url).pathname;
      authHeaders[pathname] = new Headers(init?.headers).get("Authorization");

      if (pathname === "/v1/auth/csrf-token") {
        return jsonResponse({ data: { csrf_token: "csrf-1" } });
      }
      if (pathname === "/v1/auth/login" || pathname === "/v1/auth/refresh") {
        return jsonResponse({
          data: {
            session_id: "sess-1",
            access_token: "fresh-token",
            user: makeUser(),
          },
        });
      }
      if (pathname === "/v1/auth/logout") {
        return new Response(null, { status: 204 });
      }
      if (pathname === "/v1/health") {
        return jsonResponse({ status: "ok" });
      }
      throw new Error(`Unexpected URL: ${url}`);
    }) as unknown as typeof fetch;

    const auth = createAuthManager({ fetchFn: mockFetch });
    auth.setSession({
      sessionId: "sess-1",
      accessToken: "bound-token",
      user: makeLoginUser(),
    });

    configureAcmeClient({
      baseUrl: "https://api.acme.test",
      apiVersion: "1",
    });
    configureSessionCoordinator(auth.session, { origins: ["https://api.acme.test"] });

    await getCsrfToken(mockFetch);
    await authCommands.login({ email: "a@b.test", password: "password123456" }, mockFetch);
    await authCommands.refresh({ refreshToken: "" }, mockFetch);
    await authCommands.logout({ refreshToken: "" }, mockFetch);
    await healthCommands.health(mockFetch);

    expect(authHeaders["/v1/auth/csrf-token"]).toBeNull();
    expect(authHeaders["/v1/auth/login"]).toBeNull();
    expect(authHeaders["/v1/auth/refresh"]).toBeNull();
    expect(authHeaders["/v1/auth/logout"]).toBeNull();
    expect(authHeaders["/v1/health"]).toBeNull();
  });

  it("never shares the session coordinator during SSR or with unbound origins", async () => {
    const auth = createAuthManager();
    auth.setSession({
      sessionId: "sess-1",
      accessToken: "bound-token",
      user: makeLoginUser(),
    });

    configureAcmeClient({
      baseUrl: "https://api.acme.test",
      apiVersion: "1",
    });
    configureSessionCoordinator(auth.session, { origins: ["https://api.acme.test"] });

    // Unbound origin does not receive coordinator token
    expect(getSessionCoordinator("https://other.example")).toBeNull();

    // Explicit per-call accessToken bypasses coordinator
    let seenAuthHeader: string | null = null;
    const mockFetch = vi.fn(async (_input: RequestInfo | URL, init?: RequestInit) => {
      seenAuthHeader = new Headers(init?.headers).get("Authorization");
      return jsonResponse({ data: [] });
    }) as unknown as typeof fetch;

    const explicitClient = getHttpClient({ fetchFn: mockFetch, accessToken: "per-request-token" });
    await explicitClient.get("/v1/items");
    expect(seenAuthHeader).toBe("Bearer per-request-token");

    // SSR: without window, coordinator binding throws and getter returns null
    vi.unstubAllGlobals();
    expect(getSessionCoordinator("https://api.acme.test")).toBeNull();
    expect(() =>
      configureSessionCoordinator(auth.session, { origins: ["https://api.acme.test"] }),
    ).toThrow(/SSR/);

    seenAuthHeader = null;
    const ssrClient = getHttpClient({ fetchFn: mockFetch });
    await ssrClient.get("/v1/items");
    expect(seenAuthHeader).toBeNull();
  });

  it("surfaces 412 conflict after refreshing an expired token on a stale edit", async () => {
    let refreshCalls = 0;

    const mockFetch = vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = typeof input === "string" ? input : input.toString();
      const authHeader = new Headers(init?.headers).get("Authorization");

      if (url.endsWith("/v1/auth/csrf-token")) {
        return jsonResponse({ data: { csrf_token: "csrf-1" } });
      }
      if (url.endsWith("/v1/auth/refresh")) {
        refreshCalls += 1;
        return jsonResponse({
          data: {
            session_id: "sess-1",
            access_token: "fresh-token",
            user: makeUser(),
          },
        });
      }
      if (authHeader === "Bearer expired-token") {
        return jsonResponse(
          { error: { code: "auth.token_expired", message: "Token expired" } },
          401,
        );
      }
      return jsonResponse(
        { error: { code: "precondition_failed", message: "Modified in another session" } },
        412,
      );
    }) as unknown as typeof fetch;

    const auth = createAuthManager({ fetchFn: mockFetch });
    auth.setSession({
      sessionId: "sess-1",
      accessToken: "expired-token",
      user: makeLoginUser(),
    });

    configureAcmeClient({
      baseUrl: "https://api.acme.test",
      apiVersion: "1",
    });
    configureSessionCoordinator(auth.session, { origins: ["https://api.acme.test"] });

    let caught: unknown;
    try {
      await adminCommands.updateCategoryWithEtag(
        "cat-1",
        { name: "Stale edit" },
        mockFetch,
        { ifMatch: '"old-etag"' },
      );
    } catch (error) {
      caught = error;
    }

    expect(refreshCalls).toBe(1);
    expect(caught).toBeInstanceOf(UnderlayHttpError);
    expect((caught as UnderlayHttpError).status).toBe(412);
  });

  it("allows startup initialization to retry after 429 until it succeeds", async () => {
    const onLogout = vi.fn();
    let refreshCalls = 0;

    const mockFetch = vi.fn(async (input: RequestInfo | URL) => {
      const url = typeof input === "string" ? input : input.toString();
      if (url.endsWith("/v1/auth/csrf-token")) {
        return jsonResponse({ data: { csrf_token: "csrf-1" } });
      }
      if (url.endsWith("/v1/auth/refresh")) {
        refreshCalls += 1;
        if (refreshCalls === 1) {
          return jsonResponse(
            { error: { code: "auth.rate_limited", message: "Too many requests" } },
            429,
          );
        }
        return jsonResponse({
          data: {
            session_id: "sess-1",
            access_token: "restored-token",
            user: makeUser(),
          },
        });
      }
      throw new Error(`Unexpected URL: ${url}`);
    }) as unknown as typeof fetch;

    configureAcmeClient({
      baseUrl: "https://api.acme.test",
      apiVersion: "1",
    });

    const auth = createAuthManager({ onLogout, fetchFn: mockFetch });
    const firstAttempt = await auth.initialize(mockFetch);

    expect(firstAttempt).toBeNull();
    expect(refreshCalls).toBe(1);
    expect(auth.getState()).toMatchObject({
      initialized: false,
      loading: false,
      user: null,
      refreshRateLimited: true,
      refreshFailed: false,
    });
    expect(onLogout).not.toHaveBeenCalled();

    const retryAttempt = await auth.initialize(mockFetch);

    expect(retryAttempt?.email).toBe("admin@acme.test");
    expect(refreshCalls).toBe(2);
    expect(auth.getState()).toMatchObject({
      initialized: true,
      loading: false,
      refreshRateLimited: false,
      refreshFailed: false,
    });
    expect(auth.getToken()).toBe("restored-token");
    expect(onLogout).not.toHaveBeenCalled();
  });

  it("allows startup initialization to retry after network error and 503, and settles on 401", async () => {
    const onLogout = vi.fn();
    let refreshCalls = 0;

    const mockFetch = vi.fn(async (input: RequestInfo | URL) => {
      const url = typeof input === "string" ? input : input.toString();
      if (url.endsWith("/v1/auth/csrf-token")) {
        return jsonResponse({ data: { csrf_token: "csrf-1" } });
      }
      if (url.endsWith("/v1/auth/refresh")) {
        refreshCalls += 1;
        if (refreshCalls === 1) {
          throw new TypeError("Failed to fetch");
        }
        if (refreshCalls === 2) {
          return jsonResponse(
            { error: { code: "service_unavailable", message: "Down" } },
            503,
          );
        }
        if (refreshCalls === 3) {
          return jsonResponse({
            data: {
              session_id: "sess-1",
              access_token: "restored-token",
              user: makeUser(),
            },
          });
        }
        return jsonResponse(
          { error: { code: "auth.session_expired", message: "Expired" } },
          401,
        );
      }
      throw new Error(`Unexpected URL: ${url}`);
    }) as unknown as typeof fetch;

    configureAcmeClient({
      baseUrl: "https://api.acme.test",
      apiVersion: "1",
    });

    const auth = createAuthManager({ onLogout, fetchFn: mockFetch });

    expect(await auth.initialize(mockFetch)).toBeNull();
    expect(auth.getState()).toMatchObject({
      initialized: false,
      loading: false,
      user: null,
      refreshRateLimited: false,
      refreshFailed: true,
    });

    expect(await auth.initialize(mockFetch)).toBeNull();
    expect(auth.getState()).toMatchObject({
      initialized: false,
      loading: false,
      user: null,
      refreshRateLimited: false,
      refreshFailed: true,
    });

    const recovered = await auth.initialize(mockFetch);
    expect(recovered?.email).toBe("admin@acme.test");
    expect(refreshCalls).toBe(3);
    expect(auth.getState()).toMatchObject({
      initialized: true,
      loading: false,
      refreshRateLimited: false,
      refreshFailed: false,
    });
    expect(auth.getToken()).toBe("restored-token");
    expect(onLogout).not.toHaveBeenCalled();

    // A fresh manager hitting 401 on startup settles as initialized with no retry flag.
    const revokedAuth = createAuthManager({ onLogout, fetchFn: mockFetch });
    expect(await revokedAuth.initialize(mockFetch)).toBeNull();
    expect(revokedAuth.getState()).toMatchObject({
      initialized: true,
      loading: false,
      user: null,
      refreshRateLimited: false,
      refreshFailed: false,
    });
    expect(refreshCalls).toBe(4);
    expect(onLogout).not.toHaveBeenCalled();
  });
});
