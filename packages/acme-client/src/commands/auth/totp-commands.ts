import type {
  TotpStatusResponse,
  TwoFactorStatusResponse,
  TotpSetupResponse,
  TotpEnableRequest,
  EmailTotpPurpose,
  VerificationSessionResponse,
  SingleResponse,
} from "../../types/common-types.js";
import { getHttpClient } from "../../utils/client-factory.js";

export async function totpStatus(
  fetchFn: typeof fetch,
): Promise<TotpStatusResponse> {
  const http = getHttpClient({ fetchFn });
  const response = await http.get<SingleResponse<TotpStatusResponse>>("/v1/auth/totp/status");
  return response.data;
}

export async function twoFactorStatus(
  fetchFn: typeof fetch,
): Promise<TwoFactorStatusResponse> {
  const http = getHttpClient({ fetchFn });
  const response = await http.get<SingleResponse<TwoFactorStatusResponse>>("/v1/auth/2fa-status");
  return response.data;
}

export async function totpSetup(
  fetchFn: typeof fetch,
): Promise<TotpSetupResponse> {
  const http = getHttpClient({ fetchFn });
  const response = await http.post<SingleResponse<TotpSetupResponse>>("/v1/auth/totp/setup", {});
  return response.data;
}

export async function totpEnable(
  payload: TotpEnableRequest,
  fetchFn: typeof fetch,
): Promise<void> {
  const http = getHttpClient({ fetchFn });
  await http.post<void>("/v1/auth/totp/enable", payload);
}

export async function totpDisable(
  fetchFn: typeof fetch,
): Promise<void> {
  const http = getHttpClient({ fetchFn });
  await http.post<void>("/v1/auth/totp/disable", {});
}

/**
 * Verify a TOTP code for 2FA gates (authenticator app).
 */
export async function verifyTotp(
  code: string,
  purpose: EmailTotpPurpose,
  fetchFn: typeof fetch,
): Promise<VerificationSessionResponse> {
  const http = getHttpClient({ fetchFn });
  const response = await http.post<SingleResponse<VerificationSessionResponse>>(
    "/v1/auth/totp/verify",
    { code, purpose }
  );
  return response.data;
}
