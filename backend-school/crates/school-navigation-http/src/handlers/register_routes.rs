use crate::state::NavigationHttpState;
use school_auth_context::origin::extract_subdomain_from_request;
use school_auth_context::tenant::tenant_context_by_subdomain;
use school_http::HttpError as AppError;
use school_navigation::models::RouteRegistration;
use school_navigation::models::RouteRegistrationResponse;
use school_navigation::services::route_registration_service;

use subtle::ConstantTimeEq;

use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    Json as JsonResponse,
};

/// Synchronize the complete frontend route inventory after tenant deployment.
pub async fn register_routes(
    State(state): State<NavigationHttpState>,
    headers: HeaderMap,
    JsonResponse(data): JsonResponse<RouteRegistration>,
) -> Result<impl IntoResponse, AppError> {
    let deploy_key = headers.get("X-Deploy-Key").and_then(|h| h.to_str().ok());
    let expected_key = std::env::var("DEPLOY_KEY").unwrap_or_default();

    match verify_deploy_key(deploy_key, &expected_key) {
        DeployKeyCheck::Accepted => {}
        DeployKeyCheck::Unconfigured => {
            tracing::error!("DEPLOY_KEY is missing or shorter than the required minimum");
            return Err(AppError::InternalServerError(
                "Server configuration error".to_string(),
            ));
        }
        DeployKeyCheck::Rejected => {
            tracing::warn!("Invalid deploy key provided");
            return Err(AppError::AuthError("Invalid deploy key".to_string()));
        }
    }

    let subdomain = extract_subdomain_from_request(&headers).map_err(|_| {
        tracing::warn!("No subdomain provided for route registration");
        AppError::BadRequest("No subdomain specified".to_string())
    })?;

    let pool = tenant_context_by_subdomain(&state.auth_runtime, &subdomain)
        .await?
        .pool;
    let outcome = route_registration_service::sync_routes(&pool, &data).await?;

    Ok((
        StatusCode::OK,
        JsonResponse(RouteRegistrationResponse {
            success: true,
            registered: outcome.registered,
            message: format!(
                "Synced {} routes (preserved user customizations)",
                outcome.registered
            ),
        }),
    ))
}

/// Same minimum the installer enforces for deployment secrets.
const MIN_DEPLOY_KEY_LEN: usize = 16;

#[derive(Debug, PartialEq, Eq)]
enum DeployKeyCheck {
    Accepted,
    Rejected,
    Unconfigured,
}

/// Example-file and fixture wording the installer also rejects (`config.sh`).
fn is_placeholder(key: &str) -> bool {
    let key = key.to_ascii_lowercase();
    let compact: String = key.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    [
        "changeme",
        "replaceme",
        "placeholder",
        "dummy",
        "yoursecret",
    ]
    .iter()
    .any(|marker| compact.contains(marker))
        || key.contains("test-only")
}

/// Fail closed when the server key is unset, too short or a published placeholder, so an empty or short
/// configuration can never be matched by an empty or guessed header. Comparison is
/// constant-time.
fn verify_deploy_key(provided: Option<&str>, expected: &str) -> DeployKeyCheck {
    if expected.trim().len() < MIN_DEPLOY_KEY_LEN || is_placeholder(expected) {
        return DeployKeyCheck::Unconfigured;
    }
    match provided {
        Some(provided) if bool::from(provided.as_bytes().ct_eq(expected.as_bytes())) => {
            DeployKeyCheck::Accepted
        }
        _ => DeployKeyCheck::Rejected,
    }
}

#[cfg(test)]
mod tests {
    use super::{verify_deploy_key, DeployKeyCheck};

    const KEY: &str = "0123456789abcdef0123";

    #[test]
    fn unset_empty_or_short_server_key_never_accepts_a_request() {
        for expected in [
            "",
            "   ",
            "short-key",
            "0123456789abcde",
            "local-dev-key-change-me",
            "local-dev-key-change-me-in-production",
            "Replace_Me_With_A_Real_Deploy_Key",
            "deploy-placeholder-value",
            "test-only-deploy-key",
            "dummy-deploy-key-value",
            "your-secret-deploy-key",
        ] {
            for provided in [None, Some(""), Some(expected), Some(KEY)] {
                assert_eq!(
                    verify_deploy_key(provided, expected),
                    DeployKeyCheck::Unconfigured,
                    "expected={expected:?} provided={provided:?}"
                );
            }
        }
    }

    #[test]
    fn only_the_exact_configured_key_is_accepted() {
        assert_eq!(verify_deploy_key(Some(KEY), KEY), DeployKeyCheck::Accepted);
        for provided in [
            None,
            Some(""),
            Some("0123456789abcdef012"),
            Some("0123456789abcdef01234"),
            Some("0123456789ABCDEF0123"),
            Some(" 0123456789abcdef0123"),
        ] {
            assert_eq!(
                verify_deploy_key(provided, KEY),
                DeployKeyCheck::Rejected,
                "{provided:?}"
            );
        }
    }
}
