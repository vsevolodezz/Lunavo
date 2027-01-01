//! Клиент API Яндекс Музыки (api.music.yandex.net) и модели данных.
//!
//! - [`client::YmClient`] — HTTP поверх reqwest: не больше 4 запросов разом, повтор 429/5xx;
//! - [`models`] — сырые ответы API (serde, все поля необязательные);
//! - [`items`] — плоские словари для QML (как в models.py) и контекст очереди;
//! - [`sign`] — подписи get-file-info, текстов и прямых ссылок; [`crypto`] — расшифровка encraw.
// Production requires an explicit provider configuration. Unit tests use only synthetic identifiers.
macro_rules! provider_setting {
    ($name:literal) => {{
        #[cfg(test)]
        { concat!("fixture-", $name) }
        #[cfg(not(test))]
        {
            match option_env!($name) {
                Some(value) if !value.trim_ascii().is_empty() => value,
                _ if cfg!(debug_assertions) => "",
                _ => panic!(concat!("Missing provider configuration: ", $name)),
            }
        }
    }};
}

pub mod client;
pub mod crypto;
pub mod diff;
pub mod error;
pub mod items;
pub mod models;
pub mod sign;

pub use client::{
    ClientConfig, LyricsFormat, PlayReport, RotorEvent, RotorFeedback, RotorSessionNew, SearchType, YmClient,
    utc_now_iso,
};
pub use diff::{DiffOp, DiffTrack};
pub use error::{ApiError, Result};
pub use items::{
    AlbumInfo, AlbumItem, ArtistInfo, ArtistItem, ArtistRef, PlayContext, PlaylistItem, TrackItem, cover_url,
};
