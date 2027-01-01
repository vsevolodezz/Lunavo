//! Experimental shared-room API. Endpoint contracts are independently
//! implemented from MarshalX/yandex-music-api source f54eaa475d89 (2026-12-26).
//! A room is a shared recommendation wave, not a cross-user playback clock.
#[path = "wave_invite.rs"]
pub mod invite;

use super::*;
use crate::models::Cover;
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::HashSet;
use tokio::time::{Instant, timeout_at};

const ROOM_DETAIL_LIMIT: usize = 8;
const ROOM_DETAIL_BUDGET: Duration = Duration::from_secs(3);

const MAX_METADATA: usize = 2 * 1024 * 1024;

fn nullable_vec<'de, D, T>(d: D) -> std::result::Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Ok(Option::<Vec<T>>::deserialize(d)?.unwrap_or_default())
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WaveInfo {
    pub name: Option<String>,
    pub description: Option<String>,
    #[serde(default, deserialize_with = "nullable_vec")]
    pub seeds: Vec<String>,
    pub station_id: Option<String>,
    pub id_for_from: Option<String>,
    #[serde(rename = "type")]
    pub kind: Option<String>,
}

impl WaveInfo {
    /// Do not invent a default seed for a missing/malformed wave.
    pub fn validated_seeds(&self) -> Option<&[String]> {
        valid_seeds(&self.seeds).then_some(&self.seeds)
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WaveRoomMember {
    pub uid: Option<i64>,
    pub name: Option<String>,
    pub cover: Option<Cover>,
    pub status: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WaveRoom {
    pub id: String,
    pub name: Option<String>,
    pub owner: Option<WaveRoomMember>,
    #[serde(default, deserialize_with = "nullable_vec")]
    pub members: Vec<WaveRoomMember>,
    pub wave: Option<WaveInfo>,
    pub status: Option<String>,
    pub timestamp: Option<String>,
}

impl WaveRoom {
    pub fn is_enabled(&self) -> bool {
        valid_id(&self.id) && self.status.as_deref() == Some("ENABLED")
    }

    /// The directory may contain only an ID; this is a display candidate, not playback authorization.
    pub fn is_candidate(&self) -> bool {
        valid_id(&self.id) && matches!(self.status.as_deref(), None | Some("ENABLED"))
    }

    pub fn explicitly_inactive(&self, uid: i64) -> bool {
        let inactive = |m: &WaveRoomMember| matches!(m.status.as_deref(), Some("INACTIVE_EXIT" | "INACTIVE_SUBSCRIPTION"));
        let mut members = self.members.iter().filter(|m| m.uid == Some(uid)).peekable();
        if members.peek().is_some() {
            return members.any(inactive);
        }
        self.owner.as_ref().is_some_and(|m| m.uid == Some(uid) && inactive(m))
    }

    /// Only missing authorization fields require a detail lookup. A joint
    /// wave combines tastes asynchronously: another member's identity,
    /// membership status or playback is not an access prerequisite.
    pub fn needs_detail(&self, uid: i64) -> bool {
        self.is_candidate() && !self.explicitly_inactive(uid) &&
            (!self.is_enabled() || self.playable_seeds().is_none() || !self.is_active_member(uid))
    }

    /// DRAFT, DISABLED, missing/unknown states and unusable seeds never play.
    /// The caller must additionally check the signed-in member's ACTIVE status.
    pub fn playable_seeds(&self) -> Option<&[String]> {
        if !self.is_enabled() {
            return None;
        }
        self.wave.as_ref()?.validated_seeds()
    }

    pub fn is_active_member(&self, uid: i64) -> bool {
        if uid <= 0 { return false; }
        // Owner is a separate optional upstream model and may not be repeated.
        // An explicitly listed member's status is authoritative over a summary.
        let mut members = self.members.iter().filter(|m| m.uid == Some(uid)).peekable();
        if members.peek().is_some() {
            return members.all(|m| m.status.as_deref() == Some("ACTIVE"));
        }
        self.owner.as_ref().is_some_and(|m| m.uid == Some(uid) && m.status.as_deref() == Some("ACTIVE"))
    }
}

/// Account-scoped directory; unresolved rows remain visible but every start must
/// fetch and validate the exact room again. Only the name may be reused from a summary.
#[derive(Clone, Debug, Default)]
pub struct WaveRoomDirectory {
    pub rooms: Vec<WaveRoom>,
    pub unresolved: HashSet<String>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WaveRoomReference {
    pub room_id: String,
}

fn invalid(message: &str) -> ApiError {
    ApiError::BadRequest { code: "invalid-wave-input".into(), message: message.into() }
}

fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 1024 && !matches!(id, "." | "..")
        && !id.chars().any(|c| c.is_whitespace() || c.is_control() || matches!(c, '/' | '\\' | '?' | '#'))
}

fn valid_seeds(seeds: &[String]) -> bool {
    !seeds.is_empty() && seeds.iter().all(|s| {
        !s.is_empty() && s.len() <= 1024 && !s.chars().any(|c| c.is_whitespace() || c.is_control() || c == ',')
    })
}

fn check_room(room: WaveRoom, expected: Option<&str>) -> Result<WaveRoom> {
    if !valid_id(&room.id) || expected.is_some_and(|id| id != room.id) {
        return Err(ApiError::Decode("Неожиданный идентификатор комнаты".into()));
    }
    Ok(room)
}

impl YmClient {
    fn room_call(&self, method: Method, id: &str, action: Option<&'static str>) -> Result<Call> {
        if !valid_id(id) {
            return Err(invalid("Некорректный идентификатор комнаты"));
        }
        let mut url = reqwest::Url::parse(&self.api("/wave/rooms"))
            .map_err(|_| invalid("Некорректный адрес API"))?;
        {
            let mut segments = url.path_segments_mut().map_err(|_| invalid("Некорректный адрес API"))?;
            segments.push(id);
            if let Some(action) = action {
                segments.push(action);
            }
        }
        Ok(Call::new(method, url.to_string()))
    }

    // One attempt: repeating POST create after an ambiguous failure can create
    // a duplicate room. Keep the existing OAuth/header/semaphore policy.
    async fn wave_request(&self, call: Call) -> Result<Value> {
        self.need_token()?;
        if !provider_configured() && !loopback_fixture(&call.url) {
            return Err(ApiError::NotConfigured);
        }
        let _permit = self.inner.gate.acquire().await.map_err(|_| ApiError::Network("клиент закрыт".to_owned()))?;
        let mut response = self.build(&call).send().await.map_err(|e| ApiError::from(e.without_url()))?;
        let status = response.status().as_u16();
        if response.content_length().is_some_and(|n| n > MAX_METADATA as u64) {
            return Err(ApiError::Decode("Слишком большой ответ API комнат".into()));
        }
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|e| ApiError::from(e.without_url()))? {
            if body.len().saturating_add(chunk.len()) > MAX_METADATA {
                return Err(ApiError::Decode("Слишком большой ответ API комнат".into()));
            }
            body.extend_from_slice(&chunk);
        }
        if !(200..300).contains(&status) {
            return Err(ApiError::from_response(status, &String::from_utf8_lossy(&body)));
        }
        if body.is_empty() {
            return Ok(Value::Null);
        }
        let value: Value = serde_json::from_slice(&body)?;
        // Some providers put a logical failure inside a 2xx envelope.
        if value.get("error").is_some_and(|e| !e.is_null())
            || value.get("result").and_then(|v| v.get("error")).is_some_and(|e| !e.is_null())
        {
            return Err(ApiError::from_response(400, &String::from_utf8_lossy(&body)));
        }
        Ok(value.get("result").cloned().unwrap_or(value))
    }

    pub async fn wave_rooms(&self) -> Result<Vec<WaveRoom>> {
        let value = self.wave_request(self.get("/wave/rooms")).await?;
        if value.is_null() {
            return Ok(Vec::new());
        }
        let rooms: Vec<Option<WaveRoom>> = decode(value)?;
        rooms.into_iter().flatten().map(|room| check_room(room, None)).collect()
    }

    pub async fn wave_room_directory(&self, uid: i64, current: impl Fn() -> bool) -> Result<WaveRoomDirectory> {
        let check_account = || if uid > 0 && current() { Ok(()) } else { Err(ApiError::NoToken) };
        check_account()?;
        let result = self.wave_rooms().await;
        check_account()?;
        let mut seen = HashSet::new();
        let mut directory = WaveRoomDirectory { rooms: result?.into_iter().filter(|r| seen.insert(r.id.clone())).collect(), unresolved: HashSet::new() };
        let deadline = Instant::now() + ROOM_DETAIL_BUDGET;
        let mut attempts = 0;
        for room in &mut directory.rooms {
            if !room.needs_detail(uid) { continue; }
            check_account()?;
            if attempts < ROOM_DETAIL_LIMIT && Instant::now() < deadline {
                attempts += 1;
                let result = timeout_at(deadline, self.wave_room(&room.id)).await;
                check_account()?;
                if let Ok(Ok(mut detail)) = result {
                    if matches!(detail.status.as_deref(), None | Some("ENABLED" | "DISABLED" | "DRAFT")) {
                        if detail.name.as_deref().is_none_or(|name| name.trim().is_empty()) {
                            detail.name = room.name.clone();
                        }
                        *room = detail;
                    }
                }
            }
            if room.needs_detail(uid) { directory.unresolved.insert(room.id.clone()); }
        }
        check_account()?;
        Ok(directory)
    }

    fn wave_room_create_call(&self) -> Call {
        let mut call = self.post("/wave/rooms").once();
        // 307/308 can replay this mutation; 302/303 can instead return a GET
        // that is not evidence this specific create succeeded.
        call.no_redirect = true;
        call
    }

    pub async fn wave_room_create(&self) -> Result<WaveRoom> {
        let value = self.wave_request(self.wave_room_create_call()).await?;
        let room: WaveRoom = decode(value)?;
        // An opaque created ID is allowed to contain characters that must be
        // encoded in an invitation. Do not loosen room_call's validation.
        if !invite::valid_created_id(&room.id) {
            return Err(ApiError::Decode("Некорректный ответ при создании волны".into()));
        }
        Ok(room)
    }

    pub async fn wave_room(&self, room_id: &str) -> Result<WaveRoom> {
        let value = self.wave_request(self.room_call(Method::GET, room_id, None)?).await?;
        check_room(decode(value)?, Some(room_id))
    }

    pub async fn wave_room_rename(&self, room_id: &str, name: &str) -> Result<WaveRoom> {
        if name.trim().is_empty() || name.len() > 1024 || name.chars().any(char::is_control) {
            return Err(invalid("Некорректное название комнаты"));
        }
        let value = self.wave_request(self.room_call(Method::PUT, room_id, None)?.json(json!({"name": name}))).await?;
        check_room(decode(value)?, Some(room_id))
    }

    pub async fn wave_room_enter(&self, room_id: &str) -> Result<WaveRoom> {
        let value = self.wave_request(self.room_call(Method::PUT, room_id, Some("enter"))?).await?;
        check_room(decode(value)?, Some(room_id))
    }

    pub async fn wave_room_exit(&self, room_id: &str) -> Result<()> {
        self.wave_request(self.room_call(Method::PUT, room_id, Some("exit"))?).await.map(drop)
    }

    pub async fn wave_room_resolve(&self, seeds: &[String]) -> Result<WaveRoomReference> {
        if !valid_seeds(seeds) {
            return Err(invalid("Нет корректных сидов волны"));
        }
        let call = Call::new(Method::PUT, self.api("/wave/rooms/resolve")).json(json!({"seeds": seeds}));
        let room: WaveRoomReference = decode(self.wave_request(call).await?)?;
        if !valid_id(&room.room_id) {
            return Err(ApiError::Decode("Некорректный идентификатор найденной комнаты".into()));
        }
        Ok(room)
    }


}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use tokio::{io::{AsyncReadExt, AsyncWriteExt}, net::TcpListener};

    struct Request {
        method: String,
        target: String,
        headers: BTreeMap<String, String>,
        body: Vec<u8>,
    }
    async fn fixture(responses: Vec<(u16, &'static str)>) -> (YmClient, tokio::task::JoinHandle<Vec<Request>>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base_url = format!("http://{}", listener.local_addr().unwrap());
        let client = YmClient::with_config(Some("synthetic-oauth".into()), ClientConfig {
            base_url, timeout: Duration::from_secs(3), ..Default::default()
        }).unwrap();
        let task = tokio::spawn(async move {
            let mut calls = Vec::new();
            for (status, response) in responses {
                let (mut stream, _) = tokio::time::timeout(Duration::from_secs(4), listener.accept()).await.unwrap().unwrap();
                let mut bytes = Vec::new();
                let header_end = loop {
                    let mut buf = [0; 1024];
                    let n = stream.read(&mut buf).await.unwrap();
                    assert!(n > 0);
                    bytes.extend_from_slice(&buf[..n]);
                    assert!(bytes.len() < 64 * 1024);
                    if let Some(i) = bytes.windows(4).position(|w| w == b"\r\n\r\n") { break i + 4; }
                };
                let head = String::from_utf8(bytes[..header_end].to_vec()).unwrap();
                let mut lines = head.split("\r\n");
                let request = lines.next().unwrap();
                let mut fields = request.split_whitespace();
                let method = fields.next().unwrap().to_owned();
                let target = fields.next().unwrap().to_owned();
                let headers: BTreeMap<String, String> = lines.filter_map(|l| l.split_once(':'))
                    .map(|(k, v)| (k.to_ascii_lowercase(), v.trim().to_owned())).collect();
                let len = headers.get("content-length").and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
                while bytes.len() < header_end + len {
                    let mut buf = [0; 1024];
                    let n = stream.read(&mut buf).await.unwrap();
                    assert!(n > 0);
                    bytes.extend_from_slice(&buf[..n]);
                }
                calls.push(Request { method, target, headers, body: bytes[header_end..header_end+len].to_vec() });
                let answer = format!(
                    "HTTP/1.1 {status} Fixture\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}", response.len()
                );
                stream.write_all(answer.as_bytes()).await.unwrap();
            }
            calls
        });
        (client, task)
    }

    const ROOM: &str = r#"{"result":{"id":"fixture-room","name":"Друзья","status":"ENABLED","members":[{"uid":42,"status":"ACTIVE"},{"uid":43,"status":"INACTIVE_SUBSCRIPTION"}],"wave":{"seeds":["synthetic:alice","synthetic:bob"],"idForFrom":"fixture-from"}}}"#;
    const DRAFT: &str = r#"{"result":{"id":"fixture-room","status":"DRAFT","members":null,"wave":null}}"#;

    #[tokio::test]
    async fn room_http_contract_and_server_seed_gate() {
        let (client, server) = fixture(vec![
            (200, r#"{"result":[{"id":"fixture-room","status":"DRAFT"}]}"#),
            (200, DRAFT), (200, ROOM), (200, ROOM), (200, ROOM), (204, ""),
            (200, r#"{"result":{"roomId":"fixture-room"}}"#),
        ]).await;
        assert!(client.wave_room_create_call().no_redirect);
        assert_eq!(client.wave_rooms().await.unwrap()[0].id, "fixture-room");
        assert!(client.wave_room_create().await.unwrap().playable_seeds().is_none());
        let room = client.wave_room("fixture-room").await.unwrap();
        assert_eq!(room.playable_seeds().unwrap(), ["synthetic:alice", "synthetic:bob"]);
        assert!(room.is_active_member(42)); assert!(!room.is_active_member(43));
        client.wave_room_rename("fixture-room", "Новое имя").await.unwrap();
        client.wave_room_enter("fixture-room").await.unwrap();
        client.wave_room_exit("fixture-room").await.unwrap();
        assert_eq!(client.wave_room_resolve(room.playable_seeds().unwrap()).await.unwrap().room_id, room.id);
        let requests = server.await.unwrap();
        let expected = [
            ("GET","/wave/rooms"),("POST","/wave/rooms"),("GET","/wave/rooms/fixture-room"),
            ("PUT","/wave/rooms/fixture-room"),("PUT","/wave/rooms/fixture-room/enter"),
            ("PUT","/wave/rooms/fixture-room/exit"),("PUT","/wave/rooms/resolve"),
        ];
        for (r, (method, path)) in requests.iter().zip(expected) {
            assert_eq!(r.method, method); assert_eq!(r.target, path);
            assert_eq!(r.headers.get("authorization").map(String::as_str), Some("OAuth synthetic-oauth"));
            assert!(r.headers.contains_key("x-yandex-music-client"));
        }
        for i in [0,1,2,4,5] {assert!(requests[i].body.is_empty());}
        assert_eq!(serde_json::from_slice::<Value>(&requests[3].body).unwrap(), json!({"name": "Новое имя"}));
        assert_eq!(serde_json::from_slice::<Value>(&requests[6].body).unwrap(), json!({"seeds":["synthetic:alice","synthetic:bob"]}));
    }

    #[tokio::test]
    async fn room_mutations_fail_closed_without_retries_or_logical_success() {
        let (client, server) = fixture(vec![
            (503,r#"{"error":{"name":"BUSY","message":"try later"}}"#),
            (400,r#"{"error":{"name":"ROOM_LIMIT_EXCEEDED","message":"limit"}}"#),
            (400,r#"{"error":{"name":"ROOM_DUPLICATION","message":"duplicate"}}"#),
            (200,r#"{"result":{"error":{"name":"ROOM_DUPLICATION","message":"duplicate"}}}"#),
            (200,r#"{"result":{"id":"wrong-room","status":"ENABLED"}}"#),
        ]).await;
        assert_eq!(client.wave_room_create().await.unwrap_err().status(),Some(503));
        assert_eq!(client.wave_room_create().await.unwrap_err().code(),Some("ROOM_LIMIT_EXCEEDED"));
        assert_eq!(client.wave_room_enter("fixture-room").await.unwrap_err().code(),Some("ROOM_DUPLICATION"));
        assert_eq!(client.wave_room_exit("fixture-room").await.unwrap_err().code(),Some("ROOM_DUPLICATION"));
        assert!(matches!(client.wave_room("fixture-room").await,Err(ApiError::Decode(_))));
        let calls = server.await.unwrap();
        assert_eq!(calls.len(),5);
        assert!(calls.iter().all(|r| r.body.is_empty()));
    }

    #[test]
    fn owner_only_membership_and_inactive_member_precedence() {
        let mut room: WaveRoom = serde_json::from_value(json!({
            "id":"fixture-room","status":"ENABLED",
            "owner":{"uid":42,"status":"ACTIVE"},
            "wave":{"seeds":["fixture:joint"]}
        })).unwrap();
        assert!(room.is_active_member(42)); assert!(!room.is_active_member(43));
        room.members.push(WaveRoomMember {uid:Some(42),status:Some("INACTIVE_SUBSCRIPTION".into()),..Default::default()});
        assert!(!room.is_active_member(42));
        room.members[0].status = None;
        assert!(!room.is_active_member(42));
        room.members[0].status = Some("ACTIVE".into());
        assert!(room.is_active_member(42));
        room.members.clear();
        room.owner.as_mut().unwrap().status = None;
        assert!(!room.is_active_member(42));
        room.status = Some("DISABLED".into());
        assert!(room.playable_seeds().is_none());
    }

    #[test]
    fn directory_candidate_does_not_authorize_playback() {
        let mut room: WaveRoom = serde_json::from_value(json!({"id":"room-sparse","name":"Synthetic room"})).unwrap();
        assert!(room.is_candidate() && room.needs_detail(42));
        assert!(!room.is_enabled() && room.playable_seeds().is_none() && !room.is_active_member(42));
        room.status = Some("ENABLED".into());
        assert!(room.is_enabled() && room.is_candidate() && room.needs_detail(42));
        room.members.push(WaveRoomMember {uid:Some(42),status:Some("INACTIVE_EXIT".into()),..Default::default()});
        assert!(room.explicitly_inactive(42) && !room.needs_detail(42));
        for status in ["DRAFT", "DISABLED", "UNVERIFIED", ""] {
            room.status=Some(status.into());
            assert!(!room.is_candidate() && !room.needs_detail(42) && room.playable_seeds().is_none());
        }
        room.status=None; room.id="../unsafe".into();
        assert!(!room.is_candidate() && !room.needs_detail(42));
    }

    #[tokio::test]
    async fn directory_hydrates_sparse_rows_preserves_failed_titles_and_revalidates_status() {
        let (client, server) = fixture(vec![
            (200,r#"{"result":[{"id":"room-1","status":"ENABLED","name":"Known name"},{"id":"room-2","name":"Other name"},{"id":"room-1"},{"id":"room-3","status":"ENABLED"},{"id":"room-4","status":"DRAFT"},{"id":"room-5","status":"ENABLED","members":[{"uid":42,"status":"INACTIVE_SUBSCRIPTION"}]}]}"#),
            (200,r#"{"result":{"id":"room-1","status":"ENABLED","members":[{"uid":42,"status":"ACTIVE"},{"uid":43,"name":"Synthetic friend","status":"ACTIVE"}],"wave":{"seeds":["fixture:verified"]}}}"#),
            (200,r#"{"result":{"id":"wrong-room","status":"ENABLED","wave":{"seeds":["fixture:wrong"]}}}"#),
            (200,r#"{"result":{"id":"room-3","status":"DISABLED"}}"#),
        ]).await;
        let directory = client.wave_room_directory(42, || true).await.unwrap();
        let rooms = directory.rooms;
        assert_eq!(rooms.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), ["room-1","room-2","room-3","room-4","room-5"]);
        assert_eq!(rooms[0].name.as_deref(),Some("Known name"));
        assert!(rooms[0].is_active_member(42));
        assert_eq!(rooms[0].playable_seeds().unwrap(),["fixture:verified"]);
        assert!(!rooms[0].needs_detail(42));
        assert!(rooms[1].is_candidate() && rooms[1].playable_seeds().is_none());
        assert_eq!(rooms[1].name.as_deref(),Some("Other name"));
        assert!(!rooms[2].is_candidate() && !rooms[3].is_candidate());
        assert!(rooms[4].explicitly_inactive(42));
        assert_eq!(directory.unresolved,HashSet::from(["room-2".into()]));
        let calls = server.await.unwrap();
        assert_eq!(calls.iter().map(|r| r.target.as_str()).collect::<Vec<_>>(),["/wave/rooms","/wave/rooms/room-1","/wave/rooms/room-2","/wave/rooms/room-3"]);
        assert!(calls.iter().all(|r| r.method=="GET" && r.body.is_empty()));
    }

    #[tokio::test]
    async fn joint_wave_access_never_depends_on_another_participant() {
        let (client,server)=fixture(vec![
            (200,r#"{"result":[
                {"id":"ready-one","status":"ENABLED","owner":{"uid":42,"status":"ACTIVE"},"wave":{"seeds":["fixture:joint"]}},
                {"id":"ready-two","status":"ENABLED","members":[{"uid":42,"status":"ACTIVE"},{"uid":43,"status":"INACTIVE_SUBSCRIPTION","name":"Fixture friend"}],"wave":{"seeds":["fixture:joint"]}},
                {"id":"sparse","name":"Friend wave"}
            ]}"#),
            (200,r#"{"result":{"id":"sparse","status":"ENABLED","members":[{"uid":42,"status":"ACTIVE"}],"wave":{"seeds":["fixture:joint"]}}}"#),
        ]).await;
        let directory=client.wave_room_directory(42,||true).await.unwrap();
        assert_eq!(directory.rooms.len(),3);
        assert!(directory.unresolved.is_empty());
        for room in &directory.rooms {
            assert!(room.is_enabled() && room.is_active_member(42) && room.playable_seeds().is_some());
            assert!(!room.needs_detail(42));
        }
        let calls=server.await.unwrap();
        assert_eq!(calls.iter().map(|r|r.target.as_str()).collect::<Vec<_>>(),["/wave/rooms","/wave/rooms/sparse"]);
        assert!(calls.iter().all(|r|r.method=="GET"));
    }

    #[tokio::test]
    async fn directory_detail_omission_never_reuses_old_roles_or_seeds() {
        let (client, server) = fixture(vec![
            (200,r#"{"result":[{"id":"room-1","status":"ENABLED","name":"Previous summary","owner":{"uid":42},"wave":{"seeds":["fixture:old"]}}]}"#),
            (200,r#"{"result":{"id":"room-1"}}"#),
        ]).await;
        let directory = client.wave_room_directory(42, || true).await.unwrap();
        let r = &directory.rooms[0];
        assert!(r.is_candidate() && r.status.is_none() && r.owner.is_none() && r.wave.is_none());
        assert_eq!(r.name.as_deref(),Some("Previous summary"));
        assert!(!r.is_active_member(42) && r.playable_seeds().is_none());
        assert!(directory.unresolved.contains("room-1"));
        assert_eq!(server.await.unwrap().len(),2);
    }

    #[tokio::test]
    async fn directory_cap_and_auth_guard() {
        let mut responses=vec![(200,r#"{"result":[{"id":"r1"},{"id":"r2"},{"id":"r3"},{"id":"r4"},{"id":"r5"},{"id":"r6"},{"id":"r7"},{"id":"r8"},{"id":"r9"}]}"#)];
        responses.extend((0..ROOM_DETAIL_LIMIT).map(|_| (503,r#"{"error":{"name":"BUSY"}}"#)));
        let (client,server)=fixture(responses).await;
        let directory=client.wave_room_directory(42,||true).await.unwrap();
        assert_eq!(directory.rooms.len(),9);
        assert_eq!(directory.unresolved.len(),9);
        assert_eq!(server.await.unwrap().len(),1+ROOM_DETAIL_LIMIT);

        let (client,server)=fixture(vec![(200,r#"{"result":[{"id":"fixture-room"}]}"#),(200,ROOM)]).await;
        let checks=std::cell::Cell::new(0);
        let result=client.wave_room_directory(42,|| { let n=checks.get(); checks.set(n+1); n<3 }).await;
        assert!(matches!(result,Err(ApiError::NoToken)));
        assert_eq!(server.await.unwrap().len(),2); // account changed while the detail was in flight
    }

    #[tokio::test]
    async fn no_oauth_or_unsafe_id_never_requests() {
        let client = YmClient::with_config(None, ClientConfig {base_url:"http://127.0.0.1:9".into(), ..Default::default()}).unwrap();
        assert!(matches!(client.wave_rooms().await, Err(ApiError::NoToken)));
        for id in ["",".","..","../other","a/b","a?b","a#b","a\n"] {
            assert!(matches!(client.wave_room(id).await,Err(ApiError::BadRequest{..})));
        }
        let mut r = WaveRoom { id: "fixture-room".into(), status:Some("ENABLED".into()), wave:Some(WaveInfo { seeds:vec!["fixture:one".into(),"".into()], ..Default::default() }), ..Default::default() };
        assert!(r.playable_seeds().is_none());
        r.wave.as_mut().unwrap().seeds.pop();
        assert!(r.playable_seeds().is_some());
        for status in ["DRAFT","DISABLED","UNKNOWN",""] {
            r.status = Some(status.into()); assert!(r.playable_seeds().is_none());
        }
    }
}
