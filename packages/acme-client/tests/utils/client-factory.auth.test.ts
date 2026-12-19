import { afterEach, describe, expect, it, vi } from "vitest";
import { UnderlayHttpError } from "@inflatable-cookie/underlay/client/errors";

import {
  configureAcmeClient,
  configureAcmeClientAuth,
  createAuthManager,
  adminCommands,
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

function makeUser() {
  return {
    id: "01900000-0000-7000-8000-000000000001",
    email: "admin@acme.test",
    display_name: "Admin",
    role: "admin",
  };
}

describe("client-factory configured auth and 401 refresh", () => {
  afterEach(() => {
    configureAcmeClientAuth(null);
  });

  it("refreshes an expired token once and retries the command", async () => {
    const onLogout = vi.fn();
    const auth = createAuthManager({ onLogout });
    auth.setSession({
      accessToken: "expired-token",
      refreshToken: "refresh-1",
      user: {
        id: "01900000-0000-7000-8000-000000000001",
        email: "admin@acme.test",
        displayName: "Admin",
        role: "admin",
      },
    });

    configureAcmeClient({
      baseUrl: "https://api.acme.test",
      apiVersion: "1",
      auth: {
        getToken: () => auth.getToken(),
        onRefresh: async (fetchFn) => {
          const user = await auth.refresh(fetchFn);
          return user ? auth.getToken() : null;
        },
      },
    });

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

  it("shares a single refresh across parallel 401s", async () => {
    let currentToken = "stale-token";
    let refreshCalls = 0;

    configureAcmeClient({
      baseUrl: "https://api.acme.test",
      apiVersion: "1",
      auth: {
        getToken: () => currentToken,
        onRefresh: async () => {
          refreshCalls += 1;
          await new Promise((resolve) => setTimeout(resolve, 20));
          currentToken = "rotated-token";
          return currentToken;
        },
      },
    });

    const mockFetch = vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = typeof input === "string" ? input : input.toString();
      const authHeader = new Headers(init?.headers).get("Authorization");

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

  it("signs out when refresh fails with 401", async () => {
    const onLogout = vi.fn();
    const auth = createAuthManager({ onLogout });
    auth.setSession({
      accessToken: "expired-token",
      refreshToken: "revoked-refresh",
      user: {
        id: "01900000-0000-7000-8000-000000000001",
        email: "admin@acme.test",
        displayName: "Admin",
        role: "admin",
      },
    });

    configureAcmeClient({
      baseUrl: "https://api.acme.test",
      apiVersion: "1",
      auth: {
        getToken: () => auth.getToken(),
        onRefresh: async (fetchFn) => {
          const user = await auth.refresh(fetchFn);
          return user ? auth.getToken() : null;
        },
      },
    });

    const mockFetch = vi.fn(async (input: RequestInfo | URL) => {
      const url = typeof input === "string" ? input : input.toString();
      if (url.endsWith("/v1/auth/csrf-token")) {
        return jsonResponse({ data: { csrf_token: "csrf-1" } });
      }
      if (url.endsWith("/v1/auth/refresh")) {
        return jsonResponse(
          { error: { code: "auth.session_expired", message: "Session expired" } },
          401,
        );
      }
      return jsonResponse(
        { error: { code: "auth.token_expired", message: "Token expired" } },
        401,
      );
    }) as unknown as typeof fetch;

    await expect(adminCommands.listCategories(mockFetch)).rejects.toMatchObject({
      status: 401,
    });

    expect(onLogout).toHaveBeenCalledTimes(1);
    expect(auth.getToken()).toBeNull();
    expect(auth.getState().user).toBeNull();
    expect(auth.getState().refreshRateLimited).toBe(false);
  });

  it("does not sign out when refresh is rate-limited with 429", async () => {
    const onLogout = vi.fn();
    const auth = createAuthManager({ onLogout });
    auth.setSession({
      accessToken: "expired-token",
      refreshToken: "refresh-1",
      user: {
        id: "01900000-0000-7000-8000-000000000001",
        email: "admin@acme.test",
        displayName: "Admin",
        role: "admin",
      },
    });

    configureAcmeClient({
      baseUrl: "https://api.acme.test",
      apiVersion: "1",
      auth: {
        getToken: () => auth.getToken(),
        onRefresh: async (fetchFn) => {
          const user = await auth.refresh(fetchFn);
          return user ? auth.getToken() : null;
        },
      },
    });

    const mockFetch = vi.fn(async (input: RequestInfo | URL) => {
      const url = typeof input === "string" ? input : input.toString();
      if (url.endsWith("/v1/auth/csrf-token")) {
        return jsonResponse({ data: { csrf_token: "csrf-1" } });
      }
      if (url.endsWith("/v1/auth/refresh")) {
        return jsonResponse(
          { error: { code: "rate_limited", message: "Too many requests" } },
          429,
        );
      }
      return jsonResponse(
        { error: { code: "auth.token_expired", message: "Token expired" } },
        401,
      );
    }) as unknown as typeof fetch;

    await expect(adminCommands.listCategories(mockFetch)).rejects.toMatchObject({
      status: 401,
    });

    expect(onLogout).not.toHaveBeenCalled();
    expect(auth.getToken()).toBe("expired-token");
    expect(auth.getState().user?.email).toBe("admin@acme.test");
    expect(auth.getState().refreshRateLimited).toBe(true);
  });

  it("surfaces 412 conflict after refreshing an expired token on a stale edit", async () => {
    let currentToken = "expired-token";
    let refreshCalls = 0;

    configureAcmeClient({
      baseUrl: "https://api.acme.test",
      apiVersion: "1",
      auth: {
        getToken: () => currentToken,
        onRefresh: async () => {
          refreshCalls += 1;
          currentToken = "fresh-token";
          return currentToken;
        },
      },
    });

    const mockFetch = vi.fn(async (_input: RequestInfo | URL, init?: RequestInit) => {
      const authHeader = new Headers(init?.headers).get("Authorization");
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
});
