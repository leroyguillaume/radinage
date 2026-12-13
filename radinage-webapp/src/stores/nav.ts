import { create } from "zustand";
import { readStorage, writeStorage } from "@/lib/storage";

const COLLAPSED_KEY = "nav_collapsed";

interface NavState {
	/** Whether the side menu shows its icons only. */
	collapsed: boolean;
	toggleCollapsed: () => void;
}

export const useNavStore = create<NavState>((set, get) => ({
	collapsed: readStorage(COLLAPSED_KEY) === "true",

	toggleCollapsed: () => {
		const collapsed = !get().collapsed;
		writeStorage(COLLAPSED_KEY, String(collapsed));
		set({ collapsed });
	},
}));
