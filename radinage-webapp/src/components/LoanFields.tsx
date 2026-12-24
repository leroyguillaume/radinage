import {
	SegmentedControl,
	SimpleGrid,
	Stack,
	Text,
	TextInput,
} from "@mantine/core";
import { DateInput } from "@mantine/dates";
import { useTranslation } from "react-i18next";
import type { LoanInput } from "@/lib/loans";

interface LoanFieldsProps {
	value: LoanInput;
	onChange: (value: LoanInput) => void;
}

function Unit({ children }: { children: string }) {
	return (
		<Text c="dimmed" size="sm" aria-hidden>
			{children}
		</Text>
	);
}

/** The terms of a loan account. */
export function LoanFields({ value, onChange }: LoanFieldsProps) {
	const { t, i18n } = useTranslation();
	const set = (change: Partial<LoanInput>) => onChange({ ...value, ...change });

	return (
		<Stack gap="sm">
			<Stack gap={4}>
				<Text size="sm" fw={500}>
					{t("accounts.loan.repayment")}
				</Text>
				<SegmentedControl
					fullWidth
					value={value.repayment}
					onChange={(repayment) =>
						set({
							repayment: repayment === "inFine" ? repayment : "amortizing",
						})
					}
					data={[
						{
							value: "amortizing",
							label: t("accounts.loan.repayments.amortizing"),
						},
						{ value: "inFine", label: t("accounts.loan.repayments.inFine") },
					]}
				/>
				<Text size="xs" c="dimmed">
					{t(`accounts.loan.repaymentHints.${value.repayment}`)}
				</Text>
			</Stack>
			<TextInput
				label={t("accounts.loan.principal")}
				inputMode="decimal"
				required
				rightSection={<Unit>€</Unit>}
				value={value.principal}
				onChange={(e) => set({ principal: e.currentTarget.value })}
			/>
			<SimpleGrid cols={2} spacing="sm">
				<TextInput
					label={t("accounts.loan.annualRate")}
					inputMode="decimal"
					required
					rightSection={<Unit>%</Unit>}
					value={value.annualRate}
					onChange={(e) => set({ annualRate: e.currentTarget.value })}
				/>
				<TextInput
					label={t("accounts.loan.durationMonths")}
					inputMode="numeric"
					required
					rightSectionWidth={56}
					rightSection={<Unit>{t("accounts.loan.months")}</Unit>}
					value={value.durationMonths}
					onChange={(e) => set({ durationMonths: e.currentTarget.value })}
				/>
				<DateInput
					label={t("accounts.loan.firstPaymentDate")}
					locale={i18n.language}
					valueFormat="DD/MM/YYYY"
					required
					value={value.firstPaymentDate}
					onChange={(firstPaymentDate) => set({ firstPaymentDate })}
				/>
				<TextInput
					label={t("accounts.loan.monthlyInsurance")}
					inputMode="decimal"
					rightSection={<Unit>€</Unit>}
					value={value.monthlyInsurance}
					onChange={(e) => set({ monthlyInsurance: e.currentTarget.value })}
				/>
			</SimpleGrid>
		</Stack>
	);
}
