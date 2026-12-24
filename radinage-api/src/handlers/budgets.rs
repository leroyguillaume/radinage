use crate::{
    AppState,
    auth::middleware::AuthUser,
    domain::{
        account::AccountKind,
        budget::{
            Budget, BudgetFields, BudgetKind, BudgetType, ClosedPeriod, CurrentPeriod,
            LabelPattern, Recurrence, Rule, YearMonth,
        },
    },
    error::{AppError, AppResult},
    handlers::{accounts::ensure_account_kind, categories::ensure_category_is_users},
    repositories::{
        AccountRepository, BudgetRepository, BudgetSortField, CategoryRepository,
        ListBudgetsParams, OperationRepository, SortOrder,
    },
    services::matcher::{MatcherService, MatcherServiceImpl},
};
use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
};
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

// ── DTOs ─────────────────────────────────────────────────────────────────────

/// A budget category used to classify and track spending.
#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct BudgetResponse {
    /// Unique identifier of the budget.
    pub id: Uuid,
    /// Human-readable name of the budget category (e.g. "Rent", "Groceries").
    pub label: String,
    /// Whether this budget tracks expenses, income, or savings.
    pub budget_type: BudgetType,
    /// Recurring (with periods) or occasional (single month) budget definition.
    pub kind: BudgetKind,
    /// Auto-matching rules used to link operations to this budget.
    pub rules: Vec<Rule>,
    /// Default category of the operations and split parts linked to this budget, `null` when
    /// none.
    pub category_id: Option<Uuid>,
    /// Savings account a savings budget's money goes to, or loan an expense budget repays,
    /// `null` when none.
    pub account_id: Option<Uuid>,
    /// Timestamp when the budget was created.
    pub created_at: DateTime<Utc>,
}

impl From<Budget> for BudgetResponse {
    fn from(b: Budget) -> Self {
        Self {
            id: b.id,
            label: b.label,
            budget_type: b.budget_type,
            kind: b.kind,
            rules: b.rules,
            category_id: b.category_id,
            account_id: b.account_id,
            created_at: b.created_at,
        }
    }
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CreateBudgetRequest {
    /// Human-readable name of the budget category.
    pub label: String,
    /// Whether this budget tracks expenses, income, or savings.
    pub budget_type: BudgetType,
    /// Recurring or occasional budget definition.
    pub kind: BudgetKindRequest,
    /// Auto-matching rules for linking operations automatically.
    pub rules: Vec<RuleRequest>,
    /// One of the caller's categories, given to the operations and split parts linked to the
    /// budget that have none of their own; `null` (the default) for none.
    #[serde(default)]
    pub category_id: Option<Uuid>,
    /// One of the caller's savings accounts, which a savings budget's linked amounts land on
    /// (they add up to its current balance), or one of the caller's loans, which an expense
    /// budget pays the installments of. An income budget takes none; `null` (the default) for
    /// none.
    #[serde(default)]
    pub account_id: Option<Uuid>,
}

/// Defines the budget scheduling type. Discriminated by the `type` field.
#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum BudgetKindRequest {
    /// A recurring budget with at least one period. Past periods have a
    /// definite end date; only the current (last) period may be open-ended.
    Recurring {
        /// How often the budget repeats (weekly, monthly, quarterly, yearly).
        recurrence: Recurrence,
        /// Past periods whose date range is fully known (may be empty).
        #[serde(rename = "closedPeriods")]
        closed_periods: Vec<ClosedPeriodRequest>,
        /// The latest / active period, whose end date is optional.
        #[serde(rename = "currentPeriod")]
        current_period: CurrentPeriodRequest,
    },
    /// A one-off budget for a single specific month.
    Occasional {
        /// Month number (1–12).
        month: u32,
        /// Four-digit year.
        year: u32,
        /// Budgeted amount for that month (as a decimal string).
        #[schemars(with = "String")]
        amount: Decimal,
    },
}

/// A past period within a recurring budget whose month range is fully known.
#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ClosedPeriodRequest {
    /// First month of the period (inclusive).
    pub start: YearMonth,
    /// Last month of the period (inclusive).
    pub end: YearMonth,
    /// Budgeted amount for this period (as a decimal string).
    #[schemars(with = "String")]
    pub amount: Decimal,
}

/// The current (last) period of a recurring budget. Its end month is optional.
#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CurrentPeriodRequest {
    /// First month of the period (inclusive).
    pub start: YearMonth,
    /// Last month of the period (inclusive). Omit if the period is open-ended.
    pub end: Option<YearMonth>,
    /// Budgeted amount for this period (as a decimal string).
    #[schemars(with = "String")]
    pub amount: Decimal,
}

/// An auto-matching rule that links operations to a budget based on their label.
#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RuleRequest {
    /// Pattern to match against the operation label.
    pub label_pattern: LabelPatternRequest,
    /// When true, the operation amount must also match the budget amount.
    pub match_amount: bool,
}

/// Pattern used to match operation labels. Discriminated by the `type` field; the matched text goes in `value`.
#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", content = "value", rename_all = "camelCase")]
pub enum LabelPatternRequest {
    /// Match labels that begin with the given text (case-insensitive).
    StartsWith(String),
    /// Match labels that end with the given text (case-insensitive).
    EndsWith(String),
    /// Match labels that contain the given text anywhere (case-insensitive).
    Contains(String),
}

#[derive(Debug, Deserialize, Default, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ListBudgetsQuery {
    /// Field to sort results by (default: `createdAt`).
    pub sort: Option<BudgetSortField>,
    /// Sort direction: `asc` or `desc` (default: `desc`).
    pub order: Option<SortOrder>,
    /// Case-insensitive substring filter on the budget label.
    pub label: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ApplyBudgetRequest {
    /// When true, re-link even operations that already have a manual budget link. Default: false.
    #[serde(default)]
    #[schemars(default)]
    pub force: bool,
}

/// Result of applying budget rules to operations.
#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ApplyBudgetResponse {
    /// Number of operations that were newly linked to the budget.
    pub updated: usize,
    /// Number of operations skipped (already manually linked without `force`, or split).
    pub skipped: usize,
}

// ── Handlers ─────────────────────────────────────────────────────────────────

pub async fn list_budgets<U, O, B: BudgetRepository, P, C, R, A>(
    State(state): State<AppState<U, O, B, P, C, R, A>>,
    auth_user: AuthUser,
    Query(q): Query<ListBudgetsQuery>,
) -> AppResult<Json<Vec<BudgetResponse>>> {
    let params = ListBudgetsParams {
        label_filter: q
            .label
            .as_deref()
            .map(|l| format!("%{}%", l.to_lowercase())),
        sort: q.sort.unwrap_or_default(),
        order: q.order.unwrap_or_default(),
    };

    let budgets = state.budget_repo.list(auth_user.id, &params).await?;
    let data = budgets.into_iter().map(BudgetResponse::from).collect();
    Ok(Json(data))
}

pub async fn get_budget<U, O, B: BudgetRepository, P, C, R, A>(
    State(state): State<AppState<U, O, B, P, C, R, A>>,
    auth_user: AuthUser,
    Path(id): Path<Uuid>,
) -> AppResult<Json<BudgetResponse>> {
    let budget = state.budget_repo.find_by_id(id, auth_user.id).await?;
    Ok(Json(BudgetResponse::from(budget)))
}

pub async fn create_budget<
    U,
    O,
    B: BudgetRepository,
    P,
    C: CategoryRepository,
    R,
    A: AccountRepository,
>(
    State(state): State<AppState<U, O, B, P, C, R, A>>,
    auth_user: AuthUser,
    Json(body): Json<CreateBudgetRequest>,
) -> AppResult<(StatusCode, Json<BudgetResponse>)> {
    let max = state.config.max_budgets_per_user;
    let count = state.budget_repo.count(auth_user.id).await?;
    if count >= i64::from(max) {
        return Err(AppError::Conflict(format!("budget limit reached ({max})")));
    }
    let fields = request_to_fields(body);
    validate_fields(&state, &fields, auth_user.id).await?;
    let budget = state.budget_repo.create(auth_user.id, &fields).await?;
    Ok((StatusCode::CREATED, Json(BudgetResponse::from(budget))))
}

pub async fn update_budget<
    U,
    O,
    B: BudgetRepository,
    P,
    C: CategoryRepository,
    R,
    A: AccountRepository,
>(
    State(state): State<AppState<U, O, B, P, C, R, A>>,
    auth_user: AuthUser,
    Path(id): Path<Uuid>,
    Json(body): Json<CreateBudgetRequest>,
) -> AppResult<Json<BudgetResponse>> {
    let fields = request_to_fields(body);
    validate_fields(&state, &fields, auth_user.id).await?;
    let budget = state
        .budget_repo
        .update(id, auth_user.id, &fields)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(Json(BudgetResponse::from(budget)))
}

pub async fn delete_budget<U, O, B: BudgetRepository, P, C, R, A>(
    State(state): State<AppState<U, O, B, P, C, R, A>>,
    auth_user: AuthUser,
    Path(id): Path<Uuid>,
) -> AppResult<StatusCode> {
    let found = state.budget_repo.delete(id, auth_user.id).await?;
    if !found {
        return Err(AppError::NotFound);
    }
    Ok(StatusCode::NO_CONTENT)
}

pub async fn apply_budget<U, O: OperationRepository, B: BudgetRepository, P, C, R, A>(
    State(state): State<AppState<U, O, B, P, C, R, A>>,
    auth_user: AuthUser,
    Path(budget_id): Path<Uuid>,
    Json(body): Json<ApplyBudgetRequest>,
) -> AppResult<Json<ApplyBudgetResponse>> {
    let user_id = auth_user.id;
    let budget = state.budget_repo.find_by_id(budget_id, user_id).await?;
    let ops = state.operation_repo.list_all_for_user(user_id).await?;

    let matcher = MatcherServiceImpl;
    let mut updated = 0usize;
    let mut skipped = 0usize;

    for op in ops {
        if op.is_split()
            || !op.accepts_budget(&budget)
            || (!body.force && op.budget_link.is_manual())
        {
            skipped += 1;
            continue;
        }
        if matcher
            .match_operation(&op, std::slice::from_ref(&budget))
            .is_some()
        {
            state.operation_repo.set_auto_link(op.id, budget.id).await?;
            updated += 1;
        }
    }

    Ok(Json(ApplyBudgetResponse { updated, skipped }))
}

// ── Helpers ───────────────────────────────────────────────────────────────────

/// Check what a create or update writes: periods that do not overlap, and a category and an
/// account of the user's, a savings account for a savings budget, a loan for an expense
/// budget repaying it, none for an income budget.
async fn validate_fields<U, O, B, P, C: CategoryRepository, R, A: AccountRepository>(
    state: &AppState<U, O, B, P, C, R, A>,
    fields: &BudgetFields,
    user_id: Uuid,
) -> AppResult<()> {
    fields
        .kind
        .validate_no_overlap()
        .map_err(AppError::BadRequest)?;
    let account_kind = match fields.budget_type {
        BudgetType::Savings => AccountKind::Savings,
        BudgetType::Expense => AccountKind::Loan,
        BudgetType::Income if fields.account_id.is_some() => {
            return Err(AppError::BadRequest(
                "an income budget names no account".to_string(),
            ));
        }
        BudgetType::Income => AccountKind::Checking,
    };
    ensure_category_is_users(&state.category_repo, fields.category_id, user_id).await?;
    ensure_account_kind(
        &state.account_repo,
        fields.account_id,
        user_id,
        account_kind,
    )
    .await
}

/// Convert a request DTO to the domain fields it writes.
fn request_to_fields(body: CreateBudgetRequest) -> BudgetFields {
    let kind = match body.kind {
        BudgetKindRequest::Recurring {
            recurrence,
            closed_periods,
            current_period,
        } => BudgetKind::Recurring {
            recurrence,
            closed_periods: closed_periods
                .into_iter()
                .map(|p| ClosedPeriod {
                    start: p.start,
                    end: p.end,
                    amount: p.amount,
                })
                .collect(),
            current_period: CurrentPeriod {
                start: current_period.start,
                end: current_period.end,
                amount: current_period.amount,
            },
        },
        BudgetKindRequest::Occasional {
            month,
            year,
            amount,
        } => BudgetKind::Occasional {
            month,
            year,
            amount,
        },
    };

    let rules = body
        .rules
        .into_iter()
        .map(|r| Rule {
            label_pattern: match r.label_pattern {
                LabelPatternRequest::StartsWith(v) => LabelPattern::StartsWith(v),
                LabelPatternRequest::EndsWith(v) => LabelPattern::EndsWith(v),
                LabelPatternRequest::Contains(v) => LabelPattern::Contains(v),
            },
            match_amount: r.match_amount,
        })
        .collect();

    BudgetFields {
        label: body.label,
        budget_type: body.budget_type,
        kind,
        rules,
        category_id: body.category_id,
        account_id: body.account_id,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        domain::{
            account::{Account, AccountFields, AccountKind},
            budget::BudgetKind,
            operation::{BudgetLink, Operation, OperationSplit},
            user::UserRole,
        },
        error::AppError,
        repositories::{
            MockAccountRepository, MockBudgetRepository, MockCategoryRepository,
            MockOperationRepository, MockUserRepository,
        },
        test_util::{
            auth_header, build_test_router, json_request, main_account, make_test_state,
            make_test_state_with_all, make_test_state_with_categories, no_categories,
            no_ignore_rules, no_import_profiles, response_json,
        },
    };
    use axum::http::StatusCode;
    use chrono::{NaiveDate, Utc};
    use rust_decimal::Decimal;
    use tower::ServiceExt;
    use uuid::Uuid;

    fn make_budget(id: Uuid, user_id: Uuid) -> Budget {
        Budget {
            id,
            user_id,
            label: "Test".to_string(),
            budget_type: BudgetType::Expense,
            kind: BudgetKind::Recurring {
                recurrence: Recurrence::Monthly,
                closed_periods: vec![],
                current_period: CurrentPeriod {
                    start: YearMonth::new(2024, 1),
                    end: None,
                    amount: Decimal::new(-100, 0),
                },
            },
            rules: vec![],
            category_id: None,
            account_id: None,
            created_at: Utc::now(),
        }
    }

    fn make_op_unlinked(user_id: Uuid) -> Operation {
        Operation {
            id: Uuid::new_v4(),
            user_id,
            account_id: Uuid::nil(),
            amount: Decimal::new(-50, 0),
            date: NaiveDate::from_ymd_opt(2024, 1, 5).unwrap(),
            label: "Op".to_string(),
            effective_date: None,
            budget_link: BudgetLink::Unlinked,
            ignored: false,
            ignore_rule_id: None,
            category_id: None,
            budget_category_id: None,
            transfer: None,
            splits: vec![],
        }
    }

    fn create_budget_json() -> String {
        serde_json::to_string(&CreateBudgetRequest {
            label: "Loyer".to_string(),
            budget_type: BudgetType::Expense,
            kind: BudgetKindRequest::Recurring {
                recurrence: Recurrence::Monthly,
                closed_periods: vec![],
                current_period: CurrentPeriodRequest {
                    start: YearMonth::new(2024, 1),
                    end: None,
                    amount: Decimal::new(-800, 0),
                },
            },
            rules: vec![],
            category_id: None,
            account_id: None,
        })
        .unwrap()
    }

    #[tokio::test]
    async fn list_budgets_returns_all_budgets() {
        let user_id = Uuid::new_v4();
        let budgets = vec![make_budget(Uuid::new_v4(), user_id)];
        let mut budget_repo = MockBudgetRepository::new();
        budget_repo.expect_list().once().returning(move |_, _| {
            let budgets = budgets.clone();
            Box::pin(async move { Ok(budgets) })
        });

        let app = build_test_router(make_test_state(
            MockUserRepository::new(),
            MockOperationRepository::new(),
            budget_repo,
        ));

        let auth = auth_header(user_id, UserRole::User);
        let req = json_request("GET", "/budgets", None, Some(&auth));
        let resp = app.oneshot(req).await.unwrap();

        assert_eq!(resp.status(), StatusCode::OK);
        let json: Vec<BudgetResponse> = response_json(resp).await;
        assert_eq!(json.len(), 1);
    }

    #[tokio::test]
    async fn create_budget_returns_201() {
        let user_id = Uuid::new_v4();
        let budget = make_budget(Uuid::new_v4(), user_id);
        let mut budget_repo = MockBudgetRepository::new();
        budget_repo
            .expect_count()
            .once()
            .returning(|_| Box::pin(async { Ok(0) }));
        budget_repo.expect_create().once().returning(move |_, _| {
            let budget = budget.clone();
            Box::pin(async { Ok(budget) })
        });

        let app = build_test_router(make_test_state(
            MockUserRepository::new(),
            MockOperationRepository::new(),
            budget_repo,
        ));

        let auth = auth_header(user_id, UserRole::User);
        let body = create_budget_json();
        let req = json_request("POST", "/budgets", Some(&body), Some(&auth));
        let resp = app.oneshot(req).await.unwrap();

        assert_eq!(resp.status(), StatusCode::CREATED);
    }

    #[tokio::test]
    async fn create_budget_returns_409_when_limit_reached() {
        let user_id = Uuid::new_v4();
        let mut budget_repo = MockBudgetRepository::new();
        budget_repo
            .expect_count()
            .once()
            .returning(|_| Box::pin(async { Ok(100) }));

        let app = build_test_router(make_test_state(
            MockUserRepository::new(),
            MockOperationRepository::new(),
            budget_repo,
        ));

        let auth = auth_header(user_id, UserRole::User);
        let body = create_budget_json();
        let req = json_request("POST", "/budgets", Some(&body), Some(&auth));
        let resp = app.oneshot(req).await.unwrap();

        assert_eq!(resp.status(), StatusCode::CONFLICT);
    }

    #[tokio::test]
    async fn create_budget_returns_400_when_periods_overlap() {
        let user_id = Uuid::new_v4();
        let mut budget_repo = MockBudgetRepository::new();
        budget_repo
            .expect_count()
            .once()
            .returning(|_| Box::pin(async { Ok(0) }));

        let app = build_test_router(make_test_state(
            MockUserRepository::new(),
            MockOperationRepository::new(),
            budget_repo,
        ));

        let body = r#"{
            "label": "Test",
            "budgetType": "expense",
            "kind": {
                "type": "recurring",
                "recurrence": "monthly",
                "closedPeriods": [
                    {"start": {"year": 2023, "month": 1}, "end": {"year": 2023, "month": 8}, "amount": "-700.00"}
                ],
                "currentPeriod": {
                    "start": {"year": 2023, "month": 6},
                    "end": null,
                    "amount": "-800.00"
                }
            },
            "rules": []
        }"#;
        let auth = auth_header(user_id, UserRole::User);
        let req = json_request("POST", "/budgets", Some(body), Some(&auth));
        let resp = app.oneshot(req).await.unwrap();

        assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn update_budget_not_found_returns_404() {
        let user_id = Uuid::new_v4();
        let budget_id = Uuid::new_v4();
        let mut budget_repo = MockBudgetRepository::new();
        budget_repo
            .expect_update()
            .once()
            .returning(|_, _, _| Box::pin(async { Ok(None) }));

        let app = build_test_router(make_test_state(
            MockUserRepository::new(),
            MockOperationRepository::new(),
            budget_repo,
        ));

        let auth = auth_header(user_id, UserRole::User);
        let body = create_budget_json();
        let req = json_request(
            "PUT",
            &format!("/budgets/{budget_id}"),
            Some(&body),
            Some(&auth),
        );
        let resp = app.oneshot(req).await.unwrap();

        assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn apply_budget_skips_manual_when_no_force() {
        let user_id = Uuid::new_v4();
        let budget_id = Uuid::new_v4();
        let budget = make_budget(budget_id, user_id);

        let mut op_repo = MockOperationRepository::new();
        let mut budget_repo = MockBudgetRepository::new();

        budget_repo
            .expect_find_by_id()
            .once()
            .returning(move |_, _| {
                let budget = budget.clone();
                Box::pin(async { Ok(budget) })
            });

        let manual_op = Operation {
            budget_link: BudgetLink::Manual { budget_id },
            ..make_op_unlinked(user_id)
        };
        op_repo
            .expect_list_all_for_user()
            .once()
            .returning(move |_| {
                let op = manual_op.clone();
                Box::pin(async { Ok(vec![op]) })
            });

        let app = build_test_router(make_test_state(
            MockUserRepository::new(),
            op_repo,
            budget_repo,
        ));

        let auth = auth_header(user_id, UserRole::User);
        let body = r#"{"force": false}"#;
        let req = json_request(
            "POST",
            &format!("/budgets/{budget_id}/apply"),
            Some(body),
            Some(&auth),
        );
        let resp = app.oneshot(req).await.unwrap();

        assert_eq!(resp.status(), StatusCode::OK);
        let json: ApplyBudgetResponse = response_json(resp).await;
        assert_eq!(json.skipped, 1);
        assert_eq!(json.updated, 0);
    }

    #[tokio::test]
    async fn apply_budget_never_touches_split_operations() {
        let user_id = Uuid::new_v4();
        let budget_id = Uuid::new_v4();
        let budget = Budget {
            rules: vec![Rule {
                label_pattern: LabelPattern::Contains("Op".to_string()),
                match_amount: false,
            }],
            ..make_budget(budget_id, user_id)
        };

        let mut op_repo = MockOperationRepository::new();
        let mut budget_repo = MockBudgetRepository::new();

        budget_repo
            .expect_find_by_id()
            .once()
            .returning(move |_, _| {
                let budget = budget.clone();
                Box::pin(async { Ok(budget) })
            });
        let split_op = Operation {
            splits: vec![
                OperationSplit {
                    id: Uuid::new_v4(),
                    amount: Decimal::new(-20, 0),
                    effective_date: None,
                    budget_id: None,
                    category_id: None,
                    budget_category_id: None,
                },
                OperationSplit {
                    id: Uuid::new_v4(),
                    amount: Decimal::new(-30, 0),
                    effective_date: None,
                    budget_id: None,
                    category_id: None,
                    budget_category_id: None,
                },
            ],
            ..make_op_unlinked(user_id)
        };
        op_repo
            .expect_list_all_for_user()
            .once()
            .returning(move |_| {
                let op = split_op.clone();
                Box::pin(async { Ok(vec![op]) })
            });
        op_repo.expect_set_auto_link().never();

        let app = build_test_router(make_test_state(
            MockUserRepository::new(),
            op_repo,
            budget_repo,
        ));

        let auth = auth_header(user_id, UserRole::User);
        let req = json_request(
            "POST",
            &format!("/budgets/{budget_id}/apply"),
            Some(r#"{"force": true}"#),
            Some(&auth),
        );
        let resp = app.oneshot(req).await.unwrap();

        assert_eq!(resp.status(), StatusCode::OK);
        let json: ApplyBudgetResponse = response_json(resp).await;
        assert_eq!(json.skipped, 1);
        assert_eq!(json.updated, 0);
    }

    #[tokio::test]
    async fn apply_budget_budget_not_found_returns_404() {
        let mut budget_repo = MockBudgetRepository::new();
        budget_repo
            .expect_find_by_id()
            .once()
            .returning(|_, _| Box::pin(async { Err(AppError::NotFound) }));

        let app = build_test_router(make_test_state(
            MockUserRepository::new(),
            MockOperationRepository::new(),
            budget_repo,
        ));

        let auth = auth_header(Uuid::new_v4(), UserRole::User);
        let budget_id = Uuid::new_v4();
        let body = r#"{"force": false}"#;
        let req = json_request(
            "POST",
            &format!("/budgets/{budget_id}/apply"),
            Some(body),
            Some(&auth),
        );
        let resp = app.oneshot(req).await.unwrap();

        assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    }

    #[test]
    fn deserialize_frontend_recurring_payload() {
        // The enum uses rename_all=camelCase which renames variant names,
        // but internal fields of variants keep their own rename rules.
        // Fields like closed_periods/current_period must be sent as
        // closedPeriods/currentPeriod because the enum-level rename_all
        // applies to field names too in internally-tagged enums.
        let json = r#"{
            "label": "Loyer",
            "budgetType": "expense",
            "kind": {
                "type": "recurring",
                "recurrence": "monthly",
                "closedPeriods": [],
                "currentPeriod": {
                    "start": {"year": 2024, "month": 1},
                    "end": null,
                    "amount": "-800.00"
                }
            },
            "rules": []
        }"#;
        let req: CreateBudgetRequest = serde_json::from_str(json).unwrap();
        assert_eq!(req.label, "Loyer");
    }

    #[test]
    fn deserialize_frontend_recurring_with_closed_periods() {
        let json = r#"{
            "label": "Loyer",
            "budgetType": "expense",
            "kind": {
                "type": "recurring",
                "recurrence": "monthly",
                "closedPeriods": [
                    {"start": {"year": 2023, "month": 1}, "end": {"year": 2023, "month": 12}, "amount": "-700.00"}
                ],
                "currentPeriod": {
                    "start": {"year": 2024, "month": 1},
                    "end": null,
                    "amount": "-800.00"
                }
            },
            "rules": []
        }"#;
        let req: CreateBudgetRequest = serde_json::from_str(json).unwrap();
        assert_eq!(req.label, "Loyer");
    }

    #[test]
    fn serialize_budget_response_uses_camel_case() {
        let budget = Budget {
            id: Uuid::nil(),
            user_id: Uuid::nil(),
            label: "Loyer".to_string(),
            budget_type: BudgetType::Expense,
            kind: BudgetKind::Recurring {
                recurrence: Recurrence::Monthly,
                closed_periods: vec![],
                current_period: CurrentPeriod {
                    start: YearMonth::new(2024, 1),
                    end: None,
                    amount: Decimal::new(-800, 0),
                },
            },
            rules: vec![],
            category_id: None,
            account_id: None,
            created_at: Utc::now(),
        };
        let resp = BudgetResponse::from(budget);
        let json = serde_json::to_string(&resp).unwrap();

        // Ensure the JSON uses camelCase field names
        assert!(
            json.contains("\"closedPeriods\""),
            "expected closedPeriods in JSON: {json}"
        );
        assert!(
            json.contains("\"currentPeriod\""),
            "expected currentPeriod in JSON: {json}"
        );
        assert!(
            json.contains("\"budgetType\""),
            "expected budgetType in JSON: {json}"
        );
        // Ensure it does NOT contain snake_case
        assert!(
            !json.contains("\"closed_periods\""),
            "unexpected closed_periods in JSON: {json}"
        );
        assert!(
            !json.contains("\"current_period\""),
            "unexpected current_period in JSON: {json}"
        );
    }

    #[test]
    fn deserialize_frontend_occasional_payload() {
        let json = r#"{
            "label": "Vacances",
            "budgetType": "expense",
            "kind": {
                "type": "occasional",
                "month": 7,
                "year": 2024,
                "amount": "-2000.00"
            },
            "rules": []
        }"#;
        let req: CreateBudgetRequest = serde_json::from_str(json).unwrap();
        assert_eq!(req.label, "Vacances");
    }

    fn budget_json_in_category(category_id: Uuid) -> String {
        let mut body: serde_json::Value = serde_json::from_str(&create_budget_json()).unwrap();
        body["categoryId"] = serde_json::json!(category_id);
        body.to_string()
    }

    fn categories_existing(found: bool) -> MockCategoryRepository {
        let mut repo = MockCategoryRepository::new();
        repo.expect_exists()
            .returning(move |_, _| Box::pin(async move { Ok(found) }));
        repo
    }

    #[tokio::test]
    async fn create_budget_stores_its_category() {
        let category_id = Uuid::new_v4();
        let mut budget_repo = MockBudgetRepository::new();
        budget_repo
            .expect_count()
            .returning(|_| Box::pin(async { Ok(0) }));
        budget_repo
            .expect_create()
            .withf(move |_, fields| fields.category_id == Some(category_id))
            .once()
            .returning(|user_id, fields| {
                let budget = Budget {
                    id: Uuid::new_v4(),
                    user_id,
                    label: fields.label.clone(),
                    budget_type: fields.budget_type,
                    kind: fields.kind.clone(),
                    rules: fields.rules.clone(),
                    category_id: fields.category_id,
                    account_id: None,
                    created_at: Utc::now(),
                };
                Box::pin(async { Ok(budget) })
            });

        let app = build_test_router(make_test_state_with_categories(
            MockUserRepository::new(),
            MockOperationRepository::new(),
            budget_repo,
            categories_existing(true),
        ));
        let auth = auth_header(Uuid::new_v4(), UserRole::User);
        let body = budget_json_in_category(category_id);
        let resp = app
            .oneshot(json_request("POST", "/budgets", Some(&body), Some(&auth)))
            .await
            .unwrap();

        assert_eq!(resp.status(), StatusCode::CREATED);
        let json: BudgetResponse = response_json(resp).await;
        assert_eq!(json.category_id, Some(category_id));
    }

    #[tokio::test]
    async fn create_or_update_budget_with_unknown_category_returns_400() {
        for (method, uri) in [
            ("POST", "/budgets".to_string()),
            ("PUT", format!("/budgets/{}", Uuid::new_v4())),
        ] {
            let mut budget_repo = MockBudgetRepository::new();
            budget_repo
                .expect_count()
                .returning(|_| Box::pin(async { Ok(0) }));
            budget_repo.expect_create().never();
            budget_repo.expect_update().never();

            let app = build_test_router(make_test_state_with_categories(
                MockUserRepository::new(),
                MockOperationRepository::new(),
                budget_repo,
                categories_existing(false),
            ));
            let auth = auth_header(Uuid::new_v4(), UserRole::User);
            let body = budget_json_in_category(Uuid::new_v4());
            let resp = app
                .oneshot(json_request(method, &uri, Some(&body), Some(&auth)))
                .await
                .unwrap();

            assert_eq!(resp.status(), StatusCode::BAD_REQUEST, "{method}");
        }
    }

    fn savings_json(budget_type: &str, account_id: Uuid) -> String {
        let mut body: serde_json::Value = serde_json::from_str(&create_budget_json()).unwrap();
        body["budgetType"] = serde_json::json!(budget_type);
        body["accountId"] = serde_json::json!(account_id);
        body.to_string()
    }

    fn accounts_of_kind(kind: AccountKind) -> MockAccountRepository {
        let mut repo = MockAccountRepository::new();
        repo.expect_find().returning(move |id, user_id| {
            let account = Account {
                fields: AccountFields {
                    name: "Livret A".to_string(),
                    kind,
                    imported: false,
                    loan: None,
                },
                ..main_account(id, user_id)
            };
            Box::pin(async move { Ok(Some(account)) })
        });
        repo
    }

    async fn post_savings(
        budget_repo: MockBudgetRepository,
        account_repo: MockAccountRepository,
        body: String,
    ) -> axum::response::Response {
        let app = build_test_router(make_test_state_with_all(
            MockUserRepository::new(),
            MockOperationRepository::new(),
            budget_repo,
            no_import_profiles(),
            no_categories(),
            no_ignore_rules(),
            account_repo,
        ));
        let auth = auth_header(Uuid::new_v4(), UserRole::User);
        app.oneshot(json_request("POST", "/budgets", Some(&body), Some(&auth)))
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn create_savings_budget_stores_its_savings_account() {
        assert_create_stores_the_account("savings", AccountKind::Savings).await;
    }

    #[tokio::test]
    async fn create_expense_budget_stores_the_loan_it_repays() {
        assert_create_stores_the_account("expense", AccountKind::Loan).await;
    }

    async fn assert_create_stores_the_account(budget_type: &str, kind: AccountKind) {
        let account_id = Uuid::new_v4();
        let mut budget_repo = MockBudgetRepository::new();
        budget_repo
            .expect_count()
            .returning(|_| Box::pin(async { Ok(0) }));
        budget_repo
            .expect_create()
            .withf(move |_, fields| fields.account_id == Some(account_id))
            .once()
            .returning(|user_id, fields| {
                let budget = Budget {
                    budget_type: fields.budget_type,
                    account_id: fields.account_id,
                    ..make_budget(Uuid::new_v4(), user_id)
                };
                Box::pin(async { Ok(budget) })
            });

        let resp = post_savings(
            budget_repo,
            accounts_of_kind(kind),
            savings_json(budget_type, account_id),
        )
        .await;

        assert_eq!(resp.status(), StatusCode::CREATED, "{budget_type}");
        let json: serde_json::Value = response_json(resp).await;
        assert_eq!(json["accountId"], account_id.to_string());
    }

    #[tokio::test]
    async fn a_budget_names_only_the_kind_of_account_it_goes_to() {
        for (budget_type, kind) in [
            ("expense", AccountKind::Savings),
            ("expense", AccountKind::Checking),
            ("savings", AccountKind::Checking),
            ("savings", AccountKind::Loan),
            ("income", AccountKind::Loan),
        ] {
            let mut budget_repo = MockBudgetRepository::new();
            budget_repo
                .expect_count()
                .returning(|_| Box::pin(async { Ok(0) }));
            budget_repo.expect_create().never();

            let resp = post_savings(
                budget_repo,
                accounts_of_kind(kind),
                savings_json(budget_type, Uuid::new_v4()),
            )
            .await;

            assert_eq!(
                resp.status(),
                StatusCode::BAD_REQUEST,
                "{budget_type} {kind:?}"
            );
        }
    }
}
