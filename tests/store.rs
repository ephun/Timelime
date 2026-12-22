use timelime::{EventInput, Store, TimelineItem};

fn event(i: i64) -> EventInput {
    EventInput {
        external_id: format!("photo-{i}"),
        source: "immich".into(),
        kind: "photo".into(),
        title: format!("Photo {i}"),
        start_ms: i * 1_000,
        end_ms: None,
        url: format!("https://immich.local/photos/{i}"),
        color: Some("#8b5cf6".into()),
        entities: vec!["person:ethan".into()],
    }
}

#[test]
fn connection_settings_round_trip_without_exposing_secret_contents() {
    let store = Store::memory().unwrap();
    let input = timelime::ConnectionConfig {
        kind: "cinetrack".into(),
        enabled: true,
        api_url: "http://cinetrack:8000".into(),
        public_url: "http://example:8001".into(),
        secret_path: Some("/data/connections/cinetrack.key".into()),
    };
    store.upsert_connection(input.clone()).unwrap();
    assert_eq!(store.connection("cinetrack").unwrap(), Some(input));
}

#[test]
fn upsert_keeps_one_cached_event_and_consolidates_entities() {
    let store = Store::memory().unwrap();
    let first = store.upsert_event(event(7)).unwrap();
    let mut changed = event(7);
    changed.title = "Edited title".into();
    let second = store.upsert_event(changed).unwrap();
    assert_eq!(first, second);

    let page = store.timeline(0, 10_000, 1_000).unwrap();
    assert_eq!(page.total, 1);
    match &page.items[0] {
        TimelineItem::Event(item) => {
            assert_eq!(item.title, "Edited title");
            assert_eq!(item.entities, vec!["person:ethan"]);
        }
        _ => panic!("expected event"),
    }
}

#[test]
fn batch_upsert_commits_a_page_of_events() {
    let store = Store::memory().unwrap();
    let inserted = store
        .upsert_events(vec![event(1), event(2), event(3)])
        .unwrap();
    assert_eq!(inserted, 3);
    assert_eq!(store.timeline(0, 4_000, 100).unwrap().total, 3);
}

#[test]
fn timeline_switches_to_lod_buckets_when_density_is_high() {
    let store = Store::memory().unwrap();
    for i in 0..2_500 {
        store.upsert_event(event(i)).unwrap();
    }
    let page = store.timeline(0, 2_500_000, 120).unwrap();
    assert_eq!(page.total, 2_500);
    assert!(page.items.len() <= 240);
    assert!(
        page.items
            .iter()
            .all(|item| matches!(item, TimelineItem::Bucket(_)))
    );
}

#[test]
fn api_keys_are_returned_once_and_stored_as_hashes() {
    let store = Store::memory().unwrap();
    let issued = store.issue_api_key("Immich bridge").unwrap();
    assert!(issued.secret.starts_with("tlm_"));
    assert!(store.authenticate_api_key(&issued.secret).unwrap());
    assert!(!store.authenticate_api_key("tlm_wrong").unwrap());
    assert!(!store.database_contains(&issued.secret).unwrap());
}

#[test]
fn external_urls_must_be_http_or_https() {
    let store = Store::memory().unwrap();
    let mut unsafe_event = event(1);
    unsafe_event.url = "javascript:alert(1)".into();
    assert!(store.upsert_event(unsafe_event).is_err());
}

#[test]
#[ignore = "million-point capacity verification"]
fn million_points_collapse_to_a_bounded_lod_response() {
    let store = Store::memory().unwrap();
    for i in 0..1_000_000 {
        store.upsert_event(event(i)).unwrap();
    }
    let started = std::time::Instant::now();
    let page = store.timeline(0, 1_000_000_000, 1_920).unwrap();
    assert_eq!(page.total, 1_000_000);
    assert!(page.lod);
    assert!(page.items.len() <= 3_840);
    assert!(started.elapsed() < std::time::Duration::from_secs(2));
}
