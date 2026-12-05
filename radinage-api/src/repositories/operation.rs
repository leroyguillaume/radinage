use crate::{
    domain::{
        account::AccountKind,
        budget::BudgetType,
        operation::{BudgetLink, NewOperation, NewOperationSplit, Operation, OperationSplit},
        transfer::{Transfer, TransferFlow},
    },
    error::{AppError, AppResult},
    repositories::SortOrder,
};
use chrono::NaiveDate;
use rust_decimal::Decimal;
use schemars::JsonSchema;
use serde::Deserialize;
use sqlx::{AssertSqlSafe, PgPool, Row};
use std::collections::HashMap;
use uuid::Uuid;

/// Sort field for operation listings.
#[derive(Debug, Deserialize, Clone, Copy, Default, JsonSchema)]
#[schemars(transform = crate::schema::flatten_string_enum)]
#[serde(rename_all = "camelCase")]
pub enum OperationSortField {
    /// Sort by operation date (default).
    #[default]
    Date,
    /// Sort alphabetically by label.
    Label,
    /// Sort by amount.
    Amount,
}

impl OperationSortField {
    pub fn as_sql(&self) -> &'static str {
        match self {
            Self::Date => OPERATION_DATE,
            Self::Label => "o.label",
            Self::Amount => "o.amount",
        }
    }
}

/// Parameters for a paginated, filtered, sorted list of operations.
#[derive(Debug, Default)]
pub struct ListOperationsParams {
    /// Inclusive bounds on the accounting date, which a split operation meets through any part.
    pub date_from: Option<NaiveDate>,
    pub date_to: Option<NaiveDate>,
    /// Label filter already formatted as `%pattern%` for SQL LIKE.
    pub label_filter: Option<String>,
    pub amount: Option<Decimal>,
    /// Inclusive lower bound on the absolute amount.
    pub amount_min: Option<Decimal>,
    /// Inclusive upper bound on the absolute amount.
    pub amount_max: Option<Decimal>,
    pub direction: Option<OperationDirection>,
    pub sort: OperationSortField,
    pub order: SortOrder,
    pub limit: i64,
    pub offset: i64,
    pub ignored: IgnoredFilter,
    pub transfers: TransferFilter,
    pub category: CategoryFilter,
    /// When not empty, keeps the operations linked to one of these budgets, a split operation
    /// through any of its parts.
    pub budget_ids: Vec<Uuid>,
    /// When not empty, keeps the operations of one of these accounts.
    pub account_ids: Vec<Uuid>,
    /// When not empty, keeps the transfers with one of these accounts.
    pub transfer_account_ids: Vec<Uuid>,
}

/// Which operations a listing keeps by their ignored flag.
#[derive(Debug, Deserialize, Clone, Copy, Default, PartialEq, Eq, JsonSchema)]
#[schemars(transform = crate::schema::flatten_string_enum)]
#[serde(rename_all = "camelCase")]
pub enum IgnoredFilter {
    /// The operations that are not ignored.
    #[default]
    Excluded,
    /// Every operation, ignored or not.
    Included,
    /// The ignored operations alone.
    Only,
}

/// Which operations a listing keeps by whether they are transfers between the user's accounts.
#[derive(Debug, Deserialize, Clone, Copy, Default, PartialEq, Eq, JsonSchema)]
#[schemars(transform = crate::schema::flatten_string_enum)]
#[serde(rename_all = "camelCase")]
pub enum TransferFilter {
    /// Every operation, transfer or not.
    #[default]
    Included,
    /// The operations that are not transfers.
    Excluded,
    /// The transfers alone.
    Only,
}

/// Which categories the operations listed must count towards: an unsplit operation through
/// its effective category, a split one through any of its parts. Empty means no filter.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CategoryFilter {
    pub category_ids: Vec<Uuid>,
    /// Also keeps the operations, or parts, without an effective category.
    pub uncategorized: bool,
}

impl CategoryFilter {
    fn is_empty(&self) -> bool {
        self.category_ids.is_empty() && !self.uncategorized
    }
}

/// Sign of the operations listed.
#[derive(Debug, Deserialize, Clone, Copy, PartialEq, Eq, JsonSchema)]
#[schemars(transform = crate::schema::flatten_string_enum)]
#[serde(rename_all = "camelCase")]
pub enum OperationDirection {
    /// Negative amounts.
    Expense,
    /// Positive amounts.
    Income,
}

/// Aggregates over every operation matching a listing's filters, across all pages.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OperationTotals {
    pub count: i64,
    /// Sum of the positive amounts.
    pub income: Decimal,
    /// Sum of the negative amounts.
    pub expense: Decimal,
    /// Earliest accounting date, `None` when nothing matches.
    pub first_date: Option<NaiveDate>,
    /// Latest accounting date, `None` when nothing matches.
    pub last_date: Option<NaiveDate>,
}

/// Non-ignored amounts of one effective category over a date range.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CategoryTotal {
    /// `None` for amounts without a category.
    pub category_id: Option<Uuid>,
    /// Sum of the positive amounts, or the net sum when positive for a category netting its totals.
    pub income: Decimal,
    /// Sum of the negative amounts, or the net sum when negative for a category netting its totals.
    pub expense: Decimal,
}

/// A single row returned by the monthly-summary query: an unsplit operation, or one split
/// part reported as `manual` when it has a budget and `unlinked` otherwise.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SummaryRow {
    /// Account of the operation the amount comes from.
    pub account_id: Uuid,
    pub amount: Decimal,
    /// Accounting date of the operation (its effective date if set, otherwise its date).
    pub date: NaiveDate,
    pub budget_link_type: String,
    /// Budget the operation (or split part) counts towards, if any.
    pub budget_id: Option<Uuid>,
    pub budget_type: Option<String>,
    /// Kind of the other account when the operation is a transfer.
    pub transfer_account_kind: Option<String>,
}

/// Where a summary row's amount is accounted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SummaryCategory {
    /// Not linked to any budget, or linked to a budget whose type is unknown.
    Unbudgeted,
    /// Linked to a budget of the given type.
    Budgeted(BudgetType),
    /// A transfer with another account, not linked to a budget.
    Transfer(TransferFlow),
}

impl SummaryRow {
    /// Category of this row, `None` for a link type the summary does not count. A transfer
    /// counts as one, unless it puts money on a savings account under a savings budget.
    pub fn category(&self) -> Option<SummaryCategory> {
        if let Some(kind) = self
            .transfer_account_kind
            .as_deref()
            .and_then(|k| k.parse::<AccountKind>().ok())
        {
            let flow = TransferFlow::of(kind, self.amount);
            let saved_by_budget = flow == TransferFlow::ToSavings
                && self.budget_type.as_deref() == Some(BudgetType::Savings.as_str());
            if !saved_by_budget {
                return Some(SummaryCategory::Transfer(flow));
            }
        }
        match self.budget_link_type.as_str() {
            "unlinked" => Some(SummaryCategory::Unbudgeted),
            "manual" | "auto" => Some(
                self.budget_type
                    .as_deref()
                    .and_then(|s| s.parse::<BudgetType>().ok())
                    .map_or(SummaryCategory::Unbudgeted, SummaryCategory::Budgeted),
            ),
            _ => None,
        }
    }
}

/// Data access interface for operations.
#[cfg_attr(test, mockall::automock)]
pub trait OperationRepository: Send + Sync + 'static {
    /// Fetch a single operation by id, scoped to the given user.
    fn find_by_id(
        &self,
        id: Uuid,
        user_id: Uuid,
    ) -> impl std::future::Future<Output = AppResult<Operation>> + Send;

    /// List operations with filtering and pagination, with the totals of every match.
    fn list(
        &self,
        user_id: Uuid,
        params: &ListOperationsParams,
    ) -> impl std::future::Future<Output = AppResult<(Vec<Operation>, OperationTotals)>> + Send;

    /// Insert a new operation row. The budget link starts as `Unlinked`.
    fn insert(
        &self,
        id: Uuid,
        user_id: Uuid,
        operation: &NewOperation,
    ) -> impl std::future::Future<Output = AppResult<()>> + Send;

    /// Update an existing operation's fields. Returns `true` if found, `false` if not.
    fn update(
        &self,
        id: Uuid,
        user_id: Uuid,
        amount: Decimal,
        date: NaiveDate,
        effective_date: Option<NaiveDate>,
        label: &str,
    ) -> impl std::future::Future<Output = AppResult<bool>> + Send;

    /// Delete an operation. Returns `true` if found, `false` if not.
    fn delete(
        &self,
        id: Uuid,
        user_id: Uuid,
    ) -> impl std::future::Future<Output = AppResult<bool>> + Send;

    /// Set the budget link on an operation scoped to the given user.
    /// Returns `true` if found, `false` if not.
    fn set_budget_link(
        &self,
        id: Uuid,
        user_id: Uuid,
        link: &BudgetLink,
    ) -> impl std::future::Future<Output = AppResult<bool>> + Send;

    /// Set or clear the category of an operation scoped to the given user.
    /// Returns `true` if found, `false` if not.
    fn set_category(
        &self,
        id: Uuid,
        user_id: Uuid,
        category_id: Option<Uuid>,
    ) -> impl std::future::Future<Output = AppResult<bool>> + Send;

    /// Set the own category of the user's operations among `ids`, or clear it. Split operations
    /// are left untouched: their parts carry their categories. Returns how many changed.
    fn set_categories(
        &self,
        ids: &[Uuid],
        user_id: Uuid,
        category_id: Option<Uuid>,
    ) -> impl std::future::Future<Output = AppResult<u64>> + Send;

    /// Move the user's operations among `ids` to another of their accounts. Returns how many
    /// moved.
    fn set_accounts(
        &self,
        ids: &[Uuid],
        user_id: Uuid,
        account_id: Uuid,
    ) -> impl std::future::Future<Output = AppResult<u64>> + Send;

    /// Set an auto budget link without a user-id check (used internally by the matcher).
    /// Split operations are left untouched.
    fn set_auto_link(
        &self,
        op_id: Uuid,
        budget_id: Uuid,
    ) -> impl std::future::Future<Output = AppResult<()>> + Send;

    /// Fetch all operations belonging to a user (no pagination).
    fn list_all_for_user(
        &self,
        user_id: Uuid,
    ) -> impl std::future::Future<Output = AppResult<Vec<Operation>>> + Send;

    /// Mark a not yet ignored operation as ignored by the rule; one already ignored keeps how
    /// it was.
    fn ignore_by_rule(
        &self,
        op_id: Uuid,
        rule_id: Uuid,
    ) -> impl std::future::Future<Output = AppResult<()>> + Send;

    /// Set or clear the ignored flag on an operation, by hand: it no longer records a rule.
    /// Returns `true` if found.
    fn set_ignored(
        &self,
        id: Uuid,
        user_id: Uuid,
        ignored: bool,
    ) -> impl std::future::Future<Output = AppResult<bool>> + Send;

    /// Give `label` to one operation of the account with that date and amount and a blank
    /// label. Returns `false` if there is none.
    fn fill_blank_label(
        &self,
        user_id: Uuid,
        account_id: Uuid,
        amount: Decimal,
        date: NaiveDate,
        label: &str,
    ) -> impl std::future::Future<Output = AppResult<bool>> + Send;

    /// Check whether an operation with the same date, label and amount already exists on the
    /// account.
    fn exists_by_fields(
        &self,
        user_id: Uuid,
        account_id: Uuid,
        amount: Decimal,
        date: NaiveDate,
        label: &str,
    ) -> impl std::future::Future<Output = AppResult<bool>> + Send;

    /// Atomically replace an operation's splits and reset its own budget link to unlinked and
    /// its own category to none.
    /// Returns `true` if found, `false` if not.
    fn replace_splits(
        &self,
        id: Uuid,
        user_id: Uuid,
        splits: &[NewOperationSplit],
    ) -> impl std::future::Future<Output = AppResult<bool>> + Send;

    /// Remove all splits of an operation. Returns `true` if found, `false` if not.
    fn clear_splits(
        &self,
        id: Uuid,
        user_id: Uuid,
    ) -> impl std::future::Future<Output = AppResult<bool>> + Send;

    /// Make an unsplit operation of the user a transfer with `account_id`, made by `rule_id`
    /// when given. Its category is cleared and its budget link kept only when the operation
    /// still accepts that budget; the operation it was paired with, if any, is unpaired, and
    /// stops being a transfer unless a rule made it one. Returns `false` if not found.
    fn set_transfer(
        &self,
        id: Uuid,
        user_id: Uuid,
        account_id: Uuid,
        rule_id: Option<Uuid>,
    ) -> impl std::future::Future<Output = AppResult<bool>> + Send;

    /// Stop an operation of the user, and the operation it is paired with, being transfers.
    /// Returns `false` if not found.
    fn clear_transfer(
        &self,
        id: Uuid,
        user_id: Uuid,
    ) -> impl std::future::Future<Output = AppResult<bool>> + Send;

    /// Pair a transfer of the user with the operation on the other side, when the other
    /// account receives operations: `counterpart_id` when given, an operation of the other
    /// account of opposite amount and not split; else the closest by date among the transfers
    /// of the other account with this one, of opposite amount within
    /// [`TRANSFER_PAIRING_DAYS`] days and not paired yet, so that only what was recognized as a
    /// transfer on both sides is paired. Both become each other's transfer, without category
    /// nor budget link, and a previous pairing is undone. Returns the counterpart, `None` when
    /// there is none.
    fn pair_transfer(
        &self,
        id: Uuid,
        user_id: Uuid,
        counterpart_id: Option<Uuid>,
    ) -> impl std::future::Future<Output = AppResult<Option<Uuid>>> + Send;

    /// Fetch the non-ignored amounts whose accounting date falls in `[month_start, month_end]`,
    /// joining budget type from the budgets table. A split operation yields one row per split
    /// instead of a row for itself. Backs both the summary and the forecast.
    fn list_for_summary(
        &self,
        user_id: Uuid,
        month_start: NaiveDate,
        month_end: NaiveDate,
    ) -> impl std::future::Future<Output = AppResult<Vec<SummaryRow>>> + Send;

    /// Totals per effective category of the non-ignored amounts whose accounting date falls in
    /// `[from, to]`, a split operation counting through its parts. Transfers and amounts linked
    /// to a savings budget are left out: they are neither income nor expenses.
    /// A category that nets its totals reports its net sum, as income or expense by its sign.
    fn category_totals(
        &self,
        user_id: Uuid,
        from: NaiveDate,
        to: NaiveDate,
    ) -> impl std::future::Future<Output = AppResult<Vec<CategoryTotal>>> + Send;
}

/// Days between the two sides of a transfer for them to be paired automatically.
pub const TRANSFER_PAIRING_DAYS: i32 = 5;

/// PostgreSQL-backed operation repository.
#[derive(Clone)]
pub struct PgOperationRepository {
    pool: PgPool,
}

impl PgOperationRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

/// Columns read into an [`Operation`], from `operations o`.
const OPERATION_COLUMNS: &str = "o.id, o.user_id, o.account_id, o.amount, o.date, o.effective_date, o.label, \
     o.budget_link_type, o.budget_link_id, o.ignored, o.ignore_rule_id, o.category_id, \
     (SELECT b.category_id FROM budgets b WHERE b.id = o.budget_link_id) AS budget_category_id, \
     o.transfer_account_id, o.transfer_rule_id, o.transfer_operation_id, \
     (SELECT ta.kind FROM accounts ta WHERE ta.id = o.transfer_account_id) AS transfer_account_kind";

/// Accounting date of an operation `o`.
const OPERATION_DATE: &str = "COALESCE(o.effective_date, o.date)";

/// Accounting date of a split part `s` of the operation `o`.
const SPLIT_DATE: &str = "COALESCE(s.effective_date, o.effective_date, o.date)";

/// Effective category of an unsplit operation `o`.
const OPERATION_CATEGORY: &str = "COALESCE(o.category_id, \
     (SELECT b.category_id FROM budgets b WHERE b.id = o.budget_link_id))";

/// Effective category of a split part `s`.
const SPLIT_CATEGORY: &str =
    "COALESCE(s.category_id, (SELECT b.category_id FROM budgets b WHERE b.id = s.budget_id))";

/// Whether the transfer `o` puts money on a savings account, the only one with a budget link.
const TO_SAVINGS: &str = "o.amount < 0 \
     AND (SELECT ta.kind FROM accounts ta WHERE ta.id = o.transfer_account_id) = 'savings'";

/// Whether budget `b` is a savings budget the transfer `o` may count towards: one sending its
/// money to the transfer's account, or to no account in particular.
const SAVINGS_BUDGET_OF_TRANSFER: &str = "b.budget_type = 'savings' \
     AND (b.account_id IS NULL OR b.account_id = o.transfer_account_id)";

/// Makes the operations `o` its `WHERE` clause appended to it selects stop being transfers.
const CLEAR_TRANSFERS: &str = "UPDATE operations o \
     SET transfer_account_id = NULL, transfer_rule_id = NULL, transfer_operation_id = NULL";

/// Unpairs the operations `o` its `WHERE` clause appended to it selects: a transfer a rule
/// recognized stays one, waiting for another other side; any other stops being a transfer.
const UNPAIR_TRANSFERS: &str = "UPDATE operations o \
     SET transfer_operation_id = NULL, \
         transfer_account_id = CASE WHEN o.transfer_rule_id IS NULL THEN NULL \
                                    ELSE o.transfer_account_id END";

/// `AND` clause keeping an unsplit operation `o` whose `operation_test` holds, and a split one
/// with a part `s` whose `split_test` holds.
fn whole_or_any_part(operation_test: &str, split_test: &str) -> String {
    format!(
        "AND CASE WHEN EXISTS (SELECT 1 FROM operation_splits s WHERE s.operation_id = o.id)
             THEN EXISTS (SELECT 1 FROM operation_splits s
                          WHERE s.operation_id = o.id AND {split_test})
             ELSE {operation_test}
         END"
    )
}

/// Filters shared by the listing and its totals, binding `$1` to `$11` as [`bind_list_filters`]
/// does.
fn list_filters_sql(params: &ListOperationsParams) -> String {
    let ignored = match params.ignored {
        IgnoredFilter::Excluded => "AND o.ignored = FALSE",
        IgnoredFilter::Included => "",
        IgnoredFilter::Only => "AND o.ignored = TRUE",
    };
    let transfers = match params.transfers {
        TransferFilter::Included => "",
        TransferFilter::Excluded => "AND o.transfer_account_id IS NULL",
        TransferFilter::Only => "AND o.transfer_account_id IS NOT NULL",
    };
    let direction = match params.direction {
        None => "",
        Some(OperationDirection::Expense) => "AND o.amount < 0",
        Some(OperationDirection::Income) => "AND o.amount > 0",
    };
    let category = if params.category.is_empty() {
        String::new()
    } else {
        let test = |expr: &str| {
            let null = if params.category.uncategorized {
                format!(" OR {expr} IS NULL")
            } else {
                String::new()
            };
            format!("({expr} = ANY($6){null})")
        };
        whole_or_any_part(&test(OPERATION_CATEGORY), &test(SPLIT_CATEGORY))
    };
    let budget = if params.budget_ids.is_empty() {
        String::new()
    } else {
        whole_or_any_part("o.budget_link_id = ANY($7)", "s.budget_id = ANY($7)")
    };
    let in_range = |date: &str| {
        format!("($2::date IS NULL OR {date} >= $2) AND ($3::date IS NULL OR {date} <= $3)")
    };
    let dates = whole_or_any_part(&in_range(OPERATION_DATE), &in_range(SPLIT_DATE));
    format!(
        "WHERE o.user_id = $1
           {dates}
           AND ($4::text IS NULL OR LOWER(o.label) LIKE $4)
           AND ($5::numeric IS NULL OR o.amount = $5)
           AND ($8::numeric IS NULL OR ABS(o.amount) >= $8)
           AND ($9::numeric IS NULL OR ABS(o.amount) <= $9)
           AND (cardinality($10::uuid[]) = 0 OR o.account_id = ANY($10))
           AND (cardinality($11::uuid[]) = 0 OR o.transfer_account_id = ANY($11))
           {ignored}
           {transfers}
           {direction}
           {category}
           {budget}"
    )
}

fn bind_list_filters<'q>(
    query: sqlx::query::Query<'q, sqlx::Postgres, sqlx::postgres::PgArguments>,
    user_id: Uuid,
    params: &'q ListOperationsParams,
) -> sqlx::query::Query<'q, sqlx::Postgres, sqlx::postgres::PgArguments> {
    query
        .bind(user_id)
        .bind(params.date_from)
        .bind(params.date_to)
        .bind(params.label_filter.as_deref())
        .bind(params.amount)
        .bind(&params.category.category_ids)
        .bind(&params.budget_ids)
        .bind(params.amount_min)
        .bind(params.amount_max)
        .bind(&params.account_ids)
        .bind(&params.transfer_account_ids)
}

/// Build a `BudgetLink` from the raw database columns.
fn budget_link_from_cols(link_type: &str, budget_id: Option<Uuid>) -> BudgetLink {
    match link_type {
        "manual" => BudgetLink::Manual {
            budget_id: budget_id.unwrap_or_default(),
        },
        "auto" => BudgetLink::Auto {
            budget_id: budget_id.unwrap_or_default(),
        },
        _ => BudgetLink::Unlinked,
    }
}

/// Map a database row to an `Operation`.
fn row_to_operation(row: &sqlx::postgres::PgRow) -> AppResult<Operation> {
    let link_type: &str = row.try_get("budget_link_type").unwrap_or("unlinked");
    let link_id: Option<Uuid> = row.try_get("budget_link_id").unwrap_or(None);
    Ok(Operation {
        id: row.try_get("id")?,
        user_id: row.try_get("user_id")?,
        account_id: row.try_get("account_id")?,
        amount: row.try_get("amount")?,
        date: row.try_get("date")?,
        effective_date: row.try_get("effective_date").unwrap_or(None),
        label: row.try_get("label")?,
        budget_link: budget_link_from_cols(link_type, link_id),
        ignored: row.try_get("ignored").unwrap_or(false),
        ignore_rule_id: row.try_get("ignore_rule_id")?,
        category_id: row.try_get("category_id")?,
        budget_category_id: row.try_get("budget_category_id")?,
        transfer: transfer_from_row(row)?,
        splits: Vec::new(),
    })
}

/// The transfer read from the `transfer_*` columns of [`OPERATION_COLUMNS`].
fn transfer_from_row(row: &sqlx::postgres::PgRow) -> AppResult<Option<Transfer>> {
    let account_id: Option<Uuid> = row.try_get("transfer_account_id")?;
    let kind: Option<&str> = row.try_get("transfer_account_kind")?;
    let (Some(account_id), Some(kind)) = (account_id, kind) else {
        return Ok(None);
    };
    Ok(Some(Transfer {
        account_id,
        account_kind: kind.parse().map_err(AppError::Internal)?,
        rule_id: row.try_get("transfer_rule_id")?,
        operation_id: row.try_get("transfer_operation_id")?,
    }))
}

/// Fill in the splits of the given operations with a single query.
async fn attach_splits(pool: &PgPool, ops: &mut [Operation]) -> AppResult<()> {
    if ops.is_empty() {
        return Ok(());
    }
    let ids: Vec<Uuid> = ops.iter().map(|op| op.id).collect();
    let rows = sqlx::query(
        "SELECT s.id, s.operation_id, s.amount, s.effective_date, s.budget_id, s.category_id,
                (SELECT b.category_id FROM budgets b WHERE b.id = s.budget_id) AS budget_category_id
         FROM operation_splits s
         WHERE s.operation_id = ANY($1) ORDER BY s.operation_id, s.position",
    )
    .bind(&ids)
    .fetch_all(pool)
    .await?;

    let mut by_operation: HashMap<Uuid, Vec<OperationSplit>> = HashMap::new();
    for row in &rows {
        by_operation
            .entry(row.try_get("operation_id")?)
            .or_default()
            .push(OperationSplit {
                id: row.try_get("id")?,
                amount: row.try_get("amount")?,
                effective_date: row.try_get("effective_date")?,
                budget_id: row.try_get("budget_id")?,
                category_id: row.try_get("category_id")?,
                budget_category_id: row.try_get("budget_category_id")?,
            });
    }
    for op in ops {
        if let Some(splits) = by_operation.remove(&op.id) {
            op.splits = splits;
        }
    }
    Ok(())
}

/// Make the operations `a` and `b` each other's transfer, without category nor budget link,
/// undoing the pairings either had before.
async fn link_halves(conn: &mut sqlx::PgConnection, a: Uuid, b: Uuid) -> AppResult<()> {
    sqlx::query(AssertSqlSafe(format!(
        "{UNPAIR_TRANSFERS} WHERE o.transfer_operation_id IN ($1, $2) AND o.id NOT IN ($1, $2)"
    )))
    .bind(a)
    .bind(b)
    .execute(&mut *conn)
    .await?;
    sqlx::query(
        "UPDATE operations o
         SET transfer_account_id = other.account_id, transfer_operation_id = other.id,
             transfer_rule_id = CASE WHEN o.transfer_account_id = other.account_id
                                     THEN o.transfer_rule_id END,
             category_id = NULL, budget_link_type = 'unlinked', budget_link_id = NULL
         FROM operations other
         WHERE (o.id = $1 AND other.id = $2) OR (o.id = $2 AND other.id = $1)",
    )
    .bind(a)
    .bind(b)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

impl OperationRepository for PgOperationRepository {
    async fn find_by_id(&self, id: Uuid, user_id: Uuid) -> AppResult<Operation> {
        let row = sqlx::query(AssertSqlSafe(format!(
            "SELECT {OPERATION_COLUMNS} FROM operations o WHERE o.id = $1 AND o.user_id = $2"
        )))
        .bind(id)
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await?
        .ok_or(AppError::NotFound)?;

        let mut ops = [row_to_operation(&row)?];
        attach_splits(&self.pool, &mut ops).await?;
        let [op] = ops;
        Ok(op)
    }

    async fn list(
        &self,
        user_id: Uuid,
        params: &ListOperationsParams,
    ) -> AppResult<(Vec<Operation>, OperationTotals)> {
        let filters = list_filters_sql(params);
        let sql = format!(
            "SELECT {OPERATION_COLUMNS} FROM operations o
             {filters}
             ORDER BY {sort_col} {sort_dir}, o.id DESC
             LIMIT $12 OFFSET $13",
            sort_col = params.sort.as_sql(),
            sort_dir = params.order.as_sql(),
        );
        let rows = bind_list_filters(sqlx::query(AssertSqlSafe(sql)), user_id, params)
            .bind(params.limit)
            .bind(params.offset)
            .fetch_all(&self.pool)
            .await?;

        let totals_sql = format!(
            "SELECT COUNT(*) AS count,
                    COALESCE(SUM(o.amount) FILTER (WHERE o.amount > 0), 0) AS income,
                    COALESCE(SUM(o.amount) FILTER (WHERE o.amount < 0), 0) AS expense,
                    MIN({OPERATION_DATE}) AS first_date,
                    MAX({OPERATION_DATE}) AS last_date
             FROM operations o {filters}"
        );
        let totals_row = bind_list_filters(sqlx::query(AssertSqlSafe(totals_sql)), user_id, params)
            .fetch_one(&self.pool)
            .await?;
        let totals = OperationTotals {
            count: totals_row.try_get("count")?,
            income: totals_row.try_get("income")?,
            expense: totals_row.try_get("expense")?,
            first_date: totals_row.try_get("first_date")?,
            last_date: totals_row.try_get("last_date")?,
        };

        let mut ops = rows
            .iter()
            .map(row_to_operation)
            .collect::<AppResult<Vec<_>>>()?;
        attach_splits(&self.pool, &mut ops).await?;

        Ok((ops, totals))
    }

    async fn insert(&self, id: Uuid, user_id: Uuid, operation: &NewOperation) -> AppResult<()> {
        sqlx::query(
            "INSERT INTO operations (id, user_id, account_id, amount, date, effective_date, label) \
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(id)
        .bind(user_id)
        .bind(operation.account_id)
        .bind(operation.amount)
        .bind(operation.date)
        .bind(operation.effective_date)
        .bind(&operation.label)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn update(
        &self,
        id: Uuid,
        user_id: Uuid,
        amount: Decimal,
        date: NaiveDate,
        effective_date: Option<NaiveDate>,
        label: &str,
    ) -> AppResult<bool> {
        let affected = sqlx::query(
            "UPDATE operations SET amount = $1, date = $2, effective_date = $3, label = $4
             WHERE id = $5 AND user_id = $6",
        )
        .bind(amount)
        .bind(date)
        .bind(effective_date)
        .bind(label)
        .bind(id)
        .bind(user_id)
        .execute(&self.pool)
        .await?
        .rows_affected();
        Ok(affected > 0)
    }

    async fn delete(&self, id: Uuid, user_id: Uuid) -> AppResult<bool> {
        let affected = sqlx::query("DELETE FROM operations WHERE id = $1 AND user_id = $2")
            .bind(id)
            .bind(user_id)
            .execute(&self.pool)
            .await?
            .rows_affected();
        Ok(affected > 0)
    }

    async fn set_budget_link(&self, id: Uuid, user_id: Uuid, link: &BudgetLink) -> AppResult<bool> {
        let (link_type, link_id) = budget_link_to_cols(link);
        let affected = sqlx::query(
            "UPDATE operations SET budget_link_type = $1, budget_link_id = $2
             WHERE id = $3 AND user_id = $4",
        )
        .bind(link_type)
        .bind(link_id)
        .bind(id)
        .bind(user_id)
        .execute(&self.pool)
        .await?
        .rows_affected();
        Ok(affected > 0)
    }

    async fn set_category(
        &self,
        id: Uuid,
        user_id: Uuid,
        category_id: Option<Uuid>,
    ) -> AppResult<bool> {
        let affected =
            sqlx::query("UPDATE operations SET category_id = $1 WHERE id = $2 AND user_id = $3")
                .bind(category_id)
                .bind(id)
                .bind(user_id)
                .execute(&self.pool)
                .await?
                .rows_affected();
        Ok(affected > 0)
    }

    async fn set_categories(
        &self,
        ids: &[Uuid],
        user_id: Uuid,
        category_id: Option<Uuid>,
    ) -> AppResult<u64> {
        let affected = sqlx::query(
            "UPDATE operations o SET category_id = $1
             WHERE o.id = ANY($2) AND o.user_id = $3 AND o.transfer_account_id IS NULL
               AND NOT EXISTS (SELECT 1 FROM operation_splits s WHERE s.operation_id = o.id)",
        )
        .bind(category_id)
        .bind(ids)
        .bind(user_id)
        .execute(&self.pool)
        .await?
        .rows_affected();
        Ok(affected)
    }

    async fn set_accounts(&self, ids: &[Uuid], user_id: Uuid, account_id: Uuid) -> AppResult<u64> {
        let mut tx = self.pool.begin().await?;
        // A transfer moved to another account no longer says where the money went.
        sqlx::query(AssertSqlSafe(format!(
            "{UNPAIR_TRANSFERS} WHERE o.user_id = $2
               AND o.transfer_operation_id = ANY($1) AND o.id <> ALL($1)"
        )))
        .bind(ids)
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
        sqlx::query(AssertSqlSafe(format!(
            "{CLEAR_TRANSFERS} WHERE o.user_id = $2 AND o.id = ANY($1)"
        )))
        .bind(ids)
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
        let affected = sqlx::query(
            "UPDATE operations SET account_id = $1 WHERE id = ANY($2) AND user_id = $3",
        )
        .bind(account_id)
        .bind(ids)
        .bind(user_id)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        tx.commit().await?;
        Ok(affected)
    }

    async fn set_auto_link(&self, op_id: Uuid, budget_id: Uuid) -> AppResult<()> {
        sqlx::query(AssertSqlSafe(format!(
            "UPDATE operations o SET budget_link_type = 'auto', budget_link_id = $1
             WHERE o.id = $2
               AND NOT EXISTS (SELECT 1 FROM operation_splits WHERE operation_id = $2)
               AND (o.transfer_account_id IS NULL
                    OR EXISTS (SELECT 1 FROM budgets b
                               WHERE b.id = $1 AND {SAVINGS_BUDGET_OF_TRANSFER})
                       AND {TO_SAVINGS})"
        )))
        .bind(budget_id)
        .bind(op_id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn list_all_for_user(&self, user_id: Uuid) -> AppResult<Vec<Operation>> {
        let rows = sqlx::query(AssertSqlSafe(format!(
            "SELECT {OPERATION_COLUMNS} FROM operations o WHERE o.user_id = $1"
        )))
        .bind(user_id)
        .fetch_all(&self.pool)
        .await?;

        let mut ops = rows
            .iter()
            .map(row_to_operation)
            .collect::<AppResult<Vec<_>>>()?;
        attach_splits(&self.pool, &mut ops).await?;
        Ok(ops)
    }

    async fn ignore_by_rule(&self, op_id: Uuid, rule_id: Uuid) -> AppResult<()> {
        sqlx::query(
            "UPDATE operations SET ignored = TRUE, ignore_rule_id = $2 \
             WHERE id = $1 AND ignored = FALSE",
        )
        .bind(op_id)
        .bind(rule_id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn set_ignored(&self, id: Uuid, user_id: Uuid, ignored: bool) -> AppResult<bool> {
        let affected = sqlx::query(
            "UPDATE operations SET ignored = $1, ignore_rule_id = NULL \
                 WHERE id = $2 AND user_id = $3",
        )
        .bind(ignored)
        .bind(id)
        .bind(user_id)
        .execute(&self.pool)
        .await?
        .rows_affected();
        Ok(affected > 0)
    }

    async fn fill_blank_label(
        &self,
        user_id: Uuid,
        account_id: Uuid,
        amount: Decimal,
        date: NaiveDate,
        label: &str,
    ) -> AppResult<bool> {
        let affected = sqlx::query(
            "UPDATE operations SET label = $5 WHERE id = (\
             SELECT id FROM operations WHERE user_id = $1 AND account_id = $2 \
             AND amount = $3 AND date = $4 AND btrim(label) = '' \
             ORDER BY id LIMIT 1 FOR UPDATE)",
        )
        .bind(user_id)
        .bind(account_id)
        .bind(amount)
        .bind(date)
        .bind(label)
        .execute(&self.pool)
        .await?
        .rows_affected();
        Ok(affected > 0)
    }

    async fn exists_by_fields(
        &self,
        user_id: Uuid,
        account_id: Uuid,
        amount: Decimal,
        date: NaiveDate,
        label: &str,
    ) -> AppResult<bool> {
        let row = sqlx::query(
            "SELECT EXISTS(SELECT 1 FROM operations WHERE user_id = $1 AND account_id = $2 \
             AND amount = $3 AND date = $4 AND label = $5) AS found",
        )
        .bind(user_id)
        .bind(account_id)
        .bind(amount)
        .bind(date)
        .bind(label)
        .fetch_one(&self.pool)
        .await?;
        Ok(row.try_get("found")?)
    }

    async fn replace_splits(
        &self,
        id: Uuid,
        user_id: Uuid,
        splits: &[NewOperationSplit],
    ) -> AppResult<bool> {
        let mut tx = self.pool.begin().await?;
        // Locking the row serialises concurrent replacements of the same operation's splits.
        let found = sqlx::query(
            "UPDATE operations
             SET budget_link_type = 'unlinked', budget_link_id = NULL, category_id = NULL
             WHERE id = $1 AND user_id = $2",
        )
        .bind(id)
        .bind(user_id)
        .execute(&mut *tx)
        .await?
        .rows_affected()
            > 0;
        if !found {
            return Ok(false);
        }

        sqlx::query("DELETE FROM operation_splits WHERE operation_id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        for (position, split) in (0_i32..).zip(splits) {
            sqlx::query(
                "INSERT INTO operation_splits
                     (operation_id, position, amount, effective_date, budget_id, category_id)
                 VALUES ($1, $2, $3, $4, $5, $6)",
            )
            .bind(id)
            .bind(position)
            .bind(split.amount)
            .bind(split.effective_date)
            .bind(split.budget_id)
            .bind(split.category_id)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(true)
    }

    async fn clear_splits(&self, id: Uuid, user_id: Uuid) -> AppResult<bool> {
        let row = sqlx::query(
            "WITH owned AS (SELECT id FROM operations WHERE id = $1 AND user_id = $2),
                  removed AS (
                      DELETE FROM operation_splits
                      WHERE operation_id IN (SELECT id FROM owned)
                  )
             SELECT EXISTS(SELECT 1 FROM owned) AS found",
        )
        .bind(id)
        .bind(user_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(row.try_get("found")?)
    }

    async fn set_transfer(
        &self,
        id: Uuid,
        user_id: Uuid,
        account_id: Uuid,
        rule_id: Option<Uuid>,
    ) -> AppResult<bool> {
        // Only money put on a savings account keeps its link, and to a savings budget only.
        let keeps_budget = "o.amount < 0
             AND (SELECT a.kind FROM accounts a WHERE a.id = $3) = 'savings'
             AND EXISTS (SELECT 1 FROM budgets b WHERE b.id = o.budget_link_id
                         AND b.budget_type = 'savings'
                         AND (b.account_id IS NULL OR b.account_id = $3))";
        let mut tx = self.pool.begin().await?;
        sqlx::query(AssertSqlSafe(format!(
            "{UNPAIR_TRANSFERS} WHERE o.transfer_operation_id = $1 AND o.user_id = $2"
        )))
        .bind(id)
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
        let found = sqlx::query(AssertSqlSafe(format!(
            "UPDATE operations o
             SET transfer_account_id = $3, transfer_rule_id = $4, transfer_operation_id = NULL,
                 category_id = NULL,
                 budget_link_type = CASE WHEN {keeps_budget} THEN o.budget_link_type
                                         ELSE 'unlinked' END,
                 budget_link_id = CASE WHEN {keeps_budget} THEN o.budget_link_id END
             WHERE o.id = $1 AND o.user_id = $2
               AND NOT EXISTS (SELECT 1 FROM operation_splits s WHERE s.operation_id = o.id)"
        )))
        .bind(id)
        .bind(user_id)
        .bind(account_id)
        .bind(rule_id)
        .execute(&mut *tx)
        .await?
        .rows_affected()
            > 0;
        tx.commit().await?;
        Ok(found)
    }

    async fn clear_transfer(&self, id: Uuid, user_id: Uuid) -> AppResult<bool> {
        let row = sqlx::query(AssertSqlSafe(format!(
            "WITH owned AS (SELECT id FROM operations WHERE id = $1 AND user_id = $2),
                  cleared AS (
                      {CLEAR_TRANSFERS}
                      WHERE o.id IN (SELECT id FROM owned)
                         OR o.transfer_operation_id IN (SELECT id FROM owned)
                  )
             SELECT EXISTS(SELECT 1 FROM owned) AS found"
        )))
        .bind(id)
        .bind(user_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(row.try_get("found")?)
    }

    async fn pair_transfer(
        &self,
        id: Uuid,
        user_id: Uuid,
        counterpart_id: Option<Uuid>,
    ) -> AppResult<Option<Uuid>> {
        let mut tx = self.pool.begin().await?;
        let row = sqlx::query(
            "SELECT c.id FROM operations o
             JOIN accounts ta ON ta.id = o.transfer_account_id
                             AND ta.kind = 'checking' AND ta.imported
             JOIN operations c ON c.account_id = ta.id AND c.user_id = o.user_id
                              AND c.amount = -o.amount
             WHERE o.id = $1 AND o.user_id = $2
               AND ($3::uuid IS NULL OR c.id = $3)
               AND ($3::uuid IS NOT NULL OR ABS(c.date - o.date) <= $4)
               AND (c.transfer_account_id IS NULL AND $3::uuid IS NOT NULL
                    OR c.transfer_account_id = o.account_id)
               AND ($3::uuid IS NOT NULL OR c.transfer_operation_id IS NULL
                    OR c.transfer_operation_id = o.id)
               AND NOT EXISTS (SELECT 1 FROM operation_splits s WHERE s.operation_id = c.id)
             ORDER BY ABS(c.date - o.date), c.transfer_account_id IS NULL, c.id
             LIMIT 1",
        )
        .bind(id)
        .bind(user_id)
        .bind(counterpart_id)
        .bind(TRANSFER_PAIRING_DAYS)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        let counterpart: Uuid = row.try_get("id")?;
        link_halves(&mut tx, id, counterpart).await?;
        tx.commit().await?;
        Ok(Some(counterpart))
    }

    async fn list_for_summary(
        &self,
        user_id: Uuid,
        month_start: NaiveDate,
        month_end: NaiveDate,
    ) -> AppResult<Vec<SummaryRow>> {
        let rows = sqlx::query(AssertSqlSafe(format!(
            "SELECT o.account_id, o.amount, {OPERATION_DATE} AS accounting_date,
                    o.budget_link_type, o.budget_link_id AS budget_id, b.budget_type,
                    ta.kind AS transfer_account_kind
             FROM operations o
             LEFT JOIN budgets b ON b.id = o.budget_link_id
             LEFT JOIN accounts ta ON ta.id = o.transfer_account_id
             WHERE o.user_id = $1
               AND {OPERATION_DATE} BETWEEN $2 AND $3
               AND o.ignored = FALSE
               AND NOT EXISTS (SELECT 1 FROM operation_splits s WHERE s.operation_id = o.id)
             UNION ALL
             SELECT o.account_id, s.amount, {SPLIT_DATE},
                    CASE WHEN s.budget_id IS NULL THEN 'unlinked' ELSE 'manual' END,
                    s.budget_id, b.budget_type, NULL
             FROM operation_splits s
             JOIN operations o ON o.id = s.operation_id
             LEFT JOIN budgets b ON b.id = s.budget_id
             WHERE o.user_id = $1
               AND {SPLIT_DATE} BETWEEN $2 AND $3
               AND o.ignored = FALSE"
        )))
        .bind(user_id)
        .bind(month_start)
        .bind(month_end)
        .fetch_all(&self.pool)
        .await?;

        Ok(rows
            .iter()
            .map(|r| {
                Ok(SummaryRow {
                    account_id: r.try_get("account_id")?,
                    amount: r.try_get("amount")?,
                    date: r.try_get("accounting_date")?,
                    budget_link_type: r.try_get("budget_link_type")?,
                    budget_id: r.try_get("budget_id")?,
                    budget_type: r.try_get("budget_type")?,
                    transfer_account_kind: r.try_get("transfer_account_kind")?,
                })
            })
            .collect::<Result<_, sqlx::Error>>()?)
    }

    async fn category_totals(
        &self,
        user_id: Uuid,
        from: NaiveDate,
        to: NaiveDate,
    ) -> AppResult<Vec<CategoryTotal>> {
        let rows = sqlx::query(AssertSqlSafe(format!(
            "WITH amounts AS (
                 SELECT o.amount, {OPERATION_CATEGORY} AS category_id
                 FROM operations o
                 LEFT JOIN budgets b ON b.id = o.budget_link_id
                 WHERE o.user_id = $1
                   AND {OPERATION_DATE} BETWEEN $2 AND $3
                   AND o.ignored = FALSE
                   AND b.budget_type IS DISTINCT FROM 'savings'
                   AND o.transfer_account_id IS NULL
                   AND NOT EXISTS (SELECT 1 FROM operation_splits s WHERE s.operation_id = o.id)
                 UNION ALL
                 SELECT s.amount, {SPLIT_CATEGORY}
                 FROM operation_splits s
                 JOIN operations o ON o.id = s.operation_id
                 LEFT JOIN budgets b ON b.id = s.budget_id
                 WHERE o.user_id = $1
                   AND {SPLIT_DATE} BETWEEN $2 AND $3
                   AND o.ignored = FALSE
                   AND b.budget_type IS DISTINCT FROM 'savings'
             )
             SELECT a.category_id,
                    CASE WHEN c.net_totals THEN GREATEST(SUM(a.amount), 0)
                         ELSE COALESCE(SUM(a.amount) FILTER (WHERE a.amount > 0), 0)
                    END AS income,
                    CASE WHEN c.net_totals THEN LEAST(SUM(a.amount), 0)
                         ELSE COALESCE(SUM(a.amount) FILTER (WHERE a.amount < 0), 0)
                    END AS expense
             FROM amounts a
             LEFT JOIN categories c ON c.id = a.category_id
             GROUP BY a.category_id, c.net_totals
             ORDER BY expense, income DESC"
        )))
        .bind(user_id)
        .bind(from)
        .bind(to)
        .fetch_all(&self.pool)
        .await?;

        Ok(rows
            .iter()
            .map(|r| {
                Ok(CategoryTotal {
                    category_id: r.try_get("category_id")?,
                    income: r.try_get("income")?,
                    expense: r.try_get("expense")?,
                })
            })
            .collect::<Result<_, sqlx::Error>>()?)
    }
}

/// Convert a `BudgetLink` to the (link_type, link_id) pair stored in the database.
fn budget_link_to_cols(link: &BudgetLink) -> (&'static str, Option<Uuid>) {
    match link {
        BudgetLink::Unlinked => ("unlinked", None),
        BudgetLink::Manual { budget_id } => ("manual", Some(*budget_id)),
        BudgetLink::Auto { budget_id } => ("auto", Some(*budget_id)),
    }
}

#[cfg(test)]
mod unit_tests {
    use super::*;

    #[test]
    fn budget_link_from_cols_unlinked() {
        assert_eq!(
            budget_link_from_cols("unlinked", None),
            BudgetLink::Unlinked
        );
    }

    #[test]
    fn budget_link_from_cols_unknown_defaults_to_unlinked() {
        assert_eq!(budget_link_from_cols("other", None), BudgetLink::Unlinked);
    }

    #[test]
    fn budget_link_from_cols_manual() {
        let id = Uuid::new_v4();
        assert_eq!(
            budget_link_from_cols("manual", Some(id)),
            BudgetLink::Manual { budget_id: id }
        );
    }

    #[test]
    fn budget_link_from_cols_auto() {
        let id = Uuid::new_v4();
        assert_eq!(
            budget_link_from_cols("auto", Some(id)),
            BudgetLink::Auto { budget_id: id }
        );
    }
}

#[cfg(test)]
mod integration_tests {
    use super::*;
    use crate::domain::last_day_of_month;
    use rust_decimal_macros::dec;
    use sqlx::PgPool;

    /// A user with one imported checking account sharing its id, so that the tests insert
    /// their operations with `user_id` as the account.
    async fn setup_user(pool: &PgPool) -> Uuid {
        let user_id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO users (id, username, password_hash, role) VALUES ($1, $2, $3, 'user')",
        )
        .bind(user_id)
        .bind(format!("user_{user_id}"))
        .bind("hash")
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO accounts (id, user_id, name, kind, imported) \
             VALUES ($1, $1, 'Main', 'checking', TRUE)",
        )
        .bind(user_id)
        .execute(pool)
        .await
        .unwrap();
        user_id
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn insert_and_find_by_id(pool: PgPool) {
        let repo = PgOperationRepository::new(pool.clone());
        let user_id = setup_user(&pool).await;
        let op_id = Uuid::new_v4();

        repo.insert(
            op_id,
            user_id,
            &NewOperation {
                account_id: user_id,
                amount: dec!(-50),
                date: NaiveDate::from_ymd_opt(2024, 1, 15).unwrap(),
                effective_date: None,
                label: "Groceries".to_string(),
            },
        )
        .await
        .unwrap();

        let op = repo.find_by_id(op_id, user_id).await.unwrap();
        assert_eq!(op.id, op_id);
        assert_eq!(op.label, "Groceries");
        assert_eq!(op.amount, dec!(-50));
        assert_eq!(op.budget_link, BudgetLink::Unlinked);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn find_by_id_wrong_user_returns_not_found(pool: PgPool) {
        let repo = PgOperationRepository::new(pool.clone());
        let user_id = setup_user(&pool).await;
        let other_user_id = setup_user(&pool).await;
        let op_id = Uuid::new_v4();

        repo.insert(
            op_id,
            user_id,
            &NewOperation {
                account_id: user_id,
                amount: dec!(-10),
                date: NaiveDate::from_ymd_opt(2024, 1, 1).unwrap(),
                effective_date: None,
                label: "Test".to_string(),
            },
        )
        .await
        .unwrap();

        let err = repo.find_by_id(op_id, other_user_id).await.unwrap_err();
        assert!(matches!(err, AppError::NotFound));
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn update_operation(pool: PgPool) {
        let repo = PgOperationRepository::new(pool.clone());
        let user_id = setup_user(&pool).await;
        let op_id = Uuid::new_v4();

        repo.insert(
            op_id,
            user_id,
            &NewOperation {
                account_id: user_id,
                amount: dec!(-100),
                date: NaiveDate::from_ymd_opt(2024, 1, 1).unwrap(),
                effective_date: None,
                label: "Original".to_string(),
            },
        )
        .await
        .unwrap();

        let found = repo
            .update(
                op_id,
                user_id,
                dec!(-200),
                NaiveDate::from_ymd_opt(2024, 2, 1).unwrap(),
                None,
                "Updated",
            )
            .await
            .unwrap();
        assert!(found);

        let op = repo.find_by_id(op_id, user_id).await.unwrap();
        assert_eq!(op.label, "Updated");
        assert_eq!(op.amount, dec!(-200));
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn update_nonexistent_returns_false(pool: PgPool) {
        let repo = PgOperationRepository::new(pool.clone());
        let user_id = setup_user(&pool).await;
        let found = repo
            .update(
                Uuid::new_v4(),
                user_id,
                dec!(-10),
                NaiveDate::from_ymd_opt(2024, 1, 1).unwrap(),
                None,
                "X",
            )
            .await
            .unwrap();
        assert!(!found);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn delete_operation(pool: PgPool) {
        let repo = PgOperationRepository::new(pool.clone());
        let user_id = setup_user(&pool).await;
        let op_id = Uuid::new_v4();

        repo.insert(
            op_id,
            user_id,
            &NewOperation {
                account_id: user_id,
                amount: dec!(-50),
                date: NaiveDate::from_ymd_opt(2024, 1, 1).unwrap(),
                effective_date: None,
                label: "ToDelete".to_string(),
            },
        )
        .await
        .unwrap();

        assert!(repo.delete(op_id, user_id).await.unwrap());
        assert!(!repo.delete(op_id, user_id).await.unwrap());
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn list_with_pagination(pool: PgPool) {
        let repo = PgOperationRepository::new(pool.clone());
        let user_id = setup_user(&pool).await;

        for i in 0..5i32 {
            repo.insert(
                Uuid::new_v4(),
                user_id,
                &NewOperation {
                    account_id: user_id,
                    amount: Decimal::from(i),
                    date: NaiveDate::from_ymd_opt(2024, 1, i as u32 + 1).unwrap(),
                    effective_date: None,
                    label: format!("Op {i}"),
                },
            )
            .await
            .unwrap();
        }

        let params = ListOperationsParams {
            sort: OperationSortField::Date,
            order: SortOrder::Asc,
            limit: 2,
            ..Default::default()
        };

        let (ops, totals) = repo.list(user_id, &params).await.unwrap();
        assert_eq!(totals.count, 5);
        assert_eq!(ops.len(), 2);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn list_sorts_by_effective_date_when_present(pool: PgPool) {
        let repo = PgOperationRepository::new(pool.clone());
        let user_id = setup_user(&pool).await;

        // Op A: date Jan 10, no effective_date → sorting key = Jan 10
        let id_a = Uuid::new_v4();
        repo.insert(
            id_a,
            user_id,
            &NewOperation {
                account_id: user_id,
                amount: dec!(-10),
                date: NaiveDate::from_ymd_opt(2024, 1, 10).unwrap(),
                effective_date: None,
                label: "A".to_string(),
            },
        )
        .await
        .unwrap();

        // Op B: date Jan 5, effective_date Jan 20 → sorting key = Jan 20
        let id_b = Uuid::new_v4();
        repo.insert(
            id_b,
            user_id,
            &NewOperation {
                account_id: user_id,
                amount: dec!(-20),
                date: NaiveDate::from_ymd_opt(2024, 1, 5).unwrap(),
                effective_date: Some(NaiveDate::from_ymd_opt(2024, 1, 20).unwrap()),
                label: "B".to_string(),
            },
        )
        .await
        .unwrap();

        // Op C: date Jan 15, no effective_date → sorting key = Jan 15
        let id_c = Uuid::new_v4();
        repo.insert(
            id_c,
            user_id,
            &NewOperation {
                account_id: user_id,
                amount: dec!(-30),
                date: NaiveDate::from_ymd_opt(2024, 1, 15).unwrap(),
                effective_date: None,
                label: "C".to_string(),
            },
        )
        .await
        .unwrap();

        let params = ListOperationsParams {
            sort: OperationSortField::Date,
            order: SortOrder::Asc,
            limit: 10,
            ..Default::default()
        };

        let (ops, _) = repo.list(user_id, &params).await.unwrap();
        assert_eq!(ops.len(), 3);
        // Ascending by COALESCE(effective_date, date): A (Jan 10), C (Jan 15), B (Jan 20)
        assert_eq!(ops[0].id, id_a);
        assert_eq!(ops[1].id, id_c);
        assert_eq!(ops[2].id, id_b);
    }

    async fn setup_budget(pool: &PgPool, user_id: Uuid, budget_type: &str) -> Uuid {
        let budget_id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO budgets (id, user_id, label, budget_type, kind_type) VALUES ($1, $2, $3, $4, 'occasional')",
        )
        .bind(budget_id)
        .bind(user_id)
        .bind(format!("budget_{budget_id}"))
        .bind(budget_type)
        .execute(pool)
        .await
        .unwrap();
        budget_id
    }

    async fn insert_op(repo: &PgOperationRepository, user_id: Uuid, amount: Decimal) -> Uuid {
        let op_id = Uuid::new_v4();
        repo.insert(
            op_id,
            user_id,
            &NewOperation {
                account_id: user_id,
                amount,
                date: NaiveDate::from_ymd_opt(2024, 3, 10).unwrap(),
                effective_date: None,
                label: "Cash withdrawal".to_string(),
            },
        )
        .await
        .unwrap();
        op_id
    }

    fn part(amount: Decimal, budget_id: Option<Uuid>) -> NewOperationSplit {
        NewOperationSplit {
            amount,
            effective_date: None,
            budget_id,
            category_id: None,
        }
    }

    fn split_amounts(op: &Operation) -> Vec<(Decimal, Option<Uuid>)> {
        op.splits.iter().map(|s| (s.amount, s.budget_id)).collect()
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn replace_splits_stores_parts_in_order_and_unlinks(pool: PgPool) {
        let repo = PgOperationRepository::new(pool.clone());
        let user_id = setup_user(&pool).await;
        let budget_id = setup_budget(&pool, user_id, "expense").await;
        let op_id = insert_op(&repo, user_id, dec!(-100)).await;
        repo.set_budget_link(op_id, user_id, &BudgetLink::Manual { budget_id })
            .await
            .unwrap();

        let parts = [
            part(dec!(-30), Some(budget_id)),
            part(dec!(-30), None),
            part(dec!(-40), Some(budget_id)),
        ];
        assert!(repo.replace_splits(op_id, user_id, &parts).await.unwrap());

        let op = repo.find_by_id(op_id, user_id).await.unwrap();
        assert_eq!(op.budget_link, BudgetLink::Unlinked);
        assert_eq!(
            split_amounts(&op),
            vec![
                (dec!(-30), Some(budget_id)),
                (dec!(-30), None),
                (dec!(-40), Some(budget_id)),
            ]
        );

        let replacement = [part(dec!(-99.5), None), part(dec!(-0.5), Some(budget_id))];
        assert!(
            repo.replace_splits(op_id, user_id, &replacement)
                .await
                .unwrap()
        );
        let op = repo.find_by_id(op_id, user_id).await.unwrap();
        assert_eq!(
            split_amounts(&op),
            vec![(dec!(-99.5), None), (dec!(-0.5), Some(budget_id))]
        );
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn replace_splits_of_other_users_operation_returns_false(pool: PgPool) {
        let repo = PgOperationRepository::new(pool.clone());
        let user_id = setup_user(&pool).await;
        let other_user_id = setup_user(&pool).await;
        let op_id = insert_op(&repo, user_id, dec!(-100)).await;

        let parts = [part(dec!(-50), None), part(dec!(-50), None)];
        assert!(
            !repo
                .replace_splits(op_id, other_user_id, &parts)
                .await
                .unwrap()
        );
        assert!(
            repo.find_by_id(op_id, user_id)
                .await
                .unwrap()
                .splits
                .is_empty()
        );
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn clear_splits_removes_parts_and_is_idempotent(pool: PgPool) {
        let repo = PgOperationRepository::new(pool.clone());
        let user_id = setup_user(&pool).await;
        let other_user_id = setup_user(&pool).await;
        let op_id = insert_op(&repo, user_id, dec!(-100)).await;
        let parts = [part(dec!(-50), None), part(dec!(-50), None)];
        repo.replace_splits(op_id, user_id, &parts).await.unwrap();

        assert!(!repo.clear_splits(op_id, other_user_id).await.unwrap());
        assert!(repo.find_by_id(op_id, user_id).await.unwrap().is_split());

        assert!(repo.clear_splits(op_id, user_id).await.unwrap());
        assert!(!repo.find_by_id(op_id, user_id).await.unwrap().is_split());
        assert!(repo.clear_splits(op_id, user_id).await.unwrap());
        assert!(!repo.clear_splits(Uuid::new_v4(), user_id).await.unwrap());
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn splits_are_listed_with_their_operations(pool: PgPool) {
        let repo = PgOperationRepository::new(pool.clone());
        let user_id = setup_user(&pool).await;
        let split_id = insert_op(&repo, user_id, dec!(-100)).await;
        let plain_id = insert_op(&repo, user_id, dec!(-5)).await;
        let parts = [part(dec!(-60), None), part(dec!(-40), None)];
        repo.replace_splits(split_id, user_id, &parts)
            .await
            .unwrap();

        let all = repo.list_all_for_user(user_id).await.unwrap();
        let split = all.iter().find(|op| op.id == split_id).unwrap();
        let plain = all.iter().find(|op| op.id == plain_id).unwrap();
        assert_eq!(
            split_amounts(split),
            vec![(dec!(-60), None), (dec!(-40), None)]
        );
        assert!(plain.splits.is_empty());

        let params = ListOperationsParams {
            amount: Some(dec!(-100)),
            sort: OperationSortField::Date,
            order: SortOrder::Asc,
            limit: 10,
            ..Default::default()
        };
        let (ops, _) = repo.list(user_id, &params).await.unwrap();
        assert_eq!(ops.len(), 1);
        assert_eq!(ops[0].splits.len(), 2);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn deleting_a_budget_unassigns_its_split_parts(pool: PgPool) {
        let repo = PgOperationRepository::new(pool.clone());
        let user_id = setup_user(&pool).await;
        let budget_id = setup_budget(&pool, user_id, "expense").await;
        let op_id = insert_op(&repo, user_id, dec!(-100)).await;
        let parts = [part(dec!(-60), Some(budget_id)), part(dec!(-40), None)];
        repo.replace_splits(op_id, user_id, &parts).await.unwrap();

        sqlx::query("DELETE FROM budgets WHERE id = $1")
            .bind(budget_id)
            .execute(&pool)
            .await
            .unwrap();

        let op = repo.find_by_id(op_id, user_id).await.unwrap();
        assert_eq!(
            split_amounts(&op),
            vec![(dec!(-60), None), (dec!(-40), None)]
        );
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn set_auto_link_leaves_split_operations_alone(pool: PgPool) {
        let repo = PgOperationRepository::new(pool.clone());
        let user_id = setup_user(&pool).await;
        let budget_id = setup_budget(&pool, user_id, "expense").await;
        let op_id = insert_op(&repo, user_id, dec!(-100)).await;
        let parts = [part(dec!(-50), None), part(dec!(-50), None)];
        repo.replace_splits(op_id, user_id, &parts).await.unwrap();

        repo.set_auto_link(op_id, budget_id).await.unwrap();

        let op = repo.find_by_id(op_id, user_id).await.unwrap();
        assert_eq!(op.budget_link, BudgetLink::Unlinked);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn list_for_summary_counts_split_parts_instead_of_their_operation(pool: PgPool) {
        let repo = PgOperationRepository::new(pool.clone());
        let user_id = setup_user(&pool).await;
        let expense_id = setup_budget(&pool, user_id, "expense").await;
        let savings_id = setup_budget(&pool, user_id, "savings").await;

        let plain_id = insert_op(&repo, user_id, dec!(-7)).await;
        repo.set_budget_link(
            plain_id,
            user_id,
            &BudgetLink::Manual {
                budget_id: expense_id,
            },
        )
        .await
        .unwrap();
        let split_id = insert_op(&repo, user_id, dec!(-100)).await;
        let parts = [
            part(dec!(-30), Some(expense_id)),
            part(dec!(-25), Some(savings_id)),
            part(dec!(-45), None),
        ];
        repo.replace_splits(split_id, user_id, &parts)
            .await
            .unwrap();
        let ignored_id = insert_op(&repo, user_id, dec!(-80)).await;
        let ignored_parts = [part(dec!(-40), Some(expense_id)), part(dec!(-40), None)];
        repo.replace_splits(ignored_id, user_id, &ignored_parts)
            .await
            .unwrap();
        repo.set_ignored(ignored_id, user_id, true).await.unwrap();

        let mut rows: Vec<(Decimal, String, Option<String>)> = repo
            .list_for_summary(
                user_id,
                NaiveDate::from_ymd_opt(2024, 3, 1).unwrap(),
                NaiveDate::from_ymd_opt(2024, 3, 31).unwrap(),
            )
            .await
            .unwrap()
            .into_iter()
            .map(|r| (r.amount, r.budget_link_type, r.budget_type))
            .collect();
        rows.sort();

        assert_eq!(
            rows,
            vec![
                (dec!(-45), "unlinked".to_string(), None),
                (dec!(-30), "manual".to_string(), Some("expense".to_string())),
                (dec!(-25), "manual".to_string(), Some("savings".to_string())),
                (dec!(-7), "manual".to_string(), Some("expense".to_string())),
            ]
        );

        let outside = repo
            .list_for_summary(
                user_id,
                NaiveDate::from_ymd_opt(2024, 4, 1).unwrap(),
                NaiveDate::from_ymd_opt(2024, 4, 30).unwrap(),
            )
            .await
            .unwrap();
        assert!(outside.is_empty());
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn split_parts_count_in_the_month_of_their_own_date(pool: PgPool) {
        let repo = PgOperationRepository::new(pool.clone());
        let user_id = setup_user(&pool).await;
        let food = setup_category(&pool, user_id, "Food").await;
        let budget_id = setup_budget(&pool, user_id, "expense").await;
        let april_5 = NaiveDate::from_ymd_opt(2024, 4, 5).unwrap();
        let op_id = insert_op(&repo, user_id, dec!(-100)).await;
        let parts = [
            part(dec!(-60), None),
            NewOperationSplit {
                effective_date: Some(april_5),
                category_id: Some(food),
                ..part(dec!(-40), Some(budget_id))
            },
        ];
        repo.replace_splits(op_id, user_id, &parts).await.unwrap();

        let op = repo.find_by_id(op_id, user_id).await.unwrap();
        let dates: Vec<_> = op.splits.iter().map(|s| s.effective_date).collect();
        assert_eq!(dates, [None, Some(april_5)]);

        let month = |m| {
            (
                NaiveDate::from_ymd_opt(2024, m, 1).unwrap(),
                last_day_of_month(2024, m).unwrap(),
            )
        };
        let summary = |m| {
            let (from, to) = month(m);
            let repo = &repo;
            async move {
                repo.list_for_summary(user_id, from, to)
                    .await
                    .unwrap()
                    .into_iter()
                    .map(|r| (r.amount, r.date))
                    .collect::<Vec<_>>()
            }
        };
        assert_eq!(
            summary(3).await,
            [(dec!(-60), NaiveDate::from_ymd_opt(2024, 3, 10).unwrap())]
        );
        assert_eq!(summary(4).await, [(dec!(-40), april_5)]);

        let (from, to) = month(4);
        assert_eq!(
            repo.category_totals(user_id, from, to).await.unwrap(),
            [CategoryTotal {
                category_id: Some(food),
                income: Decimal::ZERO,
                expense: dec!(-40),
            }]
        );

        for (m, expected) in [(3, vec![op_id]), (4, vec![op_id]), (5, vec![])] {
            let (from, to) = month(m);
            let params = ListOperationsParams {
                date_from: Some(from),
                date_to: Some(to),
                limit: 10,
                ..Default::default()
            };
            assert_eq!(listed_ids(&repo, user_id, params).await.0, expected);
        }
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn list_for_summary_reports_accounting_date_and_budget(pool: PgPool) {
        let repo = PgOperationRepository::new(pool.clone());
        let user_id = setup_user(&pool).await;
        let expense_id = setup_budget(&pool, user_id, "expense").await;

        // Dated in February, accounted in March through its effective date.
        let deferred_id = Uuid::new_v4();
        repo.insert(
            deferred_id,
            user_id,
            &NewOperation {
                account_id: user_id,
                amount: dec!(-12),
                date: NaiveDate::from_ymd_opt(2024, 2, 28).unwrap(),
                effective_date: NaiveDate::from_ymd_opt(2024, 3, 2),
                label: "Card".to_string(),
            },
        )
        .await
        .unwrap();
        repo.set_auto_link(deferred_id, expense_id).await.unwrap();
        let split_id = insert_op(&repo, user_id, dec!(-100)).await;
        let parts = [part(dec!(-60), Some(expense_id)), part(dec!(-40), None)];
        repo.replace_splits(split_id, user_id, &parts)
            .await
            .unwrap();

        let mut rows = repo
            .list_for_summary(
                user_id,
                NaiveDate::from_ymd_opt(2024, 3, 1).unwrap(),
                NaiveDate::from_ymd_opt(2024, 3, 31).unwrap(),
            )
            .await
            .unwrap();
        rows.sort_by_key(|r| r.amount);

        let march = |day| NaiveDate::from_ymd_opt(2024, 3, day).unwrap();
        assert_eq!(
            rows,
            vec![
                SummaryRow {
                    account_id: user_id,
                    amount: dec!(-60),
                    date: march(10),
                    budget_link_type: "manual".to_string(),
                    budget_id: Some(expense_id),
                    budget_type: Some("expense".to_string()),
                    transfer_account_kind: None,
                },
                SummaryRow {
                    account_id: user_id,
                    amount: dec!(-40),
                    date: march(10),
                    budget_link_type: "unlinked".to_string(),
                    budget_id: None,
                    budget_type: None,
                    transfer_account_kind: None,
                },
                SummaryRow {
                    account_id: user_id,
                    amount: dec!(-12),
                    date: march(2),
                    budget_link_type: "auto".to_string(),
                    budget_id: Some(expense_id),
                    budget_type: Some("expense".to_string()),
                    transfer_account_kind: None,
                },
            ]
        );
    }

    #[test]
    fn summary_row_category() {
        let row = |link: &str, budget_type: Option<&str>| SummaryRow {
            account_id: Uuid::nil(),
            amount: dec!(-1),
            date: NaiveDate::from_ymd_opt(2024, 1, 1).unwrap(),
            budget_link_type: link.to_string(),
            budget_id: None,
            budget_type: budget_type.map(str::to_string),
            transfer_account_kind: None,
        };
        let cases = [
            (row("unlinked", None), Some(SummaryCategory::Unbudgeted)),
            (
                row("manual", Some("savings")),
                Some(SummaryCategory::Budgeted(BudgetType::Savings)),
            ),
            (
                row("auto", Some("income")),
                Some(SummaryCategory::Budgeted(BudgetType::Income)),
            ),
            (row("manual", None), Some(SummaryCategory::Unbudgeted)),
            (
                row("auto", Some("bogus")),
                Some(SummaryCategory::Unbudgeted),
            ),
            (row("other", Some("expense")), None),
        ];
        for (r, expected) in cases {
            assert_eq!(r.category(), expected, "{r:?}");
        }
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn set_auto_link_updates_row(pool: PgPool) {
        let repo = PgOperationRepository::new(pool.clone());
        let user_id = setup_user(&pool).await;
        let op_id = Uuid::new_v4();
        let budget_id = Uuid::new_v4();

        // Insert a dummy budget so the FK is satisfied
        sqlx::query(
            "INSERT INTO budgets (id, user_id, label, budget_type, kind_type) VALUES ($1,$2,'B','expense','occasional')",
        )
        .bind(budget_id)
        .bind(user_id)
        .execute(&pool)
        .await
        .unwrap();

        repo.insert(
            op_id,
            user_id,
            &NewOperation {
                account_id: user_id,
                amount: dec!(-10),
                date: NaiveDate::from_ymd_opt(2024, 1, 1).unwrap(),
                effective_date: None,
                label: "Op".to_string(),
            },
        )
        .await
        .unwrap();

        repo.set_auto_link(op_id, budget_id).await.unwrap();

        let op = repo.find_by_id(op_id, user_id).await.unwrap();
        assert_eq!(op.budget_link, BudgetLink::Auto { budget_id });
    }

    async fn setup_category(pool: &PgPool, user_id: Uuid, name: &str) -> Uuid {
        sqlx::query_scalar(
            "INSERT INTO categories (user_id, name, color) VALUES ($1, $2, 'teal') RETURNING id",
        )
        .bind(user_id)
        .bind(name)
        .fetch_one(pool)
        .await
        .unwrap()
    }

    async fn set_budget_category(pool: &PgPool, budget_id: Uuid, category_id: Uuid) {
        sqlx::query("UPDATE budgets SET category_id = $1 WHERE id = $2")
            .bind(category_id)
            .bind(budget_id)
            .execute(pool)
            .await
            .unwrap();
    }

    fn category_params(category_ids: &[Uuid], uncategorized: bool) -> ListOperationsParams {
        ListOperationsParams {
            category: CategoryFilter {
                category_ids: category_ids.to_vec(),
                uncategorized,
            },
            ..sorted_params()
        }
    }

    fn sorted_params() -> ListOperationsParams {
        ListOperationsParams {
            sort: OperationSortField::Amount,
            order: SortOrder::Asc,
            limit: 10,
            ..Default::default()
        }
    }

    async fn listed_ids(
        repo: &PgOperationRepository,
        user_id: Uuid,
        params: ListOperationsParams,
    ) -> (Vec<Uuid>, i64) {
        let (ops, totals) = repo.list(user_id, &params).await.unwrap();
        (ops.into_iter().map(|op| op.id).collect(), totals.count)
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn own_category_takes_precedence_over_the_budgets(pool: PgPool) {
        let repo = PgOperationRepository::new(pool.clone());
        let user_id = setup_user(&pool).await;
        let food = setup_category(&pool, user_id, "Food").await;
        let fun = setup_category(&pool, user_id, "Fun").await;
        let budget_id = setup_budget(&pool, user_id, "expense").await;
        set_budget_category(&pool, budget_id, food).await;
        let op_id = insert_op(&repo, user_id, dec!(-10)).await;
        repo.set_budget_link(op_id, user_id, &BudgetLink::Manual { budget_id })
            .await
            .unwrap();

        let op = repo.find_by_id(op_id, user_id).await.unwrap();
        assert_eq!(op.category_id, None);
        assert_eq!(op.effective_category_id(), Some(food));

        assert!(repo.set_category(op_id, user_id, Some(fun)).await.unwrap());
        let op = repo.find_by_id(op_id, user_id).await.unwrap();
        assert_eq!(op.category_id, Some(fun));
        assert_eq!(op.effective_category_id(), Some(fun));

        assert!(repo.set_category(op_id, user_id, None).await.unwrap());
        let op = repo.find_by_id(op_id, user_id).await.unwrap();
        assert_eq!(op.effective_category_id(), Some(food));
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn set_category_of_other_users_operation_returns_false(pool: PgPool) {
        let repo = PgOperationRepository::new(pool.clone());
        let user_id = setup_user(&pool).await;
        let other_id = setup_user(&pool).await;
        let category = setup_category(&pool, user_id, "Food").await;
        let op_id = insert_op(&repo, user_id, dec!(-10)).await;

        assert!(
            !repo
                .set_category(op_id, other_id, Some(category))
                .await
                .unwrap()
        );
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn replace_splits_clears_own_category_and_stores_parts_ones(pool: PgPool) {
        let repo = PgOperationRepository::new(pool.clone());
        let user_id = setup_user(&pool).await;
        let food = setup_category(&pool, user_id, "Food").await;
        let fun = setup_category(&pool, user_id, "Fun").await;
        let budget_id = setup_budget(&pool, user_id, "expense").await;
        set_budget_category(&pool, budget_id, fun).await;
        let op_id = insert_op(&repo, user_id, dec!(-100)).await;
        repo.set_category(op_id, user_id, Some(food)).await.unwrap();

        let parts = [
            NewOperationSplit {
                category_id: Some(food),
                ..part(dec!(-60), None)
            },
            part(dec!(-40), Some(budget_id)),
        ];
        repo.replace_splits(op_id, user_id, &parts).await.unwrap();

        let op = repo.find_by_id(op_id, user_id).await.unwrap();
        assert_eq!(op.category_id, None);
        let effective: Vec<_> = op
            .splits
            .iter()
            .map(OperationSplit::effective_category_id)
            .collect();
        assert_eq!(effective, [Some(food), Some(fun)]);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn list_filters_by_effective_category_and_split_parts(pool: PgPool) {
        let repo = PgOperationRepository::new(pool.clone());
        let user_id = setup_user(&pool).await;
        let food = setup_category(&pool, user_id, "Food").await;
        let fun = setup_category(&pool, user_id, "Fun").await;
        let budget_id = setup_budget(&pool, user_id, "expense").await;
        set_budget_category(&pool, budget_id, food).await;

        let own = insert_op(&repo, user_id, dec!(-1)).await;
        repo.set_category(own, user_id, Some(food)).await.unwrap();
        let through_budget = insert_op(&repo, user_id, dec!(-2)).await;
        repo.set_budget_link(through_budget, user_id, &BudgetLink::Manual { budget_id })
            .await
            .unwrap();
        let overridden = insert_op(&repo, user_id, dec!(-3)).await;
        repo.set_budget_link(overridden, user_id, &BudgetLink::Manual { budget_id })
            .await
            .unwrap();
        repo.set_category(overridden, user_id, Some(fun))
            .await
            .unwrap();
        let none = insert_op(&repo, user_id, dec!(-4)).await;
        let split = insert_op(&repo, user_id, dec!(-100)).await;
        let parts = [
            NewOperationSplit {
                category_id: Some(fun),
                ..part(dec!(-60), None)
            },
            part(dec!(-40), None),
        ];
        repo.replace_splits(split, user_id, &parts).await.unwrap();

        assert_eq!(
            listed_ids(&repo, user_id, category_params(&[food], false)).await,
            (vec![through_budget, own], 2)
        );
        assert_eq!(
            listed_ids(&repo, user_id, category_params(&[fun], false)).await,
            (vec![split, overridden], 2)
        );
        assert_eq!(
            listed_ids(&repo, user_id, category_params(&[], true)).await,
            (vec![split, none], 2)
        );
        assert_eq!(
            listed_ids(&repo, user_id, category_params(&[food, fun], false)).await,
            (vec![split, overridden, through_budget, own], 4)
        );
        assert_eq!(
            listed_ids(&repo, user_id, category_params(&[food], true)).await,
            (vec![split, none, through_budget, own], 4)
        );
        assert_eq!(listed_ids(&repo, user_id, sorted_params()).await.1, 5);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn list_filters_by_ignored_flag(pool: PgPool) {
        let repo = PgOperationRepository::new(pool.clone());
        let user_id = setup_user(&pool).await;
        let ignored = insert_op(&repo, user_id, dec!(-1)).await;
        repo.set_ignored(ignored, user_id, true).await.unwrap();
        let kept = insert_op(&repo, user_id, dec!(-2)).await;

        let by_ignored = |ignored| ListOperationsParams {
            ignored,
            ..sorted_params()
        };
        assert_eq!(
            listed_ids(&repo, user_id, by_ignored(IgnoredFilter::Excluded)).await,
            (vec![kept], 1)
        );
        assert_eq!(
            listed_ids(&repo, user_id, by_ignored(IgnoredFilter::Included)).await,
            (vec![kept, ignored], 2)
        );
        assert_eq!(
            listed_ids(&repo, user_id, by_ignored(IgnoredFilter::Only)).await,
            (vec![ignored], 1)
        );
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn list_filters_by_budget_link_and_split_parts(pool: PgPool) {
        let repo = PgOperationRepository::new(pool.clone());
        let user_id = setup_user(&pool).await;
        let rent = setup_budget(&pool, user_id, "expense").await;
        let food = setup_budget(&pool, user_id, "expense").await;

        let linked = insert_op(&repo, user_id, dec!(-1)).await;
        repo.set_budget_link(linked, user_id, &BudgetLink::Manual { budget_id: rent })
            .await
            .unwrap();
        let other = insert_op(&repo, user_id, dec!(-2)).await;
        repo.set_budget_link(other, user_id, &BudgetLink::Manual { budget_id: food })
            .await
            .unwrap();
        insert_op(&repo, user_id, dec!(-3)).await;
        let split = insert_op(&repo, user_id, dec!(-100)).await;
        let parts = [part(dec!(-60), Some(rent)), part(dec!(-40), None)];
        repo.replace_splits(split, user_id, &parts).await.unwrap();

        let by_budgets = |budget_ids: Vec<Uuid>| ListOperationsParams {
            budget_ids,
            ..sorted_params()
        };
        assert_eq!(
            listed_ids(&repo, user_id, by_budgets(vec![rent])).await,
            (vec![split, linked], 2)
        );
        assert_eq!(
            listed_ids(&repo, user_id, by_budgets(vec![rent, food])).await,
            (vec![split, other, linked], 3)
        );
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn operations_move_to_another_account_of_their_owner_only(pool: PgPool) {
        let repo = PgOperationRepository::new(pool.clone());
        let user_id = setup_user(&pool).await;
        let other_user = setup_user(&pool).await;
        let joint = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO accounts (id, user_id, name, kind, imported) \
             VALUES ($1, $2, 'Joint', 'checking', TRUE)",
        )
        .bind(joint)
        .bind(user_id)
        .execute(&pool)
        .await
        .unwrap();
        let first = insert_op(&repo, user_id, dec!(-1)).await;
        let second = insert_op(&repo, user_id, dec!(-2)).await;
        let others = insert_op(&repo, other_user, dec!(-3)).await;

        assert_eq!(
            repo.set_accounts(&[first], other_user, joint)
                .await
                .unwrap(),
            0
        );
        assert!(
            repo.set_accounts(&[first], user_id, other_user)
                .await
                .is_err()
        );
        assert_eq!(
            repo.set_accounts(&[first, second, others], user_id, joint)
                .await
                .unwrap(),
            2
        );

        for op in [first, second] {
            assert_eq!(
                repo.find_by_id(op, user_id).await.unwrap().account_id,
                joint
            );
        }
        assert_ne!(
            repo.find_by_id(others, other_user)
                .await
                .unwrap()
                .account_id,
            joint
        );
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn list_filters_by_account(pool: PgPool) {
        let repo = PgOperationRepository::new(pool.clone());
        let user_id = setup_user(&pool).await;
        let joint = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO accounts (id, user_id, name, kind, imported) \
             VALUES ($1, $2, 'Joint', 'checking', TRUE)",
        )
        .bind(joint)
        .bind(user_id)
        .execute(&pool)
        .await
        .unwrap();
        let on_main = insert_op(&repo, user_id, dec!(-1)).await;
        let on_joint = insert_op(&repo, user_id, dec!(-2)).await;
        sqlx::query("UPDATE operations SET account_id = $1 WHERE id = $2")
            .bind(joint)
            .bind(on_joint)
            .execute(&pool)
            .await
            .unwrap();

        let by_accounts = |account_ids: Vec<Uuid>| ListOperationsParams {
            account_ids,
            ..sorted_params()
        };
        assert_eq!(
            listed_ids(&repo, user_id, by_accounts(vec![joint])).await,
            (vec![on_joint], 1)
        );
        assert_eq!(
            listed_ids(&repo, user_id, by_accounts(vec![user_id])).await,
            (vec![on_main], 1)
        );
        assert_eq!(listed_ids(&repo, user_id, by_accounts(vec![])).await.1, 2);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn set_categories_changes_the_users_unsplit_operations_only(pool: PgPool) {
        let repo = PgOperationRepository::new(pool.clone());
        let user_id = setup_user(&pool).await;
        let other_user = setup_user(&pool).await;
        let food = setup_category(&pool, user_id, "Food").await;
        let first = insert_op(&repo, user_id, dec!(-1)).await;
        let second = insert_op(&repo, user_id, dec!(-2)).await;
        let others = insert_op(&repo, other_user, dec!(-3)).await;
        let split = insert_op(&repo, user_id, dec!(-100)).await;
        let parts = [part(dec!(-60), None), part(dec!(-40), None)];
        repo.replace_splits(split, user_id, &parts).await.unwrap();
        let ids = [first, second, others, split];

        assert_eq!(
            repo.set_categories(&ids, user_id, Some(food))
                .await
                .unwrap(),
            2
        );
        for op in [first, second] {
            assert_eq!(
                repo.find_by_id(op, user_id).await.unwrap().category_id,
                Some(food)
            );
        }
        assert_eq!(
            repo.find_by_id(split, user_id).await.unwrap().category_id,
            None
        );
        assert_eq!(
            repo.find_by_id(others, other_user)
                .await
                .unwrap()
                .category_id,
            None
        );

        assert_eq!(repo.set_categories(&ids, user_id, None).await.unwrap(), 2);
        assert_eq!(
            repo.find_by_id(first, user_id).await.unwrap().category_id,
            None
        );
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn list_filters_by_direction_and_absolute_amount(pool: PgPool) {
        let repo = PgOperationRepository::new(pool.clone());
        let user_id = setup_user(&pool).await;
        let small_expense = insert_op(&repo, user_id, dec!(-5)).await;
        let big_expense = insert_op(&repo, user_id, dec!(-50)).await;
        let small_income = insert_op(&repo, user_id, dec!(10)).await;
        let big_income = insert_op(&repo, user_id, dec!(500)).await;

        let expenses = ListOperationsParams {
            direction: Some(OperationDirection::Expense),
            ..sorted_params()
        };
        assert_eq!(
            listed_ids(&repo, user_id, expenses).await,
            (vec![big_expense, small_expense], 2)
        );
        let income = ListOperationsParams {
            direction: Some(OperationDirection::Income),
            ..sorted_params()
        };
        assert_eq!(
            listed_ids(&repo, user_id, income).await,
            (vec![small_income, big_income], 2)
        );
        let bounded = ListOperationsParams {
            amount_min: Some(dec!(5)),
            amount_max: Some(dec!(50)),
            ..sorted_params()
        };
        assert_eq!(
            listed_ids(&repo, user_id, bounded).await,
            (vec![big_expense, small_expense, small_income], 3)
        );
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn list_totals_cover_every_page(pool: PgPool) {
        let repo = PgOperationRepository::new(pool.clone());
        let user_id = setup_user(&pool).await;
        for (amount, day) in [(dec!(-30), 5), (dec!(-12.5), 20), (dec!(100), 12)] {
            repo.insert(
                Uuid::new_v4(),
                user_id,
                &NewOperation {
                    account_id: user_id,
                    amount,
                    date: NaiveDate::from_ymd_opt(2024, 3, day).unwrap(),
                    effective_date: None,
                    label: "Op".to_string(),
                },
            )
            .await
            .unwrap();
        }

        let params = ListOperationsParams {
            limit: 1,
            ..sorted_params()
        };
        let (ops, totals) = repo.list(user_id, &params).await.unwrap();
        assert_eq!(ops.len(), 1);
        assert_eq!(
            totals,
            OperationTotals {
                count: 3,
                income: dec!(100),
                expense: dec!(-42.5),
                first_date: NaiveDate::from_ymd_opt(2024, 3, 5),
                last_date: NaiveDate::from_ymd_opt(2024, 3, 20),
            }
        );

        let (ops, totals) = repo.list(Uuid::new_v4(), &params).await.unwrap();
        assert!(ops.is_empty());
        assert_eq!(totals, OperationTotals::default());
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn deleting_a_category_uncategorizes_operations_and_parts(pool: PgPool) {
        let repo = PgOperationRepository::new(pool.clone());
        let user_id = setup_user(&pool).await;
        let food = setup_category(&pool, user_id, "Food").await;
        let op_id = insert_op(&repo, user_id, dec!(-10)).await;
        repo.set_category(op_id, user_id, Some(food)).await.unwrap();
        let split_id = insert_op(&repo, user_id, dec!(-100)).await;
        let parts = [
            NewOperationSplit {
                category_id: Some(food),
                ..part(dec!(-60), None)
            },
            part(dec!(-40), None),
        ];
        repo.replace_splits(split_id, user_id, &parts)
            .await
            .unwrap();

        sqlx::query("DELETE FROM categories WHERE id = $1")
            .bind(food)
            .execute(&pool)
            .await
            .unwrap();

        assert_eq!(
            repo.find_by_id(op_id, user_id).await.unwrap().category_id,
            None
        );
        let split = repo.find_by_id(split_id, user_id).await.unwrap();
        assert!(split.splits.iter().all(|s| s.category_id.is_none()));
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn category_totals_net_the_categories_netting_their_totals(pool: PgPool) {
        let repo = PgOperationRepository::new(pool.clone());
        let user_id = setup_user(&pool).await;
        let outings = setup_category(&pool, user_id, "Outings").await;
        let health = setup_category(&pool, user_id, "Health").await;
        let gifts = setup_category(&pool, user_id, "Gifts").await;
        sqlx::query("UPDATE categories SET net_totals = TRUE WHERE id = ANY($1)")
            .bind([outings, health])
            .execute(&pool)
            .await
            .unwrap();
        for (amount, category) in [
            (dec!(-50), outings),
            (dec!(30), outings),
            (dec!(-10), health),
            (dec!(40), health),
            (dec!(-20), gifts),
            (dec!(50), gifts),
        ] {
            let id = insert_op(&repo, user_id, amount).await;
            repo.set_category(id, user_id, Some(category))
                .await
                .unwrap();
        }

        let totals = repo
            .category_totals(
                user_id,
                NaiveDate::from_ymd_opt(2024, 3, 1).unwrap(),
                NaiveDate::from_ymd_opt(2024, 3, 31).unwrap(),
            )
            .await
            .unwrap();

        let total = |category_id, income, expense| CategoryTotal {
            category_id: Some(category_id),
            income,
            expense,
        };
        assert_eq!(
            totals,
            [
                total(gifts, dec!(50), dec!(-20)),
                total(outings, Decimal::ZERO, dec!(-20)),
                total(health, dec!(30), Decimal::ZERO),
            ]
        );
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn category_totals_sum_income_and_expense_per_effective_category_without_savings(
        pool: PgPool,
    ) {
        let repo = PgOperationRepository::new(pool.clone());
        let user_id = setup_user(&pool).await;
        let food = setup_category(&pool, user_id, "Food").await;
        let fun = setup_category(&pool, user_id, "Fun").await;
        let budget_id = setup_budget(&pool, user_id, "expense").await;
        set_budget_category(&pool, budget_id, food).await;
        let savings_id = setup_budget(&pool, user_id, "savings").await;
        set_budget_category(&pool, savings_id, fun).await;

        let spent = insert_op(&repo, user_id, dec!(-30)).await;
        repo.set_category(spent, user_id, Some(food)).await.unwrap();
        let refund = insert_op(&repo, user_id, dec!(5)).await;
        repo.set_budget_link(refund, user_id, &BudgetLink::Manual { budget_id })
            .await
            .unwrap();
        let ignored = insert_op(&repo, user_id, dec!(-1000)).await;
        repo.set_category(ignored, user_id, Some(food))
            .await
            .unwrap();
        repo.set_ignored(ignored, user_id, true).await.unwrap();
        insert_op(&repo, user_id, dec!(-7)).await;
        let saved = insert_op(&repo, user_id, dec!(-200)).await;
        repo.set_budget_link(
            saved,
            user_id,
            &BudgetLink::Manual {
                budget_id: savings_id,
            },
        )
        .await
        .unwrap();
        let split = insert_op(&repo, user_id, dec!(-130)).await;
        let parts = [
            NewOperationSplit {
                category_id: Some(fun),
                ..part(dec!(-60), None)
            },
            part(dec!(-40), Some(budget_id)),
            part(dec!(-30), Some(savings_id)),
        ];
        repo.replace_splits(split, user_id, &parts).await.unwrap();
        repo.insert(
            Uuid::new_v4(),
            user_id,
            &NewOperation {
                account_id: user_id,
                amount: dec!(-500),
                date: NaiveDate::from_ymd_opt(2024, 4, 1).unwrap(),
                effective_date: None,
                label: "Next month".to_string(),
            },
        )
        .await
        .unwrap();

        let march = (
            NaiveDate::from_ymd_opt(2024, 3, 1).unwrap(),
            NaiveDate::from_ymd_opt(2024, 3, 31).unwrap(),
        );
        let totals = repo
            .category_totals(user_id, march.0, march.1)
            .await
            .unwrap();

        let total = |category_id| CategoryTotal {
            category_id,
            income: Decimal::ZERO,
            expense: Decimal::ZERO,
        };
        assert_eq!(
            totals,
            [
                CategoryTotal {
                    income: dec!(5),
                    expense: dec!(-70),
                    ..total(Some(food))
                },
                CategoryTotal {
                    expense: dec!(-60),
                    ..total(Some(fun))
                },
                CategoryTotal {
                    expense: dec!(-7),
                    ..total(None)
                },
            ]
        );
    }
    async fn insert_labelled(
        repo: &PgOperationRepository,
        user_id: Uuid,
        amount: Decimal,
        label: &str,
    ) -> Uuid {
        let op_id = Uuid::new_v4();
        repo.insert(
            op_id,
            user_id,
            &NewOperation {
                account_id: user_id,
                amount,
                date: NaiveDate::from_ymd_opt(2026, 10, 7).unwrap(),
                effective_date: None,
                label: label.to_string(),
            },
        )
        .await
        .unwrap();
        op_id
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn fill_blank_label_fills_one_blank_operation_at_a_time(pool: PgPool) {
        let repo = PgOperationRepository::new(pool.clone());
        let user_id = setup_user(&pool).await;
        let date = NaiveDate::from_ymd_opt(2026, 10, 7).unwrap();
        let first = insert_labelled(&repo, user_id, dec!(-3.50), "").await;
        let second = insert_labelled(&repo, user_id, dec!(-3.50), " ").await;
        let named = insert_labelled(&repo, user_id, dec!(-3.50), "CB MONOPRIX").await;
        let other_amount = insert_labelled(&repo, user_id, dec!(-4), "").await;

        for _ in 0..2 {
            assert!(
                repo.fill_blank_label(user_id, user_id, dec!(-3.50), date, "COTIS CARTE VISA")
                    .await
                    .unwrap()
            );
        }
        assert!(
            !repo
                .fill_blank_label(user_id, user_id, dec!(-3.50), date, "COTIS CARTE VISA")
                .await
                .unwrap()
        );

        for (id, label) in [
            (first, "COTIS CARTE VISA"),
            (second, "COTIS CARTE VISA"),
            (named, "CB MONOPRIX"),
            (other_amount, ""),
        ] {
            assert_eq!(repo.find_by_id(id, user_id).await.unwrap().label, label);
        }
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn fill_blank_label_leaves_other_users_alone(pool: PgPool) {
        let repo = PgOperationRepository::new(pool.clone());
        let user_id = setup_user(&pool).await;
        let other_user_id = setup_user(&pool).await;
        let date = NaiveDate::from_ymd_opt(2026, 10, 7).unwrap();
        let theirs = insert_labelled(&repo, other_user_id, dec!(-3.50), "").await;

        assert!(
            !repo
                .fill_blank_label(user_id, other_user_id, dec!(-3.50), date, "COTIS")
                .await
                .unwrap()
        );
        assert_eq!(
            repo.find_by_id(theirs, other_user_id).await.unwrap().label,
            ""
        );
    }
}

#[cfg(test)]
mod transfer_tests;
