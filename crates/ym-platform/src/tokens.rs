//! OAuth-токен (src/yamusic/tokens.py), совместимо с уже сохранённым Python-версией:
//! - Windows: Credential Manager, TargetName "YaMusic", UserName "yandex-oauth-token"
//!   (keyring::Entry::new_with_target("YaMusic", "YaMusic", "yandex-oauth-token") — как питоновский WinVaultKeyring);
//! - Linux: Secret Service, коллекция по умолчанию (разблокировать, не создавать), атрибуты
//!   {"application": "yamusic", "account": "yandex-oauth-token"}, метка "YaMusic: токен Яндекса" (крейт secret-service);
//! - macOS: Keychain через keyring (service "YaMusic", user "yandex-oauth-token");
//! - запасной вариант везде: файл dirs::token_file() (на unix — права 0600). Успешная запись в keyring удаляет файл.
//!
//! Методы асинхронные (Secret Service — D-Bus); синхронные бэкенды выполняются в spawn_blocking.
use std::path::{Path, PathBuf};

use crate::PlatformError;

pub const KEYRING_SERVICE: &str = "YaMusic";
pub const KEYRING_USER: &str = "yandex-oauth-token";
pub const SECRET_LABEL: &str = "YaMusic: токен Яндекса";

/// Где лежит токен — Auth.tokenStorage: "keyring" | "file" (пусто — нигде).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenStorage {
    Keyring,
    File,
}

impl TokenStorage {
    pub fn as_str(self) -> &'static str {
        match self {
            TokenStorage::Keyring => "keyring",
            TokenStorage::File => "file",
        }
    }
}

#[derive(Clone, Debug)]
pub struct TokenStore {
    file: PathBuf,
    use_keyring: bool,
}

impl Default for TokenStore {
    fn default() -> Self {
        Self { file: crate::dirs::token_file(), use_keyring: true }
    }
}

impl TokenStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Только файл, без keyring (тесты, отладка).
    pub fn file_only(file: impl Into<PathBuf>) -> Self {
        Self { file: file.into(), use_keyring: false }
    }

    /// If a fallback file exists it is authoritative (including a logout
    /// tombstone), rather than a potentially older credential in the keyring.
    pub async fn backend(&self) -> TokenStorage {
        if self.use_keyring && tokio::fs::symlink_metadata(&self.file).await.is_err()
            && keyring_backend::available().await {
            TokenStorage::Keyring
        } else {
            TokenStorage::File
        }
    }

    pub async fn load(&self) -> Result<Option<String>, PlatformError> {
        self.load_using(keyring_backend::load()).await
    }

    // Inject only the keyring result in tests. Real files exercise the same
    // persistence and recovery paths, without accessing any system credential.
    async fn load_using(&self, keyring: impl std::future::Future<Output=Result<Option<String>, PlatformError>>) -> Result<Option<String>, PlatformError> {
        // A present file (even empty) masks the keyring. I/O errors must not
        // cause an automatic login using an unrelated/older stored credential.
        match tokio::fs::read_to_string(&self.file).await {
            Ok(text) => {
                let token=text.trim();
                return Ok((!token.is_empty()).then(||token.to_owned()));
            }
            Err(err) if err.kind()==std::io::ErrorKind::NotFound => {}
            Err(err) => return Err(err.into()),
        }
        if self.use_keyring {
            match keyring.await {
                Ok(token) => return Ok(token.filter(|t|!t.is_empty())),
                Err(err) => tracing::debug!("токен из keyring не прочитан: {err}"),
            }
        }
        Ok(None)
    }

    pub async fn save(&self, token: &str) -> Result<TokenStorage, PlatformError> {
        self.save_using(token,keyring_backend::save(token),remove_file(&self.file)).await
    }

    async fn save_using(&self, token:&str, keyring:impl std::future::Future<Output=Result<bool,PlatformError>>,
        remove_fallback:impl std::future::Future<Output=Result<(),PlatformError>>) -> Result<TokenStorage, PlatformError> {
        if self.use_keyring {
            // The file is authoritative on restore. If it already exists,
            // suppress its old credential before changing the keyring.
            // A failed cleanup after a successful keyring write must not
            // restore a different account. A failed preflight aborts the
            // attempted replacement before touching the keyring.
            match tokio::fs::symlink_metadata(&self.file).await {
                Ok(_) => write_file(&self.file,"").await?,
                Err(err) if err.kind()==std::io::ErrorKind::NotFound => {}
                Err(err) => return Err(err.into()),
            }
            match keyring.await {
                Ok(true) => {
                    // Remove the tombstone only after the new credential
                    // has been saved successfully in the system keyring.
                    remove_fallback.await?;
                    return Ok(TokenStorage::Keyring);
                }
                Ok(false) => {}
                Err(err) => tracing::warn!("keyring недоступен, токен уйдёт в файл: {err}"),
            }
        }
        write_file(&self.file, token).await?;
        Ok(TokenStorage::File)
    }

    pub async fn clear(&self) -> Result<(), PlatformError> {
        self.clear_using(keyring_backend::clear()).await
    }

    async fn clear_using(&self, keyring:impl std::future::Future<Output=Result<(),PlatformError>>) -> Result<(), PlatformError> {
        if self.use_keyring {
            // Publish a durable, non-secret tombstone *before* attempting
            // keyring deletion. If access is denied/interrupted, automatic
            // login must still remain disabled across process restarts.
            write_file(&self.file,"").await?;
            keyring.await?;
        }
        remove_file(&self.file).await
    }
}

async fn remove_file(path: &Path) -> Result<(), PlatformError> {
    match tokio::fs::remove_file(path).await {
        Err(err) if err.kind() != std::io::ErrorKind::NotFound => Err(err.into()),
        _ => Ok(()),
    }
}

async fn write_file(path: &Path, token: &str) -> Result<(), PlatformError> {
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let path = path.to_path_buf();
    let token = token.to_owned();
    tokio::task::spawn_blocking(move || write_private(&path, &token))
        .await
        .map_err(|err| PlatformError::Io(std::io::Error::other(err)))??;
    Ok(())
}

fn write_private(path: &Path, token: &str) -> std::io::Result<()> {
    use std::io::Write;
    write_private_with(path, |file| file.write_all(token.as_bytes()))
}

/// A new private inode is published only after the complete write succeeds.
/// Neither an old file's permissive mode nor a destination symlink is inherited.
fn write_private_with(
    path: &Path, write: impl FnOnce(&mut std::fs::File) -> std::io::Result<()>,
) -> std::io::Result<()> {
    use std::{ffi::OsString, fs::{File, OpenOptions}, io, sync::atomic::{AtomicU64, Ordering}};
    #[cfg(unix)]
    use std::{fs::Permissions, os::unix::fs::{OpenOptionsExt, PermissionsExt}};
    static NEXT: AtomicU64 = AtomicU64::new(0);

    // Only delete a file whose create_new succeeded; never an existing collision.
    struct Temporary(Option<PathBuf>);
    impl Drop for Temporary {
        fn drop(&mut self) {
            if let Some(path) = self.0.take() { let _ = std::fs::remove_file(path); }
        }
    }

    let parent = path.parent().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "token has no parent"))?;
    let filename = path.file_name().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "token has no filename"))?;
    let mut created: Option<(File, Temporary)> = None;
    for _ in 0..128 {
        let mut name = OsString::from(".");
        name.push(filename);
        name.push(format!(".tmp-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        let candidate = parent.join(name);
        let mut options=OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        options.mode(0o600);
        match options.open(&candidate) {
            Ok(file) => { created = Some((file, Temporary(Some(candidate)))); break; }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    let (mut file, mut temporary) = created.ok_or_else(|| io::Error::new(io::ErrorKind::AlreadyExists, "cannot allocate private token file"))?;
    // Set permissions on the new descriptor, before any secret bytes are written.
    #[cfg(unix)]
    file.set_permissions(Permissions::from_mode(0o600))?;
    write(&mut file)?;
    file.sync_all()?;
    drop(file);
    // On Unix, replacing a destination symlink with rename does not follow it.
    // This also preserves the existing token if any previous operation failed.
    std::fs::rename(temporary.0.as_ref().unwrap(), path)?;
    temporary.0 = None;
    Ok(())
}

/// Windows/macOS: крейт keyring (синхронный — в spawn_blocking).
#[cfg(any(target_os = "windows", target_os = "macos"))]
mod keyring_backend {
    use super::{KEYRING_SERVICE, KEYRING_USER};
    use crate::PlatformError;

    fn entry() -> keyring::Result<keyring::Entry> {
        #[cfg(target_os = "windows")]
        {
            keyring::Entry::new_with_target(KEYRING_SERVICE, KEYRING_SERVICE, KEYRING_USER)
        }
        #[cfg(not(target_os = "windows"))]
        {
            keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER)
        }
    }

    async fn blocking<T: Send + 'static>(
        f: impl FnOnce() -> keyring::Result<T> + Send + 'static,
    ) -> Result<T, PlatformError> {
        tokio::task::spawn_blocking(f)
            .await
            .map_err(|err| PlatformError::Secret(err.to_string()))?
            .map_err(|err| PlatformError::Secret(err.to_string()))
    }

    pub async fn available() -> bool {
        true
    }

    pub async fn load() -> Result<Option<String>, PlatformError> {
        blocking(|| match entry()?.get_password() {
            Ok(secret) => Ok(Some(secret)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(err) => Err(err),
        })
        .await
    }

    pub async fn save(token: &str) -> Result<bool, PlatformError> {
        let token = token.to_owned();
        blocking(move || entry()?.set_password(&token).map(|()| true)).await
    }

    pub async fn clear() -> Result<(), PlatformError> {
        blocking(|| match entry()?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(err) => Err(err),
        })
        .await
    }
}

/// Linux: Secret Service, коллекция по умолчанию (как secretstorage в Python).
#[cfg(target_os = "linux")]
mod keyring_backend {
    use std::collections::HashMap;

    use secret_service::{Collection, EncryptionType, SecretService};

    use super::{KEYRING_USER, SECRET_LABEL};
    use crate::PlatformError;

    fn attrs() -> HashMap<&'static str, &'static str> {
        HashMap::from([("application", "yamusic"), ("account", KEYRING_USER)])
    }

    fn err(e: secret_service::Error) -> PlatformError {
        PlatformError::Secret(e.to_string())
    }

    async fn connect() -> Option<SecretService<'static>> {
        match SecretService::connect(EncryptionType::Dh).await {
            Ok(ss) => Some(ss),
            Err(e) => {
                tracing::debug!("Secret Service недоступен: {e}");
                None
            }
        }
    }

    /// Коллекция по умолчанию или None (без попыток её создать).
    async fn collection<'a>(ss: &'a SecretService<'_>) -> Option<Collection<'a>> {
        let collection = ss.get_collection_by_alias("default").await.ok()?;
        if collection.is_locked().await.ok()? {
            let _ = collection.unlock().await;
        }
        match collection.is_locked().await {
            Ok(false) => Some(collection),
            _ => None,
        }
    }

    pub async fn available() -> bool {
        match connect().await {
            Some(ss) => collection(&ss).await.is_some(),
            None => false,
        }
    }

    pub async fn load() -> Result<Option<String>, PlatformError> {
        let Some(ss) = connect().await else { return Ok(None) };
        let Some(collection) = collection(&ss).await else { return Ok(None) };
        let items = collection.search_items(attrs()).await.map_err(err)?;
        match items.first() {
            Some(item) => {
                let secret = item.get_secret().await.map_err(err)?;
                Ok(Some(String::from_utf8_lossy(&secret).into_owned()))
            }
            None => Ok(None),
        }
    }

    /// false — коллекции нет (запишем в файл).
    pub async fn save(token: &str) -> Result<bool, PlatformError> {
        let Some(ss) = connect().await else { return Ok(false) };
        let Some(collection) = collection(&ss).await else { return Ok(false) };
        collection
            .create_item(SECRET_LABEL, attrs(), token.as_bytes(), true, "text/plain")
            .await
            .map_err(err)?;
        Ok(true)
    }

    pub async fn clear() -> Result<(), PlatformError> {
        let Some(ss) = connect().await else { return Err(PlatformError::Secret("Secret Service недоступен".into())); };
        let Some(collection) = collection(&ss).await else { return Err(PlatformError::Secret("Хранилище недоступно".into())); };
        for item in collection.search_items(attrs()).await.map_err(err)? {
            item.delete().await.map_err(err)?;
        }
        Ok(())
    }
}

/// Прочие ОС: только файл.
#[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
mod keyring_backend {
    use crate::PlatformError;

    pub async fn available() -> bool {
        false
    }

    pub async fn load() -> Result<Option<String>, PlatformError> {
        Ok(None)
    }

    pub async fn save(_token: &str) -> Result<bool, PlatformError> {
        Ok(false)
    }

    pub async fn clear() -> Result<(), PlatformError> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_file(name: &str) -> PathBuf {
        std::env::temp_dir()
            .join(format!("ym-platform-test-{}-{name}", std::process::id()))
            .join("token")
    }

    #[tokio::test]
    async fn file_roundtrip() {
        let path = temp_file("roundtrip");
        let store = TokenStore::file_only(&path);
        assert_eq!(store.load().await.unwrap(), None);
        assert_eq!(store.backend().await, TokenStorage::File);
        assert_eq!(store.save("abc").await.unwrap(), TokenStorage::File);
        assert_eq!(store.load().await.unwrap().as_deref(), Some("abc"));
        // как Python: пробелы и перевод строки обрезаются, пустой файл — None
        std::fs::write(&path, "  tok\n").unwrap();
        assert_eq!(store.load().await.unwrap().as_deref(), Some("tok"));
        std::fs::write(&path, "\n").unwrap();
        assert_eq!(store.load().await.unwrap(), None);
        store.clear().await.unwrap();
        assert!(!path.exists());
        store.clear().await.unwrap();
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    fn fake_keyring_store(path:&Path)->TokenStore {
        TokenStore{file:path.to_owned(),use_keyring:true}
    }

    #[tokio::test]
    async fn denied_keyring_deletion_blocks_restart_and_retains_no_fallback_secret() {
        let path=temp_file("denied-keyring");
        let store=fake_keyring_store(&path);
        write_file(&path,"previous fallback fixture").await.unwrap();
        assert!(store.clear_using(async{Err(PlatformError::Secret("denied".into()))}).await.is_err());
        assert_eq!(std::fs::read(&path).unwrap(),b"");
        let restarted=fake_keyring_store(&path);
        assert!(restarted.load_using(async { panic!("stale keyring must not be accessed") }).await.unwrap().is_none());
        assert_eq!(restarted.save_using("new fallback fixture",async{Ok(false)},remove_file(&path)).await.unwrap(),TokenStorage::File);
        assert_eq!(restarted.load_using(async{Ok(Some("old keyring fixture".into()))}).await.unwrap().as_deref(),Some("new fallback fixture"));
        restarted.clear_using(async{Ok(())}).await.unwrap();
        assert!(!path.exists());
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[tokio::test]
    async fn fallback_save_wins_over_stale_keyring_and_successful_keyring_save_releases_file() {
        let path=temp_file("fallback-authority");
        let store=fake_keyring_store(&path);
        assert_eq!(store.save_using("new account fixture",async{Err(PlatformError::Secret("denied".into()))},remove_file(&path)).await.unwrap(),TokenStorage::File);
        let restarted=fake_keyring_store(&path);
        assert_eq!(restarted.load_using(async{Ok(Some("obsolete account fixture".into()))}).await.unwrap().as_deref(),Some("new account fixture"));
        // Once the keyring accepts a newer token, the stale fallback is removed.
        assert_eq!(restarted.save_using("new keyring fixture",async{Ok(true)},remove_file(&path)).await.unwrap(),TokenStorage::Keyring);
        assert!(!path.exists());
        assert_eq!(restarted.load_using(async{Ok(Some("new keyring fixture".into()))}).await.unwrap().as_deref(),Some("new keyring fixture"));
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[tokio::test]
    async fn failed_cleanup_after_successful_keyring_save_cannot_restore_old_fallback() {
        let path=temp_file("keyring-cleanup-denied");
        write_file(&path,"old fallback fixture").await.unwrap();
        let store=fake_keyring_store(&path);
        let result=store.save_using("new token fixture",async {
            assert_eq!(std::fs::read(&path).unwrap(),b""); // before keyring mutation
            Ok(true)
        },async {
            Err(PlatformError::Io(std::io::Error::new(std::io::ErrorKind::PermissionDenied,"fixture cleanup denied")))
        }).await;
        assert!(result.is_err()); // no successful new login may be claimed
        assert_eq!(std::fs::read(&path).unwrap(),b"");
        let restarted=fake_keyring_store(&path);
        assert!(restarted.load_using(async {panic!("tombstone must mask keyring after failed cleanup")}).await.unwrap().is_none());
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[tokio::test]
    async fn failed_fallback_write_or_tombstone_never_reports_success_or_loads_other_keyring() {
        let path=temp_file("failed-fallback");
        std::fs::create_dir_all(&path).unwrap(); // cannot atomically replace a directory by a token file
        let store=fake_keyring_store(&path);
        assert!(store.save_using("new fixture",async{panic!("do not change keyring before suppressing old fallback")},async{panic!("unexpected cleanup")}).await.is_err());
        assert!(store.clear_using(async{panic!("no deletion after failed tombstone")}).await.is_err());
        assert!(store.load_using(async{panic!("do not restore other credentials on file error")}).await.is_err());
        assert!(path.is_dir());
        assert_eq!(std::fs::read_dir(path.parent().unwrap()).unwrap().count(),1);
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();

        // No file at preflight, but fallback storage fails after the keyring
        // becomes unavailable. Must still fail the login, not claim persistence.
        let path=temp_file("failed-save-after-keyring");
        let store=fake_keyring_store(&path);
        let result=store.save_using("fixture",async{
            std::fs::create_dir_all(&path).unwrap();
            Ok(false)
        },async{panic!("no cleanup on unavailable keyring")}).await;
        assert!(result.is_err() && path.is_dir());
        assert_eq!(std::fs::read_dir(path.parent().unwrap()).unwrap().count(),1);
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn file_is_private() {
        use std::os::unix::fs::PermissionsExt;
        let path = temp_file("private");
        let store = TokenStore::file_only(&path);
        store.save("secret").await.unwrap();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[cfg(unix)]
    #[test]
    fn replacement_is_private_even_if_old_mode_was_public() {
        use std::os::unix::fs::PermissionsExt;
        let path = temp_file("replace-private");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "old fixture").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        write_private(&path, "new fixture").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "new fixture");
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(std::fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn replacement_does_not_follow_destination_symlink() {
        use std::os::unix::fs::{symlink, PermissionsExt};
        let path = temp_file("symlink-private");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let target = path.with_file_name("unrelated-fixture");
        std::fs::write(&target, "keep this fixture").unwrap();
        symlink(&target, &path).unwrap();
        write_private(&path, "new token fixture").unwrap();
        assert!(std::fs::symlink_metadata(&path).unwrap().file_type().is_file());
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "keep this fixture");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "new token fixture");
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(std::fs::read_dir(path.parent().unwrap()).unwrap().count(), 2);
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn failed_write_keeps_previous_token_and_removes_temporary_file() {
        use std::io::Write;
        use std::os::unix::fs::PermissionsExt;
        let path = temp_file("failed-private");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        write_private(&path, "previous fixture").unwrap();
        let result = write_private_with(&path, |file| {
            assert_eq!(file.metadata()?.permissions().mode() & 0o777, 0o600);
            file.write_all(b"partial fixture")?;
            Err(std::io::Error::other("injected write failure"))
        });
        assert!(result.is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "previous fixture");
        assert_eq!(std::fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn failed_rename_preserves_destination_and_removes_temporary_file() {
        let path = temp_file("failed-rename-private");
        std::fs::create_dir_all(&path).unwrap();
        let keep = path.join("unrelated-fixture");
        std::fs::write(&keep, "keep").unwrap();
        assert!(write_private(&path, "new fixture").is_err());
        assert!(path.is_dir());
        assert_eq!(std::fs::read_to_string(&keep).unwrap(), "keep");
        assert_eq!(std::fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[tokio::test]
    #[ignore = "пишет в настоящий keyring пользователя"]
    async fn keyring_roundtrip() {
        let store = TokenStore::new();
        let previous = store.load().await.unwrap();
        assert_eq!(store.save("ym-platform-test").await.unwrap(), store.backend().await);
        assert_eq!(store.load().await.unwrap().as_deref(), Some("ym-platform-test"));
        match previous {
            Some(token) => {
                store.save(&token).await.unwrap();
            }
            None => store.clear().await.unwrap(),
        }
    }
}
