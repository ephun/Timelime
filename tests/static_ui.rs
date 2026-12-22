#[test]
fn hidden_views_are_actually_removed_from_layout() {
    let css = include_str!("../static/app.css");
    assert!(
        css.contains("[hidden]{display:none!important}"),
        "author display rules override the HTML hidden attribute unless it is enforced"
    );
}

#[test]
fn immich_events_render_thumbnail_images() {
    let js = include_str!("../static/app.js");
    assert!(js.contains("/api/thumbnail/"));
    assert!(js.contains("class:'thumb'"));
}
