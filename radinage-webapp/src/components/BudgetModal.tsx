import {
	ActionIcon,
	Alert,
	Anchor,
	Button,
	Group,
	Modal,
	Paper,
	Select,
	Stack,
	Text,
	TextInput,
	Title,
	Tooltip,
} from "@mantine/core";
import { MonthPickerInput } from "@mantine/dates";
import {
	IconAlertCircle,
	IconCurrencyEuro,
	IconPlus,
	IconTrash,
} from "@tabler/icons-react";
import { Link } from "@tanstack/react-router";
import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { CategorySelect } from "@/components/CategoryBadge";
import {
	LabelPatternFields,
	type PatternType,
} from "@/components/LabelPatternFields";
import { toDisplayAmount, toRawAmount } from "@/lib/format";
import {
	useAccounts,
	useApplyBudget,
	useBelowBreakpoint,
	useCategories,
	useCreateBudget,
	useUpdateBudget,
} from "@/lib/hooks";
import type {
	AccountKind,
	ApplyBudgetResponse,
	BudgetResponse,
	BudgetType,
	Recurrence,
	YearMonth,
} from "@/lib/types";
import { palette } from "@/theme";

function ymToDate(ym: YearMonth): Date {
	return new Date(ym.year, ym.month - 1);
}

function dateToYm(d: Date): YearMonth {
	return { year: d.getFullYear(), month: d.getMonth() + 1 };
}

let ruleIdCounter = 0;
let periodIdCounter = 0;

interface RuleForm {
	id: number;
	patternType: PatternType;
	patternValue: string;
	matchAmount: boolean;
}

function createRule(
	partial: Omit<RuleForm, "id"> = {
		patternType: "contains",
		patternValue: "",
		matchAmount: false,
	},
): RuleForm {
	return { ...partial, id: ++ruleIdCounter };
}

interface PeriodForm {
	id: number;
	start: Date;
	end: Date | null;
	amount: string;
	displayAmount: string;
}

function createPeriod(partial?: {
	start: Date;
	end: Date | null;
	amount: string;
	displayAmount: string;
}): PeriodForm {
	return {
		id: ++periodIdCounter,
		start: partial?.start ?? new Date(),
		end: partial?.end ?? null,
		amount: partial?.amount ?? "",
		displayAmount: partial?.displayAmount ?? "",
	};
}

interface BudgetForm {
	label: string;
	budgetType: BudgetType;
	kindType: "recurring" | "occasional";
	recurrence: Recurrence;
	periods: PeriodForm[];
	occasionalAmount: string;
	displayOccasionalAmount: string;
	occasionalMonth: Date;
	rules: RuleForm[];
	categoryId: string | null;
	/** Kept while the type changes, sent when it is an account of the kind the type takes. */
	accountId: string | null;
}

function defaultForm(): BudgetForm {
	return {
		label: "",
		budgetType: "expense",
		kindType: "recurring",
		recurrence: "monthly",
		periods: [createPeriod()],
		occasionalAmount: "",
		displayOccasionalAmount: "",
		occasionalMonth: new Date(),
		rules: [],
		categoryId: null,
		accountId: null,
	};
}

function formFromBudget(budget: BudgetResponse, locale: string): BudgetForm {
	const rules: RuleForm[] = budget.rules.map((r) =>
		createRule({
			patternType: r.labelPattern.type,
			patternValue: r.labelPattern.value,
			matchAmount: r.matchAmount,
		}),
	);

	if (budget.kind.type === "occasional") {
		return {
			label: budget.label,
			budgetType: budget.budgetType,
			kindType: "occasional",
			recurrence: "monthly",
			periods: [createPeriod()],
			occasionalAmount: budget.kind.amount,
			displayOccasionalAmount: toDisplayAmount(budget.kind.amount, locale),
			occasionalMonth: new Date(budget.kind.year, budget.kind.month - 1),
			rules,
			categoryId: budget.categoryId,
			accountId: budget.accountId,
		};
	}

	const closedPeriods: PeriodForm[] = budget.kind.closedPeriods.map((p) =>
		createPeriod({
			start: ymToDate(p.start),
			end: ymToDate(p.end),
			amount: p.amount,
			displayAmount: toDisplayAmount(p.amount, locale),
		}),
	);

	const cp = budget.kind.currentPeriod;
	const currentPeriod = createPeriod({
		start: ymToDate(cp.start),
		end: cp.end ? ymToDate(cp.end) : null,
		amount: cp.amount,
		displayAmount: toDisplayAmount(cp.amount, locale),
	});

	return {
		label: budget.label,
		budgetType: budget.budgetType,
		kindType: "recurring",
		recurrence: budget.kind.recurrence,
		periods: [...closedPeriods, currentPeriod],
		occasionalAmount: "",
		displayOccasionalAmount: "",
		occasionalMonth: new Date(),
		rules,
		categoryId: budget.categoryId,
		accountId: budget.accountId,
	};
}

/** The kind of account a budget of `budgetType` names, if any. */
function linkedKind(budgetType: BudgetType): AccountKind | null {
	if (budgetType === "savings") return "savings";
	return budgetType === "expense" ? "loan" : null;
}

function formToPayload(form: BudgetForm, accountId: string | null) {
	const common = {
		label: form.label,
		budgetType: form.budgetType,
		rules: form.rules.map((r) => ({
			labelPattern: { type: r.patternType, value: r.patternValue },
			matchAmount: r.matchAmount,
		})),
		categoryId: form.categoryId,
		accountId,
	};

	if (form.kindType === "occasional") {
		return {
			...common,
			kind: {
				type: "occasional" as const,
				month: form.occasionalMonth.getMonth() + 1,
				year: form.occasionalMonth.getFullYear(),
				amount: form.occasionalAmount,
			},
		};
	}

	const allPeriods = form.periods;
	const closedPeriods = allPeriods.slice(0, -1).map((p) => ({
		start: dateToYm(p.start),
		end: p.end ? dateToYm(p.end) : dateToYm(p.start),
		amount: p.amount,
	}));

	const last = allPeriods[allPeriods.length - 1];
	const currentPeriod = {
		start: dateToYm(last.start),
		end: last.end ? dateToYm(last.end) : null,
		amount: last.amount,
	};

	return {
		...common,
		kind: {
			type: "recurring" as const,
			recurrence: form.recurrence,
			closedPeriods,
			currentPeriod,
		},
	};
}

function periodsOverlap(periods: PeriodForm[]): boolean {
	if (periods.length < 2) return false;

	// Convert each period to a [startValue, endValue] range for comparison.
	// YearMonth values are encoded as year*12+month so they can be compared as integers.
	const ranges = periods.map((p) => {
		const start = p.start.getFullYear() * 12 + p.start.getMonth();
		const end =
			p.end !== null
				? p.end.getFullYear() * 12 + p.end.getMonth()
				: Number.MAX_SAFE_INTEGER;
		return { start, end };
	});

	for (let i = 0; i < ranges.length; i++) {
		for (let j = i + 1; j < ranges.length; j++) {
			const a = ranges[i];
			const b = ranges[j];
			if (a.start <= b.end && b.start <= a.end) {
				return true;
			}
		}
	}
	return false;
}

/** Prefixes an amount with "-": an expense budget's amounts are negative. */
function withMinus(amount: string): string {
	return amount === "" || amount.startsWith("-") ? amount : `-${amount}`;
}

function AmountInput({
	label,
	displayValue,
	onChange,
	locale,
	negative,
	required,
}: {
	label: string;
	displayValue: string;
	onChange: (raw: string, display: string) => void;
	locale: string;
	negative: boolean;
	required?: boolean;
}) {
	return (
		<TextInput
			label={label}
			value={displayValue}
			onChange={(e) => {
				const typed = e.currentTarget.value;
				const display = negative ? withMinus(typed) : typed;
				onChange(toRawAmount(display, locale), display);
			}}
			onBlur={() => {
				const raw = toRawAmount(displayValue, locale);
				const num = Number.parseFloat(raw);
				if (!Number.isNaN(num)) {
					onChange(num.toFixed(2), toDisplayAmount(raw, locale));
				}
			}}
			required={required}
		/>
	);
}

function MonthInput({
	label,
	value,
	onChange,
	clearable,
}: {
	label: string;
	value: Date | null;
	onChange: (d: Date | null) => void;
	clearable?: boolean;
}) {
	return (
		<MonthPickerInput
			label={label}
			value={value}
			onChange={(date) => onChange(date ? new Date(date) : null)}
			clearable={clearable}
		/>
	);
}

function SectionHeader({
	title,
	addLabel,
	onAdd,
}: {
	title: string;
	addLabel: string;
	onAdd: () => void;
}) {
	return (
		<Group justify="space-between" mt="xs">
			<Title order={4}>{title}</Title>
			<Tooltip label={addLabel}>
				<ActionIcon
					variant="light"
					size="xl"
					onClick={onAdd}
					aria-label={addLabel}
				>
					<IconPlus size={20} />
				</ActionIcon>
			</Tooltip>
		</Group>
	);
}

function RemoveButton({
	label,
	onClick,
}: {
	label: string;
	onClick: () => void;
}) {
	return (
		<ActionIcon
			variant="subtle"
			color="gray"
			size="xl"
			onClick={onClick}
			aria-label={label}
		>
			<IconTrash size={18} />
		</ActionIcon>
	);
}

export interface BudgetInitialValues {
	amount?: string;
	label?: string;
	accountId?: string;
	rules?: {
		patternType: PatternType;
		patternValue: string;
	}[];
}

export function BudgetModal({
	opened,
	onClose,
	budget,
	initialValues,
}: {
	opened: boolean;
	onClose: () => void;
	budget: BudgetResponse | null;
	initialValues?: BudgetInitialValues;
}) {
	const { t, i18n } = useTranslation();
	const locale = i18n.language;
	const createBudget = useCreateBudget();
	const updateBudget = useUpdateBudget();
	const applyBudget = useApplyBudget();
	const categories = useCategories().data ?? [];
	const accounts = useAccounts().data ?? [];
	const [form, setForm] = useState<BudgetForm>(defaultForm);
	const accountKind = linkedKind(form.budgetType);
	const linkable = accounts.filter((a) => a.kind === accountKind);
	const [error, setError] = useState<string | null>(null);
	const [applyPrompt, setApplyPrompt] = useState<{
		budgetId: string;
		result: ApplyBudgetResponse | null;
	} | null>(null);

	const isEdit = budget !== null;
	const isMobile = useBelowBreakpoint("xs");

	const initForm = useCallback(() => {
		if (budget) {
			setForm(formFromBudget(budget, locale));
		} else {
			const base = defaultForm();
			if (initialValues) {
				if (initialValues.label) base.label = initialValues.label;
				if (initialValues.accountId) base.accountId = initialValues.accountId;
				if (initialValues.amount) {
					base.periods = [
						createPeriod({
							start: new Date(),
							end: null,
							amount: initialValues.amount,
							displayAmount: toDisplayAmount(initialValues.amount, locale),
						}),
					];
				}
				if (initialValues.rules) {
					base.rules = initialValues.rules.map((r) =>
						createRule({
							patternType: r.patternType,
							patternValue: r.patternValue,
							matchAmount: false,
						}),
					);
				}
			}
			setForm(base);
		}
		setError(null);
		setApplyPrompt(null);
	}, [budget, initialValues, locale]);

	useEffect(() => {
		if (opened) initForm();
	}, [opened, initForm]);

	function update(patch: Partial<BudgetForm>) {
		setForm((prev) => ({ ...prev, ...patch }));
	}

	function changeBudgetType(budgetType: BudgetType) {
		setForm((prev) =>
			budgetType === "expense"
				? {
						...prev,
						budgetType,
						periods: prev.periods.map((p) => ({
							...p,
							amount: withMinus(p.amount),
							displayAmount: withMinus(p.displayAmount),
						})),
						occasionalAmount: withMinus(prev.occasionalAmount),
						displayOccasionalAmount: withMinus(prev.displayOccasionalAmount),
					}
				: { ...prev, budgetType },
		);
	}

	function updatePeriod(index: number, patch: Partial<PeriodForm>) {
		setForm((prev) => ({
			...prev,
			periods: prev.periods.map((p, i) =>
				i === index ? { ...p, ...patch } : p,
			),
		}));
	}

	function addPeriod() {
		setForm((prev) => ({
			...prev,
			periods: [...prev.periods, createPeriod()],
		}));
	}

	function removePeriod(index: number) {
		setForm((prev) => ({
			...prev,
			periods: prev.periods.filter((_, i) => i !== index),
		}));
	}

	function updateRule(index: number, patch: Partial<RuleForm>) {
		setForm((prev) => ({
			...prev,
			rules: prev.rules.map((r, i) => (i === index ? { ...r, ...patch } : r)),
		}));
	}

	function addRule() {
		setForm((prev) => ({
			...prev,
			rules: [...prev.rules, createRule()],
		}));
	}

	function removeRule(index: number) {
		setForm((prev) => ({
			...prev,
			rules: prev.rules.filter((_, i) => i !== index),
		}));
	}

	async function handleSubmit() {
		setError(null);
		const payload = formToPayload(
			form,
			linkable.some((a) => a.id === form.accountId) ? form.accountId : null,
		);
		try {
			if (isEdit) {
				await updateBudget.mutateAsync({ id: budget.id, body: payload });
				onClose();
			} else {
				const created = await createBudget.mutateAsync(payload);
				if (form.rules.length > 0) {
					setApplyPrompt({ budgetId: created.id, result: null });
				} else {
					onClose();
				}
			}
		} catch {
			setError(t("budgets.saveError"));
		}
	}

	async function handleApply(force: boolean) {
		if (!applyPrompt) return;
		setError(null);
		try {
			const result = await applyBudget.mutateAsync({
				id: applyPrompt.budgetId,
				force,
			});
			setApplyPrompt((prev) => (prev ? { ...prev, result } : null));
		} catch {
			setError(t("budgets.applyError"));
		}
	}

	const isLoading =
		createBudget.isPending || updateBudget.isPending || applyBudget.isPending;

	const hasAmount =
		form.kindType === "occasional"
			? form.occasionalAmount !== ""
			: form.periods.some((p) => p.amount !== "");

	const hasOverlap =
		form.kindType === "recurring" && periodsOverlap(form.periods);

	const modalTitle = applyPrompt
		? t("budgets.applyRulesTitle")
		: isEdit
			? t("budgets.editTitle")
			: t("budgets.createTitle");

	if (applyPrompt) {
		return (
			<Modal opened={opened} onClose={onClose} title={modalTitle} size="md">
				<Stack>
					{applyPrompt.result ? (
						<>
							<Alert color="leaf" icon={<IconAlertCircle size={18} />}>
								{t("budgets.applyResult", {
									updated: applyPrompt.result.updated,
									skipped: applyPrompt.result.skipped,
								})}
							</Alert>
							<Group justify="flex-end">
								<Button onClick={onClose}>{t("common.close")}</Button>
							</Group>
						</>
					) : (
						<>
							<Text>{t("budgets.applyForcePrompt")}</Text>
							{error && (
								<Alert color="tangerine" icon={<IconAlertCircle size={18} />}>
									{error}
								</Alert>
							)}
							<Group justify="flex-end" gap="sm">
								<Button variant="default" onClick={onClose}>
									{t("common.skip")}
								</Button>
								<Button
									variant="outline"
									onClick={() => handleApply(false)}
									loading={applyBudget.isPending}
								>
									{t("budgets.applySkipManual")}
								</Button>
								<Button
									onClick={() => handleApply(true)}
									loading={applyBudget.isPending}
								>
									{t("budgets.applyForceManual")}
								</Button>
							</Group>
						</>
					)}
				</Stack>
			</Modal>
		);
	}

	return (
		<Modal
			opened={opened}
			onClose={onClose}
			title={modalTitle}
			size="lg"
			fullScreen={isMobile}
		>
			<Stack gap="md">
				<TextInput
					label={t("budgets.fields.label")}
					value={form.label}
					onChange={(e) => update({ label: e.currentTarget.value })}
					required
				/>

				<Select
					label={t("budgets.fields.budgetType")}
					value={form.budgetType}
					onChange={(v) =>
						changeBudgetType((v as BudgetType | null) ?? "expense")
					}
					data={[
						{ value: "expense", label: t("budgets.types.expense") },
						{ value: "income", label: t("budgets.types.income") },
						{ value: "savings", label: t("budgets.types.savings") },
					]}
				/>

				{form.budgetType === "expense" && linkable.length > 0 && (
					<Select
						label={t("budgets.fields.loan")}
						description={t("budgets.fields.loanHint")}
						placeholder={t("budgets.fields.noLoan")}
						data={linkable.map((a) => ({ value: a.id, label: a.name }))}
						value={
							linkable.some((a) => a.id === form.accountId)
								? form.accountId
								: null
						}
						onChange={(accountId) => update({ accountId })}
						clearable
					/>
				)}

				{form.budgetType === "savings" && (
					<Select
						label={t("budgets.fields.account")}
						description={
							linkable.length > 0 ? (
								t("budgets.fields.accountHint")
							) : (
								<>
									{t("budgets.fields.accountEmpty")}{" "}
									<Anchor
										component={Link}
										to="/accounts"
										onClick={onClose}
										inherit
									>
										{t("budgets.fields.accountCreate")}
									</Anchor>
								</>
							)
						}
						placeholder={t("budgets.fields.noAccount")}
						data={linkable.map((a) => ({ value: a.id, label: a.name }))}
						value={
							linkable.some((a) => a.id === form.accountId)
								? form.accountId
								: null
						}
						onChange={(accountId) => update({ accountId })}
						disabled={linkable.length === 0}
						clearable
					/>
				)}

				<CategorySelect
					label={t("budgets.fields.category")}
					description={
						categories.length > 0 ? (
							t("budgets.fields.categoryHint")
						) : (
							<>
								{t("budgets.fields.categoryEmpty")}{" "}
								<Anchor
									component={Link}
									to="/categories"
									onClick={onClose}
									inherit
								>
									{t("budgets.fields.categoryCreate")}
								</Anchor>
							</>
						)
					}
					placeholder={t("budgets.fields.noCategory")}
					categories={categories}
					value={form.categoryId}
					onChange={(categoryId) => update({ categoryId })}
					disabled={categories.length === 0}
					clearable
					nothingFoundMessage={t("common.noResults")}
				/>

				<Select
					label={t("budgets.fields.kind")}
					value={form.kindType}
					onChange={(v) =>
						update({
							kindType: (v as "recurring" | "occasional") ?? "recurring",
						})
					}
					data={[
						{ value: "recurring", label: t("budgets.kinds.recurring") },
						{ value: "occasional", label: t("budgets.kinds.occasional") },
					]}
				/>

				{form.kindType === "recurring" && (
					<Select
						label={t("budgets.fields.recurrence")}
						value={form.recurrence}
						onChange={(v) =>
							update({
								recurrence: (v as Recurrence | null) ?? "monthly",
							})
						}
						data={[
							{ value: "weekly", label: t("budgets.recurrences.weekly") },
							{
								value: "monthly",
								label: t("budgets.recurrences.monthly"),
							},
							{
								value: "quarterly",
								label: t("budgets.recurrences.quarterly"),
							},
							{ value: "yearly", label: t("budgets.recurrences.yearly") },
						]}
					/>
				)}

				{form.kindType === "recurring" && (
					<>
						<SectionHeader
							title={t("budgets.fields.periods")}
							addLabel={t("budgets.addPeriod")}
							onAdd={addPeriod}
						/>

						{form.periods.map((period, index) => {
							const isLast = index === form.periods.length - 1;
							return (
								<Paper
									key={period.id}
									radius="lg"
									p="md"
									bg={palette.surfaceMuted}
								>
									<Stack gap="xs">
										<Group justify="space-between" align="center">
											<Text size="sm" fw={500} c="dimmed">
												{isLast
													? t("budgets.periodCurrent")
													: t("budgets.periodClosed", { n: index + 1 })}
											</Text>
											{form.periods.length > 1 && (
												<RemoveButton
													label={t("common.delete")}
													onClick={() => removePeriod(index)}
												/>
											)}
										</Group>

										<Group grow gap="xs" wrap="wrap">
											<MonthInput
												label={t("budgets.fields.periodStart")}
												value={period.start}
												onChange={(d) => {
													if (d) updatePeriod(index, { start: d });
												}}
											/>
											<MonthInput
												label={t("budgets.fields.periodEnd")}
												value={period.end}
												onChange={(d) => updatePeriod(index, { end: d })}
												clearable={isLast}
											/>
										</Group>

										<AmountInput
											label={t("budgets.fields.amount")}
											displayValue={period.displayAmount}
											onChange={(raw, display) =>
												updatePeriod(index, {
													amount: raw,
													displayAmount: display,
												})
											}
											locale={locale}
											negative={form.budgetType === "expense"}
											required
										/>
									</Stack>
								</Paper>
							);
						})}
					</>
				)}

				{form.kindType === "occasional" && (
					<>
						<AmountInput
							label={t("budgets.fields.amount")}
							displayValue={form.displayOccasionalAmount}
							onChange={(raw, display) =>
								update({
									occasionalAmount: raw,
									displayOccasionalAmount: display,
								})
							}
							locale={locale}
							negative={form.budgetType === "expense"}
							required
						/>
						<MonthPickerInput
							label={t("budgets.fields.occasionalMonth")}
							value={form.occasionalMonth}
							onChange={(date) => {
								if (date) update({ occasionalMonth: new Date(date) });
							}}
						/>
					</>
				)}

				<SectionHeader
					title={t("budgets.fields.rules")}
					addLabel={t("budgets.addRule")}
					onAdd={addRule}
				/>

				{form.rules.map((rule, index) => (
					<Group key={rule.id} align="flex-end" wrap="wrap" gap="xs">
						<LabelPatternFields
							type={rule.patternType}
							value={rule.patternValue}
							onTypeChange={(patternType) => updateRule(index, { patternType })}
							onValueChange={(patternValue) =>
								updateRule(index, { patternValue })
							}
						/>
						<Tooltip label={t("budgets.fields.matchAmountTooltip")}>
							<ActionIcon
								variant={rule.matchAmount ? "filled" : "default"}
								size="xl"
								aria-pressed={rule.matchAmount}
								onClick={() =>
									updateRule(index, {
										matchAmount: !rule.matchAmount,
									})
								}
								aria-label={t("budgets.fields.matchAmountTooltip")}
							>
								<IconCurrencyEuro size={20} />
							</ActionIcon>
						</Tooltip>
						<RemoveButton
							label={t("common.delete")}
							onClick={() => removeRule(index)}
						/>
					</Group>
				))}

				{hasOverlap && (
					<Alert color="gold" icon={<IconAlertCircle size={18} />}>
						{t("budgets.periodsOverlap")}
					</Alert>
				)}

				{error && (
					<Alert color="tangerine" icon={<IconAlertCircle size={18} />}>
						{error}
					</Alert>
				)}

				<Group justify="flex-end" gap="sm" mt="xs">
					<Button variant="default" onClick={onClose}>
						{t("common.cancel")}
					</Button>
					<Button
						onClick={handleSubmit}
						loading={isLoading}
						disabled={!form.label || !hasAmount || hasOverlap}
					>
						{t("common.save")}
					</Button>
				</Group>
			</Stack>
		</Modal>
	);
}
