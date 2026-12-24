import { describe, expect, it } from "vitest";
import {
	type LoanInput,
	loanInputOf,
	loanProgress,
	readLoanInput,
} from "@/lib/loans";
import type { LoanResponse } from "@/lib/types";

const input: LoanInput = {
	principal: "250 000",
	annualRate: "3,45",
	durationMonths: "300",
	firstPaymentDate: "2024-03-05",
	repayment: "amortizing",
	monthlyInsurance: "",
};

const loan: LoanResponse = {
	principal: "80000.00",
	annualRate: "4.1",
	durationMonths: 180,
	firstPaymentDate: "2025-06-10",
	repayment: "inFine",
	monthlyInsurance: "15.00",
	monthlyPayment: "273.33",
	lastPaymentDate: "2040-05-10",
	totalInterest: "49199.40",
	paymentsMade: 18,
	interestPaid: "4919.94",
};

describe("readLoanInput", () => {
	it("reads the terms as the API expects them", () => {
		const terms = readLoanInput(input);

		expect(terms).toEqual({
			principal: "250000.00",
			annualRate: "3.45",
			durationMonths: 300,
			firstPaymentDate: "2024-03-05",
			repayment: "amortizing",
			monthlyInsurance: null,
		});
	});

	it.each([
		["a zero amount", { principal: "0" }],
		["a negative amount", { principal: "-5000" }],
		["a rate of 100 %", { annualRate: "100" }],
		["a fractional duration", { durationMonths: "12.5" }],
		["a duration past 50 years", { durationMonths: "601" }],
		["no first installment", { firstPaymentDate: null }],
		["an unreadable insurance", { monthlyInsurance: "abc" }],
	])("refuses %s", (_, change) => {
		const terms = readLoanInput({ ...input, ...change });

		expect(terms).toBeNull();
	});
});

describe("loanInputOf", () => {
	it("gives back the terms of a loan in the user's locale", () => {
		const value = loanInputOf(loan, "fr");

		expect(readLoanInput(value)).toEqual({
			principal: "80000.00",
			annualRate: "4.1",
			durationMonths: 180,
			firstPaymentDate: "2025-06-10",
			repayment: "inFine",
			monthlyInsurance: "15.00",
		});
	});
});

describe("loanProgress", () => {
	it("follows the capital repaid on an amortizing loan", () => {
		const progress = loanProgress(
			{ ...loan, repayment: "amortizing" },
			"-60000.00",
		);

		expect(progress).toBe(0.25);
	});

	it("follows the installments paid on a loan in fine", () => {
		const progress = loanProgress(loan, "-80000.00");

		expect(progress).toBe(0.1);
	});
});
