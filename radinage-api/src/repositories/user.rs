use crate::{
    domain::{
        access_token::{AccessToken, AccessTokenFields, TokenAccess},
        user::UserRole,
    },
    error::{AppError, AppResult},
};
use chrono::{DateTime, Utc};
use sqlx::{AssertSqlSafe, PgPool, Row, postgres::PgRow};
use uuid::Uuid;

/// User credentials returned from a database lookup.
pub struct UserCredentials {
    pub id: Uuid,
    pub password_hash: String,
    pub role: UserRole,
}

/// A user whose invitation (or reset) token is still unconsumed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PendingInvitation {
    pub user_id: Uuid,
    pub expires_at: DateTime<Utc>,
}

/// Data access interface for users.
#[cfg_attr(test, mockall::automock)]
pub trait UserRepository: Send + Sync + 'static {
    /// Fetch user credentials by username. Returns `None` if no user matches.
    fn find_by_username(
        &self,
        username: &str,
    ) -> impl std::future::Future<Output = AppResult<Option<UserCredentials>>> + Send;

    /// Insert a new user. Returns `AppError::Conflict` on duplicate username.
    fn create(
        &self,
        id: Uuid,
        username: &str,
        password_hash: &str,
        role: UserRole,
    ) -> impl std::future::Future<Output = AppResult<()>> + Send;

    /// Insert a new user with the hash of an invitation token (no password yet).
    /// Returns `AppError::Conflict` on duplicate username.
    fn create_with_invitation(
        &self,
        id: Uuid,
        username: &str,
        token_hash: &[u8],
        expires_at: DateTime<Utc>,
        role: UserRole,
    ) -> impl std::future::Future<Output = AppResult<()>> + Send;

    /// Find the pending invitation whose token hashes to `token_hash`, expired or not.
    fn find_by_invitation_token(
        &self,
        token_hash: &[u8],
    ) -> impl std::future::Future<Output = AppResult<Option<PendingInvitation>>> + Send;

    /// Activate a user account: set password hash and clear invitation token.
    fn activate(
        &self,
        user_id: Uuid,
        password_hash: &str,
    ) -> impl std::future::Future<Output = AppResult<()>> + Send;

    /// Find a user's password hash by user ID.
    fn find_password_hash(
        &self,
        user_id: Uuid,
    ) -> impl std::future::Future<Output = AppResult<String>> + Send;

    /// Update a user's password hash.
    fn change_password(
        &self,
        user_id: Uuid,
        new_password_hash: &str,
    ) -> impl std::future::Future<Output = AppResult<()>> + Send;

    /// Search for users whose username contains the given pattern (case-insensitive).
    /// Returns up to `limit` results as `(id, username)` pairs.
    fn search_by_username(
        &self,
        pattern: &str,
        limit: i64,
    ) -> impl std::future::Future<Output = AppResult<Vec<(Uuid, String)>>> + Send;

    /// Delete a user by ID. Returns `false` if the user does not exist.
    fn delete(&self, id: Uuid) -> impl std::future::Future<Output = AppResult<bool>> + Send;

    /// Set the hash of a reset token on an existing user, clearing the current password.
    /// Returns `false` if the username does not exist.
    fn set_reset_token(
        &self,
        username: &str,
        token_hash: &[u8],
        expires_at: DateTime<Utc>,
    ) -> impl std::future::Future<Output = AppResult<bool>> + Send;

    /// Create an admin user if none exists yet. Returns `true` if a new admin was created.
    fn seed_admin(
        &self,
        username: &str,
        password_hash: &str,
    ) -> impl std::future::Future<Output = AppResult<bool>> + Send;

    /// Store a session under the SHA-256 of its token, purging expired sessions on the way.
    fn create_session(
        &self,
        token_hash: &[u8],
        user_id: Uuid,
        expires_at: DateTime<Utc>,
    ) -> impl std::future::Future<Output = AppResult<()>> + Send;

    /// Find the owner of an unexpired session and their current role.
    fn find_session_user(
        &self,
        token_hash: &[u8],
    ) -> impl std::future::Future<Output = AppResult<Option<(Uuid, UserRole)>>> + Send;

    /// Delete a session. Deleting one that does not exist is not an error.
    fn delete_session(
        &self,
        token_hash: &[u8],
    ) -> impl std::future::Future<Output = AppResult<()>> + Send;

    /// List a user's access tokens, expired ones included, most recently created first.
    fn list_access_tokens(
        &self,
        user_id: Uuid,
    ) -> impl std::future::Future<Output = AppResult<Vec<AccessToken>>> + Send;

    /// Count a user's access tokens, expired ones included.
    fn count_access_tokens(
        &self,
        user_id: Uuid,
    ) -> impl std::future::Future<Output = AppResult<i64>> + Send;

    /// Store an access token under the SHA-256 of the token, with the characters shown of it.
    fn create_access_token(
        &self,
        user_id: Uuid,
        fields: &AccessTokenFields,
        token_hash: &[u8],
        prefix: &str,
    ) -> impl std::future::Future<Output = AppResult<AccessToken>> + Send;

    /// Delete one of a user's access tokens. Returns `false` when they have none with that id.
    fn delete_access_token(
        &self,
        id: Uuid,
        user_id: Uuid,
    ) -> impl std::future::Future<Output = AppResult<bool>> + Send;

    /// Find the owner of an unexpired access token, their current role and what the token
    /// allows, recording that it was used.
    fn find_access_token_user(
        &self,
        token_hash: &[u8],
    ) -> impl std::future::Future<Output = AppResult<Option<(Uuid, UserRole, TokenAccess)>>> + Send;
}

fn parse_role(row: &PgRow) -> AppResult<UserRole> {
    let role: String = row.try_get("role")?;
    role.parse()
        .map_err(|_| AppError::Internal("invalid role in database".to_string()))
}

const ACCESS_TOKEN_COLUMNS: &str =
    "id, user_id, name, prefix, access, expires_at, last_used_at, created_at";

fn parse_access(row: &PgRow) -> AppResult<TokenAccess> {
    row.try_get::<&str, _>("access")?
        .parse()
        .map_err(AppError::Internal)
}

fn row_to_access_token(row: &PgRow) -> AppResult<AccessToken> {
    Ok(AccessToken {
        id: row.try_get("id")?,
        user_id: row.try_get("user_id")?,
        fields: AccessTokenFields {
            name: row.try_get("name")?,
            access: parse_access(row)?,
            expires_at: row.try_get("expires_at")?,
        },
        prefix: row.try_get("prefix")?,
        last_used_at: row.try_get("last_used_at")?,
        created_at: row.try_get("created_at")?,
    })
}

/// PostgreSQL-backed user repository.
#[derive(Clone)]
pub struct PgUserRepository {
    pool: PgPool,
}

impl PgUserRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

impl UserRepository for PgUserRepository {
    async fn create_with_invitation(
        &self,
        id: Uuid,
        username: &str,
        token_hash: &[u8],
        expires_at: DateTime<Utc>,
        role: UserRole,
    ) -> AppResult<()> {
        // Store a placeholder hash that can never match any password.
        let placeholder_hash = "!not-activated";
        sqlx::query(
            "INSERT INTO users \
             (id, username, password_hash, role, invitation_token_hash, invitation_expires_at) \
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(id)
        .bind(username)
        .bind(placeholder_hash)
        .bind(role.as_str())
        .bind(token_hash)
        .bind(expires_at)
        .execute(&self.pool)
        .await
        .map_err(|e| match e {
            sqlx::Error::Database(ref db) if db.constraint() == Some("users_username_key") => {
                AppError::Conflict(format!("username '{username}' already exists"))
            }
            other => AppError::Database(other),
        })?;
        Ok(())
    }

    async fn find_by_invitation_token(
        &self,
        token_hash: &[u8],
    ) -> AppResult<Option<PendingInvitation>> {
        let row = sqlx::query(
            "SELECT id, invitation_expires_at FROM users WHERE invitation_token_hash = $1",
        )
        .bind(token_hash)
        .fetch_optional(&self.pool)
        .await?;
        match row {
            None => Ok(None),
            Some(r) => Ok(Some(PendingInvitation {
                user_id: r.try_get("id")?,
                expires_at: r.try_get("invitation_expires_at")?,
            })),
        }
    }

    async fn activate(&self, user_id: Uuid, password_hash: &str) -> AppResult<()> {
        sqlx::query(
            "UPDATE users \
             SET password_hash = $1, invitation_token_hash = NULL, invitation_expires_at = NULL \
             WHERE id = $2",
        )
        .bind(password_hash)
        .bind(user_id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn find_password_hash(&self, user_id: Uuid) -> AppResult<String> {
        let row = sqlx::query("SELECT password_hash FROM users WHERE id = $1")
            .bind(user_id)
            .fetch_optional(&self.pool)
            .await?;
        match row {
            None => Err(AppError::NotFound),
            Some(r) => Ok(r.try_get("password_hash")?),
        }
    }

    async fn change_password(&self, user_id: Uuid, new_password_hash: &str) -> AppResult<()> {
        sqlx::query("UPDATE users SET password_hash = $1 WHERE id = $2")
            .bind(new_password_hash)
            .bind(user_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    async fn delete(&self, id: Uuid) -> AppResult<bool> {
        let affected = sqlx::query("DELETE FROM users WHERE id = $1")
            .bind(id)
            .execute(&self.pool)
            .await?
            .rows_affected();
        Ok(affected > 0)
    }

    async fn search_by_username(
        &self,
        pattern: &str,
        limit: i64,
    ) -> AppResult<Vec<(Uuid, String)>> {
        let like = format!("%{}%", pattern.to_lowercase());
        let rows = sqlx::query(
            "SELECT id, username FROM users WHERE LOWER(username) LIKE $1 ORDER BY username LIMIT $2",
        )
        .bind(&like)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .iter()
            .map(|r| (r.try_get("id").unwrap(), r.try_get("username").unwrap()))
            .collect())
    }

    async fn set_reset_token(
        &self,
        username: &str,
        token_hash: &[u8],
        expires_at: DateTime<Utc>,
    ) -> AppResult<bool> {
        let affected = sqlx::query(
            "UPDATE users \
             SET invitation_token_hash = $1, invitation_expires_at = $2, \
             password_hash = '!not-activated' \
             WHERE username = $3",
        )
        .bind(token_hash)
        .bind(expires_at)
        .bind(username)
        .execute(&self.pool)
        .await?
        .rows_affected();
        Ok(affected > 0)
    }

    async fn seed_admin(&self, username: &str, password_hash: &str) -> AppResult<bool> {
        let exists = sqlx::query("SELECT id FROM users WHERE role = 'admin' LIMIT 1")
            .fetch_optional(&self.pool)
            .await?;

        if exists.is_some() {
            return Ok(false);
        }

        let id = Uuid::new_v4();
        self.create(id, username, password_hash, UserRole::Admin)
            .await?;
        Ok(true)
    }

    async fn find_by_username(&self, username: &str) -> AppResult<Option<UserCredentials>> {
        let row = sqlx::query("SELECT id, password_hash, role FROM users WHERE username = $1")
            .bind(username)
            .fetch_optional(&self.pool)
            .await?;

        match row {
            None => Ok(None),
            Some(r) => Ok(Some(UserCredentials {
                id: r.try_get("id")?,
                password_hash: r.try_get("password_hash")?,
                role: parse_role(&r)?,
            })),
        }
    }

    async fn create(
        &self,
        id: Uuid,
        username: &str,
        password_hash: &str,
        role: UserRole,
    ) -> AppResult<()> {
        sqlx::query(
            "INSERT INTO users (id, username, password_hash, role) VALUES ($1, $2, $3, $4)",
        )
        .bind(id)
        .bind(username)
        .bind(password_hash)
        .bind(role.as_str())
        .execute(&self.pool)
        .await
        .map_err(|e| match e {
            sqlx::Error::Database(ref db) if db.constraint() == Some("users_username_key") => {
                AppError::Conflict(format!("username '{username}' already exists"))
            }
            other => AppError::Database(other),
        })?;
        Ok(())
    }

    async fn create_session(
        &self,
        token_hash: &[u8],
        user_id: Uuid,
        expires_at: DateTime<Utc>,
    ) -> AppResult<()> {
        sqlx::query("DELETE FROM sessions WHERE expires_at <= now()")
            .execute(&self.pool)
            .await?;
        sqlx::query("INSERT INTO sessions (token_hash, user_id, expires_at) VALUES ($1, $2, $3)")
            .bind(token_hash)
            .bind(user_id)
            .bind(expires_at)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    async fn find_session_user(&self, token_hash: &[u8]) -> AppResult<Option<(Uuid, UserRole)>> {
        let row = sqlx::query(
            "SELECT u.id, u.role FROM sessions s JOIN users u ON u.id = s.user_id \
             WHERE s.token_hash = $1 AND s.expires_at > now()",
        )
        .bind(token_hash)
        .fetch_optional(&self.pool)
        .await?;
        row.map(|r| Ok((r.try_get("id")?, parse_role(&r)?)))
            .transpose()
    }

    async fn delete_session(&self, token_hash: &[u8]) -> AppResult<()> {
        sqlx::query("DELETE FROM sessions WHERE token_hash = $1")
            .bind(token_hash)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    async fn list_access_tokens(&self, user_id: Uuid) -> AppResult<Vec<AccessToken>> {
        let rows = sqlx::query(AssertSqlSafe(format!(
            "SELECT {ACCESS_TOKEN_COLUMNS} FROM access_tokens WHERE user_id = $1 \
             ORDER BY created_at DESC"
        )))
        .bind(user_id)
        .fetch_all(&self.pool)
        .await?;
        rows.iter().map(row_to_access_token).collect()
    }

    async fn count_access_tokens(&self, user_id: Uuid) -> AppResult<i64> {
        let row = sqlx::query("SELECT COUNT(*) AS n FROM access_tokens WHERE user_id = $1")
            .bind(user_id)
            .fetch_one(&self.pool)
            .await?;
        Ok(row.try_get("n")?)
    }

    async fn create_access_token(
        &self,
        user_id: Uuid,
        fields: &AccessTokenFields,
        token_hash: &[u8],
        prefix: &str,
    ) -> AppResult<AccessToken> {
        let row = sqlx::query(AssertSqlSafe(format!(
            "INSERT INTO access_tokens (user_id, name, token_hash, prefix, access, expires_at) \
             VALUES ($1, $2, $3, $4, $5, $6) RETURNING {ACCESS_TOKEN_COLUMNS}"
        )))
        .bind(user_id)
        .bind(&fields.name)
        .bind(token_hash)
        .bind(prefix)
        .bind(fields.access.as_str())
        .bind(fields.expires_at)
        .fetch_one(&self.pool)
        .await?;
        row_to_access_token(&row)
    }

    async fn delete_access_token(&self, id: Uuid, user_id: Uuid) -> AppResult<bool> {
        let result = sqlx::query("DELETE FROM access_tokens WHERE id = $1 AND user_id = $2")
            .bind(id)
            .bind(user_id)
            .execute(&self.pool)
            .await?;
        Ok(result.rows_affected() > 0)
    }

    async fn find_access_token_user(
        &self,
        token_hash: &[u8],
    ) -> AppResult<Option<(Uuid, UserRole, TokenAccess)>> {
        let Some(row) = sqlx::query(
            "SELECT u.id, u.role, t.access, \
             t.last_used_at IS NULL OR t.last_used_at < now() - INTERVAL '1 minute' AS stale \
             FROM access_tokens t JOIN users u ON u.id = t.user_id \
             WHERE t.token_hash = $1 AND (t.expires_at IS NULL OR t.expires_at > now())",
        )
        .bind(token_hash)
        .fetch_optional(&self.pool)
        .await?
        else {
            return Ok(None);
        };
        // Rewriting the row on every request would cost a write per read; a minute is as
        // precise as "last used" needs to be.
        if row.try_get("stale")? {
            sqlx::query("UPDATE access_tokens SET last_used_at = now() WHERE token_hash = $1")
                .bind(token_hash)
                .execute(&self.pool)
                .await?;
        }
        Ok(Some((
            row.try_get("id")?,
            parse_role(&row)?,
            parse_access(&row)?,
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::invitation::IssuedInvitation;
    use crate::auth::invitation::{hash_token, issue};
    use chrono::{SubsecRound, TimeDelta};
    use sqlx::PgPool;
    use std::time::Duration;

    const HOUR: Duration = Duration::from_secs(3600);

    /// What a lookup returns for `invitation`, at the microsecond precision Postgres keeps.
    fn pending(user_id: Uuid, invitation: &IssuedInvitation) -> Option<PendingInvitation> {
        Some(PendingInvitation {
            user_id,
            expires_at: invitation.expires_at.trunc_subsecs(6),
        })
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn find_by_username_returns_none_when_not_found(pool: PgPool) {
        let repo = PgUserRepository::new(pool);
        let result = repo.find_by_username("nonexistent").await.unwrap();
        assert!(result.is_none());
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn create_and_find_user(pool: PgPool) {
        let repo = PgUserRepository::new(pool);
        let id = Uuid::new_v4();
        repo.create(id, "alice", "hash123", UserRole::User)
            .await
            .unwrap();

        let creds = repo.find_by_username("alice").await.unwrap().unwrap();
        assert_eq!(creds.id, id);
        assert_eq!(creds.password_hash, "hash123");
        assert_eq!(creds.role, UserRole::User);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn create_duplicate_username_returns_conflict(pool: PgPool) {
        let repo = PgUserRepository::new(pool);
        let id1 = Uuid::new_v4();
        let id2 = Uuid::new_v4();
        repo.create(id1, "bob", "hash1", UserRole::User)
            .await
            .unwrap();

        let err = repo
            .create(id2, "bob", "hash2", UserRole::User)
            .await
            .unwrap_err();
        assert!(matches!(err, AppError::Conflict(_)));
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn create_with_invitation_and_activate(pool: PgPool) {
        let repo = PgUserRepository::new(pool);
        let id = Uuid::new_v4();
        let invitation = issue(HOUR).unwrap();
        repo.create_with_invitation(
            id,
            "invited",
            &invitation.token_hash,
            invitation.expires_at,
            UserRole::User,
        )
        .await
        .unwrap();

        // User exists but cannot login (placeholder hash)
        let creds = repo.find_by_username("invited").await.unwrap().unwrap();
        assert_eq!(creds.id, id);

        // Token lookup works
        let found = repo
            .find_by_invitation_token(&hash_token(&invitation.token))
            .await
            .unwrap();
        assert_eq!(found, pending(id, &invitation));

        // Activate sets the real password
        repo.activate(id, "real_hash").await.unwrap();
        let creds = repo.find_by_username("invited").await.unwrap().unwrap();
        assert_eq!(creds.password_hash, "real_hash");

        // Token is cleared
        let found = repo
            .find_by_invitation_token(&hash_token(&invitation.token))
            .await
            .unwrap();
        assert!(found.is_none());
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn find_by_invitation_token_returns_none_for_unknown(pool: PgPool) {
        let repo = PgUserRepository::new(pool);
        let result = repo
            .find_by_invitation_token(&hash_token("unknown"))
            .await
            .unwrap();
        assert!(result.is_none());
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn invitation_is_stored_as_hash_and_found_by_hash(pool: PgPool) {
        let repo = PgUserRepository::new(pool.clone());
        let id = Uuid::new_v4();
        let invitation = issue(HOUR).unwrap();
        repo.create_with_invitation(
            id,
            "hashed",
            &invitation.token_hash,
            invitation.expires_at,
            UserRole::User,
        )
        .await
        .unwrap();

        let stored: Vec<u8> =
            sqlx::query_scalar("SELECT invitation_token_hash FROM users WHERE id = $1")
                .bind(id)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(stored, hash_token(&invitation.token));
        assert_ne!(stored, invitation.token.as_bytes());

        assert_eq!(
            repo.find_by_invitation_token(&hash_token(&invitation.token))
                .await
                .unwrap(),
            pending(id, &invitation)
        );
        assert!(
            repo.find_by_invitation_token(invitation.token.as_bytes())
                .await
                .unwrap()
                .is_none()
        );
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn find_by_invitation_token_returns_expired_invitation(pool: PgPool) {
        let repo = PgUserRepository::new(pool);
        let id = Uuid::new_v4();
        let mut invitation = issue(HOUR).unwrap();
        invitation.expires_at = Utc::now() - TimeDelta::hours(1);
        repo.create_with_invitation(
            id,
            "expired",
            &invitation.token_hash,
            invitation.expires_at,
            UserRole::User,
        )
        .await
        .unwrap();

        let found = repo
            .find_by_invitation_token(&invitation.token_hash)
            .await
            .unwrap();
        assert_eq!(found, pending(id, &invitation));
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn create_with_invitation_duplicate_username_returns_conflict(pool: PgPool) {
        let repo = PgUserRepository::new(pool);
        repo.create(Uuid::new_v4(), "taken", "hash", UserRole::User)
            .await
            .unwrap();

        let err = repo
            .create_with_invitation(
                Uuid::new_v4(),
                "taken",
                &hash_token("token"),
                Utc::now(),
                UserRole::User,
            )
            .await
            .unwrap_err();
        assert!(matches!(err, AppError::Conflict(_)));
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn invited_user_placeholder_hash_never_matches(pool: PgPool) {
        use crate::auth;

        let repo = PgUserRepository::new(pool);
        let id = Uuid::new_v4();
        let invitation = issue(HOUR).unwrap();
        repo.create_with_invitation(
            id,
            "pending",
            &invitation.token_hash,
            invitation.expires_at,
            UserRole::User,
        )
        .await
        .unwrap();

        let creds = repo.find_by_username("pending").await.unwrap().unwrap();
        // The placeholder hash must not validate any password attempt
        assert!(auth::verify_password("", &creds.password_hash).is_err());
        assert!(auth::verify_password("password", &creds.password_hash).is_err());
        assert!(auth::verify_password("!not-activated", &creds.password_hash).is_err());
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn full_invitation_flow_create_activate_login(pool: PgPool) {
        use crate::auth;

        let repo = PgUserRepository::new(pool);
        let id = Uuid::new_v4();
        let invitation = issue(HOUR).unwrap();

        // 1. Admin creates user with invitation
        repo.create_with_invitation(
            id,
            "newuser",
            &invitation.token_hash,
            invitation.expires_at,
            UserRole::User,
        )
        .await
        .unwrap();

        // 2. Cannot login yet (placeholder hash)
        let creds = repo.find_by_username("newuser").await.unwrap().unwrap();
        assert!(auth::verify_password("chosen_password", &creds.password_hash).is_err());

        // 3. Activate account with chosen password
        let real_hash = auth::hash_password("chosen_password").unwrap();
        repo.activate(id, &real_hash).await.unwrap();

        // 4. Now login works
        let creds = repo.find_by_username("newuser").await.unwrap().unwrap();
        assert!(auth::verify_password("chosen_password", &creds.password_hash).unwrap());
        assert!(!auth::verify_password("wrong_password", &creds.password_hash).unwrap());

        // 5. Token is consumed, cannot activate again
        assert!(
            repo.find_by_invitation_token(&hash_token(&invitation.token))
                .await
                .unwrap()
                .is_none()
        );
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn delete_user_removes_user(pool: PgPool) {
        let repo = PgUserRepository::new(pool);
        let id = Uuid::new_v4();
        repo.create(id, "deleteme", "hash", UserRole::User)
            .await
            .unwrap();

        assert!(repo.delete(id).await.unwrap());
        assert!(repo.find_by_username("deleteme").await.unwrap().is_none());
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn delete_user_unknown_returns_false(pool: PgPool) {
        let repo = PgUserRepository::new(pool);
        assert!(!repo.delete(Uuid::new_v4()).await.unwrap());
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn search_by_username_returns_matching_users(pool: PgPool) {
        let repo = PgUserRepository::new(pool);
        let id_alice = Uuid::new_v4();
        let id_bob = Uuid::new_v4();
        let id_alicia = Uuid::new_v4();
        repo.create(id_alice, "alice", "hash", UserRole::User)
            .await
            .unwrap();
        repo.create(id_bob, "bob", "hash", UserRole::User)
            .await
            .unwrap();
        repo.create(id_alicia, "alicia", "hash", UserRole::User)
            .await
            .unwrap();

        let results = repo.search_by_username("ali", 10).await.unwrap();
        let usernames: Vec<&str> = results.iter().map(|(_, u)| u.as_str()).collect();
        assert_eq!(usernames, vec!["alice", "alicia"]);

        // Case-insensitive
        let results = repo.search_by_username("ALI", 10).await.unwrap();
        assert_eq!(results.len(), 2);

        // Limit
        let results = repo.search_by_username("ali", 1).await.unwrap();
        assert_eq!(results.len(), 1);

        // No match
        let results = repo.search_by_username("zzz", 10).await.unwrap();
        assert!(results.is_empty());
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn set_reset_token_invalidates_password_and_enables_reactivation(pool: PgPool) {
        use crate::auth;

        let repo = PgUserRepository::new(pool);
        let id = Uuid::new_v4();
        let hash = auth::hash_password("original").unwrap();
        repo.create(id, "resetme", &hash, UserRole::User)
            .await
            .unwrap();

        // Reset generates a token and invalidates the password
        let invitation = issue(HOUR).unwrap();
        assert!(
            repo.set_reset_token("resetme", &invitation.token_hash, invitation.expires_at)
                .await
                .unwrap()
        );

        // Old password no longer works
        let creds = repo.find_by_username("resetme").await.unwrap().unwrap();
        assert!(auth::verify_password("original", &creds.password_hash).is_err());

        // Token lookup works
        assert_eq!(
            repo.find_by_invitation_token(&hash_token(&invitation.token))
                .await
                .unwrap(),
            pending(id, &invitation)
        );

        // Activate with new password
        let new_hash = auth::hash_password("new_password").unwrap();
        repo.activate(id, &new_hash).await.unwrap();

        let creds = repo.find_by_username("resetme").await.unwrap().unwrap();
        assert!(auth::verify_password("new_password", &creds.password_hash).unwrap());

        // Token consumed
        assert!(
            repo.find_by_invitation_token(&hash_token(&invitation.token))
                .await
                .unwrap()
                .is_none()
        );
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn set_reset_token_unknown_user_returns_false(pool: PgPool) {
        let repo = PgUserRepository::new(pool);
        assert!(
            !repo
                .set_reset_token("ghost", &hash_token("token"), Utc::now())
                .await
                .unwrap()
        );
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn change_password_updates_hash(pool: PgPool) {
        use crate::auth;

        let repo = PgUserRepository::new(pool);
        let id = Uuid::new_v4();
        let original = auth::hash_password("old_pass").unwrap();
        repo.create(id, "user1", &original, UserRole::User)
            .await
            .unwrap();

        let new_hash = auth::hash_password("new_pass").unwrap();
        repo.change_password(id, &new_hash).await.unwrap();

        let creds = repo.find_by_username("user1").await.unwrap().unwrap();
        assert!(auth::verify_password("new_pass", &creds.password_hash).unwrap());
        assert!(!auth::verify_password("old_pass", &creds.password_hash).unwrap());
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn find_password_hash_returns_hash(pool: PgPool) {
        let repo = PgUserRepository::new(pool);
        let id = Uuid::new_v4();
        repo.create(id, "user2", "myhash", UserRole::User)
            .await
            .unwrap();

        let hash = repo.find_password_hash(id).await.unwrap();
        assert_eq!(hash, "myhash");
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn find_password_hash_unknown_user_returns_not_found(pool: PgPool) {
        let repo = PgUserRepository::new(pool);
        let err = repo.find_password_hash(Uuid::new_v4()).await.unwrap_err();
        assert!(matches!(err, AppError::NotFound));
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn create_admin_user(pool: PgPool) {
        let repo = PgUserRepository::new(pool);
        let id = Uuid::new_v4();
        repo.create(id, "admin_user", "adminhash", UserRole::Admin)
            .await
            .unwrap();

        let creds = repo.find_by_username("admin_user").await.unwrap().unwrap();
        assert_eq!(creds.role, UserRole::Admin);
    }

    async fn user_with_session(repo: &PgUserRepository, expires_at: DateTime<Utc>) -> Uuid {
        let id = Uuid::new_v4();
        repo.create(id, "carol", "hash", UserRole::Admin)
            .await
            .unwrap();
        repo.create_session(b"token-hash", id, expires_at)
            .await
            .unwrap();
        id
    }

    fn in_an_hour() -> DateTime<Utc> {
        Utc::now() + chrono::TimeDelta::hours(1)
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn live_session_resolves_to_its_owner(pool: PgPool) {
        let repo = PgUserRepository::new(pool);
        let id = user_with_session(&repo, in_an_hour()).await;

        let found = repo.find_session_user(b"token-hash").await.unwrap();
        assert_eq!(found, Some((id, UserRole::Admin)));
        assert_eq!(repo.find_session_user(b"other").await.unwrap(), None);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn expired_session_is_not_found(pool: PgPool) {
        let repo = PgUserRepository::new(pool);
        user_with_session(&repo, Utc::now() - chrono::TimeDelta::seconds(1)).await;

        assert_eq!(repo.find_session_user(b"token-hash").await.unwrap(), None);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn deleted_session_is_not_found(pool: PgPool) {
        let repo = PgUserRepository::new(pool);
        user_with_session(&repo, in_an_hour()).await;

        repo.delete_session(b"token-hash").await.unwrap();
        repo.delete_session(b"token-hash").await.unwrap();

        assert_eq!(repo.find_session_user(b"token-hash").await.unwrap(), None);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn session_reads_the_current_role(pool: PgPool) {
        let repo = PgUserRepository::new(pool.clone());
        let id = user_with_session(&repo, in_an_hour()).await;

        sqlx::query("UPDATE users SET role = 'user' WHERE id = $1")
            .bind(id)
            .execute(&pool)
            .await
            .unwrap();

        let found = repo.find_session_user(b"token-hash").await.unwrap();
        assert_eq!(found, Some((id, UserRole::User)));
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn deleting_the_user_ends_their_sessions(pool: PgPool) {
        let repo = PgUserRepository::new(pool);
        let id = user_with_session(&repo, in_an_hour()).await;

        repo.delete(id).await.unwrap();

        assert_eq!(repo.find_session_user(b"token-hash").await.unwrap(), None);
    }

    fn token_fields(expires_at: Option<DateTime<Utc>>) -> AccessTokenFields {
        AccessTokenFields {
            name: "Claude Code".to_string(),
            access: TokenAccess::Read,
            expires_at,
        }
    }

    async fn user_with_access_token(
        repo: &PgUserRepository,
        expires_at: Option<DateTime<Utc>>,
    ) -> (Uuid, AccessToken) {
        let id = Uuid::new_v4();
        repo.create(id, "dave", "hash", UserRole::User)
            .await
            .unwrap();
        let token = repo
            .create_access_token(id, &token_fields(expires_at), b"token-hash", "rdn_12345678")
            .await
            .unwrap();
        (id, token)
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn access_token_is_stored_and_listed_without_its_hash(pool: PgPool) {
        let repo = PgUserRepository::new(pool);
        let expires_at = in_an_hour().trunc_subsecs(6);
        let (id, token) = user_with_access_token(&repo, Some(expires_at)).await;

        assert_eq!(token.user_id, id);
        assert_eq!(token.prefix, "rdn_12345678");
        assert_eq!(token.fields, token_fields(Some(expires_at)));
        assert_eq!(token.last_used_at, None);
        assert_eq!(repo.list_access_tokens(id).await.unwrap(), vec![token]);
        assert_eq!(repo.count_access_tokens(id).await.unwrap(), 1);
        assert!(
            repo.list_access_tokens(Uuid::new_v4())
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn access_token_resolves_to_its_owner_and_records_its_use(pool: PgPool) {
        let repo = PgUserRepository::new(pool);
        let (id, _) = user_with_access_token(&repo, None).await;

        let found = repo.find_access_token_user(b"token-hash").await.unwrap();
        assert_eq!(found, Some((id, UserRole::User, TokenAccess::Read)));
        let listed = repo.list_access_tokens(id).await.unwrap();
        assert!(listed[0].last_used_at.is_some());
        assert_eq!(repo.find_access_token_user(b"other").await.unwrap(), None);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn access_token_use_is_recorded_at_most_once_a_minute(pool: PgPool) {
        let repo = PgUserRepository::new(pool.clone());
        let (id, _) = user_with_access_token(&repo, None).await;
        let recent = Utc::now() - TimeDelta::seconds(30);
        sqlx::query("UPDATE access_tokens SET last_used_at = $1")
            .bind(recent)
            .execute(&pool)
            .await
            .unwrap();

        repo.find_access_token_user(b"token-hash").await.unwrap();

        let listed = repo.list_access_tokens(id).await.unwrap();
        assert_eq!(listed[0].last_used_at, Some(recent.trunc_subsecs(6)));
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn expired_access_token_is_not_found(pool: PgPool) {
        let repo = PgUserRepository::new(pool);
        user_with_access_token(&repo, Some(Utc::now() - TimeDelta::seconds(1))).await;

        assert_eq!(
            repo.find_access_token_user(b"token-hash").await.unwrap(),
            None
        );
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn access_token_is_deleted_only_by_its_owner(pool: PgPool) {
        let repo = PgUserRepository::new(pool);
        let (id, token) = user_with_access_token(&repo, None).await;

        assert!(
            !repo
                .delete_access_token(token.id, Uuid::new_v4())
                .await
                .unwrap()
        );
        assert!(repo.delete_access_token(token.id, id).await.unwrap());
        assert!(!repo.delete_access_token(token.id, id).await.unwrap());
        assert_eq!(
            repo.find_access_token_user(b"token-hash").await.unwrap(),
            None
        );
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn opening_a_session_purges_expired_ones(pool: PgPool) {
        let repo = PgUserRepository::new(pool.clone());
        let id = user_with_session(&repo, Utc::now() - chrono::TimeDelta::seconds(1)).await;

        repo.create_session(b"fresh", id, in_an_hour())
            .await
            .unwrap();

        let hashes: Vec<Vec<u8>> = sqlx::query_scalar("SELECT token_hash FROM sessions")
            .fetch_all(&pool)
            .await
            .unwrap();
        assert_eq!(hashes, vec![b"fresh".to_vec()]);
    }
}
