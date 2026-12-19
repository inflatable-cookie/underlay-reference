import type { PagedListResponse, SingleResponse } from "../../types/common-types.js";
import type {
  Task,
  TaskWithLabels,
  CreateTaskPayload,
  UpdateTaskPayload,
  ReorderPayload,
  ReorderResult,
  BatchDeletePayload,
  BatchDeleteResult,
  BatchUpdateTaskStatusPayload,
  BatchUpdateResult,
} from "../../types/admin-types.js";
import { getAdminHttpClient } from "../../utils/client-factory.js";
import {
  appendQueryParams,
  type QueryParams,
} from "@inflatable-cookie/underlay/client/query";
import {
  getHeaderValueCaseInsensitive,
  toSnakeQueryParams,
  type WithEtag,
} from "./utils.js";

/**
 * List tasks for a project (admin).
 *
 * Supports filtering and sorting via QueryParams:
 * - `sort=position:asc,dueDate:asc`
 * - `filter[status]=pending`
 * - `filter[priority]=high`
 */
export async function listTasks(
  projectId: string,
  fetchFn: typeof fetch,
  query?: QueryParams
): Promise<PagedListResponse<TaskWithLabels>> {
  const http = getAdminHttpClient({ fetchFn });
  const path = appendQueryParams(
    `/v1/admin/projects/${encodeURIComponent(projectId)}/tasks`,
    toSnakeQueryParams(query)
  );
  return await http.get<PagedListResponse<TaskWithLabels>>(path);
}

/**
 * Get a single task by ID.
 */
export async function getTask(
  projectId: string,
  taskId: string,
  fetchFn: typeof fetch,
): Promise<Task> {
  const result = await getTaskWithEtag(projectId, taskId, fetchFn);
  return result.data;
}

export async function getTaskWithEtag(
  projectId: string,
  taskId: string,
  fetchFn: typeof fetch,
): Promise<WithEtag<Task>> {
  const http = getAdminHttpClient({ fetchFn });
  const response = await http.getWithMeta<SingleResponse<Task>>(
    `/v1/admin/projects/${encodeURIComponent(projectId)}/tasks/${encodeURIComponent(taskId)}`
  );
  return {
    data: response.body!.data,
    etag: getHeaderValueCaseInsensitive(response.headers, "etag"),
  };
}

/**
 * Create a new task.
 */
export async function createTask(
  projectId: string,
  payload: CreateTaskPayload,
  fetchFn: typeof fetch,
): Promise<Task> {
  const http = getAdminHttpClient({ fetchFn });
  const response = await http.post<SingleResponse<Task>>(
    `/v1/admin/projects/${encodeURIComponent(projectId)}/tasks`,
    payload
  );
  return response.data;
}

/**
 * Update an existing task.
 */
export async function updateTask(
  projectId: string,
  taskId: string,
  payload: UpdateTaskPayload,
  fetchFn: typeof fetch,
): Promise<Task> {
  const result = await updateTaskWithEtag(
    projectId,
    taskId,
    payload,
    fetchFn
  );
  return result.data;
}

export async function updateTaskWithEtag(
  projectId: string,
  taskId: string,
  payload: UpdateTaskPayload,
  fetchFn: typeof fetch,
  options?: { ifMatch?: string }
): Promise<WithEtag<Task>> {
  const http = getAdminHttpClient({ fetchFn });
  const headers = options?.ifMatch ? { "If-Match": options.ifMatch } : undefined;
  const response = await http.patchWithMeta<SingleResponse<Task>>(
    `/v1/admin/projects/${encodeURIComponent(projectId)}/tasks/${encodeURIComponent(taskId)}`,
    payload,
    headers
  );
  return {
    data: response.body!.data,
    etag: getHeaderValueCaseInsensitive(response.headers, "etag"),
  };
}

/**
 * Soft delete a task.
 */
export async function softDeleteTask(
  projectId: string,
  taskId: string,
  fetchFn: typeof fetch,
): Promise<void> {
  const http = getAdminHttpClient({ fetchFn });
  await http.delete(
    `/v1/admin/projects/${encodeURIComponent(projectId)}/tasks/${encodeURIComponent(taskId)}`
  );
}

/**
 * Reorder tasks within a project.
 */
export async function reorderTasks(
  projectId: string,
  payload: ReorderPayload,
  fetchFn: typeof fetch,
): Promise<ReorderResult> {
  const http = getAdminHttpClient({ fetchFn });
  return await http.put<ReorderResult>(
    `/v1/admin/projects/${encodeURIComponent(projectId)}/tasks/reorder`,
    payload
  );
}

/**
 * Batch delete tasks.
 */
export async function batchDeleteTasks(
  projectId: string,
  payload: BatchDeletePayload,
  fetchFn: typeof fetch,
): Promise<BatchDeleteResult> {
  const http = getAdminHttpClient({ fetchFn });
  return await http.post<BatchDeleteResult>(
    `/v1/admin/projects/${encodeURIComponent(projectId)}/tasks:batch-delete`,
    payload
  );
}

/**
 * Batch update task status.
 */
export async function batchUpdateTaskStatus(
  projectId: string,
  payload: BatchUpdateTaskStatusPayload,
  fetchFn: typeof fetch,
): Promise<BatchUpdateResult> {
  const http = getAdminHttpClient({ fetchFn });
  return await http.post<BatchUpdateResult>(
    `/v1/admin/projects/${encodeURIComponent(projectId)}/tasks/batch-update`,
    payload
  );
}
