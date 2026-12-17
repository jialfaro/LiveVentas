use liveventas_domain::customers::{Channel, CustomerInput};

#[test]
fn alias_is_trimmed_and_lowercased_without_dropping_accents_or_at_sign() {
    let customer = CustomerInput::new("TIKTOK", "  @ÁLVARO  ", Some(" Ana "), None).unwrap();
    assert_eq!(customer.handle(), "@álvaro");
    assert_eq!(customer.name(), Some("Ana"));
    assert_eq!(customer.contact(), None);
    assert_eq!(customer.channel(), Channel::TikTok);
}

#[test]
fn customer_validation_checks_the_normalized_length_and_optional_fields() {
    for alias in ["", "   ", "dos\nlíneas", &"á".repeat(81), &"İ".repeat(41)] {
        assert!(CustomerInput::new("MANUAL", alias, None, None).is_err());
    }
    assert!(CustomerInput::new(
        "WHATSAPP",
        &"á".repeat(80),
        Some(&"á".repeat(120)),
        Some(&"á".repeat(80))
    )
    .is_ok());
    assert!(CustomerInput::new("INSTAGRAM", "prueba", Some(" "), None).is_err());
    assert!(CustomerInput::new("INSTAGRAM", "prueba", None, Some("a\0b")).is_err());
    assert!(CustomerInput::new("OTRO", "prueba", None, None).is_err());
}
