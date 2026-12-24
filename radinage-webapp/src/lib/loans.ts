import {
	centsToDecimal,
	getDecimalSeparator,
	parseCents,
	toDisplayAmount,
} from "@/lib/format";
import type { LoanRequest, LoanResponse, Repayment } from "@/lib/types";

/** A loan's terms as typed in the account form. */
export interface LoanInput {
	principal: string;
	annualRate: string;
	durationMonths: string;
	/** YYYY-MM-DD. */
	firstPaymentDate: string | null;
	repayment: Repayment;
	monthlyInsurance: string;
}

const MAX_DURATION_MONTHS = 600;

export function loanInputOf(
	loan: LoanResponse | null,
	locale: string,
): LoanInput {
	return {
		principal: loan ? toDisplayAmount(loan.principal, locale) : "",
		annualRate: loan
			? loan.annualRate.replace(".", getDecimalSeparator(locale))
			: "",
		durationMonths: loan ? String(loan.durationMonths) : "",
		firstPaymentDate: loan?.firstPaymentDate ?? null,
		repayment: loan?.repayment ?? "amortizing",
		monthlyInsurance:
			loan && loan.monthlyInsurance !== null
				? toDisplayAmount(loan.monthlyInsurance, locale)
				: "",
	};
}

/** Positive cents of an amount typed with or without thousands separators ("250 000"). */
function readAmount(input: string): number | null {
	const compact = input.replace(/\s/g, "");
	return compact.startsWith("-") ? null : parseCents(compact);
}

/** The terms to send, or null when one of them is not valid. */
export function readLoanInput(input: LoanInput): LoanRequest | null {
	const principal = readAmount(input.principal);
	const rate = input.annualRate.trim().match(/^\d{1,2}(?:[.,]\d{1,4})?$/);
	const duration = Number(input.durationMonths.trim());
	const insurance =
		input.monthlyInsurance.trim() === ""
			? null
			: readAmount(input.monthlyInsurance);
	if (
		principal === null ||
		principal === 0 ||
		rate === null ||
		!Number.isInteger(duration) ||
		duration < 1 ||
		duration > MAX_DURATION_MONTHS ||
		input.firstPaymentDate === null ||
		(input.monthlyInsurance.trim() !== "" && insurance === null)
	) {
		return null;
	}
	return {
		principal: centsToDecimal(principal),
		annualRate: rate[0].replace(",", "."),
		durationMonths: duration,
		firstPaymentDate: input.firstPaymentDate,
		repayment: input.repayment,
		monthlyInsurance: insurance === null ? null : centsToDecimal(insurance),
	};
}

/** Capital repaid so far, from what the loan account is worth today. */
export function capitalRepaid(
	loan: LoanResponse,
	currentBalance: string | null,
): number {
	if (currentBalance === null) return 0;
	return Number(loan.principal) + Number(currentBalance);
}

/**
 * How far the loan has come, from 0 to 1: the capital repaid on an amortizing loan, the
 * installments paid on one repaid in fine, whose capital stays owed until the last one.
 */
export function loanProgress(
	loan: LoanResponse,
	currentBalance: string | null,
): number {
	const share =
		loan.repayment === "amortizing"
			? capitalRepaid(loan, currentBalance) / Number(loan.principal)
			: loan.paymentsMade / loan.durationMonths;
	return Math.min(1, Math.max(0, share));
}
