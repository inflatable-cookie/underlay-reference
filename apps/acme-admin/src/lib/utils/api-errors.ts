/**
 * API error handling utilities.
 *
 * Extracts error messages and field errors from API responses using
 * Underlay's client error helpers.
 */
import { toUserMessage, UnderlayHttpError } from "@api-client";

interface ExtractedError {
  message: string;
  fieldErrors?: Record<string, string>;
}

function snakeToCamel(key: string): string {
  return key.replace(/_([a-z])/g, (_, ch: string) => ch.toUpperCase());
}

function normalizeFieldErrors(raw: unknown): Record<string, string> | undefined {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) {
    return undefined;
  }

  const normalized: Record<string, string> = {};
  for (const [key, value] of Object.entries(raw)) {
    if (typeof value === "string" && value.trim().length > 0) {
      normalized[snakeToCamel(key)] = value;
    }
  }

  return Object.keys(normalized).length > 0 ? normalized : undefined;
}

export function isPreconditionFailed(error: unknown): boolean {
  if (error instanceof UnderlayHttpError) {
    return error.status === 412 || error.code === "resource.precondition_failed";
  }
  if (!error || typeof error !== "object") return false;
  const maybeStatus = "status" in error ? (error as { status?: unknown }).status : undefined;
  const maybeCode = "code" in error ? (error as { code?: unknown }).code : undefined;
  return maybeStatus === 412 || maybeCode === "resource.precondition_failed";
}

/**
 * Extract user-friendly error message and field errors from an API error.
 *
 * @param error - The caught error object
 * @param fallback - Default message if extraction fails
 * @returns Extracted error information
 */
export function extractApiError(error: unknown, fallback: string): ExtractedError {
  const message = toUserMessage(error) ?? fallback;

  const rawFieldErrors =
    error instanceof UnderlayHttpError
      ? error.fieldErrors
      : error && typeof error === "object" && "fieldErrors" in error
        ? (error as { fieldErrors?: unknown }).fieldErrors
        : undefined;

  return {
    message,
    fieldErrors: normalizeFieldErrors(rawFieldErrors),
  };
}
