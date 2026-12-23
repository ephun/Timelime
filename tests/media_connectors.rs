use timelime::{
    CinetrackHistory, GmvPlay, cinetrack_history_to_event, cinetrack_initial_offset,
    cinetrack_page_should_continue, gmv_page_should_continue, gmv_play_to_event,
};

#[test]
fn cinetrack_history_becomes_watch_event() {
    let item = CinetrackHistory {
        entry_key: "6188".into(),
        instance_id: "6188".into(),
        media_type: "movie".into(),
        title: "Example Movie".into(),
        display_title: "Example Movie".into(),
        played_at: "2026-11-25T23:06:56-07:00".into(),
        relative_url: "/details/tmdb/movie/1300968/example".into(),
        source: Some("tmdb".into()),
        media_id: Some("1300968".into()),
    };
    let event = cinetrack_history_to_event(item, "http://cinetrack:8000").unwrap();
    assert_eq!(event.source, "cinetrack");
    assert_eq!(event.external_id, "history-movie-6188");
    assert_eq!(event.kind, "movie");
    assert_eq!(
        event.url,
        "http://cinetrack:8000/details/tmdb/movie/1300968/example"
    );
}

#[test]
fn cinetrack_incremental_sync_stops_at_cached_recent_entry() {
    assert_eq!(cinetrack_initial_offset(false, 1_000), 1_000);
    assert_eq!(cinetrack_initial_offset(true, 1_000), 0);
    assert!(cinetrack_page_should_continue(false, true, 200, 4_927));
    assert!(!cinetrack_page_should_continue(true, true, 200, 4_927));
    assert!(!cinetrack_page_should_continue(false, false, 4_927, 4_927));
}

#[test]
fn gmv_backfill_crosses_cached_pages_but_incremental_sync_stops_at_cache() {
    assert!(gmv_page_should_continue(false, true, true));
    assert!(!gmv_page_should_continue(true, true, true));
    assert!(!gmv_page_should_continue(false, false, false));
}

#[test]
fn gmv_play_becomes_listen_event() {
    let play = GmvPlay {
        id: "play-1".into(),
        time: 1_700_000_000,
        artist: "Artist".into(),
        title: "Track".into(),
        album: "Album".into(),
        artist_key: Some("artist:Artist".into()),
        album_key: Some("album:Album".into()),
    };
    let event = gmv_play_to_event(play, "http://grafana:3000").unwrap();
    assert_eq!(event.source, "grafanamusicvis");
    assert_eq!(event.kind, "listen");
    assert_eq!(event.start_ms, 1_700_000_000_000);
    assert_eq!(event.title, "Artist — Track");
    assert_eq!(event.url, "http://grafana:3000/a/ephun-music-app");
}
