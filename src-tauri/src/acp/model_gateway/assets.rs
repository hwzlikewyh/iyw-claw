use std::{collections::HashMap, sync::Mutex, time::Instant};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::{
    auth::AccountScope,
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

impl From<super::file_upload::RegisteredFile> for Asset {
    fn from(file: super::file_upload::RegisteredFile) -> Self {
        Self {
            image_id: file.file_id,
            image_url: file.file_url,
            sha256: file.sha256,
            mime_type: file.mime_type,
            size_bytes: file.size_bytes,
            supported: true,
            found: true,
        }
    }
}

#[derive(Default)]
pub(super) struct AssetCache {
    encoded: Mutex<HashMap<AssetKey, (Instant, Asset)>>,
    authorized: Mutex<HashMap<(AccountScope, String), Instant>>,
}

#[derive(Clone, Copy, Hash, Eq, PartialEq)]
pub(super) struct AssetKey {
    pub scope: AccountScope,
    pub digest: [u8; 32],
}

impl AssetCache {
    pub fn key(scope: AccountScope, encoded: &[u8; 32]) -> AssetKey {
        let mut hash = Sha256::new();
        hash.update(scope.0);
        hash.update(encoded);
        AssetKey {
            scope,
            digest: hash.finalize().into(),
        }
    }

    pub fn get(&self, key: &AssetKey) -> Option<Asset> {
        self.encoded
            .lock()
            .ok()?
            .get(key)
            .filter(|(created, _)| created.elapsed() < URL_REUSE)
            .map(|(_, asset)| asset.clone())
    }

    pub(super) fn insert(&self, key: AssetKey, asset: Asset) {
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

    pub(super) fn owns(&self, scope: AccountScope, id: &str) -> bool {
        let uploaded = self.encoded.lock().is_ok_and(|cache| {
            cache.iter().any(|(key, (created, asset))| {
                key.scope == scope && created.elapsed() < URL_REUSE && asset.image_id == id
            })
        });
        uploaded
            || self.authorized.lock().is_ok_and(|cache| {
                cache
                    .get(&(scope, id.to_owned()))
                    .is_some_and(|created| created.elapsed() < URL_REUSE)
            })
    }

    pub(super) fn remember_authorized(&self, scope: AccountScope, ids: &[String]) {
        let Ok(mut cache) = self.authorized.lock() else {
            return;
        };
        cache.retain(|_, created| created.elapsed() < URL_REUSE);
        for id in ids {
            if cache.len() >= MAX_CACHE_ENTRIES {
                if let Some(oldest) = cache
                    .iter()
                    .min_by_key(|(_, created)| **created)
                    .map(|(key, _)| key.clone())
                {
                    cache.remove(&oldest);
                }
            }
            cache.insert((scope, id.clone()), Instant::now());
        }
    }
}

impl Runtime {
    pub(super) async fn upload(
        &self,
        (token, key): (&str, AssetKey),
        prepared: Prepared,
    ) -> Result<Asset, GatewayError> {
        let started = Instant::now();
        key.scope.check(token)?;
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
            scope: key.scope,
        }
        .upload(&descriptor, prepared.file)
        .await?;
        let asset = Asset::from(file);
        if !super::transport::valid_asset(&asset)
            || asset.sha256 != prepared.digest
            || asset.mime_type != prepared.mime
            || asset.size_bytes != prepared.size
        {
            return Err(GatewayError::unavailable(
                "Image resource identity does not match",
            ));
        }
        key.scope.check(token)?;
        self.cache.insert(key, asset.clone());
        tracing::info!(target: "model_gateway", image_bytes = prepared.size,
            elapsed_ms = started.elapsed().as_millis(),
            "local image resource prepared");
        Ok(asset)
    }
}
