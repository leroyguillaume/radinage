import { MantineProvider } from "@mantine/core";
import { DatesProvider } from "@mantine/dates";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import {
	createMemoryHistory,
	createRootRoute,
	createRoute,
	createRouter,
	RouterProvider,
} from "@tanstack/react-router";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import dayjs from "dayjs";
import type { ReactElement } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { PHONE_WIDTH, setViewportWidth } from "@/__tests__/viewport";
import { i18n } from "@/i18n";
import type { AccessTokenResponse, FeaturesResponse } from "@/lib/types";
import { useAuthStore } from "@/stores/auth";
import { theme } from "@/theme";

vi.mock("@/lib/api", () => ({
	ApiError: class ApiError extends Error {
		status: number;
		constructor(status: number, message: string) {
			super(message);
			this.name = "ApiError";
			this.status = status;
		}
	},
	apiFetch: vi.fn(),
}));

const { apiFetch, ApiError } = await import("@/lib/api");
const apiFetchMock = vi.mocked(apiFetch);
const { AccessTokensSection } = await import(
	"@/components/AccessTokensSection"
);
const { SettingsPage } = await import("@/routes/settings");
const { McpRoute, clientSnippets } = await import("@/routes/mcp");

const MCP_URL = "https://mcp.example.com/mcp";

function token(fields: Partial<AccessTokenResponse>): AccessTokenResponse {
	return {
		id: "t1",
		name: "Claude Code",
		prefix: "rdn_8f3a2c71",
		access: "read",
		expiresAt: null,
		lastUsedAt: null,
		createdAt: "2026-12-01T10:00:00Z",
		...fields,
	};
}

interface Api {
	tokens?: AccessTokenResponse[];
	features?: FeaturesResponse;
	onCall?: (path: string, init?: RequestInit) => Promise<unknown> | undefined;
}

function serve({ tokens = [], features = { mcp: null }, onCall }: Api) {
	apiFetchMock.mockImplementation((path: string, init?: RequestInit) => {
		const answer = onCall?.(path, init);
		if (answer !== undefined) return answer;
		if (path === "/access-tokens") return Promise.resolve(tokens);
		if (path === "/features") return Promise.resolve(features);
		return Promise.resolve([]);
	});
}

/** Render `component` at `/start`, with a summary page at `/` and the settings and MCP pages. */
function renderAt(component: () => ReactElement | null) {
	const rootRoute = createRootRoute();
	rootRoute.addChildren([
		createRoute({
			getParentRoute: () => rootRoute,
			path: "/start",
			component,
		}),
		...["/", "/mcp", "/settings"].map((path) =>
			createRoute({
				getParentRoute: () => rootRoute,
				path,
				component: () => <p>page {path}</p>,
			}),
		),
	]);
	const router = createRouter({
		routeTree: rootRoute,
		history: createMemoryHistory({ initialEntries: ["/start"] }),
	});
	const queryClient = new QueryClient({
		defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
	});
	render(
		<QueryClientProvider client={queryClient}>
			<MantineProvider theme={theme} env="test">
				<DatesProvider settings={{ locale: "fr" }}>
					<RouterProvider router={router} />
				</DatesProvider>
			</MantineProvider>
		</QueryClientProvider>,
	);
}

beforeEach(async () => {
	await i18n.changeLanguage("fr");
	apiFetchMock.mockReset();
	useAuthStore.setState({ isAuthenticated: true, role: "user" });
});

afterEach(() => {
	useAuthStore.setState({ isAuthenticated: false, role: null });
});

describe("AccessTokensSection", () => {
	it("lists each token by its prefix, access, use and expiry", async () => {
		serve({
			tokens: [
				token({ access: "readWrite", expiresAt: "2026-01-01T00:00:00Z" }),
			],
		});
		renderAt(AccessTokensSection);

		const row = (await screen.findByText("Claude Code")).closest("li");
		if (row === null) throw new Error("no row");
		expect(within(row).getByText("rdn_8f3a2c71…")).toBeInTheDocument();
		expect(within(row).getByText("Lecture et écriture")).toBeInTheDocument();
		expect(within(row).getByText("Jamais utilisé")).toBeInTheDocument();
		expect(within(row).getByText("Expiré")).toBeInTheDocument();
	});

	it("says when there is none", async () => {
		serve({});
		renderAt(AccessTokensSection);
		expect(await screen.findByText("Aucun token")).toBeInTheDocument();
	});

	it("creates a read-only token expiring in 90 days and shows it once", async () => {
		let sent: unknown = null;
		serve({
			onCall: (_, init) => {
				if (init?.method !== "POST") return undefined;
				sent = JSON.parse(String(init.body));
				return Promise.resolve({
					accessToken: token({}),
					token: "rdn_8f3a2c71_secret",
				});
			},
		});
		renderAt(AccessTokensSection);
		const user = userEvent.setup();

		await user.click(
			await screen.findByRole("button", { name: "Nouveau token" }),
		);
		await user.type(screen.getByLabelText(/Nom/), "  Claude Code  ");
		await user.click(screen.getByRole("button", { name: "Créer" }));

		expect(await screen.findByTestId("created-token")).toHaveTextContent(
			"rdn_8f3a2c71_secret",
		);
		expect(sent).toEqual({
			name: "Claude Code",
			access: "read",
			expiresAt: dayjs().add(90, "day").endOf("day").toISOString(),
		});
		expect(
			screen.queryByRole("link", { name: /Configurer un client/ }),
		).toBeNull();
	});

	it("creates a read-write token that never expires", async () => {
		let sent: unknown = null;
		serve({
			onCall: (_, init) => {
				if (init?.method !== "POST") return undefined;
				sent = JSON.parse(String(init.body));
				return Promise.resolve({ accessToken: token({}), token: "rdn_x" });
			},
		});
		renderAt(AccessTokensSection);
		const user = userEvent.setup();

		await user.click(
			await screen.findByRole("button", { name: "Nouveau token" }),
		);
		await user.type(screen.getByLabelText(/Nom/), "Script");
		await user.click(screen.getByLabelText("Sans expiration"));
		await user.click(screen.getByText("Lecture et écriture"));
		await user.click(screen.getByRole("button", { name: "Créer" }));

		await screen.findByTestId("created-token");
		expect(sent).toEqual({
			name: "Script",
			access: "readWrite",
			expiresAt: null,
		});
	});

	it("leads to the MCP page from a new token when MCP is on", async () => {
		serve({
			features: { mcp: { url: MCP_URL } },
			onCall: (_, init) =>
				init?.method === "POST"
					? Promise.resolve({ accessToken: token({}), token: "rdn_x" })
					: undefined,
		});
		renderAt(AccessTokensSection);
		const user = userEvent.setup();

		expect(
			await screen.findByRole("link", { name: "Utiliser avec MCP" }),
		).toHaveAttribute("href", "/mcp");
		await user.click(screen.getByRole("button", { name: "Nouveau token" }));
		await user.type(screen.getByLabelText(/Nom/), "Claude");
		await user.click(screen.getByRole("button", { name: "Créer" }));

		expect(
			await screen.findByRole("link", { name: /Configurer un client/ }),
		).toHaveAttribute("href", "/mcp");
	});

	it("says when the token limit is reached", async () => {
		serve({
			onCall: (_, init) =>
				init?.method === "POST"
					? Promise.reject(new ApiError(409, "Conflict"))
					: undefined,
		});
		renderAt(AccessTokensSection);
		const user = userEvent.setup();

		await user.click(
			await screen.findByRole("button", { name: "Nouveau token" }),
		);
		await user.type(screen.getByLabelText(/Nom/), "One too many");
		await user.click(screen.getByRole("button", { name: "Créer" }));

		expect(
			await screen.findByText(/Nombre maximum de tokens atteint/),
		).toBeInTheDocument();
	});

	it("revokes a token after confirmation", async () => {
		const deleted: string[] = [];
		serve({
			tokens: [token({})],
			onCall: (path, init) => {
				if (init?.method !== "DELETE") return undefined;
				deleted.push(path);
				return Promise.resolve(undefined);
			},
		});
		renderAt(AccessTokensSection);
		const user = userEvent.setup();

		await user.click(
			await screen.findByRole("button", { name: "Révoquer Claude Code" }),
		);
		expect(deleted).toEqual([]);
		await user.click(screen.getByRole("button", { name: "Révoquer" }));

		await waitFor(() => expect(deleted).toEqual(["/access-tokens/t1"]));
	});

	it("is not part of the settings on a phone", async () => {
		setViewportWidth(PHONE_WIDTH);
		serve({});
		renderAt(SettingsPage);

		await screen.findByText("Modifier le mot de passe");
		expect(screen.queryByText("Tokens d'accès")).toBeNull();
	});
});

describe("McpRoute", () => {
	it("shows the server, the active tokens and the client setup", async () => {
		serve({
			features: { mcp: { url: MCP_URL } },
			tokens: [
				token({}),
				token({ id: "t2", expiresAt: "2026-01-01T00:00:00Z" }),
			],
		});
		renderAt(McpRoute);

		expect(await screen.findByText("1 token actif.")).toBeInTheDocument();
		expect(screen.getAllByText(MCP_URL).length).toBeGreaterThan(0);
		expect(
			screen.getByText(/claude mcp add --transport http radinage/),
		).toHaveTextContent('--header "Authorization: Bearer <ton-token>"');
		expect(
			screen.getByRole("link", { name: "Gérer les tokens" }),
		).toHaveAttribute("href", "/settings");
	});

	it("sends back to the summary when MCP is off", async () => {
		serve({});
		renderAt(McpRoute);
		expect(await screen.findByText("page /")).toBeInTheDocument();
	});

	it("sends back to the summary on a phone", async () => {
		setViewportWidth(PHONE_WIDTH);
		serve({ features: { mcp: { url: MCP_URL } } });
		renderAt(McpRoute);
		expect(await screen.findByText("page /")).toBeInTheDocument();
	});
});

describe("clientSnippets", () => {
	it("passes the token to Claude Desktop through mcp-remote's environment", () => {
		const config = JSON.parse(clientSnippets(MCP_URL, "rdn_x").claudeDesktop);
		expect(config.mcpServers.radinage).toEqual({
			command: "npx",
			// biome-ignore lint/suspicious/noTemplateCurlyInString: the literal mcp-remote expands from env.
			args: ["mcp-remote", MCP_URL, "--header", "Authorization:${AUTH}"],
			env: { AUTH: "Bearer rdn_x" },
		});
	});
});
