-- An expense budget may name the loan whose installments it pays, as a savings budget names
-- the savings account it saves on. Which kind of account goes with which budget is checked by
-- the API, since a check constraint cannot read the account.
ALTER TABLE budgets
DROP CONSTRAINT budgets_account_savings_check,
ADD CONSTRAINT budgets_account_type_check CHECK (
    account_id IS NULL OR budget_type IN ('savings', 'expense')
);
