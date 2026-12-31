//! Documented text-only fallbacks. No credentials, writes, cache priming or HTML scraping.
use std::time::Duration;
use reqwest::{Client, Url};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use crate::{Line, LyricsQuery, LyricsResult, Word};
use crate::text::{invalid_payload, is_meta_line, is_placeholder};

// Maintainer confirmed Lunavo is a free personal noncommercial project.
// Service eligibility is not a license to the underlying lyrics. Recheck if the project changes.
// https://docs.betterlyrics.org/unison#who-can-use-unison
pub(crate) const UNISON_ELIGIBLE: bool = true;
const UNISON_CACHE_TTL: Duration = Duration::from_secs(24 * 3600);

pub(crate) fn usable_unison_cache(result: &LyricsResult, age: Option<Duration>, eligible: bool) -> bool {
    eligible && result.ok && matches!(result.kind.as_str(), "line" | "plain") && !result.lines.is_empty()
        && result.unison_credit.as_ref().is_some_and(UnisonCredit::valid)
        && age.is_some_and(|age| age < UNISON_CACHE_TTL)
}
const MAX_BYTES: usize = 128 * 1024;
const KUGOU: &str = "https://api.betterlyrics.org/kugou/getLyrics";
const UNISON: &str = "https://unison.betterlyrics.org/lyrics";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UnisonCredit {
    video_id: String,
    key_id: String,
    pub display_name: String,
}
impl UnisonCredit {
    pub(crate) fn valid(&self) -> bool {
        let id = |s: &str| !s.is_empty() && s.len() <= 128 && s.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'));
        let name = &self.display_name;
        id(&self.video_id) && id(&self.key_id) && !name.trim().is_empty() && name.len() <= 200 && !name.chars().any(char::is_control)
    }
    pub fn song_url(&self) -> String { format!("https://unison.betterlyrics.org/song/{}", self.video_id) }
    pub fn curator_url(&self) -> String { format!("https://unison.betterlyrics.org/curator/{}", self.key_id) }
}

fn query_url(q: &LyricsQuery, unison: bool) -> Option<Url> {
    let (song, artist, album) = (q.title.trim(), q.artist.trim(), q.album.trim());
    if album.len() > 1024 || [song, artist].iter().any(|s| s.is_empty() || s.len() > 1024) || !(1.0..=86_400.).contains(&q.duration) { return None; }
    let (base, keys) = if unison { (UNISON, ["song", "artist", "album", "duration"]) } else { (KUGOU, ["s", "a", "al", "d"]) };
    Url::parse_with_params(base, keys.into_iter().zip([song, artist, album, &q.duration.round().to_string()]).filter(|(_, s)| !s.is_empty())).ok()
}

// One call per candidate; never turn a timeout/rate limit into a cached six-hour miss.
async fn bounded_json(http: &Client, url: Url) -> Result<Option<Value>, String> {
    let mut res = http.get(url).header("Accept", "application/json").timeout(Duration::from_secs(3))
        .send().await.map_err(|_| "network error".to_owned())?;
    if res.status() == reqwest::StatusCode::NOT_FOUND { return Ok(None); }
    if !res.status().is_success() { return Err(format!("HTTP {}", res.status().as_u16())); }
    let mut data = Vec::new();
    while let Some(chunk) = res.chunk().await.map_err(|_| "invalid response")? {
        if data.len() + chunk.len() > MAX_BYTES { return Err("response too large".into()); }
        data.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&data).map(Some).map_err(|_| "invalid JSON".into())
}

fn same(a: &str, b: &str) -> bool { a.trim().to_lowercase() == b.trim().to_lowercase() }

fn interpolated_line_words(text: &str, start: f64, end: f64) -> Vec<Word> {
    let mut words = crate::lrc::interpolate_words(text, start, end);
    // The shared estimator rounds to milliseconds; keep that estimate within
    // the provider's original line boundaries, including fractional durations.
    for word in &mut words {
        word.s = word.s.clamp(start, end);
        word.e = word.e.clamp(word.s, end);
    }
    if let Some(first) = words.first_mut() { first.s = start; }
    if let Some(last) = words.last_mut() { last.e = end; }
    words
}

/// Older cached community LRC stored one Word for an entire line. Upgrade
/// only these line-only records; do not modify real word timing or plain text.
pub(crate) fn upgrade_line_cache(result: &mut LyricsResult) {
    if result.kind != "line" || !matches!(result.source.as_str(), "Kugou" | "Unison") { return; }
    for line in &mut result.lines {
        if let Line::Words { t, e, w, i } = line
            && !*i && w.len() == 1 && t.is_finite() && e.is_finite() && *e > *t
        {
            let words = interpolated_line_words(&w[0].x, *t, *e);
            if !words.is_empty() { *w = words; *i = true; }
        }
    }
}

fn timed(source: &str, text: &str, q: &LyricsQuery) -> Option<LyricsResult> {
    if text.len() > MAX_BYTES || text.lines().count() > 2000 || text.trim_start().starts_with('<') { return None; }
    for row in text.lines() {
        if row.len() > 2048 || row.bytes().filter(|b| *b == b'[').count() > 8 { return None; }
        if let Some((key, value)) = row.trim().strip_prefix('[').and_then(|v| v.strip_suffix(']')).and_then(|tag| tag.split_once(':')) {
            let expected = match key.to_ascii_lowercase().as_str() {
                "ti" => Some(&q.title), "ar" => Some(&q.artist), "al" => Some(&q.album),
                // Do not silently display nonzero-offset lyrics against the wrong clock.
                "offset" if value.trim().parse::<i64>() != Ok(0) => return None,
                _ => None,
            };
            if expected.is_some_and(|s| !s.is_empty() && !same(value, s)) { return None; }
        }
    }
    let pairs = crate::lrc::lines_from_lrc(text);
    if pairs.is_empty() || pairs.iter().any(|(t, s)| !t.is_finite() || *t > q.duration || s.contains(['<','>']))
        || invalid_payload(pairs.iter().map(|(_, s)| s.as_str()))
        || is_placeholder(pairs.iter().map(|(_, s)| s.as_str())) { return None; }
    let mut lines = Vec::new();
    for (i, (t, text)) in pairs.iter().enumerate() {
        if text.is_empty() || is_meta_line(text) { continue; }
        let end = pairs.get(i + 1).map_or(q.duration, |(t, _)| *t);
        if end > *t {
            let words = interpolated_line_words(text, *t, end);
            if !words.is_empty() {
                lines.push(Line::Words { t: *t, e: end, w: words, i: true });
            }
        }
    }
    (!lines.is_empty()).then(|| LyricsResult::found(source, "line", lines))
}

fn parse(value: Value, q: &LyricsQuery, unison: bool) -> Option<LyricsResult> {
    if !unison {
        if value.get("error").is_some() || value["provider"].as_str()? != "kugou" { return None; }
        return timed("Kugou", value["lyrics"].as_str()?, q);
    }
    if value["success"] != true { return None; }
    let data = &value["data"];
    if !same(data["song"].as_str()?, &q.title) || !same(data["artist"].as_str()?, &q.artist)
        || (!q.album.trim().is_empty() && !same(data["album"].as_str()?, &q.album)) { return None; }
    if let Some(d) = data.get("duration") && (d.as_f64()? - q.duration).abs() > 2. { return None; }
    let credit = UnisonCredit { video_id: data["videoId"].as_str()?.into(), key_id: data["submitter"]["keyId"].as_str()?.into(),
        display_name: data["submitter"]["displayName"].as_str()?.trim().into() };
    if !credit.valid() { return None; }
    let raw = data["lyrics"].as_str()?;
    let mut result = match data["format"].as_str()? {
        "lrc" => timed("Unison", raw, q)?,
        "plain" => crate::plain_lines("Unison", raw)?,
        _ => return None, // No TTML/QRC parser; never render markup as text.
    };
    result.unison_credit = Some(credit);
    Some(result)
}

pub(crate) async fn lookup(http: &Client, q: &LyricsQuery, unison: bool) -> Result<Option<LyricsResult>, String> {
    lookup_at(http, q, unison, UNISON_ELIGIBLE, query_url(q, unison)).await
}

async fn lookup_at(http: &Client, q: &LyricsQuery, unison: bool, eligible: bool, url: Option<Url>) -> Result<Option<LyricsResult>, String> {
    if unison && !eligible { return Ok(None); }
    let Some(url) = url else { return Ok(None); };
    Ok(bounded_json(http, url).await?.and_then(|value| parse(value, q, unison)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn query() -> LyricsQuery { LyricsQuery { title: "Sample #2 (Test)".into(), artist: "A & Б".into(), album: "Fixture".into(), duration: 12.4, ..Default::default() } }
    #[test]
    fn encoded_metadata_and_line_timing() {
        let q = query();
        let url = query_url(&q, false).unwrap();
        let want = [("s", &*q.title), ("a", &q.artist), ("al", &q.album), ("d", "12")];
        assert_eq!(url.query_pairs().map(|(k,v)| (k.into_owned(),v.into_owned())).collect::<Vec<_>>(), want.map(|(k,v)| (k.to_owned(), v.to_owned())));
        let hit = parse(json!({"provider":"kugou","lyrics":"[ti:Sample #2 (Test)]\n[00:02.30]one two\n[00:07.00]three"}), &q, false).unwrap();
        assert_eq!((hit.lines[0].start(), hit.lines[0].end(), hit.lines[1].end()), (2.3, 7., 12.4));
        assert!(matches!(&hit.lines[0], Line::Words { w, i: true, .. } if w.len() == 2 && w[0].s == 2.3 && w[1].e == 7.));
        let short_q = LyricsQuery { duration: 12.3456, ..q.clone() };
        let tail = timed("Kugou", "[00:04.25]One two three", &short_q).unwrap();
        assert!(matches!(&tail.lines[0], Line::Words { w, i: true, .. } if w.len() == 3 && w[0].s == 4.25 && w[2].e == short_q.duration && w.iter().all(|word| word.s >= 4.25 && word.s <= word.e && word.e <= short_q.duration)));
        for wrong in ["no timing", "[ar:Other]\n[00:01.00]x", "[AR:Other]\n[00:01.00]x", "[00:40.00]x", "[18446744073709551615:00]x", "[00:02.00]<html>x", "[00:01.00]Удалить текст", "[offset:400]\n[00:01.00]x"] {
            assert!(parse(json!({"provider":"kugou","lyrics":wrong}), &q, false).is_none());
        }
        assert!(parse(json!({"provider":"qq","lyrics":"[00:01.00]x"}), &q, false).is_none());
        assert!(parse(json!({"provider":"kugou","error":"pending","lyrics":"[00:01]a"}), &q, false).is_none());
        assert!(timed("Kugou", "[00:70]bad", &LyricsQuery { duration:100., ..q.clone() }).is_none());
        assert!(query_url(&LyricsQuery { album:String::new(), ..q.clone() }, false).is_some());
        assert!(query_url(&LyricsQuery { duration:f64::NAN, ..q }, false).is_none());
    }
    #[tokio::test]
    async fn http_contract_with_local_fixture_only() {
        use std::{io::{Read, Write}, net::TcpListener};
        let http = Client::builder().no_proxy().build().unwrap();
        for (status, body) in [(200, r#"{"provider":"kugou","lyrics":"[00:02.30]fixture"}"#.to_owned()),
                                (404, String::new()), (401, String::new()), (429, String::new()), (503, String::new()),
                                (200, "<html>".into()), (200, "x".repeat(MAX_BYTES+1))] {
            let mut url = query_url(&query(), false).unwrap();
            let server = TcpListener::bind("127.0.0.1:0").unwrap();
            let addr = server.local_addr().unwrap();
            url.set_scheme("http").unwrap(); url.set_host(Some("127.0.0.1")).unwrap(); url.set_port(Some(addr.port())).unwrap();
            let valid = body.starts_with('{');
            let responder = std::thread::spawn(move || {
                let (mut client, _) = server.accept().unwrap();
                let mut buf = [0; 4096]; let n = client.read(&mut buf).unwrap();
                let req = std::str::from_utf8(&buf[..n]).unwrap();
                assert!(req.starts_with("GET /kugou/getLyrics?s="));
                assert!(!req.to_ascii_lowercase().contains("authorization:"));
                let _ = write!(client, "HTTP/1.1 {status} Fixture\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            });
            let got = bounded_json(&http, url).await;
            responder.join().unwrap();
            if valid { assert!(parse(got.unwrap().unwrap(), &query(), false).is_some()); }
            else if status == 404 { assert!(got.unwrap().is_none()); }
            else { assert!(got.is_err()); }
        }
    }
    #[tokio::test]
    async fn cached_community_line_word_estimate_preserves_credit_and_bounds() {
        let q = query();
        let v = json!({"success":true,"data":{"song":q.title,"artist":q.artist,"album":q.album,"format":"lrc","lyrics":"[00:04.25]One two three","videoId":"fixture_123",
            "submitter":{"displayName":"Test curator","keyId":"key_test"}}});
        let hit = parse(v, &q, true).unwrap();
        assert!(matches!(&hit.lines[0], Line::Words { w, i: true, .. } if w.len() == 3));
        let mut old = hit.clone();
        old.lines = vec![Line::Words { t:4.25, e:q.duration, w:vec![Word { x:"One two three".into(), s:4.25, e:q.duration, p:None }], i:false }];
        let dir = std::env::temp_dir().join(format!("lunavo-unison-old-line-test-{}", std::process::id()));
        let fetcher = crate::LyricsFetcher::new(dir.clone());
        fetcher.write_cache("old-line", &old).await.unwrap();
        let migrated = fetcher.read_cache("old-line").await.unwrap();
        assert_eq!(migrated, hit);
        let mut plain = crate::plain_lines("Unison", "One two three").unwrap();
        plain.unison_credit = hit.unison_credit.clone();
        fetcher.write_cache("plain", &plain).await.unwrap();
        assert_eq!(fetcher.read_cache("plain").await, Some(plain));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn unison_credit_is_mandatory_and_cache_is_bounded() {
        let q = query();
        let mut v = json!({"success":true,"data":{"song":q.title,"artist":q.artist,"album":q.album,"format":"plain","lyrics":"fixture","videoId":"fixture_123",
            "submitter":{"displayName":"Test curator","keyId":"key_test"}}});
        let hit = parse(v.clone(), &q, true).unwrap();
        let cached: LyricsResult = serde_json::from_str(&hit.to_python_json()).unwrap();
        let c = cached.unison_credit.as_ref().unwrap();
        assert_eq!(c.song_url(), "https://unison.betterlyrics.org/song/fixture_123");
        assert_eq!(c.curator_url(), "https://unison.betterlyrics.org/curator/key_test");
        let dir = std::env::temp_dir().join(format!("lunavo-unison-test-{}", std::process::id()));
        let fetcher = crate::LyricsFetcher::new(dir.clone());
        fetcher.write_cache("test", &hit).await.unwrap();
        assert_eq!(fetcher.read_cache("test").await, Some(hit.clone()));
        assert!(usable_unison_cache(&cached, Some(Duration::ZERO), true));
        assert!(!usable_unison_cache(&cached, Some(Duration::ZERO), false));
        assert!(!usable_unison_cache(&cached, None, true));
        assert!(!usable_unison_cache(&cached, Some(UNISON_CACHE_TTL), true));
        let mut bad = cached.clone();
        bad.unison_credit = None;
        fetcher.write_cache("bad", &bad).await.unwrap();
        assert!(fetcher.read_cache("bad").await.is_none());
        let path = fetcher.cache_path("test");
        std::fs::File::options().write(true).open(path).unwrap().set_modified(std::time::SystemTime::now() - UNISON_CACHE_TTL).unwrap();
        assert!(fetcher.read_cache("test").await.is_none());
        std::fs::remove_dir_all(dir).unwrap();
        assert!(lookup_at(&fetcher.http, &q, true, false, Some(Url::parse("http://127.0.0.1:0/lyrics").unwrap())).await.unwrap().is_none());
        use std::{io::{Read, Write}, net::TcpListener};
        for (status, body) in [(200, v.to_string()), (404, String::new())] {
            let server = TcpListener::bind("127.0.0.1:0").unwrap();
            let addr = server.local_addr().unwrap();
            let mut url = query_url(&q, true).unwrap();
            url.set_scheme("http").unwrap(); url.set_host(Some("127.0.0.1")).unwrap(); url.set_port(Some(addr.port())).unwrap();
            let responder = std::thread::spawn(move || {
                let (mut client, _) = server.accept().unwrap();
                let mut buf = [0; 4096]; let n = client.read(&mut buf).unwrap();
                assert!(std::str::from_utf8(&buf[..n]).unwrap().starts_with("GET /lyrics?song="));
                let _ = write!(client, "HTTP/1.1 {status} Fixture\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            });
            let got = lookup_at(&fetcher.http, &q, true, true, Some(url)).await.unwrap();
            responder.join().unwrap();
            assert_eq!(got, (status == 200).then(|| hit.clone()));
        }
        v["data"]["submitter"]["keyId"] = json!("../other");
        assert!(parse(v.clone(), &q, true).is_none());
        v["data"]["submitter"] = Value::Null;
        assert!(parse(v, &q, true).is_none());
    }
}
