import { MantineProvider } from "@mantine/core";
import { DatesProvider } from "@mantine/dates";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import {
	createMemoryHistory,
	createRootRoute,
	createRoute,
	createRouter,
	Outlet,
	RouterProvider,
} from "@tanstack/react-router";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import dayjs from "dayjs";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { i18n } from "@/i18n";
import type { AccountResponse, BudgetResponse, Installment } from "@/lib/types";
import { theme } from "@/theme";

vi.mock("@/lib/api", () => ({
	ApiError: class ApiError extends Error {
		status: number;
		constructor(status: number, message: string) {
			super(message);
			this.status = status;
		}
	},
	apiFetch: vi.fn(),
}));

const { apiFetch } = await import("@/lib/api");
const apiFetchMock = vi.mocked(apiFetch);

/** Text as Testing Library normalises it, narrow no-break spaces included. */
const normalised = (text: string) => text.replace(/\s/g, " ");

/** Tomorrow, moved by `offset` months. */
const month = (offset: number) =>
	dayjs().add(1, "day").add(offset, "month").format("YYYY-MM-DD");

/** 6000 at 0 % over 6 months, two installments paid, the third due tomorrow. */
const schedule: Installment[] = [0, 1, 2, 3, 4, 5].map((i) => ({
	number: i + 1,
	date: month(i - 2),
	principal: "1000.00",
	interest: "0.00",
	remaining: `${5000 - i * 1000}.00`,
}));

function loanAccount(repayment: "amortizing" | "inFine"): AccountResponse {
	return {
		id: "auto",
		name: "Prêt auto",
		kind: "loan",
		imported: false,
		receivesOperations: false,
		balance: null,
		currentBalance: "-4000.00",
		transferredInto: false,
		loan: {
			principal: "6000.00",
			annualRate: "0",
			durationMonths: 6,
			firstPaymentDate: month(-2),
			repayment,
			monthlyInsurance: "12.00",
			monthlyPayment: "1000.00",
			lastPaymentDate: month(3),
			totalInterest: "0.00",
			paymentsMade: 2,
			interestPaid: "0.00",
		},
		createdAt: "2026-01-01T10:00:00Z",
	};
}

function installmentBudget(amount: string): BudgetResponse {
	return {
		id: "b1",
		label: "Mensualité auto",
		budgetType: "expense",
		kind: {
			type: "recurring",
			recurrence: "monthly",
			closedPeriods: [],
			currentPeriod: { start: { year: 2026, month: 1 }, end: null, amount },
		},
		rules: [],
		categoryId: null,
		accountId: "auto",
		createdAt: "2026-01-01T10:00:00Z",
	};
}

function mockApi(account: AccountResponse, budgets: BudgetResponse[] = []) {
	apiFetchMock.mockImplementation((path: string, init?: RequestInit) => {
		if (init?.method) return Promise.resolve(installmentBudget("-1012.00"));
		if (path === "/accounts") return Promise.resolve([account]);
		if (path.startsWith("/budgets")) return Promise.resolve(budgets);
		if (path === "/categories") return Promise.resolve([]);
		if (path === "/accounts/auto/balances") return Promise.resolve([]);
		if (path.startsWith("/accounts/auto/balance-history")) {
			return Promise.resolve([]);
		}
		if (path === "/accounts/auto/installments") {
			return Promise.resolve(schedule);
		}
		return Promise.reject(new Error(`Unexpected path: ${path}`));
	});
}

async function renderPage() {
	const { Route } = await import("@/routes/accounts_.$accountId");
	const rootRoute = createRootRoute({ component: Outlet });
	const pageRoute = createRoute({
		getParentRoute: () => rootRoute,
		path: "/accounts/$accountId",
		component: Route.options.component,
	});
	const router = createRouter({
		routeTree: rootRoute.addChildren([pageRoute]),
		history: createMemoryHistory({ initialEntries: ["/accounts/auto"] }),
	});
	const queryClient = new QueryClient({
		defaultOptions: { queries: { retry: false } },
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

async function scheduleCard() {
	const heading = await screen.findByRole("heading", {
		name: "Prochaines échéances (€)",
	});
	const card = heading.closest(".mantine-Paper-root");
	if (!(card instanceof HTMLElement)) throw new Error("no schedule card");
	return card;
}

beforeEach(async () => {
	await i18n.changeLanguage("fr");
	apiFetchMock.mockReset();
});

describe("loan page", () => {
	it("shows the capital repaid and the key figures of the loan", async () => {
		mockApi(loanAccount("amortizing"));

		await renderPage();

		expect(
			await screen.findByText(
				normalised("2 000,00 € remboursés sur 6 000,00 €"),
			),
		).toBeInTheDocument();
		expect(screen.getByText("encore 4 échéances")).toBeInTheDocument();
		expect(
			screen.getByText(normalised("+ 12,00 € d'assurance")),
		).toBeInTheDocument();
		expect(screen.getByText("sur 6 mois")).toBeInTheDocument();
	});

	it("lists the next three installments, not the past ones", async () => {
		mockApi(loanAccount("amortizing"));

		await renderPage();

		const rows = within(await scheduleCard()).getAllByRole("row");
		expect(rows).toHaveLength(4);
		expect(rows[1]).toHaveTextContent(normalised("3 000,00"));
	});

	it("unfolds the whole schedule", async () => {
		mockApi(loanAccount("amortizing"));
		await renderPage();
		const user = userEvent.setup();

		await user.click(
			within(await scheduleCard()).getByRole("button", {
				name: "Tout le tableau (6 échéances)",
			}),
		);

		const heading = screen.getByRole("heading", {
			name: "Tableau d'amortissement (€)",
		});
		const card = heading.closest(".mantine-Paper-root");
		if (!(card instanceof HTMLElement)) throw new Error("no schedule card");
		expect(within(card).getAllByRole("row")).toHaveLength(7);
	});

	it("tells when the capital of a loan in fine falls due", async () => {
		mockApi(loanAccount("inFine"));

		await renderPage();

		expect(
			await screen.findByText(
				normalised(
					`Le ${dayjs(month(3)).format("DD/MM/YYYY")}, 1 000,00 € à rembourser`,
				),
			),
		).toBeInTheDocument();
	});

	it("records the capital still owed instead of transfers", async () => {
		mockApi(loanAccount("amortizing"));

		await renderPage();

		expect(
			await screen.findByRole("button", {
				name: "Relever le capital restant dû",
			}),
		).toBeInTheDocument();
		expect(screen.queryByText(/Virements/)).not.toBeInTheDocument();
	});

	it("offers to create the budget following the installment", async () => {
		mockApi(loanAccount("amortizing"));
		await renderPage();
		const user = userEvent.setup();

		await user.click(
			await screen.findByRole("button", { name: "Créer le budget" }),
		);
		await user.click(
			within(await screen.findByRole("dialog")).getByRole("button", {
				name: "Enregistrer",
			}),
		);

		await waitFor(() => {
			const write = apiFetchMock.mock.calls.find(([, init]) => init?.method);
			expect(JSON.parse(String(write?.[1]?.body))).toMatchObject({
				label: "Prêt auto",
				budgetType: "expense",
				accountId: "auto",
				kind: {
					type: "recurring",
					recurrence: "monthly",
					currentPeriod: { amount: "-1012.00" },
				},
			});
		});
	});

	it("shows the budget following the installment", async () => {
		mockApi(loanAccount("amortizing"), [installmentBudget("-1012.00")]);

		await renderPage();

		expect(
			await screen.findByRole("link", { name: "Mensualité auto" }),
		).toBeInTheDocument();
		expect(screen.queryByText(/L'échéance est de/)).not.toBeInTheDocument();
	});

	it("warns when the budget expects another amount than the installment", async () => {
		mockApi(loanAccount("amortizing"), [installmentBudget("-1000.00")]);

		await renderPage();

		expect(
			await screen.findByText(
				normalised(
					"L'échéance est de 1 012,00 € par mois, assurance comprise.",
				),
			),
		).toBeInTheDocument();
	});
});
