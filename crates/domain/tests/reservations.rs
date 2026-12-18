use liveventas_domain::{
    inventory::{InventoryBalance, InventoryError},
    reservations::{
        PaymentIntent, Reservation, ReservationError, ReservationRole, ReservationStatus,
        ReservationTtl, StockEffect,
    },
    sales::{LineItem, SaleError, SaleQuantity},
    settlement::{ManualPayment, PaymentMethod, Settlement, SettlementError},
    Uuid,
};

use PaymentIntent::{Regular, ResolveReview};
use ReservationRole::{Owner, Seller};
use ReservationStatus::{Cancelled, Confirmed, Expired, Held, ReviewRequired};
use StockEffect::{Consume, Keep, Release};

fn reservation(status: ReservationStatus, total: i64, paid: i64) -> Reservation {
    Reservation::new(status, Settlement::new(total, paid).unwrap()).unwrap()
}

fn entry(cents: i64) -> ManualPayment {
    ManualPayment::new(PaymentMethod::Yape, cents, None).unwrap()
}

#[test]
fn hold_protects_inventory_and_confirm_consumes_the_same_reserved_units() {
    let original = InventoryBalance::new(5, 0).unwrap();
    let inventory = original.reserve(2).unwrap();
    assert_eq!(
        (
            inventory.on_hand(),
            inventory.reserved(),
            inventory.available()
        ),
        (5, 2, 3)
    );
    let sale = LineItem::new(Uuid::from_u128(1), SaleQuantity::new(4).unwrap()).unwrap();
    assert_eq!(sale.deduct(inventory), Err(SaleError::InsufficientStock));
    assert_eq!(original, InventoryBalance::new(5, 0).unwrap());

    let reserve = reservation(Held, 8000, 0);
    let partial = reserve
        .reconcile(false)
        .record(&entry(2000), Seller, Regular)
        .unwrap();
    assert_eq!(partial.status(), Held);
    assert_eq!(partial.settlement().balance(), 6000);
    assert_eq!(
        partial.reconcile(false).confirm(Seller),
        Err(ReservationError::Unpaid)
    );
    assert_eq!(
        partial
            .reconcile(false)
            .record(&entry(6001), Seller, Regular),
        Err(ReservationError::Settlement(
            SettlementError::ExceedsBalance
        ))
    );

    let paid = partial
        .reconcile(false)
        .record(&entry(6000), Seller, Regular)
        .unwrap();
    assert_eq!(paid.status(), Held);
    let confirmed = paid.reconcile(false).confirm(Seller).unwrap();
    assert_eq!(
        (confirmed.from, confirmed.to, confirmed.stock),
        (Held, Confirmed, Consume)
    );
    assert_eq!(inventory.consume_reserved(2), InventoryBalance::new(3, 0));
    assert_eq!(
        reservation(Confirmed, 8000, 8000)
            .reconcile(false)
            .confirm(Owner),
        Err(ReservationError::InvalidState)
    );
}

#[test]
fn expired_unpaid_reservation_releases_once_and_rejects_a_late_payment() {
    let reserve = reservation(Held, 8000, 0);
    assert!(reserve.reconcile(false).expiration().is_none());
    let due = reserve.reconcile(true);
    let transition = due.expiration().unwrap();
    assert_eq!(
        (transition.from, transition.to, transition.stock),
        (Held, Expired, Release)
    );
    assert_eq!(
        due.record(&entry(2000), Owner, Regular),
        Err(ReservationError::InvalidState)
    );
    assert_eq!(
        due.record(&entry(2000), Owner, ResolveReview),
        Err(ReservationError::InvalidState)
    );
    let after = due.reservation();
    assert_eq!(after.status(), Expired);
    assert_eq!(after.settlement().paid(), 0);
    assert!(after.reconcile(true).expiration().is_none());
    assert_eq!(
        after.reconcile(true).cancel(Owner),
        Err(ReservationError::InvalidState)
    );
    assert_eq!(
        InventoryBalance::new(5, 2).unwrap().release(2),
        InventoryBalance::new(5, 0)
    );
}

#[test]
fn expiry_keeps_partial_or_full_funds_and_requires_owner_resolution() {
    for paid in [2000, 8000] {
        let due = reservation(Held, 8000, paid).reconcile(true);
        let transition = due.expiration().unwrap();
        assert_eq!(
            (transition.from, transition.to, transition.stock),
            (Held, ReviewRequired, Keep)
        );
        assert_eq!(due.reservation().settlement().paid(), paid);
        assert_eq!(due.confirm(Seller), Err(ReservationError::Forbidden));
        assert_eq!(due.cancel(Seller), Err(ReservationError::Forbidden));
        assert_eq!(
            due.refund(&entry(1), Seller),
            Err(ReservationError::Forbidden)
        );
        assert_eq!(
            due.record(&entry(1), Owner, Regular),
            Err(ReservationError::ReviewRequired)
        );
        assert_eq!(
            due.record(&entry(1), Seller, ResolveReview),
            Err(ReservationError::Forbidden)
        );
        assert!(due.reservation().reconcile(true).expiration().is_none());
    }

    let review = reservation(Held, 8000, 2000).reconcile(true);
    let paid = review.record(&entry(6000), Owner, ResolveReview).unwrap();
    let confirmed = paid.reconcile(true).confirm(Owner).unwrap();
    assert_eq!(
        (confirmed.from, confirmed.to, confirmed.stock),
        (ReviewRequired, Confirmed, Consume)
    );
}

#[test]
fn external_refunds_lower_the_net_and_cancellation_releases_only_after_full_refund() {
    let held = reservation(Held, 8000, 2000).reconcile(false);
    assert_eq!(held.cancel(Seller), Err(ReservationError::Forbidden));
    assert_eq!(
        held.refund(&entry(1000), Owner),
        Err(ReservationError::InvalidState)
    );
    let review_start = held.cancel(Owner).unwrap();
    assert_eq!(
        (review_start.to, review_start.stock),
        (ReviewRequired, Keep)
    );

    let review = reservation(ReviewRequired, 8000, 2000).reconcile(false);
    assert_eq!(review.cancel(Owner), Err(ReservationError::MoneyPending));
    assert_eq!(
        review.refund(&entry(2001), Owner),
        Err(ReservationError::Settlement(SettlementError::ExceedsPaid))
    );
    let partial = review.refund(&entry(500), Owner).unwrap();
    assert_eq!(
        (partial.status(), partial.settlement().paid()),
        (ReviewRequired, 1500)
    );
    assert_eq!(
        partial.reconcile(true).cancel(Owner),
        Err(ReservationError::MoneyPending)
    );
    let refunded = partial.reconcile(true).refund(&entry(1500), Owner).unwrap();
    assert_eq!(refunded.settlement().balance(), 8000);
    assert!(refunded.reconcile(true).expiration().is_none());
    let cancelled = refunded.reconcile(true).cancel(Owner).unwrap();
    assert_eq!(
        (cancelled.from, cancelled.to, cancelled.stock),
        (ReviewRequired, Cancelled, Release)
    );
}

#[test]
fn unpaid_cancellation_is_available_to_seller_and_terminal_states_keep_valid_balances() {
    let cancelled = reservation(Held, 8000, 0)
        .reconcile(false)
        .cancel(Seller)
        .unwrap();
    assert_eq!(
        (cancelled.from, cancelled.to, cancelled.stock),
        (Held, Cancelled, Release)
    );
    let free = reservation(Held, 0, 0);
    assert_eq!(free.reconcile(false).confirm(Seller).unwrap().to, Confirmed);
    assert_eq!(free.reconcile(true).expiration().unwrap().to, Expired);

    for (status, total, paid) in [
        (Expired, 8000, 1),
        (Cancelled, 8000, 1),
        (Confirmed, 8000, 7999),
    ] {
        assert_eq!(
            Reservation::new(status, Settlement::new(total, paid).unwrap()),
            Err(ReservationError::InvalidState)
        );
    }
}

#[test]
fn stock_bounds_and_ttl_are_exact_at_integer_limits() {
    let stock = InventoryBalance::new(i64::MAX, i64::MAX - 1).unwrap();
    let full = stock.reserve(1).unwrap();
    assert_eq!(full.reserved(), i64::MAX);
    assert_eq!(full.available(), 0);
    assert_eq!(full.reserve(1), Err(InventoryError::InsufficientStock));
    assert_eq!(full.consume_reserved(i64::MAX), InventoryBalance::new(0, 0));
    assert_eq!(
        stock.release(i64::MAX),
        Err(InventoryError::InsufficientReserved)
    );
    assert_eq!(stock.reserve(0), Err(InventoryError::InvalidQuantity));
    assert_eq!(stock.release(-1), Err(InventoryError::InvalidQuantity));
    assert_eq!(
        stock.consume_reserved(0),
        Err(InventoryError::InvalidQuantity)
    );

    assert_eq!(ReservationTtl::DEFAULT.minutes(), 1440);
    assert_eq!(ReservationTtl::new(i32::MAX).unwrap().minutes(), i32::MAX);
    assert_eq!(ReservationTtl::new(1).unwrap().minutes(), 1);
    assert_eq!(ReservationTtl::new(0), Err(ReservationError::InvalidTtl));
    assert_eq!(ReservationTtl::new(-1), Err(ReservationError::InvalidTtl));
}

#[test]
fn refund_exactly_reaches_zero_without_overflow() {
    let full = Settlement::new(i64::MAX, i64::MAX).unwrap();
    assert_eq!(full.refund(i64::MAX), Settlement::new(i64::MAX, 0));
    assert_eq!(full.refund(0), Err(SettlementError::InvalidRefund));
    assert_eq!(full.refund(i64::MIN), Err(SettlementError::InvalidRefund));
}
