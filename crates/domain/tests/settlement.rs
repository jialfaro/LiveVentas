use liveventas_domain::settlement::{
    Fulfillment as F, ManualPayment, PaymentMethod, Settlement, SettlementError as E,
};

#[test]
fn manual_payments_are_positive_and_bounded_by_current_balance() {
    let payment =
        ManualPayment::new(PaymentMethod::Yape, 1250, Some("  Operación local  ")).unwrap();
    let order = Settlement::new(3500, 2250).unwrap();
    assert_eq!(payment.reference(), Some("Operación local"));
    assert_eq!(order.apply(&payment).unwrap().paid(), 3500);
    assert_eq!(order.apply(&payment).unwrap().balance(), 0);
    assert_eq!(order.balance(), 1250);
    let excess = ManualPayment::new(PaymentMethod::Cash, 1251, None).unwrap();
    assert_eq!(order.apply(&excess), Err(E::ExceedsBalance));
    assert!(ManualPayment::new(PaymentMethod::Cash, 0, None).is_err());
    assert!(ManualPayment::new(PaymentMethod::Cash, -1, None).is_err());
    assert!(ManualPayment::new(PaymentMethod::Cash, 1, Some("línea\nnueva")).is_err());
    assert!(ManualPayment::new(PaymentMethod::Cash, 1, Some(&"X".repeat(121))).is_err());
    assert!(PaymentMethod::parse("TARJETA").is_err());
    assert!(Settlement::new(10, 11).is_err());
    assert!(Settlement::new(10, -1).is_err());
    let full = ManualPayment::new(PaymentMethod::Transfer, i64::MAX, None).unwrap();
    assert_eq!(
        Settlement::new(i64::MAX, 0)
            .unwrap()
            .apply(&full)
            .unwrap()
            .balance(),
        0
    );
}

#[test]
fn fulfillment_only_moves_forward_and_requires_zero_balance() {
    let unpaid = Settlement::new(100, 30).unwrap();
    let paid = Settlement::new(100, 100).unwrap();
    for (from, to) in [
        (F::Pending, F::Preparing),
        (F::Preparing, F::Shipped),
        (F::Preparing, F::Delivered),
        (F::Shipped, F::Delivered),
    ] {
        assert_eq!(from.advance(to, unpaid), Err(E::Unpaid));
        assert_eq!(from.advance(to, paid), Ok(()));
    }
    for (from, to) in [
        (F::Pending, F::Delivered),
        (F::Pending, F::Pending),
        (F::Shipped, F::Preparing),
        (F::Delivered, F::Shipped),
    ] {
        assert_eq!(from.advance(to, paid), Err(E::InvalidTransition));
    }
    assert_eq!(
        F::Pending.advance(F::Preparing, Settlement::new(0, 0).unwrap()),
        Ok(())
    );
}
