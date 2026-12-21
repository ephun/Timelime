use timelime::Store;

#[test]
fn first_user_setup_is_single_use_and_sessions_expire() {
    let store = Store::memory().unwrap();
    assert!(store.needs_setup().unwrap());
    store
        .create_owner("owner", "correct horse battery staple")
        .unwrap();
    assert!(!store.needs_setup().unwrap());
    assert!(
        store
            .create_owner("other", "another strong password")
            .is_err()
    );

    let session = store
        .login("owner", "correct horse battery staple")
        .unwrap();
    assert!(
        store
            .session_user(&session, i64::MAX / 4)
            .unwrap()
            .is_none()
    );
    assert_eq!(
        store.session_user(&session, 0).unwrap().as_deref(),
        Some("owner")
    );
}
