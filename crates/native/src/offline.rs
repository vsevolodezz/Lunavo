//! Read-only access to user-owned recordings that already exist. The preview's
//! import/delete/quota UI is gone; neither directory nor any existing file is changed.
use std::{collections::HashSet,path::Path};
use ym_api::TrackItem;

fn filename_ok(name:&str)->bool {
    ym_services::resolver::valid_local(name)&&!name.chars().any(char::is_control)
}
fn title_for(path:&Path)->String {
    let stem=path.file_stem().and_then(|s|s.to_str()).unwrap_or_default();
    stem.split_once('_').filter(|(hash,_)|hash.len()==64&&hash.bytes().all(|c|c.is_ascii_hexdigit())).map_or(stem,|(_,title)|title).to_owned()
}
fn list_at(base:&Path)->Vec<TrackItem> {
    let mut seen=HashSet::new();let mut rows=Vec::new();
    // Same precedence as the existing resolver, including its legacy Music directory.
    for subdir in ["LunavoOffline","Music"] {
        let root=base.join(subdir);
        if !std::fs::symlink_metadata(&root).ok().is_some_and(|m|m.file_type().is_dir()){continue;}
        let Ok(entries)=std::fs::read_dir(root)else{continue};
        for entry in entries.flatten(){
            let path=entry.path();let Some(name)=path.file_name().and_then(|n|n.to_str()).filter(|n|filename_ok(n))else{continue};
            if !entry.file_type().ok().is_some_and(|t|t.is_file())||!entry.metadata().ok().is_some_and(|m|m.len()>0){continue;}
            let key=if cfg!(windows){name.to_lowercase()}else{name.to_owned()};if !seen.insert(key){continue;}
            rows.push(TrackItem{track_id:format!("offline-{name}"),title:title_for(&path),artists:"Сохранённый файл".into(),available:true,..Default::default()});
        }
    }
    rows.sort_by_key(|t|(t.title.to_lowercase(),t.track_id.clone()));rows
}
pub fn list()->Vec<TrackItem>{list_at(&ym_platform::dirs::app_data_dir())}
#[test]
fn saved_files_remain_read_only_and_legacy_access_is_preserved(){
    let root=std::env::temp_dir().join(format!("lunavo-existing-files-{}",std::process::id()));
    std::fs::create_dir_all(root.join("Music")).unwrap();std::fs::create_dir_all(root.join("LunavoOffline")).unwrap();
    let a=root.join("Music/legacy.wav");let b=root.join("LunavoOffline/preview.flac");let partial=root.join("LunavoOffline/partial.part");let zero=root.join("Music/empty.wav");
    std::fs::write(&a,b"synthetic legacy").unwrap();std::fs::write(&b,b"synthetic saved").unwrap();std::fs::write(&partial,b"partial").unwrap();std::fs::write(&zero,b"").unwrap();
    let rows=list_at(&root);assert_eq!(rows.iter().map(|t|t.track_id.as_str()).collect::<Vec<_>>(),["offline-legacy.wav","offline-preview.flac"]);
    assert_eq!(std::fs::read(a).unwrap(),b"synthetic legacy");assert_eq!(std::fs::read(b).unwrap(),b"synthetic saved");assert!(partial.is_file()&&zero.is_file());
    assert!(list_at(&root.join("not-created")).is_empty());assert!(!root.join("not-created").exists());
    std::fs::remove_dir_all(root).unwrap();
}
