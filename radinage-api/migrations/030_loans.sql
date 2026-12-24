-- A loan is an account worth the capital still owed. Its terms give the schedule that capital
-- follows; a loan account has exactly one row here, which the API keeps in step with its kind.
ALTER TABLE accounts
DROP CONSTRAINT accounts_kind_check,
ADD CONSTRAINT accounts_kind_check CHECK (kind IN ('checking', 'savings', 'loan'));

CREATE TABLE loans (
    account_id UUID PRIMARY KEY,
    user_id UUID NOT NULL,
    principal NUMERIC(15, 2) NOT NULL CHECK (principal > 0),
    -- Yearly nominal rate, in percent.
    annual_rate NUMERIC(6, 4) NOT NULL CHECK (annual_rate >= 0 AND annual_rate < 100),
    duration_months INTEGER NOT NULL CHECK (duration_months BETWEEN 1 AND 600),
    first_payment_date DATE NOT NULL,
    repayment TEXT NOT NULL CHECK (repayment IN ('amortizing', 'inFine')),
    monthly_insurance NUMERIC(15, 2) CHECK (monthly_insurance >= 0),
    CONSTRAINT loans_account_fkey FOREIGN KEY (account_id, user_id)
    REFERENCES accounts (id, user_id) ON DELETE CASCADE
);
