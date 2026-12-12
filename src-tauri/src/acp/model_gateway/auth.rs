//! 本地只认可当前登录会话的 Fusion token，不签发另一套本地凭据。
use std::sync::{OnceLock, RwLock};

use sha2::{Digest, Sha256};

use super::error::GatewayError;

struct Credential {
    digest: [u8; 32],
    expires_at_ms: i64,
    scope: AccountScope,
}

#[derive(Clone, Copy, Hash, Eq, PartialEq)]
pub(crate) struct AccountScope(pub(super) [u8; 32]);

impl AccountScope {
    pub(crate) fn check(self, token: &str) -> Result<(), GatewayError> {
        if scope(token).ok() == Some(self) {
            Ok(())
        } else {
            tracing::warn!(target: "model_gateway", code = "workspace_switching",
                "account changed during request; original request stopped");
            Err(GatewayError {
                status: axum::http::StatusCode::CONFLICT,
                code: "workspace_switching",
                message: "Account or workspace changed; submit the request again",
            })
        }
    }
}

fn credentials() -> &'static RwLock<Option<Credential>> {
    static CURRENT: OnceLock<RwLock<Option<Credential>>> = OnceLock::new();
    CURRENT.get_or_init(|| RwLock::new(None))
}

pub(crate) fn update_credentials(
    token: Option<&str>,
    expires_at_ms: Option<i64>,
    identity: Option<(&str, Option<&str>)>,
) {
    let next = token
        .zip(expires_at_ms)
        .zip(identity)
        .filter(|((token, _), _)| !token.trim().is_empty())
        .map(
            |((token, expires_at_ms), (session, organization))| Credential {
                digest: Sha256::digest(token.trim().as_bytes()).into(),
                expires_at_ms,
                scope: account_scope(session, organization, token),
            },
        );
    match credentials().write() {
        Ok(mut current) => {
            if current.as_ref().map(|value| value.scope) != next.as_ref().map(|value| value.scope) {
                tracing::info!(target: "model_gateway", ready = next.is_some(),
                    "account resource scope changed");
            }
            *current = next;
        }
        Err(_) => {
            tracing::error!(target: "model_gateway", "local credential state unavailable; requests remain blocked")
        }
    }
}

pub(super) fn check(token: &str) -> Result<(), GatewayError> {
    scope(token).map(|_| ())
}

pub(crate) fn scope(token: &str) -> Result<AccountScope, GatewayError> {
    if crate::commands::iyw_account::workspace_switching() {
        return Err(GatewayError::unauthorized());
    }
    let digest: [u8; 32] = Sha256::digest(token.as_bytes()).into();
    let current = credentials()
        .read()
        .map_err(|_| GatewayError::unauthorized())?;
    if let Some(credential) = current.as_ref().filter(|credential| {
        credential.digest == digest
            && chrono::Utc::now().timestamp_millis() < credential.expires_at_ms
    }) {
        Ok(credential.scope)
    } else {
        Err(GatewayError::unauthorized())
    }
}

fn account_scope(session: &str, organization: Option<&str>, token: &str) -> AccountScope {
    let mut hash = Sha256::new();
    // 旧安装可能尚无 session_id，仍需按凭据隔离不同账号。
    let identity = if session.is_empty() {
        token.trim()
    } else {
        session
    };
    for part in [identity, organization.unwrap_or_default()] {
        hash.update((part.len() as u64).to_be_bytes());
        hash.update(part.as_bytes());
    }
    AccountScope(hash.finalize().into())
}
