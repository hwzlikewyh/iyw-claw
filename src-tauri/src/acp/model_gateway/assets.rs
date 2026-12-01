use std::{collections::HashMap, sync::Mutex, time::Instant};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::{
    error::GatewayError,
    limits::{MAX_CACHE_ENTRIES, URL_REUSE},
    media::Prepared,
    target, Runtime,
};

#[derive(Clone, Deserialize, Serialize)]
pub(super) struct Asset {
    #[serde(alias = "file_id")]
    pub image_id: String,
    #[serde(alias = "file_url")]
    pub image_url: String,
    pub sha256: String,
    pub mime_type: String,
    pub size_bytes: u64,
    #[serde(default = "yes")]
    pub supported: bool,
    #[serde(default = "yes")]
    pub found: bool,
}

fn yes() -> bool {
    true
}

#[derive(Default)]
pub(super) struct AssetCache {
    encoded: Mutex<HashMap<[u8; 32], (Instant, Asset)>>,
}

impl AssetCache {
    pub fn key(token: &str, encoded: &[u8; 32]) -> [u8; 32] {
        let mut hash = Sha256::new();
        hash.update(token.as_bytes());
        hash.update(encoded);
        hash.finalize().into()
    }

    pub fn get(&self, key: &[u8; 32]) -> Option<Asset> {
        self.encoded
            .lock()
            .ok()?
            .get(key)
            .filter(|(created, _)| created.elapsed() < URL_REUSE)
            .map(|(_, asset)| asset.clone())
    }

    pub(super) fn insert(&self, key: [u8; 32], asset: Asset) {
        let Ok(mut cache) = self.encoded.lock() else {
            return;
        };
        if cache.len() >= MAX_CACHE_ENTRIES / 2 {
            if let Some(oldest) = cache
                .iter()
                .min_by_key(|(_, (created, _))| *created)
                .map(|(key, _)| *key)
            {
                cache.remove(&oldest);
            }
        }
        cache.insert(key, (Instant::now(), asset));
    }
}

impl Runtime {
    pub(super) async fn upload(
        &self,
        (token, _model): (&str, &str),
        prepared: Prepared,
    ) -> Result<Asset, GatewayError> {
        let started = Instant::now();
        let key = AssetCache::key(token, &prepared.encoded_digest);
        if let Some(asset) = self.cache.get(&key) {
            return Ok(asset);
        }
        let api_url = target::resolve(&self.upstream, "/v1/files")?;
        let descriptor = super::file_upload::FileDescriptor {
            filename: format!(
                "image.{}",
                prepared.mime.split('/').next_back().unwrap_or("bin")
            ),
            sha256: prepared.digest.clone(),
            mime_type: prepared.mime.to_owned(),
            size_bytes: prepared.size,
        };
        let file = super::file_upload::FileTransfer {
            client: &self.client,
            api_url: &api_url,
            token,
        }
        .upload(&descriptor, prepared.file)
        .await?;
        let asset = Asset {
            image_id: file.file_id,
            image_url: file.file_url,
            sha256: file.sha256,
            mime_type: file.mime_type,
            size_bytes: file.size_bytes,
            supported: true,
            found: true,
        };
        if !super::transport::valid_asset(&asset)
            || asset.sha256 != prepared.digest
            || asset.mime_type != prepared.mime
            || asset.size_bytes != prepared.size
        {
            return Err(GatewayError::unavailable(
                "Image resource identity does not match",
            ));
        }
        self.cache.insert(key, asset.clone());
        tracing::info!(target: "model_gateway", image_bytes = prepared.size,
            elapsed_ms = started.elapsed().as_millis(),
            "local image resource prepared");
        Ok(asset)
    }
}
