//! A loan's terms and the schedule that follows from them: what each monthly installment
//! repays of the capital, what it pays in interest, and what is still owed after it.

use super::account::{AccountBalance, DailyMovement};
use chrono::{Months, NaiveDate};
use rust_decimal::{Decimal, RoundingStrategy};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Longest loan accepted, in months: 50 years.
pub const MAX_DURATION_MONTHS: u32 = 600;

string_enum! {
    /// How a loan's capital is repaid: a part with every installment, or all of it with the
    /// last one, the others paying the interest alone.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
    #[schemars(transform = crate::schema::flatten_string_enum)]
    #[serde(rename_all = "camelCase")]
    pub enum Repayment ("repayment") {
        Amortizing => "amortizing",
        InFine => "inFine",
    }
}

/// What a loan was signed for. The rate is fixed and installments are monthly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoanTerms {
    /// Capital borrowed.
    pub principal: Decimal,
    /// Yearly nominal rate, in percent (3.45 for 3.45 %).
    pub annual_rate: Decimal,
    pub duration_months: u32,
    pub first_payment_date: NaiveDate,
    pub repayment: Repayment,
    /// Insurance paid with every installment, on top of it; not part of the schedule.
    pub monthly_insurance: Option<Decimal>,
}

/// One monthly installment of a loan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Installment {
    /// 1 for the first installment.
    pub number: u32,
    pub date: NaiveDate,
    /// Capital the installment repays.
    pub principal: Decimal,
    pub interest: Decimal,
    /// Capital still owed once the installment is paid.
    pub remaining: Decimal,
}

fn cents(amount: Decimal) -> Decimal {
    amount.round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero)
}

impl LoanTerms {
    /// Check the terms describe a loan the schedule can be computed for: a positive capital in
    /// cents, a rate from 0 (included) to 100 with at most 4 decimals, 1 to 600 months and a
    /// non-negative insurance in cents.
    pub fn validate(&self) -> Result<(), String> {
        if self.principal <= Decimal::ZERO || self.principal.scale() > 2 {
            return Err("the principal is a positive amount in cents".to_string());
        }
        if self.annual_rate < Decimal::ZERO
            || self.annual_rate >= Decimal::ONE_HUNDRED
            || self.annual_rate.scale() > 4
        {
            return Err(
                "the annual rate is a percentage from 0 to 100 with at most 4 decimals".to_string(),
            );
        }
        if !(1..=MAX_DURATION_MONTHS).contains(&self.duration_months) {
            return Err(format!("the duration is 1 to {MAX_DURATION_MONTHS} months"));
        }
        if self
            .monthly_insurance
            .is_some_and(|i| i < Decimal::ZERO || i.scale() > 2)
        {
            return Err("the monthly insurance is a non-negative amount in cents".to_string());
        }
        if self.payment_date(self.duration_months).is_none() || self.disbursement_date().is_none() {
            return Err("the installments fall outside the supported dates".to_string());
        }
        Ok(())
    }

    /// Date of installment `number`, counted from 1; the day of the month of the first
    /// installment, or the month's last day when it has fewer days.
    fn payment_date(&self, number: u32) -> Option<NaiveDate> {
        self.first_payment_date
            .checked_add_months(Months::new(number.saturating_sub(1)))
    }

    /// The day the capital was lent: one month before the first installment.
    fn disbursement_date(&self) -> Option<NaiveDate> {
        self.first_payment_date.checked_sub_months(Months::new(1))
    }

    fn monthly_rate(&self) -> Decimal {
        self.annual_rate / Decimal::from(1200)
    }

    /// The constant installment of an amortizing loan, in cents.
    fn amortizing_payment(&self) -> Decimal {
        let n = Decimal::from(self.duration_months);
        let rate = self.monthly_rate();
        if rate.is_zero() {
            return cents(self.principal / n);
        }
        let growth =
            (0..self.duration_months).fold(Decimal::ONE, |acc, _| acc * (Decimal::ONE + rate));
        cents(self.principal * rate * growth / (growth - Decimal::ONE))
    }

    /// Every installment, in order. Interest is the capital still owed times the monthly rate,
    /// in cents; the last installment repays whatever the rounding left.
    ///
    /// # Panics
    ///
    /// When the terms do not pass [`LoanTerms::validate`].
    pub fn installments(&self) -> Vec<Installment> {
        let rate = self.monthly_rate();
        let payment = self.amortizing_payment();
        let mut remaining = self.principal;
        (1..=self.duration_months)
            .map(|number| {
                let interest = cents(remaining * rate);
                let principal = if number == self.duration_months {
                    remaining
                } else {
                    match self.repayment {
                        Repayment::Amortizing => (payment - interest).min(remaining),
                        Repayment::InFine => Decimal::ZERO,
                    }
                };
                remaining -= principal;
                Installment {
                    number,
                    date: self
                        .payment_date(number)
                        .expect("validated terms have every installment date"),
                    principal,
                    interest,
                    remaining,
                }
            })
            .collect()
    }

    /// What the account was worth when the loan was taken: the capital borrowed, owed.
    ///
    /// # Panics
    ///
    /// When the terms do not pass [`LoanTerms::validate`].
    pub fn starting_balance(&self) -> AccountBalance {
        AccountBalance {
            amount: -self.principal,
            date: self
                .disbursement_date()
                .expect("validated terms have a disbursement date"),
        }
    }

    /// What each installment brought the balance back up by: the capital it repaid.
    pub fn movements(&self) -> Vec<DailyMovement> {
        self.installments()
            .into_iter()
            .filter(|i| !i.principal.is_zero())
            .map(|i| DailyMovement {
                date: i.date,
                amount: i.principal,
            })
            .collect()
    }

    /// The readings an account's history starts from: `readings`, sorted by date, preceded by
    /// the loan's starting balance unless a reading already covers the loan's first day.
    pub fn readings_from_start(&self, readings: &[AccountBalance]) -> Vec<AccountBalance> {
        let start = self.starting_balance();
        let covered = readings.first().is_some_and(|r| r.date <= start.date);
        (!covered)
            .then_some(start)
            .into_iter()
            .chain(readings.iter().copied())
            .collect()
    }

    /// Balance of the account at the end of `day`: the latest balance read, or the starting
    /// balance without one, plus the capital repaid after it.
    pub fn balance_on(&self, latest: Option<AccountBalance>, day: NaiveDate) -> Decimal {
        let from = latest.unwrap_or_else(|| self.starting_balance());
        from.amount
            + self
                .installments()
                .iter()
                .filter(|i| i.date > from.date && i.date <= day)
                .map(|i| i.principal)
                .sum::<Decimal>()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    fn mortgage() -> LoanTerms {
        LoanTerms {
            principal: dec!(250000),
            annual_rate: dec!(3.45),
            duration_months: 300,
            first_payment_date: date(2024, 3, 5),
            repayment: Repayment::Amortizing,
            monthly_insurance: Some(dec!(62.50)),
        }
    }

    fn in_fine() -> LoanTerms {
        LoanTerms {
            principal: dec!(80000),
            annual_rate: dec!(4.10),
            duration_months: 180,
            first_payment_date: date(2025, 6, 10),
            repayment: Repayment::InFine,
            monthly_insurance: None,
        }
    }

    #[test]
    fn an_amortizing_loan_pays_a_constant_installment_that_repays_all_the_capital() {
        let installments = mortgage().installments();

        let first = installments[0];
        assert_eq!(first.date, date(2024, 3, 5));
        assert_eq!(first.interest, dec!(718.75));
        assert_eq!(first.principal + first.interest, dec!(1244.87));
        assert!(
            installments[..299]
                .iter()
                .all(|i| i.principal + i.interest == dec!(1244.87))
        );
        let last = installments[299];
        assert_eq!(last.date, date(2049, 2, 5));
        assert_eq!(last.remaining, Decimal::ZERO);
        assert_eq!(
            installments.iter().map(|i| i.principal).sum::<Decimal>(),
            dec!(250000)
        );
    }

    #[test]
    fn an_in_fine_loan_pays_interest_alone_until_the_last_installment_repays_the_capital() {
        let installments = in_fine().installments();

        assert!(
            installments[..179]
                .iter()
                .all(|i| i.principal.is_zero() && i.interest == dec!(273.33))
        );
        let last = installments[179];
        assert_eq!(last.date, date(2040, 5, 10));
        assert_eq!(last.principal, dec!(80000));
        assert_eq!(last.remaining, Decimal::ZERO);
    }

    #[test]
    fn an_interest_free_loan_splits_the_capital_evenly_and_the_last_installment_rounds() {
        let terms = LoanTerms {
            principal: dec!(1000),
            annual_rate: Decimal::ZERO,
            duration_months: 3,
            ..mortgage()
        };

        let installments = terms.installments();

        let principals: Vec<_> = installments.iter().map(|i| i.principal).collect();
        assert_eq!(principals, [dec!(333.33), dec!(333.33), dec!(333.34)]);
        assert!(installments.iter().all(|i| i.interest.is_zero()));
    }

    #[test]
    fn installments_keep_the_first_day_of_the_month_or_the_last_day_of_a_shorter_month() {
        let terms = LoanTerms {
            first_payment_date: date(2026, 1, 31),
            duration_months: 3,
            ..mortgage()
        };

        let dates: Vec<_> = terms.installments().iter().map(|i| i.date).collect();

        assert_eq!(
            dates,
            [date(2026, 1, 31), date(2026, 2, 28), date(2026, 3, 31)]
        );
    }

    #[test]
    fn without_a_reading_the_balance_is_the_capital_still_owed_by_the_schedule() {
        let terms = mortgage();
        let after_34 = terms.installments()[33].remaining;

        let balance = terms.balance_on(None, date(2026, 12, 24));

        assert_eq!(balance, -after_34);
    }

    #[test]
    fn a_reading_replaces_the_schedule_from_its_date() {
        let terms = mortgage();
        let reading = AccountBalance {
            amount: dec!(-230000),
            date: date(2026, 12, 10),
        };
        let january = terms.installments()[34].principal;

        let balance = terms.balance_on(Some(reading), date(2027, 1, 5));

        assert_eq!(balance, dec!(-230000) + january);
    }

    #[test]
    fn the_balance_is_the_whole_capital_owed_before_the_first_installment() {
        let balance = in_fine().balance_on(None, date(2025, 5, 20));

        assert_eq!(balance, dec!(-80000));
    }

    #[test]
    fn the_history_starts_from_the_loan_unless_a_reading_already_covers_its_first_day() {
        let terms = in_fine();
        let later = AccountBalance {
            amount: dec!(-80000),
            date: date(2026, 1, 1),
        };
        let earlier = AccountBalance {
            amount: dec!(-80000),
            date: date(2025, 5, 10),
        };

        let from_later = terms.readings_from_start(&[later]);
        let from_earlier = terms.readings_from_start(&[earlier, later]);

        assert_eq!(from_later, [terms.starting_balance(), later]);
        assert_eq!(from_earlier, [earlier, later]);
    }

    #[test]
    fn only_installments_repaying_capital_move_the_balance() {
        let movements = in_fine().movements();

        assert_eq!(
            movements,
            [DailyMovement {
                date: date(2040, 5, 10),
                amount: dec!(80000)
            }]
        );
    }

    #[test]
    fn terms_outside_what_a_schedule_supports_are_refused() {
        let cases = [
            LoanTerms {
                principal: Decimal::ZERO,
                ..mortgage()
            },
            LoanTerms {
                principal: dec!(100.001),
                ..mortgage()
            },
            LoanTerms {
                annual_rate: dec!(-1),
                ..mortgage()
            },
            LoanTerms {
                annual_rate: dec!(100),
                ..mortgage()
            },
            LoanTerms {
                annual_rate: dec!(3.45678),
                ..mortgage()
            },
            LoanTerms {
                duration_months: 0,
                ..mortgage()
            },
            LoanTerms {
                duration_months: 601,
                ..mortgage()
            },
            LoanTerms {
                monthly_insurance: Some(dec!(-1)),
                ..mortgage()
            },
        ];

        for terms in cases {
            assert!(terms.validate().is_err(), "accepted {terms:?}");
        }
    }

    #[test]
    fn usual_terms_are_accepted() {
        assert_eq!(mortgage().validate(), Ok(()));
        assert_eq!(in_fine().validate(), Ok(()));
    }

    #[test]
    fn repayment_round_trips_through_its_string() {
        for repayment in Repayment::ALL {
            assert_eq!(
                repayment.as_str().parse::<Repayment>().as_ref(),
                Ok(repayment)
            );
            assert_eq!(
                serde_json::to_string(repayment).unwrap(),
                format!("\"{}\"", repayment.as_str())
            );
        }
    }
}
