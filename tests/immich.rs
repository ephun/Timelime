use timelime::{ImmichAsset, immich_asset_to_event};

#[test]
fn immich_asset_becomes_external_metadata_link() {
    let asset = ImmichAsset {
        id: "asset-1".into(),
        asset_type: "IMAGE".into(),
        original_file_name: "IMG_0001.JPG".into(),
        file_created_at: "2026-12-20T18:30:00.000Z".into(),
        people: vec!["Ethan Kendrick".into()],
    };
    let event = immich_asset_to_event(asset, "https://photos.ephun.net").unwrap();
    assert_eq!(event.external_id, "asset-1");
    assert_eq!(event.source, "immich");
    assert_eq!(event.kind, "photo");
    assert_eq!(event.title, "IMG_0001.JPG");
    assert_eq!(event.url, "https://photos.ephun.net/photos/asset-1");
    assert_eq!(event.entities, vec!["person:Ethan Kendrick"]);
}

#[test]
fn immich_video_uses_video_kind() {
    let asset = ImmichAsset {
        id: "video-1".into(),
        asset_type: "VIDEO".into(),
        original_file_name: "clip.mov".into(),
        file_created_at: "2026-12-20T18:30:00Z".into(),
        people: vec![],
    };
    assert_eq!(
        immich_asset_to_event(asset, "https://photos.ephun.net/")
            .unwrap()
            .kind,
        "video"
    );
}
