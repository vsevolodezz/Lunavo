use super::*;
use sha2::{Digest, Sha256};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use tokio::io::AsyncWriteExt;

const REPO: &str = "https://github.com/vsevolodezz/Lunavo";
const API: &str = "https://api.github.com/repos/vsevolodezz/Lunavo/releases/latest";
const CHECK_INTERVAL: Duration = Duration::from_secs(3 * 60 * 60);
type Version = [u32; 3];

fn version(s: &str) -> Option<Version> {
    let mut parts = s.strip_prefix('v').unwrap_or(s).split('.');
    fn component(s: &str) -> Option<u32> {
        if s.is_empty() || (s.len() > 1 && s.starts_with('0')) || !s.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        s.parse().ok()
    }
    let v = [component(parts.next()?)?, component(parts.next()?)?, component(parts.next()?)?];
    parts.next().is_none().then_some(v)
}
fn version_text(v: Version) -> String { format!("{}.{}.{}", v[0], v[1], v[2]) }
fn named_version(name: &str, prefix: &str, suffix: &str) -> Option<Version> {
    let text = name.strip_prefix(prefix)?.strip_suffix(suffix)?;
    let v = version(text)?;
    (text == version_text(v)).then_some(v)
}
fn safe_tag(tag: &str) -> bool {
    !tag.is_empty() && tag.len() <= 80 && tag != "." && tag != ".."
        && tag.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
}
fn digest_text(text: &str) -> Option<String> {
    let hex = text.strip_prefix("sha256:")?;
    (hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit())).then(|| hex.to_ascii_lowercase())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Platform { Windows, MacArm, MacIntel }
impl Platform {
    fn current() -> Option<Self> {
        if cfg!(all(windows, target_arch = "x86_64")) { Some(Self::Windows) }
        else if cfg!(all(target_os = "macos", target_arch = "aarch64")) { Some(Self::MacArm) }
        else if cfg!(all(target_os = "macos", target_arch = "x86_64")) { Some(Self::MacIntel) }
        else { None }
    }
    fn limit(self) -> u64 { match self { Self::Windows => 150_000_000, _ => 750_000_000 } }
    fn suffix(self) -> &'static str { match self { Self::Windows => "exe", _ => "dmg" } }
    fn label(self) -> &'static str { match self {
        Self::Windows => "windows-x64", Self::MacArm => "macos-arm64", Self::MacIntel => "macos-x86_64"
    } }
    fn mac_arch(self) -> Option<&'static str> { match self {
        Self::MacArm => Some("arm64"), Self::MacIntel => Some("x86_64"), _ => None
    } }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Offer {
    platform: Platform,
    version: Version,
    tag: String,
    name: String,
    digest: Option<String>,
    size: Option<u64>,
}
impl Offer {
    fn downloadable(&self) -> bool {
        self.digest.is_some() && self.size.is_some_and(|s| s > 0 && s <= self.platform.limit())
    }
    fn release_url(&self) -> String { format!("{REPO}/releases/tag/{}", self.tag) }
    fn asset_url(&self) -> String { format!("{REPO}/releases/download/{}/{}", self.tag, self.name) }
}

// A generic setup.exe is never assigned an Android/iOS or arbitrary release tag.
// Corroborate it with the versioned Windows portable sibling and the Windows
// release label or matching stable desktop tag.
fn windows_label(name: &str) -> Option<Version> {
    let mut words = name.split_whitespace();
    while let Some(word) = words.next() {
        if word.eq_ignore_ascii_case("Windows") {
            return version(words.next()?.trim_end_matches([',', ';', '/']));
        }
    }
    None
}
fn select_offer(info: &serde_json::Value, platform: Platform, current: Version) -> Option<Offer> {
    if info["draft"].as_bool().unwrap_or(false) || info["prerelease"].as_bool().unwrap_or(false) {
        return None;
    }
    let tag = info["tag_name"].as_str()?;
    if !safe_tag(tag) { return None; }
    let assets = info["assets"].as_array()?;
    let title_version = windows_label(info["name"].as_str().unwrap_or_default());
    let tag_version = version(tag);
    // Stable filenames have no version of their own. Only accept them under an exact stable release tag.
    let stable_asset = match platform {
        Platform::Windows if assets.iter().any(|a| a["name"] == "Lunavo-Portable.zip")
            && title_version.is_none_or(|v| Some(v) == tag_version) => Some("Lunavo-Setup.exe"),
        Platform::MacArm => Some("Lunavo-macOS-arm64.dmg"),
        Platform::MacIntel => Some("Lunavo-macOS-x64.dmg"),
        _ => None,
    };
    let mut portable: Vec<Version> = assets.iter().filter_map(|a| {
        named_version(a["name"].as_str()?, "Lunavo-Windows-", "-x64-portable.zip")
    }).collect();
    portable.sort_unstable();
    portable.dedup();
    let generic = match portable.as_slice() {
        [one] if title_version.or(tag_version) == Some(*one)
            || (title_version.is_none() && tag_version == Some(*one)) => Some(*one),
        [] if title_version.is_some() && title_version == tag_version => title_version,
        _ => None,
    };
    assets.iter().filter_map(|a| {
        let name = a["name"].as_str()?;
        let (v, rank) = match platform {
            _ if stable_asset == Some(name) => (tag_version?, 3),
            Platform::Windows => {
                if name == "setup.exe" { (generic?, 1) }
                else { (named_version(name, "Lunavo-Windows-", "-x64-setup.exe")
                    .or_else(|| named_version(name, "Lunavo-", "-x64-setup.exe"))?, 2) }
            }
            mac => {
                let arch = mac.mac_arch()?;
                if let Some(v) = named_version(name, "Lunavo-macOS-", &format!("-{arch}.dmg")) {
                    (v, 2)
                } else {
                    (named_version(name, "Lunavo-macOS-", "-universal.dmg")
                        .or_else(|| named_version(name, "Lunavo-macOS-", "-universal2.dmg"))?, 1)
                }
            }
        };
        if v <= current { return None; }
        let offer = Offer {
            platform, version: v, tag: tag.to_owned(), name: name.to_owned(),
            digest: a["digest"].as_str().and_then(digest_text), size: a["size"].as_u64(),
        };
        Some((offer, rank))
    }).max_by_key(|(o, rank)| (o.version, o.downloadable(), *rank)).map(|(o, _)| o)
}

fn github_client(timeout: Duration) -> anyhow::Result<reqwest::Client> {
    Ok(reqwest::Client::builder().user_agent(concat!("Lunavo/", env!("CARGO_PKG_VERSION")))
        .https_only(true).timeout(timeout)
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            let url = attempt.url();
            let allowed = matches!(url.host_str(), Some("github.com" | "api.github.com"
                | "release-assets.githubusercontent.com" | "objects.githubusercontent.com"
                | "github-releases.githubusercontent.com"));
            if url.scheme() == "https" && allowed && attempt.previous().len() < 5
                && url.username().is_empty() && url.password().is_none() {
                attempt.follow()
            } else { attempt.error("Unexpected update redirect") }
        })).build()?)
}
async fn check(platform: Platform, current: Version) -> anyhow::Result<Option<Offer>> {
    let client = github_client(Duration::from_secs(20))?;
    let mut response = client.get(API).send().await?.error_for_status()?;
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        anyhow::ensure!(bytes.len() + chunk.len() <= 2_000_000, "Release metadata too large");
        bytes.extend_from_slice(&chunk);
    }
    let info: serde_json::Value = serde_json::from_slice(&bytes)?;
    Ok(select_offer(&info, platform, current))
}

fn check_deadline(started: tokio::time::Instant) -> tokio::time::Instant { started + CHECK_INTERVAL }
enum CheckEvent { Started, Finished(anyhow::Result<Option<Offer>>) }
fn start_checks(ctx: Context, platform: Platform, current: Version)
    -> (tokio::sync::mpsc::Sender<()>, mpsc::Receiver<CheckEvent>) {
    let (manual, mut signal) = tokio::sync::mpsc::channel::<()>(1);
    let (tx, rx) = mpsc::channel();
    tokio::spawn(async move {
        loop {
            let started = tokio::time::Instant::now();
            if tx.send(CheckEvent::Started).is_err() { break; }
            ctx.request_repaint();
            if tx.send(CheckEvent::Finished(check(platform, current).await)).is_err() { break; }
            ctx.request_repaint();
            // The background task runs even when the window is minimized. A
            // manual request explicitly resets the next automatic deadline.
            tokio::select! {
                _ = tokio::time::sleep_until(check_deadline(started)) => {},
                value = signal.recv() => { if value.is_none() { break; } }
            }
        }
    });
    (manual, rx)
}

fn verify_container(path: &Path, platform: Platform) -> anyhow::Result<()> {
    let mut file = std::fs::File::open(path)?;
    match platform {
        Platform::Windows => {
            let mut head = [0; 64];
            file.read_exact(&mut head)?;
            anyhow::ensure!(&head[..2] == b"MZ", "Not a Windows executable");
            let offset = u32::from_le_bytes(head[60..64].try_into()?) as u64;
            anyhow::ensure!(offset >= 64 && offset <= 1_000_000, "Invalid executable header");
            file.seek(SeekFrom::Start(offset))?;
            let mut pe = [0; 4];
            file.read_exact(&mut pe)?;
            anyhow::ensure!(&pe == b"PE\0\0", "Invalid executable header");
        }
        _ => {
            file.seek(SeekFrom::End(-512))?;
            let mut signature = [0; 4];
            file.read_exact(&mut signature)?;
            anyhow::ensure!(&signature == b"koly", "Not a macOS disk image");
        }
    }
    Ok(())
}
fn matches_digest(actual: &str, expected: &str) -> bool { actual.eq_ignore_ascii_case(expected) }
fn verify_file(path: &Path, offer: &Offer) -> anyhow::Result<()> {
    anyhow::ensure!(offer.downloadable(), "Unverified update");
    anyhow::ensure!(std::fs::metadata(path)?.len() == offer.size.unwrap(), "Invalid update size");
    verify_container(path, offer.platform)?;
    let mut file = std::fs::File::open(path)?;
    let mut state = Sha256::new();
    let mut chunk = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut chunk)?;
        if n == 0 { break; }
        state.update(&chunk[..n]);
    }
    anyhow::ensure!(matches_digest(&format!("{:x}", state.finalize()), offer.digest.as_deref().unwrap()), "Invalid update SHA-256");
    Ok(())
}

#[derive(Clone)]
struct Ready { offer: Offer, path: PathBuf }
async fn download(offer: Offer) -> anyhow::Result<Ready> {
    anyhow::ensure!(offer.downloadable(), "Unverified update");
    let expected = offer.digest.as_deref().unwrap();
    let size = offer.size.unwrap();
    let dir = ym_platform::dirs::cache_subdir("updates");
    tokio::fs::create_dir_all(&dir).await?;
    let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos();
    let path = dir.join(format!("Lunavo-{}-{}-{}-{nonce}.{}", version_text(offer.version),
        offer.platform.label(), std::process::id(), offer.platform.suffix()));
    let part = path.with_extension("part");
    let mut file = tokio::fs::OpenOptions::new().create_new(true).write(true).open(&part).await?;
    let result: anyhow::Result<()> = async {
        let client = github_client(Duration::from_secs(300))?;
        let mut res = client.get(offer.asset_url()).send().await?.error_for_status()?;
        if let Some(n) = res.content_length() { anyhow::ensure!(n == size, "Invalid update size"); }
        let mut state = Sha256::new();
        let mut count = 0u64;
        while let Some(chunk) = res.chunk().await? {
            count = count.saturating_add(chunk.len() as u64);
            anyhow::ensure!(count <= size && count <= offer.platform.limit(), "Update exceeds declared size");
            file.write_all(&chunk).await?;
            state.update(&chunk);
        }
        anyhow::ensure!(count == size && matches_digest(&format!("{:x}", state.finalize()), expected), "Invalid update digest");
        file.flush().await?;
        file.sync_all().await?;
        Ok(())
    }.await;
    drop(file);
    let result = result.and_then(|_| verify_container(&part, offer.platform));
    if let Err(e) = result {
        let _ = tokio::fs::remove_file(&part).await;
        return Err(e);
    }
    if let Err(e) = tokio::fs::rename(&part, &path).await {
        let _ = tokio::fs::remove_file(&part).await;
        return Err(e.into());
    }
    Ok(Ready { offer, path })
}

#[derive(Default)]
pub(super) struct Updates {
    manual: Option<tokio::sync::mpsc::Sender<()>>,
    checks: Option<mpsc::Receiver<CheckEvent>>,
    checking: bool,
    download_rx: Option<mpsc::Receiver<anyhow::Result<Ready>>>,
    download_offer: Option<Offer>,
    offer: Option<Offer>,
    ready: Option<Ready>,
    dismissed: Option<Version>,
    status: String,
    notice: String,
}
impl Updates {
    pub(super) fn poll(&mut self, ctx: &Context) {
        if self.checks.is_none() {
            if let (Some(platform), Some(current)) = (Platform::current(), version(env!("CARGO_PKG_VERSION"))) {
                let (manual, checks) = start_checks(ctx.clone(), platform, current);
                self.manual = Some(manual);
                self.checks = Some(checks);
                self.checking = true;
            }
        }
        if let Some(rx) = &self.checks {
            while let Ok(event) = rx.try_recv() {
                match event {
                    CheckEvent::Started => self.checking = true,
                    CheckEvent::Finished(result) => {
                        self.checking = false;
                        match result {
                            Ok(Some(offer)) => {
                                self.status = format!("Доступна {}", version_text(offer.version));
                                if self.offer.as_ref() != Some(&offer) {
                                    self.ready = None;
                                    self.notice.clear();
                                    self.offer = Some(offer);
                                }
                            }
                            Ok(None) => {
                                self.status = "Нет новой версии для этой платформы".into();
                                self.offer = None;
                                self.ready = None;
                            }
                            Err(_) => {
                                // No error banner for offline checks. Preserve a
                                // previously verified offer and expose retry in Settings.
                                if self.offer.is_none() { self.status = "Не удалось проверить обновления".into(); }
                            }
                        }
                    }
                }
            }
        }
        if let Some(rx) = &self.download_rx {
            match rx.try_recv() {
                Ok(Ok(ready)) => {
                    if self.offer.as_ref() == Some(&ready.offer) {
                        self.ready = Some(ready);
                        self.notice.clear();
                    }
                    self.download_rx = None;
                    self.download_offer = None;
                }
                Ok(Err(_)) | Err(mpsc::TryRecvError::Disconnected) => {
                    if self.download_offer == self.offer && self.offer.is_some() {
                        self.notice = "Не удалось загрузить и проверить файл. Повторите или откройте GitHub.".into();
                    }
                    self.download_rx = None;
                    self.download_offer = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
    }
    fn start_download(&mut self, ctx: &Context, offer: Offer) {
        if !offer.downloadable() || self.download_rx.is_some() { return; }
        let (tx, rx) = mpsc::channel();
        self.download_rx = Some(rx);
        self.download_offer = Some(offer.clone());
        self.notice.clear();
        let ctx = ctx.clone();
        tokio::spawn(async move {
            let _ = tx.send(download(offer).await);
            ctx.request_repaint();
        });
    }
    pub(super) fn settings(&mut self, ui: &mut Ui) {
        if Platform::current().is_none() {
            ui.hyperlink_to("Открыть выпуски на GitHub", format!("{REPO}/releases"));
            return;
        }
        ui.label(if self.checking { "Проверяем GitHub…" } else { &self.status });
        ui.weak("Автопроверка при запуске и каждые 3 часа. Установка только после подтверждения.");
        ui.hyperlink_to("Открыть выпуски на GitHub", format!("{REPO}/releases"));
        if ui.add_enabled(!self.checking && self.manual.is_some(), Button::new("Проверить обновления")).clicked() {
            if self.manual.as_ref().is_some_and(|tx| tx.try_send(()).is_ok()) {
                self.checking = true;
                self.dismissed = None;
            }
        }
        if self.offer.is_some() && ui.button("Показать обновление").clicked() { self.dismissed = None; }
    }
    pub(super) fn visible(&self)->bool { self.offer.as_ref().is_some_and(|o| self.dismissed != Some(o.version)) }
    pub(super) fn install(&mut self, ctx: &Context,p: Palette) -> bool {
        let Some(offer) = self.offer.clone() else { return false; };
        if self.dismissed == Some(offer.version) { return false; }
        let mut quit = false;
        let mut start = false;
        use crate::playlists::{dialog_surface,dialog_button,heading,modal_body,modal_layout};
        let screen=ctx.screen_rect();
        let ready=self.ready.as_ref().filter(|r|r.offer==offer);
        let modal=dialog_surface(Id::new("lunavo-update"),p,screen).show(ctx,|ui|{
            modal_layout(ui,screen);
            modal_body(ui,screen,2,|ui|{
                heading(ui,p,"Обновление Lunavo",format!("Доступна новая версия {}",version_text(offer.version)));
                if !self.notice.is_empty(){ui.colored_label(ui.visuals().error_fg_color,&self.notice);}
                ui.hyperlink_to("Открыть выпуск на GitHub",offer.release_url());
                if ready.is_some(){ui.weak(if offer.platform==Platform::Windows{"Файл проверен. При открытии установщика Lunavo закроется."}else{"Файл загружен, контрольная сумма проверена."});}
                else if self.download_rx.is_some(){ui.horizontal_wrapped(|ui|{ui.spinner();ui.weak("Загрузка и проверка…");});}
                else if !offer.downloadable(){ui.weak("У выпуска нет проверяемой контрольной суммы или размера. Обновитесь через страницу GitHub.");}
            });
            ui.add_space(6.);
            ui.horizontal_wrapped(|ui|{
                if dialog_button(ui,p,"Позже",false,false,true).clicked(){return 1;}
                if ready.is_some(){
                    let label=if offer.platform==Platform::Windows{"Открыть установщик"}else{"Открыть DMG"};
                    if dialog_button(ui,p,label,true,false,true).clicked(){return 2;}
                }else if offer.downloadable()&&dialog_button(ui,p,"Скачать обновление",true,false,self.download_rx.is_none()).clicked(){return 3;}
                0
            }).inner
        });
        if modal.should_close()||modal.inner==1 {self.dismissed=Some(offer.version);}
        else if modal.inner==3{start=true;}
        else if modal.inner==2 && let Some(ready)=ready{
            let opened=verify_file(&ready.path,&offer).is_ok() && match offer.platform{
                Platform::Windows if cfg!(windows)=>std::process::Command::new(&ready.path).spawn().is_ok(),
                Platform::MacArm|Platform::MacIntel if cfg!(target_os="macos")=>std::process::Command::new("/usr/bin/open").arg(&ready.path).spawn().is_ok(),
                _=>false,
            };
            if opened{quit=offer.platform==Platform::Windows;self.dismissed=Some(offer.version);}
            else{self.notice="Не удалось проверить или открыть файл обновления.".into();self.ready=None;}
        }
        if start { self.start_download(ctx, offer); }
        quit
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn asset(name: &str, digest: bool) -> serde_json::Value {
        json!({"name":name, "size":42000, "digest": if digest { format!("sha256:{}", "a".repeat(64)) } else { String::new() }})
    }
    #[test]
    fn stable_versions_strict() {
        assert!(version("v0.1.10") > version("0.1.2"));
        for bad in ["v1.0.0-rc", "vv1.0.0", "0.01.6", "0.1", "0.1.6+build", "1.2.3/4"] {
            assert!(version(bad).is_none());
        }
    }
    #[test]
    fn windows_uses_corroborated_platform_asset_not_mixed_tag() {
        let r = json!({"tag_name":"0.3.12", "name":"Lunavo — Windows 0.1.6 / Android 0.3.12 / iOS 0.1.25", "assets":[
            asset("setup.exe", true), asset("Lunavo-Windows-0.1.6-x64-portable.zip", true),
            asset("Lunavo-Android-0.3.12.apk", true), asset("Lunavo-iOS-0.1.25-unsigned.ipa", true)]});
        let offer = select_offer(&r, Platform::Windows, [0,1,5]).unwrap();
        assert_eq!(offer.version, [0,1,6]); assert_eq!(offer.name, "setup.exe");
        assert!(offer.downloadable());
        assert!(select_offer(&r, Platform::Windows, [0,1,6]).is_none());
        assert!(select_offer(&r, Platform::MacArm, [0,1,5]).is_none());
        let ambiguous = json!({"tag_name":"0.3.12", "name":"Android 0.3.12", "assets":[asset("setup.exe", true)]});
        assert!(select_offer(&ambiguous, Platform::Windows, [0,1,5]).is_none());
    }
    #[test]
    fn unified_lunavo_release_title_and_bare_semver() {
        let r = json!({"tag_name":"0.4.0", "name":"Lunavo", "draft":false, "prerelease":false, "assets":[
            asset("setup.exe", true),
            asset("Lunavo-Windows-0.4.0-x64-portable.zip", true),
            asset("Lunavo-macOS-0.4.0-arm64.dmg", true),
            asset("Lunavo-macOS-0.4.0-x86_64.dmg", true),
            asset("Lunavo-Android-0.4.0.apk", true),
            asset("Lunavo-iOS-0.4.0-unsigned.ipa", true)]});
        for (platform, expected) in [(Platform::Windows, "setup.exe"),
            (Platform::MacArm, "Lunavo-macOS-0.4.0-arm64.dmg"),
            (Platform::MacIntel, "Lunavo-macOS-0.4.0-x86_64.dmg")] {
            let offer = select_offer(&r, platform, [0,1,6]).unwrap();
            assert_eq!(offer.version, [0,4,0]);
            assert_eq!(offer.name, expected);
            assert!(offer.downloadable());
            assert!(select_offer(&r, platform, [0,4,0]).is_none());
        }
        let ambiguous = json!({"tag_name":"0.4.0","name":"Lunavo","assets":[asset("setup.exe", true)]});
        assert!(select_offer(&ambiguous, Platform::Windows, [0,1,6]).is_none());
    }
    #[test]
    fn stable_filenames_use_strict_tag_and_exact_platform() {
        let mut r = json!({"tag_name":"v0.4.3","name":"Lunavo","assets":[
            asset("Lunavo-Setup.exe",true), asset("Lunavo-Portable.zip",true),
            asset("Lunavo-macOS-arm64.dmg",true), asset("Lunavo-macOS-x64.dmg",true),
            asset("Lunavo.apk",true), asset("Lunavo.ipa",true)]});
        for (platform, expected) in [(Platform::Windows,"Lunavo-Setup.exe"),
            (Platform::MacArm,"Lunavo-macOS-arm64.dmg"), (Platform::MacIntel,"Lunavo-macOS-x64.dmg")] {
            let o = select_offer(&r,platform,[0,4,2]).unwrap();
            assert_eq!(o.version,[0,4,3]);
            assert_eq!(o.asset_url(),format!("{REPO}/releases/download/v0.4.3/{expected}"));
            assert!(o.downloadable());
            assert!(select_offer(&r,platform,[0,4,3]).is_none());
        }
        for tag in ["v0.4.03","v0.4.3-beta","nightly","../0.4.3"] {
            r["tag_name"] = json!(tag);
            for p in [Platform::Windows,Platform::MacArm,Platform::MacIntel] {
                assert!(select_offer(&r,p,[0,4,2]).is_none());
            }
        }
        let incomplete = json!({"tag_name":"0.4.3","assets":[asset("Lunavo-Setup.exe",true),
            asset("Lunavo-Portable.zip.exe",true), asset("Lunavo-macOS-x64.dmg",false)]});
        assert!(select_offer(&incomplete,Platform::Windows,[0,4,2]).is_none());
        assert!(select_offer(&incomplete,Platform::MacArm,[0,4,2]).is_none());
        assert!(!select_offer(&incomplete,Platform::MacIntel,[0,4,2]).unwrap().downloadable());
    }
    #[test]
    fn mac_matches_architecture_and_version_and_falls_back_to_universal() {
        let r = json!({"tag_name":"0.1.8","name":"Mixed", "assets":[
            asset("Lunavo-macOS-0.1.6-arm64.dmg", true),
            asset("Lunavo-macOS-0.1.8-x86_64.dmg", true),
            asset("Lunavo-macOS-0.1.7-universal.dmg", true),
            asset("Lunavo-0.1.9-x64-setup.exe", true)]});
        assert_eq!(select_offer(&r,Platform::MacArm,[0,1,5]).unwrap().version,[0,1,7]);
        assert_eq!(select_offer(&r,Platform::MacIntel,[0,1,5]).unwrap().version,[0,1,8]);
        assert_eq!(select_offer(&r,Platform::Windows,[0,1,5]).unwrap().version,[0,1,9]);
        let intel = json!({"tag_name":"0.1.8","assets":[asset("Lunavo-macOS-0.1.8-x86_64.dmg",true)]});
        assert!(select_offer(&intel,Platform::MacArm,[0,1,5]).is_none());
    }
    #[test]
    fn no_digest_no_download_unsafe_release_rejected() {
        let r = json!({"tag_name":"0.1.6","assets":[asset("Lunavo-0.1.6-x64-setup.exe",false)]});
        assert!(!select_offer(&r,Platform::Windows,[0,1,5]).unwrap().downloadable());
        let bad = json!({"tag_name":"../0.1.6","assets":[asset("Lunavo-0.1.6-x64-setup.exe",true)]});
        assert!(select_offer(&bad,Platform::Windows,[0,1,5]).is_none());
        let rc = json!({"tag_name":"0.1.6","prerelease":true,"assets":[asset("Lunavo-0.1.6-x64-setup.exe",true)]});
        assert!(select_offer(&rc,Platform::Windows,[0,1,5]).is_none());
    }
    #[test]
    fn three_hour_clock() {
        let start = tokio::time::Instant::now();
        assert_eq!(check_deadline(start) - start, Duration::from_secs(10800));
        assert!(check_deadline(start) > start + Duration::from_secs(10799));
    }
    #[test]
    fn digest_mismatch_rejected_before_launch() {
        let mut bytes = vec![0; 128];
        bytes[..2].copy_from_slice(b"MZ");
        bytes[60..64].copy_from_slice(&64u32.to_le_bytes());
        bytes[64..68].copy_from_slice(b"PE\0\0");
        let p = std::env::temp_dir().join(format!("lunavo-synthetic-update-{}-{}.exe",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::write(&p,&bytes).unwrap();
        let mut o = Offer { platform:Platform::Windows,version:[0,1,6],tag:"0.1.6".into(),name:"setup.exe".into(),digest:Some(format!("{:x}",Sha256::digest(&bytes))),size:Some(bytes.len() as u64) };
        assert!(verify_file(&p,&o).is_ok());
        o.digest=Some("00".repeat(32)); assert!(verify_file(&p,&o).is_err());
        o.digest=None; assert!(verify_file(&p,&o).is_err());
        std::fs::remove_file(p).unwrap();
    }
}
