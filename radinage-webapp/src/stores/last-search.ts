import { useEffect } from "react";
import { create } from "zustand";
import { readStorage, removeStorage, writeStorage } from "@/lib/storage";

const STORAGE_KEY = "last_search";

type Search = Record<string, unknown>;

interface LastSearchState {
	/** Search params each page was last shown with, by route path. */
	searches: Record<string, Search>;
	remember: (path: string, search: Search) => void;
	clear: () => void;
}

function readSearches(): Record<string, Search> {
	try {
		const stored = readStorage(STORAGE_KEY);
		const parsed: unknown = stored ? JSON.parse(stored) : null;
		return typeof parsed === "object" && parsed !== null
			? (parsed as Record<string, Search>)
			: {};
	} catch {
		return {};
	}
}

export const useLastSearchStore = create<LastSearchState>((set, get) => ({
	searches: readSearches(),

	remember: (path, search) => {
		const searches = { ...get().searches, [path]: search };
		writeStorage(STORAGE_KEY, JSON.stringify(searches));
		set({ searches });
	},

	clear: () => {
		removeStorage(STORAGE_KEY);
		set({ searches: {} });
	},
}));

/** Keeps `search` as the one the menu link to `path` brings back. */
export function useRememberSearch(path: string, search: Search) {
	const remember = useLastSearchStore((s) => s.remember);
	const serialized = JSON.stringify(search);
	useEffect(() => {
		remember(path, JSON.parse(serialized));
	}, [path, serialized, remember]);
}
