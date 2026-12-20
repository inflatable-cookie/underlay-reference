import { get } from "svelte/store";
import { beforeEach, describe, expect, it, vi } from "vitest";

type LoginUser = {
	userId: string;
	email: string;
	displayName: string;
	roles: string[];
};

type LoginResponse = {
	sessionId: string;
	accessToken: string;
	user: LoginUser;
};

type AuthState = {
	initialized: boolean;
	loading: boolean;
	user: LoginUser | null;
	error: string | null;
	refreshRateLimited: boolean;
	refreshFailed: boolean;
};

const gotoMock = vi.fn(async () => undefined);

function createManager(options: { onLogout?: () => void; onSessionReplaced?: () => void } = {}) {
	const user: LoginUser = {
		userId: "user_1",
		email: "user@example.com",
		displayName: "Example User",
		roles: ["user"]
	};

	let state: AuthState = {
		initialized: false,
		loading: false,
		user: null,
		error: null,
		refreshRateLimited: false,
		refreshFailed: false
	};
	const listeners = new Set<(next: AuthState) => void>();
	const emit = (patch: Partial<AuthState>) => {
		state = { ...state, ...patch };
		for (const listener of listeners) {
			listener({ ...state });
		}
	};

	return {
		session: {} as Record<string, unknown>,
		subscribe: vi.fn((listener: (next: AuthState) => void) => {
			listeners.add(listener);
			listener({ ...state });
			return () => listeners.delete(listener);
		}),
		initialize: vi.fn(async () => {
			emit({ initialized: true, loading: false, refreshRateLimited: false, refreshFailed: false });
			return null;
		}),
		login: vi.fn(async () => {
			emit({ initialized: true, loading: false, user, error: null, refreshRateLimited: false, refreshFailed: false });
			return user;
		}),
		register: vi.fn(async () => {
			emit({ initialized: true, loading: false, user, error: null, refreshRateLimited: false, refreshFailed: false });
			return user;
		}),
		logout: vi.fn(async () => {
			emit({ initialized: true, loading: false, user: null, error: null, refreshRateLimited: false, refreshFailed: false });
			options.onLogout?.();
		}),
		getToken: vi.fn(() => "access_123"),
		setSession: vi.fn((response: LoginResponse) => {
			emit({ initialized: true, loading: false, user: response.user, error: null, refreshRateLimited: false, refreshFailed: false });
			return response.user;
		}),
		refresh: vi.fn(async () => user)
	};
}

async function loadStore() {
	let capturedOptions: { onLogout?: () => void; onSessionReplaced?: () => void } = {};
	let manager = createManager();

	vi.doMock("$app/navigation", () => ({
		goto: gotoMock
	}));
	vi.doMock("$app/env", () => ({
		browser: true
	}));
	vi.doMock("@api-client/utils/auth-manager.js", () => ({
		createAuthManager: vi.fn((options: { onLogout?: () => void; onSessionReplaced?: () => void }) => {
			capturedOptions = options;
			manager = createManager(options);
			return manager;
		})
	}));

	const module = await import("../../../src/lib/stores/auth");

	return {
		auth: module.auth,
		currentUser: module.currentUser,
		authLoading: module.authLoading,
		manager,
		capturedOptions
	};
}

describe("auth store", () => {
	beforeEach(() => {
		vi.resetModules();
		vi.clearAllMocks();
	});

	it("sets the user after successful login", async () => {
		const { auth, currentUser, authLoading, manager } = await loadStore();

		await auth.login("user@example.com", "hunter2");

		expect(manager.login).toHaveBeenCalledWith(
			{ email: "user@example.com", password: "hunter2" },
			expect.any(Function)
		);
		expect(get(currentUser)?.email).toBe("user@example.com");
		expect(get(authLoading)).toBe(false);
	});

	it("clears the user and redirects on logout", async () => {
		const { auth, currentUser, manager } = await loadStore();

		auth.setSession({
			sessionId: "session_1",
			accessToken: "access_123",
			user: {
				userId: "user_1",
				email: "user@example.com",
				displayName: "Example User",
				roles: ["user"]
			}
		});

		await auth.logout();

		expect(manager.logout).toHaveBeenCalledWith(expect.any(Function));
		expect(get(currentUser)).toBeNull();
		expect(gotoMock).toHaveBeenCalledWith("/login");
	});

	it("retries session restoration through initialize when no user is loaded", async () => {
		const { auth, manager } = await loadStore();

		await auth.retrySession();

		expect(manager.initialize).toHaveBeenCalledWith(expect.any(Function));
		expect(manager.refresh).not.toHaveBeenCalled();
	});
});
