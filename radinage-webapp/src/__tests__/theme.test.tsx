import {
	Alert,
	Autocomplete,
	Button,
	Chip,
	ColorInput,
	Drawer,
	FileInput,
	MantineProvider,
	Modal,
	MultiSelect,
	NumberInput,
	Paper,
	PasswordInput,
	SegmentedControl,
	Select,
	TextInput,
} from "@mantine/core";
import { DateInput, DatePickerInput, MonthPickerInput } from "@mantine/dates";
import { render, screen } from "@testing-library/react";
import type { ComponentType } from "react";
import { describe, expect, it } from "vitest";
import { theme } from "@/theme";

const TOUCH_TARGET_REM = "calc(2.75rem * var(--mantine-scale))";

function renderWithTheme(ui: React.ReactNode) {
	return render(<MantineProvider theme={theme}>{ui}</MantineProvider>);
}

describe("theme", () => {
	it("pads and borders a plain Paper", () => {
		renderWithTheme(<Paper data-testid="paper" />);
		const paper = screen.getByTestId("paper");
		expect(paper).toHaveAttribute("data-with-border", "true");
		expect(paper.style.padding).toContain("--mantine-spacing-lg");
	});

	it.each([
		[
			"Modal",
			<Modal key="modal" opened onClose={() => {}} title="Title">
				Body
			</Modal>,
		],
		[
			"Drawer",
			<Drawer key="drawer" opened onClose={() => {}} title="Title">
				Body
			</Drawer>,
		],
	])("keeps the %s header flush with the top of its content", (_, ui) => {
		renderWithTheme(ui);
		const dialog = screen.getByRole("dialog");
		expect(dialog).not.toHaveAttribute("data-with-border");
		expect(dialog.style.padding).not.toContain("--mantine-spacing-lg");
	});

	it.each<[string, ComponentType<{ label: string }>]>([
		["TextInput", TextInput],
		["PasswordInput", PasswordInput],
		["NumberInput", NumberInput],
		["Select", Select],
		["MultiSelect", MultiSelect],
		["Autocomplete", Autocomplete],
		["FileInput", FileInput],
		["ColorInput", ColorInput],
		["DateInput", DateInput],
		["DatePickerInput", DatePickerInput],
		["MonthPickerInput", MonthPickerInput],
	])("gives %s 16px text so iOS does not zoom on focus", (_, Input) => {
		const { container } = renderWithTheme(<Input label="Field" />);
		const wrapper = container.querySelector<HTMLElement>(
			".mantine-Input-wrapper",
		);
		expect(wrapper?.style.getPropertyValue("--input-fz")).toBe(
			"var(--mantine-font-size-md)",
		);
	});

	it.each(["xs", "md", "compact-sm"])(
		"keeps a %s Button at least 44px tall",
		(size) => {
			renderWithTheme(<Button size={size}>Save</Button>);

			const button = screen.getByRole("button", { name: "Save" });

			expect(button.style.getPropertyValue("--button-height")).toBe(
				`max(${TOUCH_TARGET_REM}, var(--button-height-${size}))`,
			);
		},
	);

	it("makes a Chip 44px tall", () => {
		const { container } = renderWithTheme(<Chip>Account</Chip>);

		const root = container.querySelector<HTMLElement>(".mantine-Chip-root");

		expect(root?.style.getPropertyValue("--chip-size")).toBe(TOUCH_TARGET_REM);
	});

	it.each([
		[
			"Modal",
			<Modal key="modal" opened onClose={() => {}} title="Title">
				Body
			</Modal>,
		],
		[
			"Drawer",
			<Drawer key="drawer" opened onClose={() => {}} title="Title">
				Body
			</Drawer>,
		],
	])("makes the %s close button 44px wide", (name, ui) => {
		renderWithTheme(ui);

		const close = document.querySelector<HTMLElement>(`.mantine-${name}-close`);

		expect(close?.style.getPropertyValue("--cb-size")).toBe(TOUCH_TARGET_REM);
	});

	it("grows the Alert close button to 44px", () => {
		renderWithTheme(
			<Alert withCloseButton closeButtonLabel="Close" onClose={() => {}}>
				Done
			</Alert>,
		);

		const close = screen.getByRole("button", { name: "Close" });

		expect(close.style.width).toBe(TOUCH_TARGET_REM);
		expect(close.style.height).toBe(TOUCH_TARGET_REM);
	});

	it("makes each SegmentedControl option at least 44px tall", () => {
		renderWithTheme(<SegmentedControl data={["Month", "Year"]} />);

		const option = screen.getByText("Month").closest("label");

		expect(option?.style.minHeight).toBe(TOUCH_TARGET_REM);
	});
});
