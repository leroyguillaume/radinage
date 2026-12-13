import { create } from "zustand";
import { readStorage, writeStorage } from "@/lib/storage";

const STORAGE_KEY = "operations_open_sections";

interface OperationSectionsState {
	/** The monthly tracking sections shown unfolded; all others are folded. */
	open: string[];
	toggle: (section: string) => void;
}

function readOpen(): string[] {
	try {
		const stored = readStorage(STORAGE_KEY);
		const parsed: unknown = stored ? JSON.parse(stored) : null;
		return Array.isArray(parsed)
			? parsed.filter((s): s is string => typeof s === "string")
			: [];
	} catch {
		return [];
	}
}

export const useOperationSectionsStore = create<OperationSectionsState>(
	(set, get) => ({
		open: readOpen(),

		toggle: (section) => {
			const current = get().open;
			const open = current.includes(section)
				? current.filter((s) => s !== section)
				: [...current, section];
			writeStorage(STORAGE_KEY, JSON.stringify(open));
			set({ open });
		},
	}),
);
