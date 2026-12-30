use super::*;

#[derive(Default)]
pub(super) struct Recent {
    owner: Option<i64>,
    pub(super) items: Vec<TrackItem>,
}

fn remember(items: &mut Vec<TrackItem>, track: &TrackItem) -> bool {
    if track.track_id.is_empty()
        || track.blocked()
        || items.first().is_some_and(|t| t.track_id == track.track_id)
    {
        return false;
    }
    items.retain(|t| t.track_id != track.track_id);
    items.insert(0, track.clone());
    items.truncate(100);
    true
}

impl Recent {
    pub(super) fn observe(&mut self, uid: Option<i64>, now: &PlayerSnapshot) {
        let Some(id) = uid else {
            *self = Self::default();
            return;
        };
        if self.owner != uid {
            self.owner = uid;
            self.items = std::fs::read(Self::file(id))
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok())
                .unwrap_or_default();
            self.items.retain(|t| !t.blocked());
            self.items.truncate(100);
        }
        let Some(track) = now.track.as_ref() else {
            return;
        };
        if !now.playing
            || now.buffering
            || now.position_ms < 250
            || !remember(&mut self.items, track)
        {
            return;
        }
        let path = Self::file(id);
        let temp = path.with_extension("tmp");
        if let Ok(bytes) = serde_json::to_vec(&self.items) {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if std::fs::write(&temp, bytes).is_ok() {
                let _ = std::fs::rename(temp, path);
            }
        }
    }
    fn file(id: i64) -> std::path::PathBuf {
        ym_platform::dirs::app_data_dir().join(format!("recent-{id}.json"))
    }
}
#[test]
fn recent_unique_newest_first() {
    let mut list = Vec::new();
    let item = |i: usize| TrackItem {
        track_id: i.to_string(),
        ..Default::default()
    };
    for i in 1..=110 {
        assert!(remember(&mut list, &item(i)));
    }
    assert!(!remember(&mut list, &item(110)));
    assert!(remember(&mut list, &item(50)));
    assert_eq!(list.len(), 100);
    assert_eq!(list[0].track_id, "50");
    assert_eq!(list[1].track_id, "110");
    assert_eq!(list.iter().filter(|t| t.track_id == "50").count(), 1);
}
