use liveventas_domain::{
    catalog::PriceMinor,
    inventory::InventoryBalance,
    sales::{Cart, LineItem, LiveChannel, LiveLabel, SaleError, SaleQuantity},
    Uuid,
};

fn line(id: u128, quantity: i64) -> LineItem {
    LineItem::new(Uuid::from_u128(id), SaleQuantity::new(quantity).unwrap()).unwrap()
}

#[test]
fn orders_by_uuid_and_rejects_repeated_variants() {
    let cart = Cart::new(vec![line(2, 4), line(1, 2)]).unwrap();
    assert_eq!(cart.items(), &[line(1, 2), line(2, 4)]);
    assert_eq!(
        Cart::new(vec![line(1, 1), line(1, 5)]),
        Err(SaleError::DuplicateVariant)
    );
    assert_eq!(Cart::new(vec![]), Err(SaleError::InvalidLineCount));
    assert!(Cart::new((1..=20).map(|id| line(id, 1)).collect()).is_ok());
    assert_eq!(
        Cart::new((1..=21).map(|id| line(id, 1)).collect()),
        Err(SaleError::InvalidLineCount)
    );
}

#[test]
fn refuses_invalid_quantities_and_nil_variant() {
    assert!(SaleQuantity::new(0).is_err());
    assert!(SaleQuantity::new(i64::MIN).is_err());
    assert!(LineItem::new(Uuid::nil(), SaleQuantity::new(1).unwrap()).is_err());
}

#[test]
fn sale_cannot_spend_reserved_quantities() {
    let available = InventoryBalance::new(5, 3).unwrap();
    let after = line(1, 2).deduct(available).unwrap();
    assert_eq!(after, InventoryBalance::new(3, 3).unwrap());
    assert_eq!(
        line(1, 3).deduct(available),
        Err(SaleError::InsufficientStock)
    );
    assert_eq!(available.available(), 2);
}

#[test]
fn only_uses_current_server_prices_and_checks_total_overflow() {
    let cart = Cart::new(vec![line(1, 2), line(2, 1)]).unwrap();
    let price = |id| PriceMinor::new(if id == Uuid::from_u128(1) { 4990 } else { 3200 }).ok();
    assert_eq!(cart.total_minor(price), Ok(13180));
    assert_eq!(
        cart.total_minor(|_| PriceMinor::new(i64::MAX).ok()),
        Err(SaleError::AmountOverflow)
    );
    let sum_overflow = Cart::new(vec![line(1, 1), line(2, 1)]).unwrap();
    assert_eq!(
        sum_overflow.total_minor(|_| PriceMinor::new(i64::MAX).ok()),
        Err(SaleError::AmountOverflow)
    );
    assert_eq!(
        cart.total_minor(|_| None),
        Err(SaleError::VariantUnavailable)
    );
    assert_eq!(cart.total_minor(|_| PriceMinor::new(0).ok()), Ok(0));
}

#[test]
fn a_live_requires_a_social_channel_and_a_bounded_label() {
    assert_eq!(LiveChannel::new("TIKTOK").unwrap().as_str(), "TIKTOK");
    assert!(LiveChannel::new("MANUAL").is_err());
    assert_eq!(
        LiveLabel::new("  Venta sábado  ").unwrap().as_str(),
        "Venta sábado"
    );
    assert!(LiveLabel::new("dos\nlíneas").is_err());
    assert!(LiveLabel::new(&"ñ".repeat(121)).is_err());
    assert!(LiveLabel::new(&"ñ".repeat(120)).is_ok());
}
