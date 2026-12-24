export type BudgetType = "expense" | "income" | "savings";

export interface PaginatedResponse<T> {
	data: T[];
	total: number;
	page: number;
	pageSize: number;
	maxPage: number;
}

export interface OperationResponse {
	id: string;
	/** Account the operation was recorded or imported on. */
	accountId: string;
	amount: string;
	date: string;
	effectiveDate: string | null;
	label: string;
	budgetLink: BudgetLink;
	/** Ignored operations are left out of every total, summary and forecast. */
	ignored: boolean;
	/** Ignore rule that ignored the operation; null when ignored by hand or not ignored. */
	ignoreRuleId: string | null;
	/** Category the user put the operation in; always null when split. */
	categoryId: string | null;
	/** Own category, else the linked budget's; always null when split. */
	effectiveCategoryId: string | null;
	/** Transfer with another of the user's accounts; null when the operation is not one. */
	transfer: TransferResponse | null;
	/** Parts of a split operation, in order; empty when the operation is whole. */
	splits: OperationSplitResponse[];
}

/** An operation's transfer with another of the user's accounts. */
export interface TransferResponse {
	/** Where the money went for a debit, where it came from for a credit. */
	accountId: string;
	/** Transfer rule that made the operation a transfer; null when set by hand or by pairing. */
	ruleId: string | null;
	/** The operation on the other side, between two accounts receiving operations. */
	operationId: string | null;
}

export interface SetTransferRequest {
	accountId: string;
	/** Operation of the other account on the other side; looked for when omitted. */
	counterpartId?: string;
}

/** Aggregates over every operation matching a search, not only the returned page. */
export interface OperationSearchTotals {
	/** Sum of the positive amounts. */
	income: string;
	/** Sum of the negative amounts; zero or negative. */
	expense: string;
	/** Earliest accounting date (YYYY-MM-DD), null when nothing matches. */
	firstDate: string | null;
	lastDate: string | null;
}

export interface OperationSearchResponse
	extends PaginatedResponse<OperationResponse> {
	totals: OperationSearchTotals;
}

export interface OperationSplitResponse {
	id: string;
	/** Signed decimal, same sign as the parent operation's amount. */
	amount: string;
	/** Date the part counts on (YYYY-MM-DD); null to follow its operation. */
	effectiveDate: string | null;
	budgetId: string | null;
	categoryId: string | null;
	/** Own category, else the part's budget's. */
	effectiveCategoryId: string | null;
}

export type OperationSplitRequest = Omit<
	OperationSplitResponse,
	"id" | "effectiveCategoryId"
>;

export type BudgetLink =
	| { type: "unlinked" }
	| { type: "manual"; budgetId: string }
	| { type: "auto"; budgetId: string };

export interface MonthlyOperationsResponse {
	operations: OperationResponse[];
}

export interface BudgetedTotals {
	expense: string;
	income: string;
	savings: string;
}

/** Transfers not linked to a budget, signed like operations. */
export interface TransferTotals {
	/** Money put on savings accounts; zero or negative. */
	toSavings: string;
	/** Money taken back from savings accounts; zero or positive. */
	fromSavings: string;
	/** Net of the transfers with checking accounts. */
	internal: string;
}

/** Operations not linked to a budget, summed by sign. */
export interface UnbudgetedTotals {
	income: string;
	/** Zero or negative. */
	expense: string;
}

export interface MonthlySummary {
	year: number;
	month: number;
	unbudgeted: UnbudgetedTotals;
	budgeted: BudgetedTotals;
	transfers: TransferTotals;
}

export interface SummaryResponse {
	months: MonthlySummary[];
}

export interface CategoryTotal {
	/** Null for the amounts without a category. */
	categoryId: string | null;
	income: string;
	/** Zero or negative. */
	expense: string;
}

export interface CategorySummaryResponse {
	/** Most spent first. */
	categories: CategoryTotal[];
}

/** Signed like operations. */
export interface BudgetSummaryMonth {
	year: number;
	month: number;
	/** Null when the budget expects nothing that month. */
	expected: string | null;
	actual: string;
}

export interface BudgetSummaryEntry {
	budgetId: string;
	months: BudgetSummaryMonth[];
}

export interface BudgetSummaryResponse {
	budgets: BudgetSummaryEntry[];
}

export type ForecastMonthStatus = "past" | "current" | "future";

export interface ForecastFlows {
	income: string;
	expenses: string;
	/** Savings budgets plus money put on savings accounts; zero or negative. */
	savings: string;
	/** Money taken back from savings accounts; zero or positive. */
	withdrawals: string;
	/** Net of the transfers with checking accounts. */
	transfers: string;
	balance: string;
}

export interface ForecastMonth extends ForecastFlows {
	year: number;
	month: number;
	status: ForecastMonthStatus;
	/** Part of `balance` the budgets still expect this month; "0" outside the current month. */
	committed: string;
	/** Unbudgeted spending expected at `unbudgetedRate`, included in `expenses`; "0" for past months. */
	unbudgetedForecast: string;
	cumulative: string;
}

export interface ForecastResponse {
	months: ForecastMonth[];
	totals: ForecastFlows;
	/** Account balance at the start of the horizon, from the recorded balance; null when none is recorded. */
	startingBalance: string | null;
	endBalance: string;
	/** Average daily unbudgeted spending of the 3 complete months before the current one; never positive. */
	unbudgetedRate: string;
	/** Days from today to the end of the horizon, both included; 0 once it is over. */
	daysLeft: number;
	/** Per-day room for unbudgeted spending without ending in the red; may be negative, null once the horizon is over. */
	dailyBudget: string | null;
	/** First month whose cumulative is below zero. */
	firstNegativeMonth: YearMonth | null;
}

/** One budget's part in a forecast month; `projected` = `actual` + `remaining`. */
export interface ForecastBudgetLine {
	budgetId: string;
	label: string;
	budgetType: BudgetType;
	/** What the budget expects this month; null when it expects nothing. */
	expected: string | null;
	/** Net of the amounts linked this month; "0" for a future month. */
	actual: string;
	/** Still counted on top of `actual`: "0" for a past month, the whole expected amount for a future one. */
	remaining: string;
	projected: string;
}

export interface ForecastUnbudgetedLine {
	actual: string;
	/** The month's `unbudgetedForecast`. */
	forecast: string;
	projected: string;
}

export interface ForecastMonthBreakdown {
	year: number;
	month: number;
	status: ForecastMonthStatus;
	/** Sorted by type (income, expense, savings), then by decreasing magnitude of `projected`. */
	budgets: ForecastBudgetLine[];
	unbudgeted: ForecastUnbudgetedLine;
	/** The month's figures in `GET /forecast`. */
	totals: ForecastFlows;
}

export interface YearMonth {
	year: number;
	month: number;
}

export interface ClosedPeriod {
	start: YearMonth;
	end: YearMonth;
	amount: string;
}

export interface CurrentPeriod {
	start: YearMonth;
	end: YearMonth | null;
	amount: string;
}

export type Recurrence = "weekly" | "monthly" | "quarterly" | "yearly";

export type BudgetKind =
	| {
			type: "recurring";
			recurrence: Recurrence;
			closedPeriods: ClosedPeriod[];
			currentPeriod: CurrentPeriod;
	  }
	| {
			type: "occasional";
			month: number;
			year: number;
			amount: string;
	  };

export interface Rule {
	labelPattern: LabelPattern;
	matchAmount: boolean;
}

export type LabelPattern =
	| { type: "startsWith"; value: string }
	| { type: "endsWith"; value: string }
	| { type: "contains"; value: string };

export interface BudgetResponse {
	id: string;
	label: string;
	budgetType: BudgetType;
	kind: BudgetKind;
	rules: Rule[];
	/** Default category of the operations linked to the budget. */
	categoryId: string | null;
	/** Savings account a savings budget's money goes to; always null on other budgets. */
	accountId: string | null;
	createdAt: string;
}

export interface ApplyBudgetResponse {
	updated: number;
	skipped: number;
}

/** Ignores the operations whose label, and amount when given, it matches. */
export interface IgnoreRuleResponse {
	id: string;
	labelPattern: LabelPattern;
	/** Positive amount matched whatever the operation's sign; null matches any. */
	amount: string | null;
	createdAt: string;
}

export type IgnoreRuleRequest = Pick<
	IgnoreRuleResponse,
	"labelPattern" | "amount"
>;

export interface TransferRuleResponse {
	id: string;
	/** Imported checking account whose operations `labelPattern` recognizes. */
	accountId: string;
	/** The other account of the transfers. */
	counterpartAccountId: string;
	labelPattern: LabelPattern;
	/** How the other side is labelled on the other account; null when it does not receive operations. */
	counterpartLabelPattern: LabelPattern | null;
	createdAt: string;
}

export type TransferRuleRequest = Pick<
	TransferRuleResponse,
	| "accountId"
	| "counterpartAccountId"
	| "labelPattern"
	| "counterpartLabelPattern"
>;

export interface ApplyTransferRuleResponse {
	/** Matching operations the rule made transfers. */
	transferred: number;
	/** Matching operations left as they are: already transfers, or split. */
	skipped: number;
}

export interface ApplyIgnoreRuleResponse {
	/** Matching operations the rule now ignores. */
	ignored: number;
	/** Matching operations that were already ignored and are left as they are. */
	alreadyIgnored: number;
}

export interface CreateUserResponse {
	id: string;
	username: string;
	role: string;
	invitationLink?: string;
}

export interface ResetPasswordResponse {
	resetLink: string;
}

export type AccountKind = "checking" | "savings" | "loan";

/** How a loan's capital is repaid: a part with each installment, or all of it with the last. */
export type Repayment = "amortizing" | "inFine";

/** What a loan was signed for: a fixed rate and monthly installments. */
export interface LoanRequest {
	principal: string;
	/** Yearly nominal rate, in percent. */
	annualRate: string;
	durationMonths: number;
	/** YYYY-MM-DD; the next installments fall on the same day of each month. */
	firstPaymentDate: string;
	repayment: Repayment;
	/** Paid with each installment, on top of it. */
	monthlyInsurance: string | null;
}

/** A loan's terms and where its schedule stands today. */
export interface LoanResponse extends LoanRequest {
	/** First installment, capital and interest, insurance excluded. */
	monthlyPayment: string;
	/** YYYY-MM-DD. */
	lastPaymentDate: string;
	totalInterest: string;
	/** Installments dated today or earlier. */
	paymentsMade: number;
	interestPaid: string;
}

/** One monthly installment of a loan. */
export interface Installment {
	/** 1 for the first one. */
	number: number;
	/** YYYY-MM-DD. */
	date: string;
	/** Capital it repays. */
	principal: string;
	interest: string;
	/** Capital still owed once it is paid. */
	remaining: string;
}

/** Balance read on `date`; operations accounted that day are included in `amount`. */
export interface BalanceEntry {
	id: string;
	amount: string;
	/** YYYY-MM-DD, today or earlier. */
	date: string;
}

export type AccountBalance = Omit<BalanceEntry, "id">;

/** A balance in an account's history. */
export interface BalanceReading extends BalanceEntry {
	/**
	 * What the previous balance plus what the account moved after it estimated for `date`;
	 * null on the first balance.
	 */
	estimated: string | null;
}

/** The balance of an account at the end of a day. */
export interface BalancePoint {
	/** YYYY-MM-DD. */
	date: string;
	balance: string;
	/** Whether a balance was read that day, `balance` being that reading. */
	read: boolean;
	/** On a balance read after an earlier one, what was estimated for its day. */
	estimated: string | null;
}

/** A bank account; only an imported checking account holds operations. */
export interface AccountResponse {
	id: string;
	name: string;
	kind: AccountKind;
	/** Whether its statements are imported; a checking account only. */
	imported: boolean;
	/** Whether operations can be imported on it: an imported checking account. */
	receivesOperations: boolean;
	/** Most recent balance read, null when none. */
	balance: BalanceEntry | null;
	/**
	 * Balance today: `balance`, plus the operations dated after it on an account receiving
	 * them, the capital repaid after it on a loan (from the capital borrowed without a
	 * balance), or what landed on it after it otherwise: the transfers with it and what its
	 * savings budgets saved.
	 */
	currentBalance: string | null;
	/** Whether operations of other accounts are transfers with this one. */
	transferredInto: boolean;
	/** A loan's terms and where its schedule stands; null on any other account. */
	loan: LoanResponse | null;
	createdAt: string;
}

export type AccountRequest = Pick<
	AccountResponse,
	"name" | "kind" | "imported"
> & {
	/** Required on a loan, null on any other account. */
	loan: LoanRequest | null;
};

export interface ExportDataResponse {
	version: number;
	exportedAt: string;
	accounts?: unknown[];
	budgets: unknown[];
	operations: unknown[];
}

export interface ImportDataResponse {
	importedCategories: number;
	skippedCategories: number;
	importedBudgets: number;
	skippedBudgets: number;
	importedIgnoreRules: number;
	skippedIgnoreRules: number;
	importedOperations: number;
	skippedOperations: number;
	importedImportProfiles: number;
	skippedImportProfiles: number;
	importedAccounts: number;
	skippedAccounts: number;
	/** Balances of the accounts created, and the single balance of an older export. */
	importedBalances: number;
}

/** Field separator of a CSV file; spreadsheets ignore it. */
export type CsvDelimiter = "comma" | "semicolon" | "tab" | "pipe";

/** A named bank statement layout; columns are 0-based indexes. */
export interface ImportProfileResponse {
	id: string;
	name: string;
	/** Account the profile imports operations on. */
	accountId: string;
	labelCol: number;
	/** Column read when the label column is blank, null for none. */
	labelFallbackCol: number | null;
	amountCol: number;
	dateCol: number;
	dateFormat: string;
	skipLines: number;
	csvDelimiter: CsvDelimiter;
	lastUsedAt: string | null;
	createdAt: string;
}

export type ImportProfileRequest = Omit<
	ImportProfileResponse,
	"id" | "lastUsedAt" | "createdAt"
>;

export interface ImportPreviewResponse {
	/** Leading rows of the file, header included; rows may differ in length. */
	rows: string[][];
}

export interface ImportResult {
	imported: number;
	skipped: number;
	/** Operations whose blank label was filled from the profile's fallback column. */
	relabeled: number;
	errors: { row: number; reason: string }[];
}

/** A category's colour, as `#rrggbb`. */
export type CategoryColor = string;

/** Icons a category can be shown with, drawn from `categoryIcons`. */
export const CATEGORY_ICONS = [
	"cart",
	"bakery",
	"home",
	"rental",
	"mortgage",
	"apartment",
	"realEstate",
	"furniture",
	"cleaning",
	"laundry",
	"moving",
	"car",
	"motorbike",
	"bike",
	"bus",
	"train",
	"fuel",
	"parking",
	"tolls",
	"plane",
	"restaurant",
	"fastFood",
	"coffee",
	"drinks",
	"health",
	"pharmacy",
	"doctor",
	"dentist",
	"optician",
	"clothes",
	"onlineShopping",
	"gift",
	"phone",
	"internet",
	"computer",
	"tv",
	"electricity",
	"water",
	"heating",
	"education",
	"books",
	"baby",
	"pets",
	"movies",
	"tickets",
	"music",
	"photo",
	"hobbies",
	"games",
	"gambling",
	"sport",
	"fitness",
	"holidays",
	"accommodation",
	"camping",
	"repairs",
	"bills",
	"post",
	"taxes",
	"bank",
	"fees",
	"loan",
	"transfer",
	"refund",
	"savings",
	"investments",
	"crypto",
	"cash",
	"wallet",
	"card",
	"salary",
	"bonus",
	"business",
	"pension",
	"benefits",
	"insurance",
	"beauty",
	"tobacco",
	"garden",
	"charity",
	"subscriptions",
	"family",
	"other",
] as const;

export type CategoryIcon = (typeof CATEGORY_ICONS)[number];

export interface CategoryResponse {
	id: string;
	name: string;
	color: CategoryColor;
	/** Null shows the colour alone. */
	icon: CategoryIcon | null;
	/** Statistics count the net total, a refund offsetting the spending it refunds. */
	netTotals: boolean;
	/** Give the category to the new operations they match that have none of their own. */
	rules: CategoryRule[];
	createdAt: string;
}

export interface CategoryRule {
	labelPattern: LabelPattern;
}

/** Operations a category's rules were applied to. */
export type ApplyCategoryResponse = ApplyBudgetResponse;

/** How many of the operations a single request named changed. */
export interface OperationsUpdatedResponse {
	updated: number;
}

export type CategoryRequest = Omit<CategoryResponse, "id" | "createdAt">;

/** What a category looks like, independently of its name. */
export type CategoryLook = Pick<CategoryResponse, "color" | "icon">;

/** What a request made with an access token may do. */
export type TokenAccess = "read" | "readWrite";

/** A token to reach the API without the webapp; the token itself is only shown once. */
export interface AccessTokenResponse {
	id: string;
	name: string;
	/** First characters of the token, to recognize it. */
	prefix: string;
	access: TokenAccess;
	/** Null for a token that never expires. */
	expiresAt: string | null;
	lastUsedAt: string | null;
	createdAt: string;
}

export type AccessTokenRequest = Pick<
	AccessTokenResponse,
	"name" | "access" | "expiresAt"
>;

export interface CreatedAccessTokenResponse {
	accessToken: AccessTokenResponse;
	/** Returned by the creation only, never again. */
	token: string;
}

/** Optional features the deployment turns on. */
export interface FeaturesResponse {
	/** Null when the MCP feature is off. */
	mcp: { url: string } | null;
}
