use chrono::{DateTime, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

string_enum! {
    /// What a request authenticated by an access token may do.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
    #[schemars(transform = crate::schema::flatten_string_enum)]
    #[serde(rename_all = "camelCase")]
    pub enum TokenAccess ("token access") {
        /// `GET` requests only.
        Read => "read",
        /// Any request a session could make, user and token management aside.
        ReadWrite => "readWrite",
    }
}

/// What a user sets when creating an access token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccessTokenFields {
    pub name: String,
    pub access: TokenAccess,
    /// `None` for a token that never expires.
    pub expires_at: Option<DateTime<Utc>>,
}

/// An access token as stored: never the token itself, only its hash and first characters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccessToken {
    pub id: Uuid,
    pub user_id: Uuid,
    pub fields: AccessTokenFields,
    pub prefix: String,
    pub last_used_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn access_round_trips_through_its_string() {
        for access in TokenAccess::ALL {
            assert_eq!(access.as_str().parse::<TokenAccess>().as_ref(), Ok(access));
            assert_eq!(
                serde_json::to_string(access).unwrap(),
                format!("\"{}\"", access.as_str())
            );
        }
        assert!("admin".parse::<TokenAccess>().is_err());
    }
}
