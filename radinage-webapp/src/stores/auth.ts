import { create } from "zustand";
import { ApiError, apiFetch } from "@/lib/api";
import { readStorage, removeStorage, writeStorage } from "@/lib/storage";
import { useLastSearchStore } from "@/stores/last-search";

export interface Session {
	token: string;
	role: string;
}

interface AuthState {
	token: string | null;
	role: string | null;
	isAuthenticated: boolean;
	login: (username: string, password: string) => Promise<void>;
	/** Keep a session the API opened, such as on account activation. */
	startSession: (session: Session) => void;
	/** Revoke the session on the API, then forget it here. */
	signOut: () => Promise<void>;
	/** Forget the session here only, for a token the API already rejects. */
	logout: () => void;
}

const TOKEN_KEY = "auth_token";
const ROLE_KEY = "auth_role";

export const useAuthStore = create<AuthState>((set, get) => ({
	token: readStorage(TOKEN_KEY),
	role: readStorage(ROLE_KEY),
	isAuthenticated: readStorage(TOKEN_KEY) !== null,

	login: async (username: string, password: string) => {
		const session = await apiFetch<Session>("/auth/login", {
			method: "POST",
			body: JSON.stringify({ username, password }),
		});
		get().startSession(session);
	},

	startSession: ({ token, role }) => {
		writeStorage(TOKEN_KEY, token);
		writeStorage(ROLE_KEY, role);
		set({ token, role, isAuthenticated: true });
	},

	signOut: async () => {
		try {
			await apiFetch<void>("/auth/session", { method: "DELETE" });
		} catch {
			// An unrevoked token stays valid on the API until it expires: still sign out here.
		}
		get().logout();
	},

	logout: () => {
		removeStorage(TOKEN_KEY);
		removeStorage(ROLE_KEY);
		useLastSearchStore.getState().clear();
		set({ token: null, role: null, isAuthenticated: false });
	},
}));

export { ApiError };
