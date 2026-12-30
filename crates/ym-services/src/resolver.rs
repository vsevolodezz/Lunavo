//! Ссылки на треки для плеера (Player._resolve): tracks_file_info(track_id, quality); если качество не hq и запрос
//! упал — повтор с "hq". Нет клиента → Err("Войдите в аккаунт, чтобы слушать музыку").
use std::sync::Arc;

use futures::FutureExt;
use futures::future::BoxFuture;
use ym_api::models::DownloadInfo;
use ym_player::{Quality, StreamInfo, StreamResolver};

use crate::auth::AuthService;
use reqwest::Url;
use std::{collections::HashSet, time::Duration};
use ym_platform::{SettingKey as K, SettingsStore};

pub fn storage_urls(base: &str, list: &str) -> Option<(Url, Url)> {
    let parse = |s: &str| {
        let u = Url::parse(s.trim()).ok()?;
        (u.scheme() == "https"
            && u.host().is_some()
            && u.username().is_empty()
            && u.password().is_none()
            && u.fragment().is_none()
            && u.query().is_none())
        .then_some(u)
    };
    let mut root = parse(base)?;
    root.path_segments_mut()
        .ok()?
        .pop_if_empty()
        .push("tracks")
        .push("");
    Some((root, parse(list)?))
}

#[derive(serde::Deserialize)]
struct Catalog {
    sources: Vec<Source>,
}
#[derive(serde::Deserialize)]
struct Source {
    tracks: std::collections::HashMap<String, serde::de::IgnoredAny>,
}
type Ids = HashSet<String>;
fn parse_ids(data: &[u8]) -> Option<Ids> {
    let catalog: Catalog = serde_json::from_slice(data).ok()?;
    Some(
        catalog
            .sources
            .into_iter()
            .flat_map(|s| s.tracks.into_keys())
            .collect(),
    )
}
fn track_url(root: &Url, ids: &Ids, track: &str) -> Option<String> {
    let id = track.split(':').next()?;
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) || !ids.contains(id) {
        return None;
    }
    Some(root.join(id).ok()?.to_string())
}
struct Storage {
    settings: Arc<SettingsStore>,
    cache: tokio::sync::Mutex<Option<Ids>>,
    loading: tokio::sync::Mutex<()>,
}
impl Storage {
    fn urls() -> Option<(Url, Url)> {
        use ym_platform::SettingValue::Str;
        let (Str(base), Str(list)) = (
            K::StorageBase.default_value(),
            K::StorageList.default_value(),
        ) else {
            return None;
        };
        storage_urls(&base, &list)
    }
    async fn refresh(&self, initial: bool) {
        let _guard = self.loading.lock().await;
        if !self.settings.get_bool(K::StorageEnabled)
            || (initial && self.cache.lock().await.is_some())
        {
            return;
        }
        let Some((_, list)) = Self::urls() else {
            return;
        };
        let next = Self::load(list).await;
        let mut cache = self.cache.lock().await;
        if next.is_some() || cache.is_none() {
            *cache = Some(next.unwrap_or_default());
        }
    }
    async fn load(list: Url) -> Option<Ids> {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(6))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .ok()?;
        let mut r = http.get(list).send().await.ok()?;
        if !r.status().is_success() {
            return None;
        }
        let mut data = Vec::new();
        while let Some(chunk) = r.chunk().await.ok()? {
            if data.len() + chunk.len() > 16 * 1024 * 1024 {
                return None;
            }
            data.extend_from_slice(&chunk);
        }
        parse_ids(&data)
    }
    async fn resolve(&self, track: &str) -> Option<String> {
        if !self.settings.get_bool(K::StorageEnabled) {
            return None;
        }
        let (root, _) = Self::urls()?;
        if self.cache.lock().await.is_none() {
            self.refresh(true).await;
        }
        track_url(&root, self.cache.lock().await.as_ref()?, track)
    }
}
pub const NOT_SIGNED_IN: &str = "Войдите в аккаунт, чтобы слушать музыку";

pub struct ApiResolver {
    auth: Arc<AuthService>,
    storage: Arc<Storage>,
}

impl ApiResolver {
    pub fn new(
        auth: Arc<AuthService>,
        settings: Arc<SettingsStore>,
        runtime: Option<&tokio::runtime::Handle>,
    ) -> Arc<Self> {
        let storage = Arc::new(Storage {
            settings,
            cache: Default::default(),
            loading: Default::default(),
        });
        if let Some(rt) = runtime {
            let weak = Arc::downgrade(&storage);
            rt.spawn(async move {
                let mut timer = tokio::time::interval(Duration::from_secs(60));
                timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
                let mut first = true;
                loop {
                    timer.tick().await;
                    let Some(storage) = weak.upgrade() else { break };
                    storage.refresh(first).await;
                    first = false;
                }
            });
        }
        Arc::new(Self { auth, storage })
    }
}
fn stream_info(info: DownloadInfo) -> Result<StreamInfo, String> {
    let url = info
        .best_url()
        .filter(|u| !u.is_empty())
        .ok_or("нет ссылки на файл")?
        .to_owned();
    Ok(StreamInfo {
        url,
        codec: info.codec,
        bitrate: info.bitrate,
    })
}

impl StreamResolver for ApiResolver {
    fn resolve(
        &self,
        track_id: String,
        quality: Quality,
    ) -> BoxFuture<'static, Result<StreamInfo, String>> {
        let client = self.auth.client();
        let storage = self.storage.clone();
        async move {
            if let Some(name) = track_id.strip_prefix("offline-") {
                if !valid_local(name) {return Err("Недопустимый локальный трек".into())}
                let base=ym_platform::dirs::app_data_dir();
                let mut path=base.join("LunavoOffline").join(name);
                if !path.is_file(){path=base.join("Music").join(name);}
                if !path.is_file() {return Err("Локальная запись удалена".into())}
                return Ok(StreamInfo{url:path.to_string_lossy().into_owned(),codec:"local".into(),bitrate:None});
            }
            if let Some(url) = storage.resolve(&track_id).await {
                return Ok(StreamInfo {
                    url,
                    codec: "S3".into(),
                    bitrate: None,
                });
            }
            let client = client.ok_or_else(|| NOT_SIGNED_IN.to_owned())?;
            let quality = quality.api_value();
            let info = match client.tracks_file_info(&track_id, quality).await {
                Ok(info) => info,
                Err(e) if quality == "hq" => return Err(e.to_string()),
                // Lossless/низкое качество недоступно или API изменился — откат на AAC/MP3
                Err(_) => client
                    .tracks_file_info(&track_id, "hq")
                    .await
                    .map_err(|e| e.to_string())?,
            };
            stream_info(info)
        }
        .boxed()
    }
}

#[test]
fn routes_only_listed_numeric_ids() {
    let ids = parse_ids(br#"{"sources":[{"tracks":{"42":{}}},{"tracks":{"73":null}}]}"#).unwrap();
    for base in ["https://example.org/music", "https://example.org/music/"] {
        let (root, _) = storage_urls(base, "https://example.org/list_v2.json").unwrap();
        assert_eq!(
            track_url(&root, &ids, "42:7").as_deref(),
            Some("https://example.org/music/tracks/42")
        );
        assert!(track_url(&root, &ids, "73").is_some());
        assert!(track_url(&root, &ids, "43").is_none());
        assert!(track_url(&root, &ids, "../42").is_none());
    }
    assert!(storage_urls("file:///music", "https://example.org/list").is_none());
    assert!(parse_ids(b"{}").is_none());
}

#[tokio::test]
async fn storage_switch_and_cached_ids() {
    use ym_platform::SettingValue::Bool;
    let settings = SettingsStore::in_memory();
    let storage = Storage {
        settings: settings.clone(),
        cache: Default::default(),
        loading: Default::default(),
    };
    settings.set(K::StorageEnabled, Bool(false));
    storage.refresh(false).await;
    assert!(storage.cache.lock().await.is_none());
    *storage.cache.lock().await = Some(Ids::from(["42".into()]));
    assert!(storage.resolve("42").await.is_none());
    settings.set(K::StorageEnabled, Bool(true));
    assert!(
        storage
            .resolve("42:1")
            .await
            .unwrap()
            .ends_with("/tracks/42")
    );
    assert!(storage.resolve("73").await.is_none());
    *storage.cache.lock().await = Some(Ids::from(["73".into()]));
    assert!(storage.resolve("42").await.is_none());
    assert!(storage.resolve("73").await.is_some());
}

pub fn valid_local(name:&str)->bool {
    !name.contains(['/', '\\', ':']) && name.len()>4 &&
    matches!(std::path::Path::new(name).extension().and_then(|s|s.to_str()).unwrap_or_default().to_ascii_lowercase().as_str(),
        "mp3"|"flac"|"m4a"|"aac"|"wav"|"ogg"|"opus")
}

#[test]
fn offline_paths() {
    assert!(valid_local("Моя песня.FLAC"));
    for path in ["../audio.mp3", "x:audio.mp3", "test.exe", "dir\\track.wav"] {
        assert!(!valid_local(path));
    }
}
