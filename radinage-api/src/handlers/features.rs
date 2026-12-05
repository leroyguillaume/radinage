use crate::{AppState, auth::middleware::AuthUser};
use axum::{Json, extract::State};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The optional features this deployment turns on.
#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FeaturesResponse {
    /// The MCP server to reach the API from an MCP client, null when the feature is off.
    pub mcp: Option<McpFeatureResponse>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct McpFeatureResponse {
    /// URL MCP clients connect to.
    pub url: String,
}

pub async fn get_features<U, O, B, P, C, R, A>(
    State(state): State<AppState<U, O, B, P, C, R, A>>,
    _: AuthUser,
) -> Json<FeaturesResponse> {
    Json(FeaturesResponse {
        mcp: state.config.mcp_url().map(|url| McpFeatureResponse {
            url: url.to_string(),
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        domain::user::UserRole,
        test_util::{
            auth_header, build_test_router, json_request, make_test_config,
            make_test_state_with_config, response_json,
        },
    };
    use axum::http::StatusCode;
    use tower::ServiceExt;
    use uuid::Uuid;

    async fn features(mcp_enabled: bool) -> FeaturesResponse {
        let mut config = make_test_config();
        config.mcp_enabled = mcp_enabled;
        config.mcp_url = Some("https://mcp.example.com/mcp".to_string());
        let state = make_test_state_with_config(config);
        let auth = auth_header(Uuid::new_v4(), UserRole::User);

        let response = build_test_router(state)
            .oneshot(json_request("GET", "/features", None, Some(&auth)))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        response_json(response).await
    }

    #[tokio::test]
    async fn mcp_is_absent_when_disabled() {
        assert!(features(false).await.mcp.is_none());
    }

    #[tokio::test]
    async fn mcp_carries_its_url_when_enabled() {
        let mcp = features(true).await.mcp.unwrap();
        assert_eq!(mcp.url, "https://mcp.example.com/mcp");
    }
}
