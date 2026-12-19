import { describe, it, expect } from "vitest";
import {
	DEFAULT_CATEGORY_COLOR,
	parseCategoryFormData,
	parseFormBoolean,
} from "#lib/forms/category-form.js";

function buildCategoryFormData(fields: Record<string, string>): FormData {
	const formData = new FormData();
	for (const [key, value] of Object.entries(fields)) {
		formData.set(key, value);
	}
	return formData;
}

describe("parseFormBoolean", () => {
	it("parses 'true' and 'false' submitted by Switch hidden inputs", () => {
		const active = new FormData();
		active.set("isActive", "true");
		expect(parseFormBoolean(active, "isActive", false)).toBe(true);

		const inactive = new FormData();
		inactive.set("isActive", "false");
		expect(parseFormBoolean(inactive, "isActive", true)).toBe(false);
	});

	it("falls back to defaultValue when missing or unexpected", () => {
		const empty = new FormData();
		expect(parseFormBoolean(empty, "isActive", true)).toBe(true);
		expect(parseFormBoolean(empty, "isActive", false)).toBe(false);

		const unexpected = new FormData();
		unexpected.set("isActive", "on");
		expect(parseFormBoolean(unexpected, "isActive", true)).toBe(true);
		expect(parseFormBoolean(unexpected, "isActive", false)).toBe(false);
	});
});

describe("parseCategoryFormData", () => {
	it("reads isActive consistently for create and edit when active", () => {
		const formData = buildCategoryFormData({
			name: "Engineering",
			slug: "engineering",
			description: "Core work",
			color: "#22c55e",
			isActive: "true",
			intent: "save-close",
		});

		const createParsed = parseCategoryFormData(formData, { defaultSlugFromName: true });
		const editParsed = parseCategoryFormData(formData);

		expect(createParsed.isActive).toBe(true);
		expect(editParsed.isActive).toBe(true);
		expect(createParsed).toEqual(editParsed);
	});

	it("reads isActive consistently for create and edit when inactive", () => {
		const formData = buildCategoryFormData({
			name: "Archived",
			slug: "archived",
			description: "",
			color: "#ef4444",
			isActive: "false",
			intent: "save",
		});

		const createParsed = parseCategoryFormData(formData, { defaultSlugFromName: true });
		const editParsed = parseCategoryFormData(formData);

		expect(createParsed.isActive).toBe(false);
		expect(editParsed.isActive).toBe(false);
		expect(createParsed.description).toBeNull();
		expect(createParsed).toEqual(editParsed);
	});

	it("defaults slug from name only when defaultSlugFromName is enabled", () => {
		const formData = buildCategoryFormData({
			name: "Product Design",
			slug: "",
			isActive: "true",
		});

		const createParsed = parseCategoryFormData(formData, { defaultSlugFromName: true });
		const editParsed = parseCategoryFormData(formData);

		expect(createParsed.slug).toBe("product-design");
		expect(editParsed.slug).toBe("");
		expect(createParsed.color).toBe(DEFAULT_CATEGORY_COLOR);
	});
});
