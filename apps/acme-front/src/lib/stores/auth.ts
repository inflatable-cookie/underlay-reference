/**
 * Client-side auth store for Acme Front SPA.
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
} from '@api-client/utils/auth-manager.js';
import type {
  LoginUser,
  LoginResponse
} from '@api-client/types/common-types.js';

export interface AuthState {
  initialized: boolean;
  loading: boolean;
  user: LoginUser | null;
  error: string | null;
  refreshRateLimited: boolean;
  refreshFailed: boolean;
}

export interface AuthStore {
  readonly session: SessionCoordinator<LoginResponse>;
  subscribe: (run: (state: AuthState) => void) => () => void;
  initialize: () => Promise<void>;
  retrySession: () => Promise<void>;
  login: (email: string, password: string) => Promise<LoginUser>;
  register: (email: string, password: string, displayName: string) => Promise<LoginUser>;
  logout: () => Promise<void>;
  getToken: () => string | null;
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
    lockName: 'acme-front-auth-refresh',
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

    async register(email: string, password: string, displayName: string): Promise<LoginUser> {
      return await manager.register({ email, password, displayName }, fetch);
    },

    async logout(): Promise<void> {
      await manager.logout(fetch);
    },

    getToken() {
      return manager.getToken();
    },

    setSession(response: LoginResponse): LoginUser {
      return manager.setSession(response);
    }
  };
}

// Singleton auth store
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

// Derived stores
export const isAuthenticated = derived(auth, $auth => $auth.user !== null);
export const currentUser = derived(auth, $auth => $auth.user);
export const authLoading = derived(auth, $auth => $auth.loading || !$auth.initialized);
