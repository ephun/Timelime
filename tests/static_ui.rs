#[test]
fn hidden_views_are_actually_removed_from_layout() {
    let css = include_str!("../static/app.css");
    assert!(
        css.contains("[hidden]{display:none!important}"),
        "author display rules override the HTML hidden attribute unless it is enforced"
    );
}

#[test]
fn modular_connection_settings_are_present() {
    let html = include_str!("../static/index.html");
    let js = include_str!("../static/app.js");
    for kind in [
        "immich",
        "dawarich",
        "msgvault",
        "cinetrack",
        "grafanamusicvis",
    ] {
        assert!(html.contains(&format!("data-connection=\"{kind}\"")));
    }
    assert!(html.contains("id=\"settings\""));
    assert!(html.contains("id=\"settings-button\""));
    assert!(js.contains("/api/settings/connections"));
}

#[test]
fn calendar_views_use_a_separate_vertical_schedule() {
    let html = include_str!("../static/index.html");
    let css = include_str!("../static/app.css");
    let js = include_str!("../static/app.js");
    assert!(html.contains("id=\"schedule\""));
    assert!(html.contains("id=\"schedule-grid\""));
    assert!(html.contains("id=\"calendar-prev\" class=\"icon schedule-nav schedule-prev\""));
    assert!(html.contains("id=\"calendar-next\" class=\"icon schedule-nav schedule-next\""));
    let header = html.split("</header>").next().unwrap();
    assert!(!header.contains("id=\"calendar-prev\""));
    assert!(!header.contains("id=\"calendar-next\""));
    assert!(css.contains(".schedule-nav"));
    assert!(css.contains("height:1440px"));
    assert!(js.contains("renderSchedule"));
    assert!(js.contains("schedule.hidden = !calendarMode"));
}

#[test]
fn calendar_views_and_large_bands_are_present() {
    let html = include_str!("../static/index.html");
    let css = include_str!("../static/app.css");
    let js = include_str!("../static/app.js");
    assert!(html.contains("id=\"view-day\""));
    assert!(html.contains("id=\"view-week\""));
    assert!(js.contains("timeline-state.mjs"));
    assert!(css.contains("--lane-height:96px"));
}

#[test]
fn immich_events_render_thumbnail_images() {
    let js = include_str!("../static/app.js");
    assert!(js.contains("/api/thumbnail/"));
    assert!(js.contains("class: 'thumb'"));
}
