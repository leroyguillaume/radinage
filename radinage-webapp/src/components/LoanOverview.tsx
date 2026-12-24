import {
	Alert,
	Box,
	Button,
	Group,
	Loader,
	Paper,
	Progress,
	SimpleGrid,
	Stack,
	Table,
	Text,
} from "@mantine/core";
import { IconAlertCircle, IconCalendarDue } from "@tabler/icons-react";
import dayjs from "dayjs";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import {
	Area,
	AreaChart,
	CartesianGrid,
	ReferenceLine,
	ResponsiveContainer,
	Tooltip,
	XAxis,
	YAxis,
} from "recharts";
import { LoanBudgetCard } from "@/components/LoanBudgetCard";
import { StatTile } from "@/components/StatTile";
import { formatAmount, formatCompactAmount, formatIsoDate } from "@/lib/format";
import { useLoanInstallments } from "@/lib/hooks";
import { capitalRepaid, loanProgress } from "@/lib/loans";
import { budgetTypeTones, neutralTone } from "@/lib/tones";
import type { AccountResponse, Installment, LoanResponse } from "@/lib/types";
import { palette } from "@/theme";

const NEXT_COUNT = 3;
const AXIS = "var(--mantine-color-dimmed)";

function useDuration() {
	const { t } = useTranslation();
	return (months: number) =>
		months % 12 === 0
			? t("accounts.loan.years", { count: months / 12 })
			: t("accounts.loan.monthCount", { count: months });
}

function ScheduleChart({
	loan,
	installments,
	today,
}: {
	loan: LoanResponse;
	installments: Installment[];
	today: string;
}) {
	const { t, i18n } = useTranslation();
	const time = (date: string) => dayjs(date).valueOf();
	const start = dayjs(loan.firstPaymentDate).subtract(1, "month");
	const rows = [
		{ time: start.valueOf(), remaining: Number(loan.principal) },
		...installments.map((i) => ({
			time: time(i.date),
			remaining: Number(i.remaining),
		})),
	];
	const formatYear = (value: number) =>
		new Date(value).toLocaleDateString(i18n.language, { year: "numeric" });

	return (
		<Box h={200}>
			<ResponsiveContainer width="100%" height="100%">
				<AreaChart
					data={rows}
					margin={{ top: 8, right: 8, bottom: 0, left: 0 }}
				>
					<CartesianGrid vertical={false} stroke={palette.divider} />
					<XAxis
						dataKey="time"
						type="number"
						scale="time"
						domain={["dataMin", "dataMax"]}
						tickFormatter={formatYear}
						tick={{ fill: AXIS, fontSize: 11 }}
						tickLine={false}
						axisLine={false}
						minTickGap={32}
					/>
					<YAxis
						domain={[0, "auto"]}
						tickFormatter={formatCompactAmount}
						tick={{ fill: AXIS, fontSize: 11 }}
						tickLine={false}
						axisLine={false}
						width={64}
					/>
					<Tooltip
						labelFormatter={(value) =>
							new Date(Number(value)).toLocaleDateString(i18n.language)
						}
						formatter={(value) => formatAmount(Number(value))}
					/>
					<Area
						dataKey="remaining"
						name={t("accounts.loan.capitalOwed")}
						type="stepAfter"
						stroke={budgetTypeTones.expense.fill}
						fill="var(--mantine-color-tangerine-1)"
						strokeWidth={2.5}
						isAnimationActive={false}
					/>
					<ReferenceLine
						x={time(today)}
						stroke="var(--mantine-color-forest-7)"
						strokeDasharray="3 3"
						label={{
							value: t("accounts.loan.today"),
							position: "insideTopLeft",
							fill: "var(--mantine-color-forest-7)",
							fontSize: 11,
							fontWeight: 700,
						}}
						ifOverflow="hidden"
					/>
				</AreaChart>
			</ResponsiveContainer>
		</Box>
	);
}

function ScheduleTable({ installments }: { installments: Installment[] }) {
	const { t, i18n } = useTranslation();
	const number = new Intl.NumberFormat(i18n.language, {
		minimumFractionDigits: 2,
		maximumFractionDigits: 2,
	});
	const cell = (amount: string) => number.format(Number(amount));
	return (
		<Box className="overflow-x-auto">
			<Table
				className="tabular-nums whitespace-nowrap"
				fz="sm"
				verticalSpacing={6}
				horizontalSpacing={4}
			>
				<Table.Thead>
					<Table.Tr>
						<Table.Th>{t("accounts.loan.columns.date")}</Table.Th>
						<Table.Th ta="right">
							{t("accounts.loan.columns.principal")}
						</Table.Th>
						<Table.Th ta="right">
							{t("accounts.loan.columns.interest")}
						</Table.Th>
						<Table.Th ta="right">
							{t("accounts.loan.columns.remaining")}
						</Table.Th>
					</Table.Tr>
				</Table.Thead>
				<Table.Tbody>
					{installments.map((i) => (
						<Table.Tr key={i.number}>
							<Table.Td>
								{dayjs(i.date).toDate().toLocaleDateString(i18n.language, {
									day: "2-digit",
									month: "2-digit",
									year: "2-digit",
								})}
							</Table.Td>
							<Table.Td ta="right">{cell(i.principal)}</Table.Td>
							<Table.Td ta="right">{cell(i.interest)}</Table.Td>
							<Table.Td ta="right" fw={700}>
								{cell(i.remaining)}
							</Table.Td>
						</Table.Tr>
					))}
				</Table.Tbody>
			</Table>
		</Box>
	);
}

/** Where a loan stands: what is repaid, its key figures, its capital over time and schedule. */
export function LoanOverview({
	account,
	loan,
}: {
	account: AccountResponse;
	loan: LoanResponse;
}) {
	const { t, i18n } = useTranslation();
	const duration = useDuration();
	const [today] = useState(() => dayjs().format("YYYY-MM-DD"));
	const [showAll, setShowAll] = useState(false);
	const installmentsQuery = useLoanInstallments(account.id);
	const installments = installmentsQuery.data ?? [];
	const progress = loanProgress(loan, account.currentBalance);
	const paymentsLeft = loan.durationMonths - loan.paymentsMade;
	const lastDate = formatIsoDate(loan.lastPaymentDate, i18n.language);
	const interestToCome = Number(loan.totalInterest) - Number(loan.interestPaid);
	const upcoming = installments.filter((i) => i.date > today);
	const shown = showAll ? installments : upcoming.slice(0, NEXT_COUNT);
	const last = installments.at(-1);

	return (
		<Stack gap="lg">
			<Paper>
				<Stack gap="sm">
					{loan.repayment === "amortizing" && (
						<Text size="sm">
							{t("accounts.loan.repaidOf", {
								repaid: formatAmount(
									capitalRepaid(loan, account.currentBalance),
								),
								principal: formatAmount(loan.principal),
							})}
						</Text>
					)}
					<Progress
						value={progress * 100}
						color={loan.repayment === "amortizing" ? "leaf.5" : "forest.2"}
						size="lg"
						aria-label={t("accounts.loan.paymentsProgress", {
							made: loan.paymentsMade,
							total: loan.durationMonths,
						})}
					/>
					<Group gap="sm" wrap="nowrap" align="flex-start">
						<IconCalendarDue
							size={20}
							color="var(--mantine-color-forest-7)"
							aria-hidden
						/>
						<Box>
							<Text size="sm" fw={600}>
								{paymentsLeft === 0
									? t("accounts.loan.repaid")
									: loan.repayment === "inFine" && last
										? t("accounts.loan.finalRepayment", {
												date: lastDate,
												amount: formatAmount(
													Number(last.principal) + Number(last.interest),
												),
											})
										: t("accounts.loan.lastPayment", { date: lastDate })}
							</Text>
							{paymentsLeft > 0 && (
								<Text size="sm" c="dimmed">
									{t("accounts.loan.paymentsLeft", { count: paymentsLeft })}
								</Text>
							)}
						</Box>
					</Group>
				</Stack>
			</Paper>

			<SimpleGrid cols={{ base: 2, md: 4 }} spacing="md">
				<StatTile
					label={t("accounts.loan.monthlyPayment")}
					value={formatAmount(loan.monthlyPayment)}
					dotColor={neutralTone.fill}
					hint={[
						loan.repayment === "inFine"
							? t("accounts.loan.interestOnly")
							: null,
						loan.monthlyInsurance === null
							? null
							: t("accounts.loan.insurance", {
									amount: formatAmount(loan.monthlyInsurance),
								}),
					]
						.filter((part) => part !== null)
						.join(", ")}
				/>
				<StatTile
					label={t("accounts.loan.fixedRate")}
					value={`${Number(loan.annualRate).toLocaleString(i18n.language, {
						maximumFractionDigits: 4,
					})} %`}
					dotColor={neutralTone.fill}
					hint={t("accounts.loan.over", {
						duration: duration(loan.durationMonths),
					})}
				/>
				<StatTile
					label={t("accounts.loan.interestPaid")}
					value={formatAmount(loan.interestPaid)}
					valueColor={budgetTypeTones.expense.text}
					dotColor={budgetTypeTones.expense.fill}
					hint={t("accounts.loan.payments", { count: loan.paymentsMade })}
				/>
				<StatTile
					label={t("accounts.loan.interestToCome")}
					value={formatAmount(interestToCome)}
					dotColor={budgetTypeTones.expense.fill}
					hint={t("accounts.loan.totalCost", {
						amount: formatAmount(loan.totalInterest),
					})}
				/>
			</SimpleGrid>

			<LoanBudgetCard account={account} loan={loan} />

			{installmentsQuery.isError && (
				<Alert color="tangerine" icon={<IconAlertCircle size={16} />}>
					{t("accounts.loan.scheduleError")}
				</Alert>
			)}
			{installmentsQuery.isLoading && (
				<Group justify="center">
					<Loader size="sm" />
				</Group>
			)}
			{installments.length > 0 && (
				<>
					<Paper>
						<Stack gap="sm">
							<Text component="h2" fw={700} fz="md">
								{t("accounts.loan.capitalOwed")}
							</Text>
							<ScheduleChart
								loan={loan}
								installments={installments}
								today={today}
							/>
						</Stack>
					</Paper>
					<Paper>
						<Stack gap="sm">
							<Text component="h2" fw={700} fz="md">
								{t(
									showAll
										? "accounts.loan.schedule"
										: "accounts.loan.nextPayments",
								)}
							</Text>
							{shown.length > 0 && <ScheduleTable installments={shown} />}
							<Button variant="default" onClick={() => setShowAll(!showAll)}>
								{showAll
									? t("accounts.loan.showLess")
									: t("accounts.loan.showAll", { count: installments.length })}
							</Button>
						</Stack>
					</Paper>
				</>
			)}
		</Stack>
	);
}
