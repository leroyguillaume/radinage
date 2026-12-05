use crate::{
    AppState,
    auth::{generate_access_token, hash_session_token, middleware::SessionUser},
    domain::access_token::{AccessToken, AccessTokenFields, TokenAccess},
    error::{AppError, AppResult},
    repositories::UserRepository,
};
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use chrono::{DateTime, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

const MAX_NAME_LEN: usize = 100;

/// Body of a token creation.
#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(extend("example" = serde_json::json!({
    "name": "Claude Code — MacBook",
    "access": "read",
    "expiresAt": "2027-03-05T22:59:59Z"
})))]
pub struct AccessTokenRequest {
    /// Name telling the token apart (1 to 100 characters).
    pub name: String,
    pub access: TokenAccess,
    /// When the token stops working, in the future; null for a token that never expires.
    #[serde(default)]
    pub expires_at: Option<DateTime<Utc>>,
}

/// An access token (omits `userId`, and the token itself, which only its creation returns).
#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AccessTokenResponse {
    pub id: Uuid,
    pub name: String,
    /// First characters of the token, to recognize it.
    pub prefix: String,
    pub access: TokenAccess,
    /// When the token stops working, null if never.
    pub expires_at: Option<DateTime<Utc>>,
    /// When a request last used the token, to the minute; null if never.
    pub last_used_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

impl From<AccessToken> for AccessTokenResponse {
    fn from(t: AccessToken) -> Self {
        Self {
            id: t.id,
            name: t.fields.name,
            prefix: t.prefix,
            access: t.fields.access,
            expires_at: t.fields.expires_at,
            last_used_at: t.last_used_at,
            created_at: t.created_at,
        }
    }
}

/// A token just created, with the token itself.
#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CreatedAccessTokenResponse {
    pub access_token: AccessTokenResponse,
    /// The token to send as `Authorization: Bearer`. It is returned once and never again.
    pub token: String,
}

fn fields(body: AccessTokenRequest, now: DateTime<Utc>) -> AppResult<AccessTokenFields> {
    let name = body.name.trim().to_string();
    if name.is_empty() || name.chars().count() > MAX_NAME_LEN {
        return Err(AppError::BadRequest(format!(
            "name must be 1 to {MAX_NAME_LEN} characters"
        )));
    }
    if body.expires_at.is_some_and(|at| at <= now) {
        return Err(AppError::BadRequest(
            "expiresAt must be in the future".to_string(),
        ));
    }
    Ok(AccessTokenFields {
        name,
        access: body.access,
        expires_at: body.expires_at,
    })
}

pub async fn list_access_tokens<U: UserRepository, O, B, P, C, R, A>(
    State(state): State<AppState<U, O, B, P, C, R, A>>,
    SessionUser(auth_user): SessionUser,
) -> AppResult<Json<Vec<AccessTokenResponse>>> {
    let tokens = state.user_repo.list_access_tokens(auth_user.id).await?;
    Ok(Json(
        tokens.into_iter().map(AccessTokenResponse::from).collect(),
    ))
}

pub async fn create_access_token<U: UserRepository, O, B, P, C, R, A>(
    State(state): State<AppState<U, O, B, P, C, R, A>>,
    SessionUser(auth_user): SessionUser,
    Json(body): Json<AccessTokenRequest>,
) -> AppResult<(StatusCode, Json<CreatedAccessTokenResponse>)> {
    let fields = fields(body, Utc::now())?;
    let max = state.config.max_access_tokens_per_user;
    if state.user_repo.count_access_tokens(auth_user.id).await? >= i64::from(max) {
        return Err(AppError::Conflict(format!(
            "access token limit reached ({max})"
        )));
    }
    let (token, prefix) = generate_access_token()?;
    let access_token = state
        .user_repo
        .create_access_token(auth_user.id, &fields, &hash_session_token(&token), &prefix)
        .await?;
    Ok((
        StatusCode::CREATED,
        Json(CreatedAccessTokenResponse {
            access_token: access_token.into(),
            token,
        }),
    ))
}

pub async fn delete_access_token<U: UserRepository, O, B, P, C, R, A>(
    State(state): State<AppState<U, O, B, P, C, R, A>>,
    SessionUser(auth_user): SessionUser,
    Path(id): Path<Uuid>,
) -> AppResult<StatusCode> {
    if !state
        .user_repo
        .delete_access_token(id, auth_user.id)
        .await?
    {
        return Err(AppError::NotFound);
    }
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        auth::ACCESS_TOKEN_PREFIX,
        domain::user::UserRole,
        repositories::{MockBudgetRepository, MockOperationRepository, MockUserRepository},
        test_util::{auth_header, build_test_router, json_request, make_test_state, response_json},
    };
    use chrono::TimeDelta;
    use std::sync::{Arc, Mutex};
    use tower::ServiceExt;

    fn request(expires_at: Option<DateTime<Utc>>) -> AccessTokenRequest {
        AccessTokenRequest {
            name: "  Claude Code  ".to_string(),
            access: TokenAccess::Read,
            expires_at,
        }
    }

    fn app(user_repo: MockUserRepository) -> axum::Router {
        build_test_router(make_test_state(
            user_repo,
            MockOperationRepository::new(),
            MockBudgetRepository::new(),
        ))
    }

    fn stored(user_id: Uuid, fields: AccessTokenFields, prefix: &str) -> AccessToken {
        AccessToken {
            id: Uuid::new_v4(),
            user_id,
            fields,
            prefix: prefix.to_string(),
            last_used_at: None,
            created_at: Utc::now(),
        }
    }

    #[test]
    fn request_is_trimmed_into_fields() {
        let now = Utc::now();
        let expires_at = now + TimeDelta::days(90);
        let fields = fields(request(Some(expires_at)), now).unwrap();
        assert_eq!(
            fields,
            AccessTokenFields {
                name: "Claude Code".to_string(),
                access: TokenAccess::Read,
                expires_at: Some(expires_at),
            }
        );
    }

    #[test]
    fn blank_or_overlong_name_is_rejected() {
        for name in ["   ", &"x".repeat(MAX_NAME_LEN + 1)] {
            let req = AccessTokenRequest {
                name: name.to_string(),
                ..request(None)
            };
            assert!(matches!(
                fields(req, Utc::now()),
                Err(AppError::BadRequest(_))
            ));
        }
    }

    #[test]
    fn expiry_in_the_past_is_rejected() {
        let now = Utc::now();
        assert!(matches!(
            fields(request(Some(now)), now),
            Err(AppError::BadRequest(_))
        ));
    }

    #[tokio::test]
    async fn creation_returns_the_token_once_and_stores_only_its_hash() {
        let user_id = Uuid::new_v4();
        let saved = Arc::new(Mutex::new(None));
        let mut repo = MockUserRepository::new();
        repo.expect_count_access_tokens()
            .returning(|_| Box::pin(async { Ok(0) }));
        let sink = saved.clone();
        repo.expect_create_access_token()
            .once()
            .returning(move |owner, fields, hash, prefix| {
                *sink.lock().unwrap() = Some(hash.to_vec());
                let token = stored(owner, fields.clone(), prefix);
                Box::pin(async move { Ok(token) })
            });
        let auth = auth_header(user_id, UserRole::User);
        let body = serde_json::to_string(&request(None)).unwrap();

        let response = app(repo)
            .oneshot(json_request(
                "POST",
                "/access-tokens",
                Some(&body),
                Some(&auth),
            ))
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::CREATED);
        let created: CreatedAccessTokenResponse = response_json(response).await;
        assert!(created.token.starts_with(ACCESS_TOKEN_PREFIX));
        assert!(created.token.starts_with(&created.access_token.prefix));
        assert_eq!(created.access_token.name, "Claude Code");
        assert_eq!(
            saved.lock().unwrap().take(),
            Some(hash_session_token(&created.token))
        );
    }

    #[tokio::test]
    async fn creation_is_refused_at_the_limit() {
        let mut repo = MockUserRepository::new();
        repo.expect_count_access_tokens()
            .returning(|_| Box::pin(async { Ok(20) }));
        let auth = auth_header(Uuid::new_v4(), UserRole::User);
        let body = serde_json::to_string(&request(None)).unwrap();

        let response = app(repo)
            .oneshot(json_request(
                "POST",
                "/access-tokens",
                Some(&body),
                Some(&auth),
            ))
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::CONFLICT);
    }

    #[tokio::test]
    async fn an_access_token_cannot_create_another() {
        let mut repo = MockUserRepository::new();
        repo.expect_find_access_token_user().returning(|_| {
            Box::pin(async { Ok(Some((Uuid::nil(), UserRole::User, TokenAccess::ReadWrite))) })
        });
        let body = serde_json::to_string(&request(None)).unwrap();

        let response = app(repo)
            .oneshot(json_request(
                "POST",
                "/access-tokens",
                Some(&body),
                Some("Bearer rdn_secret"),
            ))
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn list_returns_the_users_tokens() {
        let user_id = Uuid::new_v4();
        let mut repo = MockUserRepository::new();
        repo.expect_list_access_tokens()
            .withf(move |owner| *owner == user_id)
            .returning(move |owner| {
                let token = stored(
                    owner,
                    fields(request(None), Utc::now()).unwrap(),
                    "rdn_1234abcd",
                );
                Box::pin(async move { Ok(vec![token]) })
            });
        let auth = auth_header(user_id, UserRole::User);

        let response = app(repo)
            .oneshot(json_request("GET", "/access-tokens", None, Some(&auth)))
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        let listed: Vec<AccessTokenResponse> = response_json(response).await;
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].prefix, "rdn_1234abcd");
    }

    #[tokio::test]
    async fn deleting_an_unknown_token_is_not_found() {
        let mut repo = MockUserRepository::new();
        repo.expect_delete_access_token()
            .returning(|_, _| Box::pin(async { Ok(false) }));
        let auth = auth_header(Uuid::new_v4(), UserRole::User);
        let uri = format!("/access-tokens/{}", Uuid::new_v4());

        let response = app(repo)
            .oneshot(json_request("DELETE", &uri, None, Some(&auth)))
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn deleting_a_token_revokes_it() {
        let user_id = Uuid::new_v4();
        let mut repo = MockUserRepository::new();
        repo.expect_delete_access_token()
            .withf(move |_, owner| *owner == user_id)
            .once()
            .returning(|_, _| Box::pin(async { Ok(true) }));
        let auth = auth_header(user_id, UserRole::User);
        let uri = format!("/access-tokens/{}", Uuid::new_v4());

        let response = app(repo)
            .oneshot(json_request("DELETE", &uri, None, Some(&auth)))
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::NO_CONTENT);
    }
}
