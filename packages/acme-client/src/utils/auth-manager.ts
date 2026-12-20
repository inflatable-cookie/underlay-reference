/**
 * Authentication manager for coordinating user state around Underlay's
 * shared browser session coordinator (`@inflatable-cookie/underlay/client/session`).
 *
 * The coordinator owns access tokens, expiry, single-flight refresh, cross-tab
 * Web Locks turn-taking, session-replacement detection, and transient vs revoked
 * refresh classification. This module keeps the app's user state, CSRF cleanup,
 * `logged_in` cookie startup hint, and auth command callbacks.
 */

import {
	createSessionCoordinator,
	type RefreshTokenTransport,
	type SessionCoordinator,
	type SessionLogoutEvent,
	type SessionRefreshOperation,
	type SessionRefreshOutcome,
	type SessionReplacedEvent,
} from "@inflatable-cookie/underlay/client/session";
import { clearCsrfToken } from "./csrf-manager.js";
import type {
	LoginRequest,
	LoginResponse,
	LoginStartRequest,
	LoginStartResponse,
	LoginUser,
	RegisterRequest,
} from "../types/common-types.js";
import * as authCommands from "../commands/auth-commands.js";

/** Configuration for the auth manager. */
export interface AuthManagerConfig {
	/** Where the refresh token is carried. Browser flows use `"cookie"`. */
	transport?: RefreshTokenTransport;
	/** Web Locks name, unique per app on one origin. */
	lockName?: string;
	/** Maximum milliseconds to wait for the Web Lock before refreshing without it. */
	lockWaitTimeoutMs?: number;
	/** Callback when a known session ends through explicit logout or a revoked refresh. */
	onLogout?: (event: SessionLogoutEvent) => void;
	/** Callback when another tab replaces the active session during refresh. */
	onSessionReplaced?: (event: SessionReplacedEvent<LoginResponse>) => void;
	/** Buffer time (seconds) before token expiry to trigger refresh. Default: 60. */
	refreshBufferSeconds?: number;
	/** Fallback access-token lifetime (seconds) when a response omits expiry. Default: 900. */
	defaultExpiresInSeconds?: number;
	/** Skip browser session restoration without the shared-domain logged_in cookie. */
	useSessionCookieHint?: boolean;
	/** Default fetch implementation for coordinator-initiated refreshes. */
	fetchFn?: typeof fetch;
	/** Clock injection for tests. */
	now?: () => number;
}

/** Auth manager state. */
export interface AuthState {
	/** Whether auth has been initialized. */
	initialized: boolean;
	/** Whether an interactive auth operation (init, login, logout) is running. */
	loading: boolean;
	/** Current user, or null if not authenticated. */
	user: LoginUser | null;
	/** Error message if last auth operation failed. */
	error: string | null;
	/** True when the last temporary refresh failure was HTTP 429. */
	refreshRateLimited: boolean;
	/** True when a non-429 temporary failure (network error or 5xx) blocked session restoration. */
	refreshFailed: boolean;
}

/** Auth manager interface. */
export interface AuthManager {
	/** Underlying Underlay session coordinator to bind in the browser or pass per SSR request. */
	readonly session: SessionCoordinator<LoginResponse>;

	/** Get current auth state. */
	getState(): AuthState;

	/** Subscribe to auth state changes (including background refresh rate-limit / logout / replacement). */
	subscribe(listener: (state: AuthState) => void): () => void;

	/** Get the current access token (or null). */
	getToken(): string | null;

	/** Check if user is authenticated (has a non-expired access token). */
	isAuthenticated(): boolean;

	/**
	 * Initialize auth state from cookies.
	 * Call this on app startup to restore session.
	 * Returns the user if session was restored, null otherwise.
	 */
	initialize(fetchFn: typeof fetch): Promise<LoginUser | null>;

	/**
	 * Login with email and password.
	 * Returns the user on success.
	 * @throws {Error} On login failure
	 */
	login(payload: LoginRequest, fetchFn: typeof fetch): Promise<LoginUser>;

	/**
	 * Register a new user.
	 * Returns the user on success.
	 * @throws {Error} On registration failure
	 */
	register(payload: RegisterRequest, fetchFn: typeof fetch): Promise<LoginUser>;

	/**
	 * Start two-factor login flow.
	 * Returns whether 2FA is required and the login state ID if so.
	 * Set enforceEmailFallback: true for admin apps that require 2FA even without TOTP configured.
	 */
	loginStart(payload: LoginStartRequest, fetchFn: typeof fetch): Promise<LoginStartResponse>;

	/**
	 * Complete two-factor login with TOTP code.
	 * Returns the user on success.
	 */
	loginFinish(
		payload: { loginStateId: string; code: string },
		fetchFn: typeof fetch,
	): Promise<LoginUser>;

	/**
	 * Logout the current user.
	 * Clears tokens and calls the onLogout callback unless a replacement login wins.
	 */
	logout(fetchFn: typeof fetch): Promise<void>;

	/**
	 * Refresh the access token through the shared session coordinator.
	 * Returns the user on success/replacement, or null if temporary/revoked.
	 */
	refresh(fetchFn: typeof fetch): Promise<LoginUser | null>;

	/**
	 * Set session from an external login response (e.g., passkey login).
	 */
	setSession(response: LoginResponse): LoginUser;

	/**
	 * Get an expiry-aware token provider backed by the session coordinator.
	 */
	getTokenProvider(): () => Promise<string | null>;
}

/**
 * Create an auth manager instance backed by Underlay's session coordinator.
 */
export function createAuthManager(config: AuthManagerConfig = {}): AuthManager {
	const defaultFetchFn: typeof fetch =
		config.fetchFn ?? ((input, init) => globalThis.fetch(input, init));

	let state: AuthState = {
		initialized: false,
		loading: false,
		user: null,
		error: null,
		refreshRateLimited: false,
		refreshFailed: false,
	};

	const listeners = new Set<(next: AuthState) => void>();

	function notify(): void {
		const snapshot = { ...state };
		for (const listener of listeners) {
			listener(snapshot);
		}
	}

	function setState(patch: Partial<AuthState>): void {
		state = { ...state, ...patch };
		notify();
	}

	const refreshWith =
		(fetchFn: typeof fetch): SessionRefreshOperation<LoginResponse> =>
		async (context) => {
			const tokenModeOptions =
				context.transport === "body" ? { tokenMode: "body" as const } : undefined;
			return await authCommands.refresh(
				{ refreshToken: context.refreshToken ?? "" },
				fetchFn,
				tokenModeOptions,
			);
		};

	const session = createSessionCoordinator<LoginResponse>({
		transport: config.transport ?? "cookie",
		lockName: config.lockName ?? "acme-auth-refresh",
		lockWaitTimeoutMs: config.lockWaitTimeoutMs,
		refreshBufferSeconds: config.refreshBufferSeconds ?? 60,
		defaultExpiresInSeconds: config.defaultExpiresInSeconds ?? 900,
		now: config.now,
		extractTokens: (response) => ({
			accessToken: response.accessToken,
			refreshToken: response.refreshToken,
			sessionId: response.sessionId,
		}),
		refresh: refreshWith(defaultFetchFn),
		onLogout: (event) => {
			clearCsrfToken();
			setState({
				initialized: true,
				loading: false,
				user: null,
				error: null,
				refreshRateLimited: false,
				refreshFailed: false,
			});
			config.onLogout?.(event);
		},
		onSessionReplaced: (event) => {
			clearCsrfToken();
			setState({
				initialized: true,
				loading: false,
				user: event.result.user,
				error: null,
				refreshRateLimited: false,
				refreshFailed: false,
			});
			config.onSessionReplaced?.(event);
		},
	});

	// Keep the rate-limit flag in sync when HttpClient triggers a refresh directly
	// without flipping `loading` (which would unmount active views/dialogs).
	session.subscribe((next) => {
		if (state.refreshRateLimited !== next.rateLimited) {
			setState({ refreshRateLimited: next.rateLimited });
		}
	});

	function applyUserSession(user: LoginUser): LoginUser {
		setState({
			initialized: true,
			loading: false,
			user,
			error: null,
			refreshRateLimited: false,
			refreshFailed: false,
		});
		return user;
	}

	function applyRefreshOutcome(outcome: SessionRefreshOutcome<LoginResponse>): LoginUser | null {
		switch (outcome.status) {
			case "success":
			case "replaced":
				return applyUserSession(outcome.result.user);
			case "temporary": {
				const pendingRestore = state.user === null;
				setState({
					// Keep restoration retryable when no user has been loaded yet so
					// Retry session (via initialize) sends another refresh and layouts
					// do not redirect an active session to /login.
					initialized: !pendingRestore,
					loading: false,
					refreshRateLimited: outcome.rateLimited,
					refreshFailed: pendingRestore && !outcome.rateLimited,
				});
				return null;
			}
			case "revoked":
				setState({
					initialized: true,
					loading: false,
					user: null,
					error: null,
					refreshRateLimited: false,
					refreshFailed: false,
				});
				return null;
			case "stale":
				setState({ loading: false });
				return session.getAccessToken() !== null ? state.user : null;
		}
	}

	function hasSessionCookieHint(): boolean {
		return (
			typeof document !== "undefined" &&
			document.cookie.split(";").some((cookie) => cookie.trim() === "logged_in=1")
		);
	}

	return {
		session,

		getState(): AuthState {
			return { ...state };
		},

		subscribe(listener: (next: AuthState) => void): () => void {
			listeners.add(listener);
			listener({ ...state });
			return () => {
				listeners.delete(listener);
			};
		},

		getToken(): string | null {
			return session.getAccessToken();
		},

		isAuthenticated(): boolean {
			return session.isAuthenticated();
		},

		async initialize(fetchFn: typeof fetch): Promise<LoginUser | null> {
			if (state.initialized) {
				return state.user;
			}

			if (
				config.useSessionCookieHint &&
				typeof document !== "undefined" &&
				!session.getRefreshToken() &&
				!hasSessionCookieHint()
			) {
				setState({
					initialized: true,
					loading: false,
					refreshRateLimited: false,
					refreshFailed: false,
				});
				return null;
			}

			setState({ loading: true });
			const outcome = await session.initialize(refreshWith(fetchFn));
			return applyRefreshOutcome(outcome);
		},

		async login(payload: LoginRequest, fetchFn: typeof fetch): Promise<LoginUser> {
			setState({ loading: true, error: null });

			try {
				const response = await session.login(() => authCommands.login(payload, fetchFn));
				return applyUserSession(response.user);
			} catch (error) {
				const message = error instanceof Error ? error.message : "Login failed";
				setState({ loading: false, error: message });
				throw error;
			}
		},

		async register(payload: RegisterRequest, fetchFn: typeof fetch): Promise<LoginUser> {
			setState({ loading: true, error: null });

			try {
				const response = await session.login(() => authCommands.register(payload, fetchFn));
				return applyUserSession(response.user);
			} catch (error) {
				const message = error instanceof Error ? error.message : "Registration failed";
				setState({ loading: false, error: message });
				throw error;
			}
		},

		async loginStart(payload: LoginStartRequest, fetchFn: typeof fetch): Promise<LoginStartResponse> {
			setState({ loading: true, error: null });

			try {
				const response = await authCommands.loginStart(payload, fetchFn);
				if (response.session) {
					session.setSession(response.session);
					applyUserSession(response.session.user);
				} else {
					setState({ loading: false });
				}
				return response;
			} catch (error) {
				const message = error instanceof Error ? error.message : "Login failed";
				setState({ loading: false, error: message });
				throw error;
			}
		},

		async loginFinish(
			payload: { loginStateId: string; code: string },
			fetchFn: typeof fetch,
		): Promise<LoginUser> {
			setState({ loading: true, error: null });

			try {
				const response = await session.login(() => authCommands.loginFinish(payload, fetchFn));
				return applyUserSession(response.user);
			} catch (error) {
				const message = error instanceof Error ? error.message : "Login failed";
				setState({ loading: false, error: message });
				throw error;
			}
		},

		async logout(fetchFn: typeof fetch): Promise<void> {
			setState({ loading: true });

			await session.logout(async (context) => {
				await authCommands.logout(
					{ refreshToken: context.refreshToken ?? "" },
					fetchFn,
					context.accessToken ?? undefined,
				);
			});
		},

		async refresh(fetchFn: typeof fetch): Promise<LoginUser | null> {
			const outcome = await session.refresh(refreshWith(fetchFn));
			return applyRefreshOutcome(outcome);
		},

		getTokenProvider(): () => Promise<string | null> {
			return session.getTokenProvider();
		},

		setSession(response: LoginResponse): LoginUser {
			session.setSession(response);
			return applyUserSession(response.user);
		},
	};
}

/**
 * Default global auth manager instance for browser SPAs.
 * Configure it once at app startup with `configureAuthManager()`.
 */
let defaultAuthManager: AuthManager | null = null;

/**
 * Configure the default auth manager.
 * Call this once at app startup.
 */
export function configureAuthManager(config: AuthManagerConfig = {}): AuthManager {
	defaultAuthManager = createAuthManager(config);
	return defaultAuthManager;
}

/**
 * Get the default auth manager.
 * Throws if not configured.
 */
export function getAuthManager(): AuthManager {
	if (!defaultAuthManager) {
		throw new Error("Auth manager not configured. Call configureAuthManager() at app startup.");
	}
	return defaultAuthManager;
}
