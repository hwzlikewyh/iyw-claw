use super::protocol::Snapshot;
use super::{
    protocol::{access, key},
    UserMemoryService,
};
use std::sync::OnceLock;

impl Snapshot {
    fn supports(&self, model: &str, dim: usize) -> bool {
        self.vector_spaces.iter().any(|s| {
            s.metric == "COSINE"
                && s.model == model
                && s.dimensions == dim
                && dim > 0
                && dim <= MAX_DIM
        })
    }
}

const MAX_DIM: usize = 4096;
const MAX_UPLOADS: usize = 2;

impl UserMemoryService {
    #[cfg(all(feature = "memory-semantic", target_pointer_width = "64"))]
    pub(in crate::user_memory) fn offer_account_vector(
        &self,
        model: &str,
        text: &str,
        values: &[f32],
    ) {
        let Some(remote) = self.account.data() else {
            return;
        };
        let Some(entry) = remote.items.iter().find(|i| i.content == text) else {
            return;
        };
        let Some(auth) = access() else {
            return;
        };
        if !remote.supports(model, values.len()) || !auth.current() {
            return;
        }
        static WORK: OnceLock<tokio::sync::Semaphore> = OnceLock::new();
        let Ok(permit) = WORK
            .get_or_init(|| tokio::sync::Semaphore::new(MAX_UPLOADS))
            .try_acquire()
        else {
            return;
        };
        let id = (entry.key.clone(), model.to_owned());
        let account = self.account.clone();
        {
            let mut state = account.lock();
            if state.fingerprint != Some(auth.fingerprint)
                || state.remote.version != remote.version
                || !state.vectors.insert(id.clone())
            {
                return;
            }
        }
        let body =
            serde_json::json!({"key":id.0,"scope":remote.scope,"model":model,"values":values});
        tokio::spawn(async move {
            let _permit = permit;
            if let Err(error) = auth.request("vector", &body, &remote.scope).await {
                let mut state = account.lock();
                if state.fingerprint == Some(auth.fingerprint) {
                    state.vectors.remove(&id);
                }
                tracing::debug!(code=?error.code,"[account-memory] vector upload deferred");
            }
        });
    }

    #[cfg(all(feature = "memory-semantic", target_pointer_width = "64"))]
    pub(in crate::user_memory) async fn offer_stored_vector(
        &self,
        model: &str,
        identity: &str,
        chunk: &super::super::semantic_chunks::MemoryChunk,
    ) {
        let Some(remote) = self.account.data() else {
            return;
        };
        let Some(space) = remote
            .vector_spaces
            .iter()
            .find(|s| s.model == model && s.metric == "COSINE")
        else {
            return;
        };
        let Some(entry) = remote.items.iter().find(|i| i.content == chunk.text) else {
            return;
        };
        if self
            .account
            .lock()
            .vectors
            .contains(&(entry.key.clone(), model.to_owned()))
        {
            return;
        }
        let runtime = self.semantic.clone();
        let identity = identity.to_owned();
        let id = chunk.id;
        let expected = space.dimensions;
        let values = tokio::task::spawn_blocking(move || {
            let index = runtime.index.lock().unwrap_or_else(|e| e.into_inner());
            let index = index
                .as_ref()
                .filter(|v| v.model_identity == identity && v.dimension == expected)?;
            index.dense_vector(id)
        })
        .await;
        if let Ok(Some(values)) = values {
            self.offer_account_vector(model, &chunk.text, &values);
        }
    }

    #[cfg(all(feature = "memory-semantic", target_pointer_width = "64"))]
    pub(in crate::user_memory) fn cache_account_vector(
        &self,
        text: &str,
        model: String,
        values: &[f32],
    ) {
        if self
            .account
            .data()
            .is_some_and(|data| data.supports(&model, values.len()))
        {
            self.account.lock().query_vector = Some((key("query", text), model, values.to_vec()));
        }
    }
    pub(super) fn add_query_vector(&self, text: &str, req: &mut serde_json::Value) {
        let state = self.account.lock();
        if let Some((digest, model, values)) = &state.query_vector {
            if *digest == key("query", text) && state.remote.supports(model, values.len()) {
                req["model"] = serde_json::json!(model);
                req["values"] = serde_json::json!(values);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn require_exact_model_and_dimensions() {
        let remote: Snapshot = serde_json::from_value(serde_json::json!({"vectorSpaces":[
            {"model":"default","dimensions":1024,"metric":"COSINE"},
            {"model":"compatible","dimensions":768,"metric":"COSINE"}
        ]}))
        .unwrap();
        assert!(remote.supports("compatible", 768));
        assert!(remote.supports("default", 1024));
        assert!(!remote.supports("compatible", 1024));
        assert!(!remote.supports("default", 768));
        assert!(!remote.supports("other", 768));
        assert!(!Snapshot::default().supports("default", 1024));
    }
}
