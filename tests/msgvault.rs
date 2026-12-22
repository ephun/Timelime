use timelime::{MsgVaultMessage, msgvault_message_to_event};

#[test]
fn msgvault_message_becomes_condensed_timeline_metadata() {
    let message = MsgVaultMessage {
        id: 91,
        source_id: 4,
        conversation_id: 12,
        message_type: Some("instagram".into()),
        sent_at: Some("2021-08-07T10:30:00Z".into()),
        received_at: None,
        internal_date: None,
        subject: Some("".into()),
        snippet: Some("A short preview".into()),
        deleted_at: None,
    };
    let event = msgvault_message_to_event(message, "http://msgvault:8080").unwrap();
    assert_eq!(event.external_id, "message-91");
    assert_eq!(event.source, "msgvault");
    assert_eq!(event.kind, "message");
    assert_eq!(event.title, "A short preview");
    assert_eq!(event.url, "http://msgvault:8080/messages/91");
    assert_eq!(event.entities, vec!["conversation:12", "msgvault-source:4"]);
}

#[test]
fn undated_or_locally_deleted_messages_are_not_indexed() {
    let base = MsgVaultMessage {
        id: 1,
        source_id: 1,
        conversation_id: 1,
        message_type: Some("message".into()),
        sent_at: None,
        received_at: None,
        internal_date: None,
        subject: None,
        snippet: None,
        deleted_at: None,
    };
    assert!(msgvault_message_to_event(base.clone(), "http://msgvault").is_none());
    let mut deleted = base;
    deleted.sent_at = Some("2021-01-01T00:00:00Z".into());
    deleted.deleted_at = Some("2026-01-01T00:00:00Z".into());
    assert!(msgvault_message_to_event(deleted, "http://msgvault").is_none());
}
