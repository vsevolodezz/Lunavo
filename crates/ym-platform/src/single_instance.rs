//! Единственный экземпляр (app.py: raise_running_instance).
//! Linux: если на сессионной шине уже есть mpris::BUS_NAME — вызвать у него org.mpris.MediaPlayer2.Raise
//! и вернуть true (вызывающий выходит с кодом 0). Работающий экземпляр получает просьбу как MprisCommand::Raise.
//!
//! Windows и macOS (дополнение к Python-версии, где там всегда false): работающий экземпляр держит
//! [`InstanceListener`] — именованный канал `\\.\pipe\yamusic-YaMusic-<user>` (создаётся как первый экземпляр
//! канала, т. е. работает и как мьютекс) или unix-сокет `$TMPDIR/yamusic-YaMusic.sock`. Новый процесс подключается,
//! пишет "raise\n" и выходит; без слушателя (оболочка его не запустила) — false, как раньше.
//! Протокол: клиент — строка "raise\n", сервер — ответ "ok\n".
use std::time::Duration;

use tokio::sync::mpsc;

use crate::PlatformError;

#[cfg(any(target_os = "windows", target_os = "macos", all(test, unix)))]
const REQUEST: &[u8] = b"raise\n";
#[cfg(any(target_os = "windows", target_os = "macos", all(test, unix)))]
const REPLY: &[u8] = b"ok\n";
const TIMEOUT: Duration = Duration::from_secs(3);

/// true — работающий экземпляр найден и попрошен показать окно.
pub async fn raise_running_instance() -> bool {
    match tokio::time::timeout(TIMEOUT, imp::raise()).await {
        Ok(found) => found,
        Err(_) => {
            tracing::debug!("работающий экземпляр не ответил вовремя");
            false
        }
    }
}

/// Слушатель просьб «показать окно» от новых процессов (Windows/macOS).
/// На Linux не нужен: `start` возвращает Err(Unsupported), просьба приходит через MPRIS.
pub struct InstanceListener {
    requests: mpsc::UnboundedReceiver<()>,
    task: tokio::task::JoinHandle<()>,
}

impl InstanceListener {
    /// Занять канал/сокет. Ошибка — другой экземпляр уже слушает (или ОС не поддерживается).
    /// Вызывать внутри tokio-рантайма.
    pub async fn start() -> Result<InstanceListener, PlatformError> {
        let (tx, requests) = mpsc::unbounded_channel();
        let task = imp::listen(tx).await?;
        Ok(InstanceListener { requests, task })
    }

    /// Ждать следующей просьбы показать окно; None — слушатель остановлен.
    pub async fn recv(&mut self) -> Option<()> {
        self.requests.recv().await
    }

    /// Отдать канал просьб (слушатель продолжает работать, пока жив рантайм).
    pub fn into_receiver(self) -> mpsc::UnboundedReceiver<()> {
        self.requests
    }

    pub fn close(self) {
        self.task.abort();
    }
}

/// Обработать одно подключение: прочитать просьбу, ответить.
#[cfg(any(target_os = "windows", target_os = "macos", all(test, unix)))]
async fn serve_client<S>(mut stream: S, tx: mpsc::UnboundedSender<()>)
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut buf = [0u8; 16];
    let mut len = 0;
    let read = tokio::time::timeout(TIMEOUT, async {
        while len < buf.len() {
            match stream.read(&mut buf[len..]).await {
                Ok(0) | Err(_) => break,
                Ok(n) => len += n,
            }
            if buf[..len].contains(&b'\n') {
                break;
            }
        }
    });
    let _ = read.await;
    if buf[..len] == *REQUEST {
        let _ = tx.send(());
        let _ = stream.write_all(REPLY).await;
        let _ = stream.flush().await;
    }
}

/// Клиент: отправить просьбу и дождаться ответа. true — запрос доставлен.
#[cfg(any(target_os = "windows", target_os = "macos"))]
async fn send_request<S>(mut stream: S) -> bool
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    if stream.write_all(REQUEST).await.is_err() || stream.flush().await.is_err() {
        return false;
    }
    let mut reply = [0u8; 8];
    match stream.read(&mut reply).await {
        Ok(n) if reply[..n] == *REPLY => true,
        // запрос ушёл, даже если ответ не дошёл — второй экземпляр всё равно не нужен
        _ => true,
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use tokio::sync::mpsc;
    use tokio::task::JoinHandle;

    use crate::PlatformError;
    use crate::mpris::{BUS_NAME, OBJECT_PATH};

    pub async fn raise() -> bool {
        match try_raise().await {
            Ok(found) => found,
            Err(err) => {
                tracing::debug!("D-Bus недоступен: {err}");
                false
            }
        }
    }

    async fn try_raise() -> zbus::Result<bool> {
        let conn = zbus::Connection::session().await?;
        let dbus = zbus::fdo::DBusProxy::new(&conn).await?;
        let name = zbus::names::BusName::try_from(BUS_NAME)?;
        if !dbus.name_has_owner(name).await? {
            return Ok(false);
        }
        let reply = conn
            .call_method(Some(BUS_NAME), OBJECT_PATH, Some("org.mpris.MediaPlayer2"), "Raise", &())
            .await;
        Ok(reply.is_ok())
    }

    pub async fn listen(_tx: mpsc::UnboundedSender<()>) -> Result<JoinHandle<()>, PlatformError> {
        Err(PlatformError::Unsupported)
    }
}

#[cfg(target_os = "windows")]
mod imp {
    use std::os::windows::io::AsRawHandle;
    use std::time::Duration;

    use tokio::net::windows::named_pipe::{ClientOptions, NamedPipeServer, ServerOptions};
    use tokio::sync::mpsc;
    use tokio::task::JoinHandle;

    use crate::PlatformError;
    use crate::dirs::{APPLICATION, ORGANIZATION};

    const ERROR_PIPE_BUSY: i32 = 231;

    pub fn pipe_name() -> String {
        let user: String = std::env::var("USERNAME")
            .unwrap_or_default()
            .chars()
            .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
            .collect();
        format!(r"\\.\pipe\{ORGANIZATION}-{APPLICATION}-{user}")
    }

    pub async fn raise() -> bool {
        let name = pipe_name();
        let mut attempts = 0;
        let client = loop {
            match ClientOptions::new().open(&name) {
                Ok(client) => break client,
                Err(err) if err.raw_os_error() == Some(ERROR_PIPE_BUSY) && attempts < 20 => {
                    attempts += 1;
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
                Err(_) => return false,
            }
        };
        allow_foreground(&client);
        super::send_request(client).await
    }

    /// Разрешить работающему экземпляру вывести окно на передний план (иначе Windows только мигнёт кнопкой).
    fn allow_foreground(client: &impl AsRawHandle) {
        use windows_sys::Win32::System::Pipes::GetNamedPipeServerProcessId;
        use windows_sys::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow;
        let mut pid = 0u32;
        // SAFETY: дескриптор открытого канала живёт дольше вызова, pid — валидный указатель
        unsafe {
            if GetNamedPipeServerProcessId(client.as_raw_handle(), &mut pid) != 0 && pid != 0 {
                AllowSetForegroundWindow(pid);
            }
        }
    }

    fn create(name: &str, first: bool) -> std::io::Result<NamedPipeServer> {
        ServerOptions::new().first_pipe_instance(first).create(name)
    }

    pub async fn listen(tx: mpsc::UnboundedSender<()>) -> Result<JoinHandle<()>, PlatformError> {
        let name = pipe_name();
        let mut server = create(&name, true)?;
        Ok(tokio::spawn(async move {
            loop {
                if let Err(err) = server.connect().await {
                    tracing::debug!("канал единственного экземпляра: {err}");
                }
                let next = match create(&name, false) {
                    Ok(next) => next,
                    Err(err) => {
                        tracing::warn!("канал единственного экземпляра закрыт: {err}");
                        return;
                    }
                };
                let client = std::mem::replace(&mut server, next);
                tokio::spawn(super::serve_client(client, tx.clone()));
            }
        }))
    }
}

#[cfg(target_os = "macos")]
use macos_imp as imp;

// The protocol and stale-socket lock are ordinary Unix operations; exercise them
// on Linux as well, using a private per-test directory, not the real user socket.
#[cfg(any(target_os = "macos", all(test, unix)))]
mod macos_imp {
    use std::{fs::{File, OpenOptions, TryLockError}, io, os::unix::fs::{FileTypeExt, OpenOptionsExt}, path::{Path, PathBuf}};
    use tokio::net::{UnixListener, UnixStream};
    use tokio::sync::mpsc;
    use tokio::task::JoinHandle;
    use crate::PlatformError;

    #[cfg(target_os = "macos")]
    pub fn socket_path() -> PathBuf {
        use crate::dirs::{APPLICATION, ORGANIZATION};
        // macOS provides a separate $TMPDIR for each user.
        std::env::temp_dir().join(format!("{ORGANIZATION}-{APPLICATION}.sock"))
    }

    #[cfg(target_os = "macos")]
    pub async fn raise() -> bool {
        match UnixStream::connect(socket_path()).await {
            Ok(stream) => super::send_request(stream).await,
            Err(_) => false,
        }
    }

    fn owner_lock(socket: &Path) -> io::Result<File> {
        // Keep the lock filename after shutdown: unlinking a lock inode can split
        // ownership while another launch is waiting for it. Never truncate it.
        let path = socket.with_extension("lock");
        match std::fs::symlink_metadata(&path) {
            Ok(meta) if !meta.file_type().is_file() => return Err(io::Error::new(io::ErrorKind::AlreadyExists, "instance lock is not a regular file")),
            Ok(_) => (),
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => return Err(e),
        }
        let file = OpenOptions::new().read(true).write(true).create(true).truncate(false).mode(0o600).open(path)?;
        match file.try_lock() {
            Ok(()) => Ok(file),
            Err(TryLockError::WouldBlock) => Err(io::Error::from(io::ErrorKind::AddrInUse)),
            Err(TryLockError::Error(e)) => Err(e),
        }
    }

    async fn listen_at(path: PathBuf, tx: mpsc::UnboundedSender<()>) -> Result<JoinHandle<()>, PlatformError> {
        // Serialize simultaneous launches before inspecting/removing a stale socket.
        let lock = owner_lock(&path)?;
        match UnixStream::connect(&path).await {
            Ok(_) => return Err(io::Error::from(io::ErrorKind::AddrInUse).into()),
            Err(e) if matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused) => (),
            Err(e) => return Err(e.into()),
        }
        // Only a refused Unix socket may be stale. Do not remove ordinary files,
        // directories, symbolic links, or a path whose error was permission denied.
        match std::fs::symlink_metadata(&path) {
            Ok(meta) if meta.file_type().is_socket() => std::fs::remove_file(&path)?,
            Ok(_) => return Err(io::Error::new(io::ErrorKind::AlreadyExists, "instance socket path is not a socket").into()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
        let listener = UnixListener::bind(&path)?;
        Ok(tokio::spawn(async move {
            // File is retained until the listener task exits/gets cancelled.
            let _lock = lock;
            loop {
                match listener.accept().await {
                    Ok((stream, _)) => { tokio::spawn(super::serve_client(stream, tx.clone())); }
                    Err(err) => {
                        tracing::warn!("сокет единственного экземпляра закрыт: {err}");
                        return;
                    }
                }
            }
        }))
    }

    #[cfg(target_os = "macos")]
    pub async fn listen(tx: mpsc::UnboundedSender<()>) -> Result<JoinHandle<()>, PlatformError> {
        listen_at(socket_path(), tx).await
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::sync::atomic::{AtomicU64, Ordering};
        struct TestDir(PathBuf);
        impl TestDir {
            fn new() -> Self {
                static NEXT: AtomicU64 = AtomicU64::new(0);
                loop {
                    let path = std::env::temp_dir().join(format!("lunavo-instance-test-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
                    match std::fs::create_dir(&path) {
                        Ok(()) => return Self(path),
                        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => (),
                        Err(e) => panic!("test directory: {e}"),
                    }
                }
            }
            fn socket(&self) -> PathBuf { self.0.join("listener.sock") }
        }
        impl Drop for TestDir {
            fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
        }
        #[test]
        fn lock_serializes_owners_without_unlinking_the_lockfile() {
            let d = TestDir::new(); let path = d.socket();
            let owner = owner_lock(&path).unwrap();
            assert!(matches!(owner_lock(&path), Err(e) if e.kind() == io::ErrorKind::AddrInUse));
            drop(owner);
            let _next = owner_lock(&path).unwrap();
            assert!(path.with_extension("lock").is_file());
        }
        // Unix socket creation is forbidden by some Linux CI sandboxes. The
        // actual connection/recovery case is run on the native macOS runner.
        #[cfg(target_os = "macos")]
        #[tokio::test]
        async fn lock_serializes_launches_and_recovers_stale_socket() {
            let d = TestDir::new(); let path = d.socket();
            let (tx, mut rx) = mpsc::unbounded_channel();
            let task = listen_at(path.clone(), tx.clone()).await.unwrap();
            // Never replace another instance's socket, even during startup.
            assert!(matches!(listen_at(path.clone(), tx.clone()).await, Err(PlatformError::Io(e)) if e.kind() == io::ErrorKind::AddrInUse));
            assert!(super::super::send_request(UnixStream::connect(&path).await.unwrap()).await);
            assert_eq!(rx.recv().await, Some(()));
            task.abort(); let _ = task.await;
            assert!(path.exists()); // a crash may leave this socket behind
            let next = listen_at(path.clone(), tx).await.unwrap();
            assert!(super::super::send_request(UnixStream::connect(&path).await.unwrap()).await);
            assert_eq!(rx.recv().await, Some(()));
            next.abort(); let _ = next.await;
        }
        #[tokio::test]
        async fn never_unlinks_non_socket_path_or_lock() {
            use std::io::Write;
            let d = TestDir::new(); let path = d.socket();
            std::fs::File::create(&path).unwrap().write_all(b"keep me").unwrap();
            let (tx, _) = mpsc::unbounded_channel();
            assert!(listen_at(path.clone(), tx.clone()).await.is_err());
            assert_eq!(std::fs::read(&path).unwrap(), b"keep me");
            let other = d.0.join("other.sock");
            std::os::unix::fs::symlink(&path, other.with_extension("lock")).unwrap();
            assert!(listen_at(other, tx).await.is_err());
            assert_eq!(std::fs::read(&path).unwrap(), b"keep me");
        }
    }
}

#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
mod imp {
    use tokio::sync::mpsc;
    use tokio::task::JoinHandle;

    use crate::PlatformError;

    pub async fn raise() -> bool {
        false
    }

    pub async fn listen(_tx: mpsc::UnboundedSender<()>) -> Result<JoinHandle<()>, PlatformError> {
        Err(PlatformError::Unsupported)
    }
}

#[cfg(test)]
mod tests {
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    #[tokio::test]
    async fn protocol_roundtrip() {
        let (client, server) = tokio::io::duplex(64);
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let served = tokio::spawn(super::serve_client(server, tx));
        assert!(super::send_request(client).await);
        served.await.unwrap();
        assert_eq!(rx.recv().await, Some(()));
    }

    #[cfg(any(target_os = "windows", target_os = "macos"))]
    #[tokio::test]
    async fn garbage_is_ignored() {
        use tokio::io::AsyncWriteExt;
        let (mut client, server) = tokio::io::duplex(64);
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let served = tokio::spawn(super::serve_client(server, tx));
        client.write_all(b"hello\n").await.unwrap();
        served.await.unwrap();
        assert!(rx.try_recv().is_err());
    }

    /// Настоящий канал/сокет: занимает имя пользователя, поэтому не по умолчанию.
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    #[tokio::test]
    #[ignore = "занимает имя единственного экземпляра"]
    async fn listener_receives_raise() {
        let mut listener = super::InstanceListener::start().await.unwrap();
        assert!(super::InstanceListener::start().await.is_err());
        assert!(super::raise_running_instance().await);
        assert_eq!(listener.recv().await, Some(()));
        listener.close();
    }
}
