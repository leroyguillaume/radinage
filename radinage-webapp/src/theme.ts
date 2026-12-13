import {
	Button,
	Chip,
	type CSSVariablesResolver,
	createTheme,
	getSize,
	type MantineColorsTuple,
	rem,
} from "@mantine/core";

// Shade 7 is the logo outline green, used for actions and strong text.
const forest: MantineColorsTuple = [
	"#ecf6ef",
	"#d6ebdc",
	"#acd6b9",
	"#7fc096",
	"#5aa978",
	"#3f9463",
	"#327f56",
	"#296e4f",
	"#1f5a3f",
	"#15432f",
];

// For the three money tones below, shade 5 is the logo colour (bars, dots)
// and shade 8 the text colour that keeps 4.5:1 contrast on white.
const leaf: MantineColorsTuple = [
	"#eef8ef",
	"#e3f2e1",
	"#c7e6c6",
	"#a6d8a9",
	"#85ca8c",
	"#65bc6f",
	"#4fa85b",
	"#3b9049",
	"#2b7a47",
	"#1f5a35",
];

const tangerine: MantineColorsTuple = [
	"#fff4ea",
	"#fdebd8",
	"#fbd2ad",
	"#f9b77d",
	"#f7a656",
	"#f69a37",
	"#e07a1f",
	"#c2641a",
	"#b4541a",
	"#9a4512",
];

const gold: MantineColorsTuple = [
	"#fffbea",
	"#fff4cf",
	"#ffe89e",
	"#ffdb69",
	"#fdcf47",
	"#fdc635",
	"#e2ac1c",
	"#b88a10",
	"#8a6400",
	"#6b4e00",
];

export const palette = {
	background: "#f4f8f2",
	surface: "#ffffff",
	surfaceMuted: "#f7faf6",
	border: "#e1eadf",
	divider: "#edf2eb",
	text: "#17352a",
	dimmed: "#5a7064",
	track: "#edf2eb",
} as const;

/** Caps a font size so a formatted amount (about 7 em) fits its `@container`. */
export function fitToCard(px: number): string {
	return `min(${px}px, 14cqi)`;
}

/** Smallest height and width of anything a finger has to hit. */
const TOUCH_TARGET = 44;

export const headingFont =
	"'Bricolage Grotesque Variable', 'Plus Jakarta Sans Variable', sans-serif";

export const theme = createTheme({
	primaryColor: "forest",
	primaryShade: 7,
	colors: { forest, leaf, tangerine, gold },
	fontFamily: "'Plus Jakarta Sans Variable', system-ui, sans-serif",
	headings: { fontFamily: headingFont, fontWeight: "800" },
	defaultRadius: "md",
	radius: { xs: "6px", sm: "10px", md: "14px", lg: "18px", xl: "24px" },
	cursorType: "pointer",
	components: {
		Paper: { defaultProps: { radius: "xl", withBorder: true, p: "lg" } },
		Card: { defaultProps: { radius: "xl", withBorder: true } },
		Button: Button.extend({
			defaultProps: { size: "md" },
			vars: (_theme, { size }) => ({
				root: {
					"--button-height": `max(${rem(TOUCH_TARGET)}, ${getSize(size, "button-height")})`,
				},
			}),
		}),
		Chip: Chip.extend({
			vars: () => ({ root: { "--chip-size": rem(TOUCH_TARGET) } }),
		}),
		SegmentedControl: {
			styles: {
				label: {
					minHeight: rem(TOUCH_TARGET),
					display: "grid",
					alignContent: "center",
				},
			},
		},
		ModalCloseButton: { defaultProps: { size: TOUCH_TARGET } },
		DrawerCloseButton: { defaultProps: { size: TOUCH_TARGET } },
		// Alert hard-codes a 16px close button: grow its hit area and pull the
		// margins back in so the title row keeps its height.
		Alert: {
			styles: {
				closeButton: {
					width: rem(TOUCH_TARGET),
					height: rem(TOUCH_TARGET),
					margin: rem((16 - TOUCH_TARGET) / 2),
				},
			},
		},
		// Inputs stay at md (16px text): iOS Safari zooms into any input
		// focused with smaller text, and does not zoom back out.
		TextInput: { defaultProps: { size: "md" } },
		PasswordInput: { defaultProps: { size: "md" } },
		NumberInput: { defaultProps: { size: "md" } },
		Select: { defaultProps: { size: "md" } },
		Autocomplete: { defaultProps: { size: "md" } },
		FileInput: { defaultProps: { size: "md" } },
		MonthPickerInput: { defaultProps: { size: "md" } },
		MultiSelect: { defaultProps: { size: "md" } },
		ColorInput: { defaultProps: { size: "md" } },
		DateInput: { defaultProps: { size: "md" } },
		DatePickerInput: { defaultProps: { size: "md" } },
		Modal: { defaultProps: { radius: "xl", centered: true } },
		// Modal and Drawer render their content as a Paper: without this, the
		// Paper defaults above pad the scroll area above the sticky header.
		ModalContent: { defaultProps: { p: 0, withBorder: false } },
		DrawerContent: { defaultProps: { p: 0, withBorder: false } },
		Badge: { defaultProps: { radius: "xl", variant: "light" } },
		Progress: { defaultProps: { radius: "xl" } },
	},
});

export const cssVariablesResolver: CSSVariablesResolver = () => ({
	variables: {},
	light: {
		"--mantine-color-body": palette.background,
		"--mantine-color-text": palette.text,
		"--mantine-color-dimmed": palette.dimmed,
		"--mantine-color-default-border": palette.border,
	},
	dark: {},
});
