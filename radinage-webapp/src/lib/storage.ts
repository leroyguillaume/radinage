// localStorage is missing outside a browser and throws when the browser denies
// it (blocked cookies, private mode, full quota): every access degrades to a no-op.

export function readStorage(key: string): string | null {
	try {
		return globalThis.localStorage?.getItem(key) ?? null;
	} catch {
		return null;
	}
}

export function writeStorage(key: string, value: string): void {
	try {
		globalThis.localStorage?.setItem(key, value);
	} catch {
		// Storage unavailable: the value lives in memory only.
	}
}

export function removeStorage(key: string): void {
	try {
		globalThis.localStorage?.removeItem(key);
	} catch {
		// Storage unavailable: nothing was persisted.
	}
}
