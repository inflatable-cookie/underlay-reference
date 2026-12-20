/**
 * Client-side auth store for Acme Admin SPA.
 *
 * Wraps the api-client AuthManager (backed by Underlay's SessionCoordinator)
 * and provides reactive auth state for Svelte components.
 */

import { writable, derived, get } from 'svelte/store';
import { goto } from '$app/navigation';
import { browser } from '$app/env';
import type { SessionCoordinator } from '@inflatable-cookie/underlay/client/session';
import {
  createAuthManager,
  type LoginUser,
  type LoginResponse
} from '@api-client';

export interface AuthState {
  /** Whether auth has been initialized (checked cookies). */
  initialized: boolean;
  /** Whether we're currently loading (initializing, logging in, etc). */
  loading: boolean;
  /** The authenticated user, or null if not logged in. */
  user: LoginUser | null;
  /** Error message from last auth operation, or null. */
  error: string | null;
  refreshRateLimited: boolean;
  refreshFailed: boolean;
}

export interface AuthStore {
  readonly session: SessionCoordinator<LoginResponse>;
  subscribe: (run: (state: AuthState) => void) => () => void;

  /** Initialize auth state by checking for existing session. */
  initialize: () => Promise<void>;
  retrySession: () => Promise<void>;

  /** Log in with email and password. Returns user on success, throws on failure. */
  login: (email: string, password: string) => Promise<LoginUser>;

  /**
   * Start two-factor login. Returns whether 2FA is required.
   * If 2FA is required, call loginFinish with the code.
   * If isEmailVerification is true, the code was sent via email (not TOTP/passkey).
   */
  loginStart: (email: string, password: string) => Promise<{
    requiresTwoFactor: boolean;
    isEmailVerification?: boolean;
    loginStateId?: string;
    user?: LoginUser;
  }>;

  /** Complete two-factor login with TOTP code. */
  loginFinish: (loginStateId: string, code: string) => Promise<LoginUser>;

  /** Log out the current user. */
  logout: () => Promise<void>;

  /** Get a token provider for making authenticated API calls. */
  getTokenProvider: () => () => Promise<string | null>;

  /** Get the current access token (synchronous). */
  getToken: () => string | null;

  /** Set session from an external login response (e.g., passkey login). */
  setSession: (response: LoginResponse) => LoginUser;
}

function createAuthStore(): AuthStore {
  const state = writable<AuthState>({
    initialized: false,
    loading: false,
    user: null,
    error: null,
    refreshRateLimited: false,
    refreshFailed: false
  });

  const manager = createAuthManager({
    transport: 'cookie',
    lockName: 'acme-admin-auth-refresh',
    useSessionCookieHint: true,
    onLogout: () => {
      if (browser) {
        goto('/login');
      }
    },
    onSessionReplaced: () => {
      if (browser) {
        window.location.reload();
      }
    }
  });

  manager.subscribe((next) => {
    state.set(next);
  });

  return {
    session: manager.session,
    subscribe: state.subscribe,

    async initialize() {
      const current = get(state);
      if (current.initialized || current.loading) return;

      await manager.initialize(fetch);
    },

    async retrySession() {
      if (!get(state).user) {
        await manager.initialize(fetch);
      } else {
        await manager.refresh(fetch);
      }
    },

    async login(email: string, password: string): Promise<LoginUser> {
      return await manager.login({ email, password }, fetch);
    },

    async loginStart(email: string, password: string) {
      // Admin login enforces email fallback for users without 2FA
      const result = await manager.loginStart({ email, password, enforceEmailFallback: true }, fetch);

      if (result.session) {
        return { requiresTwoFactor: false, user: result.session.user };
      }

      return {
        requiresTwoFactor: true,
        isEmailVerification: result.isEmailVerification ?? false,
        loginStateId: result.loginStateId ?? undefined
      };
    },

    async loginFinish(loginStateId: string, code: string): Promise<LoginUser> {
      return await manager.loginFinish({ loginStateId, code }, fetch);
    },

    async logout(): Promise<void> {
      await manager.logout(fetch);
    },

    getTokenProvider() {
      return manager.getTokenProvider();
    },

    getToken() {
      return manager.getToken();
    },

    setSession(response: LoginResponse): LoginUser {
      return manager.setSession(response);
    }
  };
}

// Singleton auth store - preserved across HMR in development
function getOrCreateAuthStore(): AuthStore {
  if (import.meta.hot) {
    if (!import.meta.hot.data.authStore) {
      import.meta.hot.data.authStore = createAuthStore();
    }
    return import.meta.hot.data.authStore;
  }
  return createAuthStore();
}

export const auth = getOrCreateAuthStore();

// Derived stores for convenience
export const isAuthenticated = derived(auth, $auth => $auth.user !== null);
export const currentUser = derived(auth, $auth => $auth.user);
export const authLoading = derived(auth, $auth => $auth.loading || !$auth.initialized);
