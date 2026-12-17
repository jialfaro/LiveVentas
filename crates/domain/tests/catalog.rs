use liveventas_domain::catalog::{CatalogError, PriceMinor, ProductName, Sku, VariantLabel};

#[test]
fn sku_is_trimmed_uppercase_ascii_and_stable() {
    let sku = Sku::new("  polo-azul_m.01  ").unwrap();
    assert_eq!(sku.as_str(), "POLO-AZUL_M.01");
    assert_eq!(Sku::new(sku.as_str()).unwrap(), sku);
    assert_eq!(Sku::new("Sku-1"), Sku::new("sKU-1"));
}

#[test]
fn sku_has_bounded_safe_alphabet() {
    assert!(Sku::new(&"s".repeat(64)).is_ok());
    for raw in [
        "",
        "   ",
        "a b",
        "a/b",
        "a\\b",
        "á",
        "a\nb",
        "a\0b",
        "a%b",
        &"s".repeat(65),
    ] {
        assert_eq!(Sku::new(raw), Err(CatalogError::InvalidSku));
    }
}

#[test]
fn price_is_integer_centimos_and_never_negative() {
    assert_eq!(PriceMinor::new(4990).unwrap().get(), 4990);
    assert_eq!(PriceMinor::new(0).unwrap().get(), 0);
    assert_eq!(PriceMinor::new(i64::MAX).unwrap().get(), i64::MAX);
    assert_eq!(PriceMinor::new(-1), Err(CatalogError::NegativePrice));
    assert_eq!(PriceMinor::new(i64::MIN), Err(CatalogError::NegativePrice));
}

#[test]
fn product_name_is_bounded_by_characters_and_has_no_controls() {
    assert_eq!(
        ProductName::new("  Polo algodón  ").unwrap().as_str(),
        "Polo algodón"
    );
    assert!(ProductName::new(&"ñ".repeat(120)).is_ok());
    for raw in ["", "   ", "a\nb", "a\tb", "a\0b", &"ñ".repeat(121)] {
        assert_eq!(ProductName::new(raw), Err(CatalogError::InvalidProductName));
    }
}

#[test]
fn size_and_color_labels_are_required_trimmed_and_bounded() {
    for raw in [" M ", " Azul océano ", &"ñ".repeat(40)] {
        assert_eq!(VariantLabel::new(raw).unwrap().as_str(), raw.trim());
    }
    for raw in ["", "   ", "a\nb", "a\0b", &"ñ".repeat(41)] {
        assert_eq!(
            VariantLabel::new(raw),
            Err(CatalogError::InvalidVariantLabel)
        );
    }
}
