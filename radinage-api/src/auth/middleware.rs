use crate::{
    AppState,
    auth::{ACCESS_TOKEN_PREFIX, hash_session_token},
    domain::{access_token::TokenAccess, user::UserRole},
    error::AppError,
    repositories::UserRepository,
};
use aide::{OperationInput, openapi};
use axum::{
    extract::{FromRequestParts, Request, State},
    http::{HeaderMap, Method, request::Parts},
    middleware::Next,
    response::Response,
};
use axum_extra::headers::{Authorization, HeaderMapExt, authorization::Bearer};
use uuid::Uuid;

/// What a request was authenticated with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Credential {
    /// A session opened by logging in.
    Session,
    /// An access token, and what it allows.
    AccessToken(TokenAccess),
}

impl Credential {
    fn allows(self, method: &Method) -> bool {
        match self {
            Credential::AccessToken(TokenAccess::Read) => method.is_safe(),
            Credential::Session | Credential::AccessToken(TokenAccess::ReadWrite) => true,
        }
    }
}

/// Authenticated user, resolved from the bearer token by [`authenticate`].
#[derive(Debug, Clone)]
pub struct AuthUser {
    pub id: Uuid,
    pub role: UserRole,
    pub credential: Credential,
}

impl AuthUser {
    pub fn require_admin(&self) -> Result<(), AppError> {
        if self.role == UserRole::Admin {
            Ok(())
        } else {
            Err(AppError::Forbidden)
        }
    }
}

fn add_bearer_security(operation: &mut openapi::Operation) {
    let mut requirement = indexmap::IndexMap::new();
    requirement.insert("bearerAuth".to_string(), vec![]);
    operation.security.push(requirement);
}

impl OperationInput for AuthUser {
    fn operation_input(_: &mut aide::generate::GenContext, operation: &mut openapi::Operation) {
        add_bearer_security(operation);
    }
}

impl<S: Send + Sync> FromRequestParts<S> for AuthUser {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        parts
            .extensions
            .get::<AuthUser>()
            .cloned()
            .ok_or(AppError::Unauthorized)
    }
}

/// An [`AuthUser`] authenticated by a session. Managing users and access tokens is refused
/// to an access token, whatever its access: a leaked token must not be able to mint another
/// one or lock its owner out.
pub struct SessionUser(pub AuthUser);

impl OperationInput for SessionUser {
    fn operation_input(_: &mut aide::generate::GenContext, operation: &mut openapi::Operation) {
        add_bearer_security(operation);
    }
}

impl<S: Send + Sync> FromRequestParts<S> for SessionUser {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let user = AuthUser::from_request_parts(parts, state).await?;
        if user.credential == Credential::Session {
            Ok(SessionUser(user))
        } else {
            Err(AppError::Forbidden)
        }
    }
}

/// The bearer token of the request, whether or not it names a live session.
pub struct SessionToken(pub String);

fn bearer_token(headers: &HeaderMap) -> Option<String> {
    headers
        .typed_get::<Authorization<Bearer>>()
        .map(|Authorization(bearer)| bearer.token().to_string())
}

impl OperationInput for SessionToken {
    fn operation_input(_: &mut aide::generate::GenContext, operation: &mut openapi::Operation) {
        add_bearer_security(operation);
    }
}

impl<S: Send + Sync> FromRequestParts<S> for SessionToken {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        bearer_token(&parts.headers)
            .map(SessionToken)
            .ok_or(AppError::Unauthorized)
    }
}

async fn resolve(
    user_repo: &impl UserRepository,
    token: &str,
) -> Result<Option<AuthUser>, AppError> {
    let hash = hash_session_token(token);
    Ok(if token.starts_with(ACCESS_TOKEN_PREFIX) {
        user_repo
            .find_access_token_user(&hash)
            .await?
            .map(|(id, role, access)| AuthUser {
                id,
                role,
                credential: Credential::AccessToken(access),
            })
    } else {
        user_repo
            .find_session_user(&hash)
            .await?
            .map(|(id, role)| AuthUser {
                id,
                role,
                credential: Credential::Session,
            })
    })
}

/// Resolve the bearer token, a session or an access token, to its owner and their current
/// role, and hand them to [`AuthUser`]. A read-only access token is refused any request that
/// is not a read. A request without a live token goes through untouched: the routes that
/// require one reject it through the extractor.
pub async fn authenticate<U: UserRepository, O, B, P, C, R, A>(
    State(state): State<AppState<U, O, B, P, C, R, A>>,
    mut request: Request,
    next: Next,
) -> Result<Response, AppError> {
    if let Some(token) = bearer_token(request.headers())
        && let Some(user) = resolve(&state.user_repo, &token).await?
    {
        if !user.credential.allows(request.method()) {
            return Err(AppError::Forbidden);
        }
        request.extensions_mut().insert(user);
    }
    Ok(next.run(request).await)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repositories::{MockBudgetRepository, MockOperationRepository};
    use crate::{
        repositories::MockUserRepository,
        test_util::{TestState, auth_header, json_request, make_test_state},
    };
    use axum::{Router, http::StatusCode, middleware::from_fn_with_state, routing::get};
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    use tower::ServiceExt;

    async fn admin_only(user: AuthUser) -> Result<StatusCode, AppError> {
        user.require_admin()?;
        Ok(StatusCode::NO_CONTENT)
    }

    async fn session_only(_: SessionUser) -> StatusCode {
        StatusCode::NO_CONTENT
    }

    async fn any_user(_: AuthUser) -> StatusCode {
        StatusCode::NO_CONTENT
    }

    fn token_router(access: TokenAccess) -> Router {
        let mut repo = MockUserRepository::new();
        repo.expect_find_access_token_user()
            .withf(|hash| hash == hash_session_token("rdn_secret").as_slice())
            .returning(move |_| {
                Box::pin(async move { Ok(Some((Uuid::nil(), UserRole::Admin, access))) })
            });
        let state = state_with(repo);
        Router::new()
            .route("/data", get(any_user).post(any_user))
            .route("/session-only", get(session_only))
            .layer(from_fn_with_state(state, authenticate))
    }

    async fn token_status(app: &Router, method: &str, uri: &str) -> StatusCode {
        app.clone()
            .oneshot(json_request(method, uri, None, Some("Bearer rdn_secret")))
            .await
            .unwrap()
            .status()
    }

    fn admin_router(state: TestState) -> Router {
        Router::new()
            .route("/admin", get(admin_only))
            .layer(from_fn_with_state(state, authenticate))
    }

    async fn status(app: &Router, auth: Option<&str>) -> StatusCode {
        app.clone()
            .oneshot(json_request("GET", "/admin", None, auth))
            .await
            .unwrap()
            .status()
    }

    fn state_with(user_repo: MockUserRepository) -> TestState {
        make_test_state(
            user_repo,
            MockOperationRepository::new(),
            MockBudgetRepository::new(),
        )
    }

    #[tokio::test]
    async fn live_session_authenticates_its_owner() {
        let app = admin_router(state_with(MockUserRepository::new()));
        let auth = auth_header(Uuid::new_v4(), UserRole::Admin);

        assert_eq!(status(&app, Some(&auth)).await, StatusCode::NO_CONTENT);
    }

    #[tokio::test]
    async fn missing_token_is_unauthorized() {
        let app = admin_router(state_with(MockUserRepository::new()));

        assert_eq!(status(&app, None).await, StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn revoked_or_expired_session_is_unauthorized() {
        let mut repo = MockUserRepository::new();
        repo.expect_find_session_user()
            .once()
            .returning(|_| Box::pin(async { Ok(None) }));
        let app = admin_router(state_with(repo));

        let auth = auth_header(Uuid::new_v4(), UserRole::Admin);
        assert_eq!(status(&app, Some(&auth)).await, StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn token_is_looked_up_by_its_hash() {
        let mut repo = MockUserRepository::new();
        repo.expect_find_session_user()
            .withf(|hash| hash == hash_session_token("opaque").as_slice())
            .once()
            .returning(|_| Box::pin(async { Ok(Some((Uuid::new_v4(), UserRole::Admin))) }));
        let app = admin_router(state_with(repo));

        assert_eq!(
            status(&app, Some("Bearer opaque")).await,
            StatusCode::NO_CONTENT
        );
    }

    #[tokio::test]
    async fn read_access_token_may_only_read() {
        let app = token_router(TokenAccess::Read);

        assert_eq!(
            token_status(&app, "GET", "/data").await,
            StatusCode::NO_CONTENT
        );
        assert_eq!(
            token_status(&app, "POST", "/data").await,
            StatusCode::FORBIDDEN
        );
    }

    #[tokio::test]
    async fn read_write_access_token_may_write() {
        let app = token_router(TokenAccess::ReadWrite);

        assert_eq!(
            token_status(&app, "POST", "/data").await,
            StatusCode::NO_CONTENT
        );
    }

    #[tokio::test]
    async fn access_token_is_refused_session_only_routes() {
        let app = token_router(TokenAccess::ReadWrite);

        assert_eq!(
            token_status(&app, "GET", "/session-only").await,
            StatusCode::FORBIDDEN
        );
    }

    #[tokio::test]
    async fn session_reaches_session_only_routes() {
        let app = Router::new()
            .route("/session-only", get(session_only))
            .layer(from_fn_with_state(
                state_with(MockUserRepository::new()),
                authenticate,
            ));
        let auth = auth_header(Uuid::new_v4(), UserRole::User);

        let response = app
            .oneshot(json_request("GET", "/session-only", None, Some(&auth)))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
    }

    #[tokio::test]
    async fn unknown_or_expired_access_token_is_unauthorized() {
        let mut repo = MockUserRepository::new();
        repo.expect_find_access_token_user()
            .once()
            .returning(|_| Box::pin(async { Ok(None) }));
        let app = Router::new()
            .route("/data", get(any_user))
            .layer(from_fn_with_state(state_with(repo), authenticate));

        let response = app
            .oneshot(json_request("GET", "/data", None, Some("Bearer rdn_gone")))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn role_change_takes_effect_on_the_next_request() {
        let demoted = Arc::new(AtomicBool::new(false));
        let mut repo = MockUserRepository::new();
        let flag = demoted.clone();
        repo.expect_find_session_user()
            .times(2)
            .returning(move |_| {
                let role = if flag.load(Ordering::SeqCst) {
                    UserRole::User
                } else {
                    UserRole::Admin
                };
                Box::pin(async move { Ok(Some((Uuid::nil(), role))) })
            });
        let app = admin_router(state_with(repo));

        assert_eq!(
            status(&app, Some("Bearer session")).await,
            StatusCode::NO_CONTENT
        );
        demoted.store(true, Ordering::SeqCst);
        assert_eq!(
            status(&app, Some("Bearer session")).await,
            StatusCode::FORBIDDEN
        );
    }
}
