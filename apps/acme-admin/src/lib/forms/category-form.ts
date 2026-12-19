import { slugify } from "@inflatable-cookie/underlay/utils/slug";

export const DEFAULT_CATEGORY_COLOR = "#6366f1";

export interface ParsedCategoryFormData {
  name: string;
  slug: string;
  description: string | null;
  color: string;
  isActive: boolean;
  intent: string;
  returnTo: string | null;
}

/**
 * Read a boolean submitted by a Poodle Switch + hidden input ("true"/"false").
 * Falls back to `defaultValue` when the field is absent.
 */
export function parseFormBoolean(
  formData: FormData,
  name: string,
  defaultValue: boolean,
): boolean {
  const raw = formData.get(name);
  if (raw === null) {
    return defaultValue;
  }
  const normalized = String(raw).trim().toLowerCase();
  if (normalized === "true") {
    return true;
  }
  if (normalized === "false") {
    return false;
  }
  return defaultValue;
}

/**
 * Parse CategoryForm FormData identically for create and edit routes.
 */
export function parseCategoryFormData(
  formData: FormData,
  options?: { defaultSlugFromName?: boolean },
): ParsedCategoryFormData {
  const name = String(formData.get("name") ?? "").trim();
  const rawSlug = String(formData.get("slug") ?? "").trim();
  const slug =
    rawSlug || (options?.defaultSlugFromName ? slugify(name) : "");
  const description = String(formData.get("description") ?? "").trim() || null;
  const color =
    String(formData.get("color") ?? DEFAULT_CATEGORY_COLOR).trim() ||
    DEFAULT_CATEGORY_COLOR;
  const isActive = parseFormBoolean(formData, "isActive", true);
  const intent = String(formData.get("intent") ?? "save-close");
  const returnTo = String(formData.get("returnTo") ?? "").trim() || null;

  return {
    name,
    slug,
    description,
    color,
    isActive,
    intent,
    returnTo,
  };
}
