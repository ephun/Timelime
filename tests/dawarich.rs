use timelime::{DawarichVisit, dawarich_visit_to_event};

#[test]
fn dawarich_visit_becomes_a_place_timespan() {
    let visit = DawarichVisit {
        id: 42,
        name: "Home".into(),
        status: "confirmed".into(),
        started_at: "2026-12-20T18:30:00Z".into(),
        ended_at: "2026-12-20T20:00:00Z".into(),
        place_name: Some("Home".into()),
        city: Some("Denver".into()),
        country: Some("United States".into()),
    };
    let event = dawarich_visit_to_event(visit, "https://gps.ephun.net").unwrap();
    assert_eq!(event.external_id, "visit-42");
    assert_eq!(event.source, "dawarich");
    assert_eq!(event.kind, "place");
    assert_eq!(event.end_ms.unwrap() - event.start_ms, 90 * 60 * 1000);
    assert_eq!(
        event.url,
        "https://gps.ephun.net/?panel=timeline&date=2026-12-20&visit_id=42"
    );
    assert_eq!(
        event.entities,
        vec!["place:Home", "city:Denver", "country:United States"]
    );
}

#[test]
fn declined_visit_is_not_indexed() {
    let visit = DawarichVisit {
        id: 7,
        name: "Wrong place".into(),
        status: "declined".into(),
        started_at: "2026-12-20T18:30:00Z".into(),
        ended_at: "2026-12-20T19:00:00Z".into(),
        place_name: None,
        city: None,
        country: None,
    };
    assert!(dawarich_visit_to_event(visit, "https://gps.ephun.net").is_none());
}
