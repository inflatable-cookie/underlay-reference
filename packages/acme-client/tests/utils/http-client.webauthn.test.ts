import { describe, expect, it, vi } from "vitest";
import { HttpClient } from "../../src/utils/http-client";

const { postMock } = vi.hoisted(() => ({ postMock: vi.fn() }));

vi.mock("@inflatable-cookie/underlay/client/http", () => ({
  createHttpClient: vi.fn(() => ({ post: postMock }))
}));

describe("HttpClient passkey payloads", () => {
  it("snake_cases the request but leaves the WebAuthn credential as built", async () => {
    postMock.mockResolvedValueOnce({});
    const credential = {
      id: "abc",
      rawId: "abc",
      type: "public-key",
      response: { clientDataJSON: "e30", attestationObject: "o2M" },
      clientExtensionResults: { credProps: { rk: false } }
    };

    const client = new HttpClient({
      baseUrl: "http://localhost:4000",
      apiVersion: "v1",
      enableCsrf: false
    });
    await client.post("/v1/auth/passkeys/register/finish", {
      stateId: "state",
      displayName: "Laptop",
      credential
    });

    expect(postMock.mock.calls[0]?.[1]).toEqual({
      state_id: "state",
      display_name: "Laptop",
      credential
    });
  });
});
