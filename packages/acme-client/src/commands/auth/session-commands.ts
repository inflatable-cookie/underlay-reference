import type {
  Session,
  SingleResponse,
  ListResponse,
} from "../../types/common-types.js";
import { getHttpClient } from "../../utils/client-factory.js";

export async function listSessions(
  fetchFn: typeof fetch,
): Promise<Session[]> {
  const http = getHttpClient({ fetchFn });
  const response = await http.get<ListResponse<Session>>("/v1/auth/sessions");
  return response.data;
}

export async function revokeSession(
  sessionId: string,
  fetchFn: typeof fetch,
): Promise<void> {
  const http = getHttpClient({ fetchFn });
  await http.post<void>(`/v1/auth/sessions/${sessionId}/revoke`, {});
}
