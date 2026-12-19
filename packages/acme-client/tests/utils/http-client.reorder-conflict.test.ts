import { beforeEach, describe, expect, it, vi } from "vitest";
import { extractReorderConflict } from "@inflatable-cookie/underlay/runtime/reorder";
import { HttpClient } from "../../src/utils/http-client";

const { requestMock, MockUnderlayHttpError } = vi.hoisted(() => {
  const requestMock = vi.fn();

  class MockUnderlayHttpError extends Error {
    readonly status: number;
    readonly envelope?: unknown;

    constructor(status: number, message: string, envelope?: unknown) {
      super(message);
      this.name = "UnderlayHttpError";
      this.status = status;
      this.envelope = envelope;
    }
  }

  return { requestMock, MockUnderlayHttpError };
});

vi.mock("@inflatable-cookie/underlay/client/http", () => ({
  createHttpClient: vi.fn(() => ({
    request: requestMock,
    requestWithMeta: requestMock,
    get: requestMock,
    getWithMeta: requestMock,
    post: requestMock,
    put: requestMock,
    patch: requestMock,
    delete: requestMock
  }))
}));

vi.mock("@inflatable-cookie/underlay/client/errors", () => ({
  UnderlayHttpError: MockUnderlayHttpError
}));

describe("HttpClient reorder conflict envelope passthrough", () => {
  beforeEach(() => {
    requestMock.mockReset();
  });

  it("preserves raw.context for reorder conflict extraction", async () => {
    requestMock.mockRejectedValueOnce(
      new MockUnderlayHttpError(409, "Items have changed since you started reordering.", {
        error: {
          code: "projects.reorder_conflict",
          message: "Items have changed since you started reordering."
        },
        context: {
          added_ids: ["proj_added"],
          removed_ids: ["proj_removed"]
        }
      } as any)
    );

    const client = new HttpClient({
      baseUrl: "http://localhost:4000",
      apiVersion: "v1",
      enableCsrf: false
    });

    try {
      await client.put("/v1/admin/projects/reorder", { ids: [] });
      throw new Error("expected request to fail");
    } catch (error) {
      expect(error).toBeInstanceOf(MockUnderlayHttpError);
      expect(error).toMatchObject({ status: 409 });
      const conflict = extractReorderConflict(error);
      expect(conflict).toEqual({
        addedIds: ["proj_added"],
        removedIds: ["proj_removed"],
        message: "Items have changed since you started reordering."
      });
    }
  });

  it("propagates UnderlayHttpError with fieldErrors intact", async () => {
    const err = new MockUnderlayHttpError(409, "Email already exists", {
      error: {
        code: "users.email_exists",
        message: "Email already exists",
        fieldErrors: { email: "Email is already in use" }
      }
    });
    requestMock.mockRejectedValueOnce(err);

    const client = new HttpClient({
      baseUrl: "http://localhost:4000",
      apiVersion: "v1",
      enableCsrf: false
    });

    await expect(client.post("/v1/admin/users", { email: "admin@example.com" })).rejects.toBe(err);
  });
});
