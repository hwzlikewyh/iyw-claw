use super::*;
use crate::db::{init_database_with_user_memory_root, service::app_metadata_service};
use crate::models::agent::AgentType;
use crate::user_memory::{
    AgentMemoryAppend, UserMemoryDocumentId as Doc, UserMemoryEntryListRequest, UserMemoryOrigin,
};
use axum::{routing::post, Router};
use sea_orm::DatabaseConnection;
use serde_json::json;
use std::path::Path;

mod fixture;
mod vector_protocol;
use fixture::{exchange, Storage};
use vector_protocol::verify_vector_protocol;
async fn login(db: &DatabaseConnection, user: &str) {
    let session = if user.is_empty() {
        json!({})
    } else {
        json!({
            "session_id":user,"org_code":"example","expires_at_ms":chrono::Utc::now().timestamp_millis()+3_600_000,
            "token":{"access_token":user}
        })
    };
    app_metadata_service::upsert_value(db, "iyw_account_session", &session.to_string())
        .await
        .unwrap();
    crate::commands::iyw_account::initialize_model_gateway_auth(db)
        .await
        .unwrap();
}

async fn device(root: &Path) -> UserMemoryService {
    std::fs::create_dir_all(root).unwrap();
    let mem = root.join("mem");
    let db = init_database_with_user_memory_root(root, "0.1.437", Some(&mem))
        .await
        .unwrap();
    UserMemoryService::new(db.conn, mem)
}

async fn visible(s: &UserMemoryService) -> Vec<String> {
    s.list_memory_entries(UserMemoryEntryListRequest {
        document: Doc::Memory,
        offset: 0,
        query: String::new(),
        include_inactive: false,
    })
    .await
    .unwrap()
    .entries
    .into_iter()
    .map(|e| e.content)
    .collect()
}

#[tokio::test]
async fn sync_two_devices_and_revoke_on_identity_change() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = std::env::var("IYW_MEMORY_CONTRACT_TEST_PORT")
        .ok()
        .and_then(|value| value.parse::<u16>().ok())
        .map(|port| format!("http://127.0.0.1:{port}"))
        .unwrap_or_else(|| format!("http://{}", listener.local_addr().unwrap()));
    protocol::TEST_ENDPOINT.set(endpoint).unwrap();
    let router = Router::new()
        .route("/v1/memory/sync", post(exchange))
        .route("/v1/memory/query", post(exchange))
        .with_state(Storage::default());
    let task = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let tmp = tempfile::tempdir().unwrap();
    let a = device(&tmp.path().join("a")).await;
    let b = device(&tmp.path().join("b")).await;
    login(&a.db, "example-a").await;
    let content = "跨设备验收偏好";
    a.append_user_memory_manual(AgentMemoryAppend {
        agent_type: AgentType::Codex,
        content: content.into(),
    })
    .await
    .unwrap();
    a.sync_account(None).await.unwrap();
    if std::env::var("IYW_MEMORY_CONTRACT_TEST_PORT").is_ok() {
        verify_vector_protocol(&a).await;
    }
    a.bind_memory_conversation("123").await.unwrap();
    assert!(a.owns_memory_conversation("123").await.unwrap());
    b.sync_account(None).await.unwrap();
    assert!(visible(&b).await.iter().any(|item| item == content));
    assert!(b
        .read_documents_for_agent(&[Doc::Memory])
        .await
        .unwrap()
        .documents[0]
        .content
        .contains(content));
    assert!(
        !b.settings_snapshot().await.unwrap().documents[&Doc::Memory]
            .content
            .contains(content)
    );
    verify_switch(&a, &b).await;
    verify_withdrawal(&a, &b, content).await;
    verify_documents(&a, &b).await;
    verify_stale_and_disabled(&a, &b).await;
    task.abort();
}

async fn verify_switch(a: &UserMemoryService, b: &UserMemoryService) {
    let original = protocol::access().unwrap();
    let prior_context = a
        .context_for(AgentType::Codex, UserMemoryOrigin::Root)
        .await
        .unwrap();
    assert!(prior_context.owns_active_login());
    login(&b.db, "").await;
    assert!(!original.current());
    assert!(!prior_context.owns_active_login());
    assert!(b.account_status().locked);
    assert!(b.sync_account(None).await.is_err());
    assert!(b.account_visible().is_none());
    assert!(a.snapshot().await.is_err());
    login(&b.db, "example-b").await;
    assert!(a.snapshot().await.is_err());
    a.sync_account(None).await.unwrap();
    assert!(visible(a).await.is_empty());
    let other = a.account_target().unwrap().unwrap();
    assert!(!other.owns_memory_conversation("123").await.unwrap());
    assert!(other.bind_memory_conversation("123").await.is_err());
    a.harvest_status().await.unwrap();
    let ctx = a
        .context_for(AgentType::Codex, UserMemoryOrigin::Root)
        .await
        .unwrap();
    assert!(ctx.capabilities.read_context.available);
    let recent = a.account_memory(AccountMemoryAction::Recent).await.unwrap();
    assert!(recent.as_array().unwrap().is_empty());
    assert!(a.account_visible().is_none());
}

async fn verify_withdrawal(a: &UserMemoryService, b: &UserMemoryService, content: &str) {
    login(&b.db, "example-a").await;
    b.sync_account(None).await.unwrap();
    let item = b.account.data().unwrap().items[0].clone();
    let version = b.account_status().version;
    b.sync_account(Some(AccountMemoryAction::Withdraw {
        key: item.key,
        version,
    }))
    .await
    .unwrap();
    assert!(visible(b).await.is_empty());
    a.sync_account(None).await.unwrap();
    let item = a.account.data().unwrap().removed.first().unwrap().clone();
    a.sync_account(Some(AccountMemoryAction::Restore {
        key: item,
        version: a.account_status().version,
    }))
    .await
    .unwrap();
    b.sync_account(None).await.unwrap();
    assert_eq!(visible(b).await, vec![content]);
    clear_synced(b).await;
    assert!(visible(b).await.is_empty());
    b.sync_account(None).await.unwrap();
    a.sync_account(None).await.unwrap();
    assert!(visible(b).await.is_empty());
    assert!(a.account.data().unwrap().items.is_empty());
}

async fn clear_synced(b: &UserMemoryService) {
    use crate::user_memory::ClearUserMemoryRequest;
    let page = b
        .list_memory_entries(UserMemoryEntryListRequest {
            document: Doc::Memory,
            offset: 0,
            query: String::new(),
            include_inactive: true,
        })
        .await
        .unwrap();
    let request: ClearUserMemoryRequest = serde_json::from_value(json!({
        "scope":"memory","expectedRevision":page.revision, "purgeBackups":false,
        "confirmation":"CLEAR","cloudVersion":b.account_status().version
    }))
    .unwrap();
    b.clear_user_memory(request).await.unwrap();
}

#[test]
fn reject_private_records_before_upload() {
    for value in [
        "保留 13900001111",
        "记录 token = abc",
        "请联系：test@example.net。",
        "API-KEY: abc",
        "secret abc",
    ] {
        assert!(!protocol::allowed(value));
    }
    assert!(protocol::allowed("我喜欢用中文回复"));
}

async fn verify_documents(a: &UserMemoryService, b: &UserMemoryService) {
    let prior = a.snapshot().await.unwrap();
    let patch = serde_json::from_value(json!({"expectedRevision":prior.revision,"documents":{
        "profile":{"expectedEtag":prior.documents[&Doc::Profile].etag,"content":"长途徒步偏好清单"},
        "soul":{"expectedEtag":prior.documents[&Doc::Soul].etag,"content":"长途徒步需要简洁沟通"}
    }}))
    .unwrap();
    a.update(patch).await.unwrap();
    a.sync_account(None).await.unwrap();
    b.sync_account(None).await.unwrap();
    let records = b
        .read_documents_for_agent(&[Doc::Profile, Doc::Soul])
        .await
        .unwrap();
    assert!(records
        .documents
        .iter()
        .all(|doc| doc.content.contains("长途徒步")));
    let profile = b
        .account
        .data()
        .unwrap()
        .items
        .iter()
        .find(|i| i.kind == "profile")
        .cloned()
        .unwrap();
    let graph = b
        .memory_graph(Doc::Profile, &view::cloud_id(&profile))
        .await
        .unwrap();
    assert!(graph["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .any(|n| n["document"] == "soul" && n["relation"] == "topic"));
    verify_recall(b).await;
    assert!(!b.snapshot().await.unwrap().documents[&Doc::Profile]
        .content
        .contains("长途徒步"));
    clear_synced(b).await;
    b.sync_account(None).await.unwrap();
    assert_eq!(b.account.data().unwrap().items.len(), 2);
}

async fn verify_recall(b: &UserMemoryService) {
    use crate::user_memory::{UserMemoryRecallRequest, UserMemoryRecallScope};
    let request = UserMemoryRecallRequest {
        query: "长途徒步".into(),
        limit: Some(2),
    };
    let auto = b
        .recall_prefetch(request.clone(), UserMemoryRecallScope::global())
        .await
        .unwrap();
    assert!(auto.items.iter().any(|i| i.content.contains("长途徒步")));
    let hits = b
        .recall(request, UserMemoryRecallScope::global())
        .await
        .unwrap();
    assert!(hits.items.iter().any(|i| i.content.contains("长途徒步")));
}

async fn verify_stale_and_disabled(a: &UserMemoryService, b: &UserMemoryService) {
    let old = a.account.data().unwrap();
    let entry = old.items.first().unwrap().key.clone();
    assert!(a
        .sync_account(Some(AccountMemoryAction::Withdraw {
            key: entry,
            version: "0".into()
        }))
        .await
        .is_err());
    assert_eq!(a.account.data().unwrap().version, old.version);
    let snapshot = b.snapshot().await.unwrap();
    let params =
        serde_json::from_value(json!({"expectedRevision":snapshot.revision,"enabled":false}))
            .unwrap();
    b.update(params).await.unwrap();
    let status = b.sync_account(None).await.unwrap();
    assert_eq!(status.state, "disabled");
    assert!(b.account_visible().is_none());
    assert!(b.account.data().is_none());
    assert!(!b.account_status().locked);
}
