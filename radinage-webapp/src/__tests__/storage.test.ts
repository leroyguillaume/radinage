import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { readStorage, removeStorage, writeStorage } from "@/lib/storage";

function denyStorage() {
	const denied = () => {
		throw new DOMException("denied", "SecurityError");
	};
	vi.spyOn(Storage.prototype, "getItem").mockImplementation(denied);
	vi.spyOn(Storage.prototype, "setItem").mockImplementation(denied);
	vi.spyOn(Storage.prototype, "removeItem").mockImplementation(denied);
}

beforeEach(() => {
	localStorage.clear();
});

afterEach(() => {
	vi.restoreAllMocks();
});

describe("storage", () => {
	it("reads back a written value", () => {
		writeStorage("key", "value");

		const value = readStorage("key");

		expect(value).toBe("value");
	});

	it("reads null for a key never written", () => {
		const value = readStorage("missing");

		expect(value).toBeNull();
	});

	it("forgets a removed value", () => {
		writeStorage("key", "value");

		removeStorage("key");

		expect(readStorage("key")).toBeNull();
	});

	it("reads null when the browser denies storage", () => {
		localStorage.setItem("key", "value");
		denyStorage();

		const value = readStorage("key");

		expect(value).toBeNull();
	});

	it("ignores a write the browser denies", () => {
		denyStorage();

		const write = () => writeStorage("key", "value");

		expect(write).not.toThrow();
	});

	it("ignores a removal the browser denies", () => {
		denyStorage();

		const remove = () => removeStorage("key");

		expect(remove).not.toThrow();
	});
});
