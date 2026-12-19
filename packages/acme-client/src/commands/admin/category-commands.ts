import {
  appendSuggestionParams,
  type SuggestionRequestOptions,
} from "@inflatable-cookie/underlay/client/suggestions";
import { getAdminHttpClient } from "../../utils/client-factory.js";
import {
  appendQueryParams,
  type QueryParams,
} from "@inflatable-cookie/underlay/client/query";
import type { ListResponse, PagedListResponse, SingleResponse } from "../../types/common-types.js";
import type {
  BatchDeletePayload,
  BatchDeleteResult,
  Category,
  CategoryWithCounts,
  CreateCategoryPayload,
  UpdateCategoryPayload,
  ReorderPayload,
  ReorderResult,
} from "../../types/admin-types.js";
import {
  getHeaderValueCaseInsensitive,
  toSnakeQueryParams,
  type WithEtag,
} from "./utils.js";

/**
 * List categories with counts (admin).
 *
 * Supports filtering and sorting via QueryParams:
 * - `sort=name:asc,weight:desc`
 * - `filter[isActive]=true`
 */
export async function listCategories(
  fetchFn: typeof fetch,
  query?: QueryParams,
): Promise<PagedListResponse<CategoryWithCounts>> {
  const http = getAdminHttpClient({ fetchFn });
  const path = appendQueryParams(
    "/v1/admin/categories",
    toSnakeQueryParams(query),
  );
  return await http.get<PagedListResponse<CategoryWithCounts>>(path);
}

/**
 * List categories for suggestions (RelationSelector).
 */
export async function listCategoriesForSuggestions(
  fetchFn: typeof fetch,
  options?: SuggestionRequestOptions,
): Promise<Category[]> {
  const http = getAdminHttpClient({ fetchFn });
  const query = options?.query?.trim();
  if (query) {
    const response = await listCategories(fetchFn, {
      page: 1,
      limit: options?.limit ?? 20,
      filters: [{ field: "name", value: query }],
      sort: [{ field: "name", direction: "asc" }],
    } satisfies QueryParams);
    return response.data;
  }
  const path = appendSuggestionParams("/v1/admin/categories", options);
  const response = await http.get<ListResponse<Category>>(path);
  return response.data;
}

/**
 * Get a single category by ID.
 */
export async function getCategory(
  categoryId: string,
  fetchFn: typeof fetch,
): Promise<Category> {
  const result = await getCategoryWithEtag(categoryId, fetchFn);
  return result.data;
}

export async function getCategoryWithEtag(
  categoryId: string,
  fetchFn: typeof fetch,
): Promise<WithEtag<Category>> {
  const http = getAdminHttpClient({ fetchFn });
  const response = await http.getWithMeta<SingleResponse<Category>>(
    `/v1/admin/categories/${encodeURIComponent(categoryId)}`,
  );
  return {
    data: response.body!.data,
    etag: getHeaderValueCaseInsensitive(response.headers, "etag"),
  };
}

/**
 * Create a new category.
 */
export async function createCategory(
  payload: CreateCategoryPayload,
  fetchFn: typeof fetch,
): Promise<Category> {
  const http = getAdminHttpClient({ fetchFn });
  const response = await http.post<SingleResponse<Category>>(
    "/v1/admin/categories",
    payload,
  );
  return response.data;
}

/**
 * Update an existing category.
 */
export async function updateCategory(
  categoryId: string,
  payload: UpdateCategoryPayload,
  fetchFn: typeof fetch,
): Promise<Category> {
  const result = await updateCategoryWithEtag(
    categoryId,
    payload,
    fetchFn,
  );
  return result.data;
}

export async function updateCategoryWithEtag(
  categoryId: string,
  payload: UpdateCategoryPayload,
  fetchFn: typeof fetch,
  options?: { ifMatch?: string },
): Promise<WithEtag<Category>> {
  const http = getAdminHttpClient({ fetchFn });
  const headers = options?.ifMatch
    ? { "If-Match": options.ifMatch }
    : undefined;
  const response = await http.patchWithMeta<SingleResponse<Category>>(
    `/v1/admin/categories/${encodeURIComponent(categoryId)}`,
    payload,
    headers,
  );
  return {
    data: response.body!.data,
    etag: getHeaderValueCaseInsensitive(response.headers, "etag"),
  };
}

/**
 * Soft delete a category.
 */
export async function softDeleteCategory(
  categoryId: string,
  fetchFn: typeof fetch,
): Promise<void> {
  const http = getAdminHttpClient({ fetchFn });
  await http.delete(`/v1/admin/categories/${encodeURIComponent(categoryId)}`);
}

/**
 * Reorder categories.
 */
export async function reorderCategories(
  payload: ReorderPayload,
  fetchFn: typeof fetch,
): Promise<ReorderResult> {
  const http = getAdminHttpClient({ fetchFn });
  return await http.put<ReorderResult>("/v1/admin/categories/reorder", payload);
}

/**
 * Batch soft delete categories.
 */
export async function batchDeleteCategories(
  payload: BatchDeletePayload,
  fetchFn: typeof fetch,
): Promise<BatchDeleteResult> {
  const http = getAdminHttpClient({ fetchFn });
  return await http.post<BatchDeleteResult>("/v1/admin/categories:batch-delete", payload);
}
