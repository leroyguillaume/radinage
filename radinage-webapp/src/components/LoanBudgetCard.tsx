import { Button, Group, Paper, Stack, Text } from "@mantine/core";
import { IconAlertTriangle, IconPlus } from "@tabler/icons-react";
import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { AnchorLink } from "@/components/AnchorLink";
import {
	type BudgetInitialValues,
	BudgetModal,
} from "@/components/BudgetModal";
import { centsToDecimal, decimalToCents, formatAmount } from "@/lib/format";
import { useBudgets } from "@/lib/hooks";
import type {
	AccountResponse,
	BudgetResponse,
	LoanResponse,
} from "@/lib/types";

/** What a loan costs each month: its installment plus its insurance, in cents. */
function monthlyCostCents(loan: LoanResponse): number {
	return (
		decimalToCents(loan.monthlyPayment) +
		(loan.monthlyInsurance === null ? 0 : decimalToCents(loan.monthlyInsurance))
	);
}

/** A budget's amount today, with its recurrence when it has one. */
function currentAmount(budget: BudgetResponse) {
	return budget.kind.type === "recurring"
		? {
				amount: budget.kind.currentPeriod.amount,
				recurrence: budget.kind.recurrence,
			}
		: { amount: budget.kind.amount, recurrence: null };
}

/** The expense budget following a loan's installment, or the offer to create one. */
export function LoanBudgetCard({
	account,
	loan,
}: {
	account: AccountResponse;
	loan: LoanResponse;
}) {
	const { t } = useTranslation();
	const [creating, setCreating] = useState(false);
	const budgets = (useBudgets().data ?? []).filter(
		(b) => b.budgetType === "expense" && b.accountId === account.id,
	);
	const cost = monthlyCostCents(loan);
	const initialValues = useMemo<BudgetInitialValues>(
		() => ({
			label: account.name,
			amount: centsToDecimal(-cost),
			accountId: account.id,
		}),
		[account.name, account.id, cost],
	);

	return (
		<Paper>
			<Stack gap="sm">
				<Text component="h2" fw={700} fz="md">
					{t("accounts.loan.budget.title")}
				</Text>
				{budgets.length === 0 ? (
					<>
						<Text size="sm" c="dimmed">
							{t("accounts.loan.budget.none", {
								amount: formatAmount(cost / 100),
							})}
						</Text>
						<Button
							variant="light"
							leftSection={<IconPlus size={18} />}
							onClick={() => setCreating(true)}
						>
							{t("accounts.loan.budget.create")}
						</Button>
						<BudgetModal
							opened={creating}
							onClose={() => setCreating(false)}
							budget={null}
							initialValues={initialValues}
						/>
					</>
				) : (
					budgets.map((budget) => {
						const { amount, recurrence } = currentAmount(budget);
						const differs =
							recurrence === "monthly" && decimalToCents(amount) !== -cost;
						return (
							<Stack key={budget.id} gap={4}>
								<Group justify="space-between" wrap="nowrap" gap="sm">
									<AnchorLink
										to="/budgets/$budgetId"
										params={{ budgetId: budget.id }}
										fw={600}
										miw={0}
										className="wrap-anywhere"
									>
										{budget.label}
									</AnchorLink>
									<Text className="tabular-nums whitespace-nowrap" fw={600}>
										{formatAmount(amount)}
										{recurrence &&
											` · ${t(`budgets.recurrences.${recurrence}`)}`}
									</Text>
								</Group>
								{differs && (
									<Group gap={6} wrap="nowrap" align="flex-start">
										<IconAlertTriangle
											size={16}
											color="var(--mantine-color-tangerine-7)"
											aria-hidden
										/>
										<Text size="sm" c="tangerine.8">
											{t("accounts.loan.budget.differs", {
												amount: formatAmount(cost / 100),
											})}
										</Text>
									</Group>
								)}
							</Stack>
						);
					})
				)}
			</Stack>
		</Paper>
	);
}
