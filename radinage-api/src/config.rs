use clap::Parser;
use std::time::Duration;

#[derive(Parser, Clone, Debug)]
#[command(name = "radinage-api", about = "Radinage bank tracking API")]
pub struct Config {
    /// PostgreSQL connection URL.
    #[arg(long, env = "DATABASE_URL")]
    pub database_url: String,

    /// HTTP listen address.
    #[arg(long, env = "LISTEN_ADDR", default_value = "0.0.0.0:3000")]
    pub listen_addr: String,

    /// Tracing filter directive (e.g. "info", "radinage_api=debug,tower_http=trace").
    #[arg(long, env = "LOG_FILTER", default_value = "info")]
    pub log_filter: String,

    /// Emit logs in JSON format.
    #[arg(long, env = "LOG_JSON", default_value_t = false)]
    pub log_json: bool,

    /// Session lifetime in seconds, from login to the token's expiry.
    #[arg(long, env = "SESSION_LIFETIME_SECS", default_value_t = 86400)]
    pub session_lifetime_secs: u64,

    /// Lifetime of invitation and password-reset links, in seconds.
    #[arg(long, env = "INVITATION_EXPIRATION_SECS", default_value_t = 259_200)]
    pub invitation_expiration_secs: u64,

    /// Admin account username (used for initial seeding).
    #[arg(long, env = "ADMIN_USERNAME", default_value = "admin")]
    pub admin_username: String,

    /// Admin account password (used for initial seeding).
    #[arg(long, env = "ADMIN_PASSWORD")]
    pub admin_password: String,

    /// Allowed CORS origins (comma-separated). If empty, no cross-origin request is allowed.
    #[arg(long, env = "CORS_ORIGINS", value_delimiter = ',')]
    pub cors_origins: Vec<String>,

    /// Maximum number of budgets a single user can create.
    #[arg(long, env = "MAX_BUDGETS_PER_USER", default_value_t = 100)]
    pub max_budgets_per_user: u32,

    /// Maximum number of import profiles a single user can create.
    #[arg(long, env = "MAX_IMPORT_PROFILES_PER_USER", default_value_t = 20)]
    pub max_import_profiles_per_user: u32,

    /// Maximum number of categories a single user can create.
    #[arg(long, env = "MAX_CATEGORIES_PER_USER", default_value_t = 50)]
    pub max_categories_per_user: u32,

    /// Maximum number of ignore rules a single user can create.
    #[arg(long, env = "MAX_IGNORE_RULES_PER_USER", default_value_t = 100)]
    pub max_ignore_rules_per_user: u32,

    /// Maximum number of transfer rules a single user can create.
    #[arg(long, env = "MAX_TRANSFER_RULES_PER_USER", default_value_t = 100)]
    pub max_transfer_rules_per_user: u32,

    /// Maximum number of accounts a single user can create.
    #[arg(long, env = "MAX_ACCOUNTS_PER_USER", default_value_t = 20)]
    pub max_accounts_per_user: u32,

    /// Maximum number of access tokens a single user can create, expired ones included.
    #[arg(long, env = "MAX_ACCESS_TOKENS_PER_USER", default_value_t = 20)]
    pub max_access_tokens_per_user: u32,

    /// Show the MCP page in the webapp, explaining how to reach the API from an MCP client.
    /// Requires `--mcp-url`.
    #[arg(long, env = "MCP_ENABLED", default_value_t = false)]
    pub mcp_enabled: bool,

    /// Public URL of the MCP server clients connect to (e.g. "https://mcp.example.com/mcp").
    #[arg(long, env = "MCP_URL")]
    pub mcp_url: Option<String>,

    /// Root path prefix for all API routes (e.g. "api/v1"). Empty by default.
    /// A leading "/" is stripped automatically.
    #[arg(long, env = "ROOT_PATH", default_value = "")]
    pub root_path: String,

    /// Base URL of the web application, used to generate invitation links.
    /// Example: "https://radinage.example.com"
    #[arg(long, env = "WEBAPP_URL")]
    pub webapp_url: String,
}

impl Config {
    /// Fail on settings that only make sense together.
    ///
    /// # Errors
    ///
    /// When MCP is enabled without its URL.
    pub fn validate(&self) -> Result<(), String> {
        if self.mcp_enabled && self.mcp_url.as_deref().is_none_or(str::is_empty) {
            return Err("MCP_URL is required when MCP_ENABLED is set".to_string());
        }
        Ok(())
    }

    /// The URL of the MCP server, when the MCP feature is enabled.
    pub fn mcp_url(&self) -> Option<&str> {
        self.mcp_url
            .as_deref()
            .filter(|url| self.mcp_enabled && !url.is_empty())
    }

    pub fn session_lifetime(&self) -> Duration {
        Duration::from_secs(self.session_lifetime_secs)
    }

    pub fn invitation_expiration(&self) -> Duration {
        Duration::from_secs(self.invitation_expiration_secs)
    }

    /// Returns the normalized root path with a leading "/" suitable for nesting.
    /// Returns `None` when the root path is empty (no nesting needed).
    pub fn normalized_root_path(&self) -> Option<String> {
        let trimmed = self.root_path.trim_start_matches('/');
        if trimmed.is_empty() {
            None
        } else {
            Some(format!("/{trimmed}"))
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::test_util::make_test_config;

    #[test]
    fn mcp_url_is_given_only_when_mcp_is_enabled() {
        let mut config = make_test_config();
        config.mcp_url = Some("https://mcp.example.com/mcp".to_string());
        assert_eq!(config.mcp_url(), None);

        config.mcp_enabled = true;
        assert_eq!(config.mcp_url(), Some("https://mcp.example.com/mcp"));
        assert_eq!(config.validate(), Ok(()));
    }

    #[test]
    fn enabling_mcp_requires_its_url() {
        let mut config = make_test_config();
        config.mcp_enabled = true;
        assert!(config.validate().is_err());

        config.mcp_url = Some(String::new());
        assert!(config.validate().is_err());
    }
}
