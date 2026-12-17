use liveventas_domain::inventory::{AdjustmentReason, InventoryBalance, InventoryError};

#[test]
fn rejects_invalid_persisted_balances() {
    for (on_hand, reserved) in [(-1, 0), (0, -1), (2, 3), (i64::MIN, 0)] {
        assert_eq!(
            InventoryBalance::new(on_hand, reserved),
            Err(InventoryError::InvalidBalance)
        );
    }
}

#[test]
fn available_excludes_existing_reservations() {
    for (on_hand, reserved, available) in [(0, 0, 0), (5, 3, 2), (5, 5, 0)] {
        let balance = InventoryBalance::new(on_hand, reserved).unwrap();
        assert_eq!(balance.on_hand(), on_hand);
        assert_eq!(balance.reserved(), reserved);
        assert_eq!(balance.available(), available);
    }
}

#[test]
fn additions_preserve_reserved_and_original_balance() {
    let original = InventoryBalance::new(5, 3).unwrap();
    let adjusted = original.adjust_on_hand(4).unwrap();
    assert_eq!(adjusted, InventoryBalance::new(9, 3).unwrap());
    assert_eq!(adjusted.available(), 6);
    assert_eq!(original, InventoryBalance::new(5, 3).unwrap());
}

#[test]
fn removal_to_reserved_floor_is_allowed_but_below_it_is_rejected() {
    let original = InventoryBalance::new(5, 3).unwrap();
    assert_eq!(original.adjust_on_hand(-2), InventoryBalance::new(3, 3));
    assert_eq!(
        original.adjust_on_hand(-3),
        Err(InventoryError::InsufficientStock)
    );
    assert_eq!(original.available(), 2);
}

#[test]
fn empty_and_fully_reserved_stock_cannot_be_removed() {
    for balance in [
        InventoryBalance::new(0, 0).unwrap(),
        InventoryBalance::new(5, 5).unwrap(),
    ] {
        assert_eq!(
            balance.adjust_on_hand(-1),
            Err(InventoryError::InsufficientStock)
        );
    }
}

#[test]
fn zero_adjustment_cannot_create_a_meaningless_movement() {
    assert_eq!(
        InventoryBalance::new(5, 0).unwrap().adjust_on_hand(0),
        Err(InventoryError::ZeroAdjustment)
    );
}

#[test]
fn extreme_quantities_fail_safely_without_wrapping() {
    let full = InventoryBalance::new(i64::MAX, 2).unwrap();
    assert_eq!(full.adjust_on_hand(1), Err(InventoryError::Overflow));
    assert_eq!(full.on_hand(), i64::MAX);
    assert_eq!(full.available(), i64::MAX - 2);
    let empty = InventoryBalance::new(0, 0).unwrap();
    assert_eq!(
        empty.adjust_on_hand(i64::MIN),
        Err(InventoryError::InsufficientStock)
    );
    assert_eq!(
        empty.adjust_on_hand(i64::MAX),
        InventoryBalance::new(i64::MAX, 0)
    );
    assert_eq!(
        InventoryBalance::new(i64::MAX, 0)
            .unwrap()
            .adjust_on_hand(-i64::MAX),
        Ok(empty)
    );
}

#[test]
fn adjustments_preserve_invariants_across_small_state_space() {
    for on_hand in 0..=20 {
        for reserved in 0..=on_hand {
            let original = InventoryBalance::new(on_hand, reserved).unwrap();
            for delta in -25..=25 {
                let result = original.adjust_on_hand(delta);
                if delta == 0 {
                    assert_eq!(result, Err(InventoryError::ZeroAdjustment));
                } else if on_hand + delta < reserved {
                    assert_eq!(result, Err(InventoryError::InsufficientStock));
                } else {
                    let adjusted = result.unwrap();
                    assert_eq!(adjusted.on_hand(), on_hand + delta);
                    assert_eq!(adjusted.reserved(), reserved);
                    assert_eq!(adjusted.available(), on_hand + delta - reserved);
                    assert!(adjusted.available() >= 0);
                }
                assert_eq!(original.on_hand(), on_hand);
            }
        }
    }
}

#[test]
fn adjustment_requires_bounded_nonempty_reason_without_controls() {
    assert_eq!(
        AdjustmentReason::new("  Conteo físico  ").unwrap().as_str(),
        "Conteo físico"
    );
    assert!(AdjustmentReason::new(&"ñ".repeat(200)).is_ok());
    for reason in ["", "   ", "conteo\nmanual", "a\0b", &"ñ".repeat(201)] {
        assert_eq!(
            AdjustmentReason::new(reason),
            Err(InventoryError::InvalidReason)
        );
    }
}
