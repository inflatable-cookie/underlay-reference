import { describe, expect, it } from "vitest";

import { publicApiConfig } from "#lib/config/public-api.js";

// Guards the Vitest redirect in vite.config.ts: with a generated file on
// disk (environment "effigy"), tests must still see the stub values.
describe("public config in tests", () => {
	it("uses the stub instead of the generated module", () => {
		expect(publicApiConfig.environment).toBe("test");
		expect(publicApiConfig.baseUrl).toBe("https://api.acme.test");
	});
});
