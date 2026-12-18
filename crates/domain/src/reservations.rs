//! Decisiones sobre una reserva. La persistencia autoriza, bloquea y registra cada efecto.
use crate::settlement::{ManualPayment, Settlement, SettlementError};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReservationStatus {
    Held,
    ReviewRequired,
    Confirmed,
    Expired,
    Cancelled,
}

impl ReservationStatus {
    pub fn parse(value: &str) -> Result<Self, ReservationError> {
        match value {
            "HELD" => Ok(Self::Held),
            "REVIEW_REQUIRED" => Ok(Self::ReviewRequired),
            "CONFIRMED" => Ok(Self::Confirmed),
            "EXPIRED" => Ok(Self::Expired),
            "CANCELLED" => Ok(Self::Cancelled),
            _ => Err(ReservationError::InvalidState),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Held => "HELD",
            Self::ReviewRequired => "REVIEW_REQUIRED",
            Self::Confirmed => "CONFIRMED",
            Self::Expired => "EXPIRED",
            Self::Cancelled => "CANCELLED",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReservationRole {
    Owner,
    Seller,
}

impl ReservationRole {
    fn require_owner(self) -> Result<(), ReservationError> {
        if self == Self::Owner {
            Ok(())
        } else {
            Err(ReservationError::Forbidden)
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReservationError {
    InvalidState,
    InvalidTtl,
    Forbidden,
    Unpaid,
    MoneyPending,
    ReviewRequired,
    Settlement(SettlementError),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReservationTtl(i32);
impl ReservationTtl {
    pub const DEFAULT: Self = Self(1440);

    pub fn new(minutes: i32) -> Result<Self, ReservationError> {
        if minutes <= 0 {
            return Err(ReservationError::InvalidTtl);
        }
        Ok(Self(minutes))
    }

    pub fn minutes(self) -> i32 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StockEffect {
    Keep,
    Release,
    Consume,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StateChange {
    pub from: ReservationStatus,
    pub to: ReservationStatus,
    pub stock: StockEffect,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaymentIntent {
    Regular,
    ResolveReview,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reservation {
    status: ReservationStatus,
    settlement: Settlement,
}

impl Reservation {
    pub fn new(
        status: ReservationStatus,
        settlement: Settlement,
    ) -> Result<Self, ReservationError> {
        match status {
            ReservationStatus::Confirmed if settlement.balance() != 0 => {
                return Err(ReservationError::InvalidState);
            }
            ReservationStatus::Expired | ReservationStatus::Cancelled if settlement.paid() != 0 => {
                return Err(ReservationError::InvalidState);
            }
            _ => {}
        }
        Ok(Self { status, settlement })
    }

    pub fn status(self) -> ReservationStatus {
        self.status
    }

    pub fn settlement(self) -> Settlement {
        self.settlement
    }

    /// La fecha está vencida si PostgreSQL observa `expires_at <= clock_timestamp()`
    /// bajo lock de la orden. La decisión de vencimiento se conserva separada
    /// del intento posterior de abono, confirmación o cancelación.
    pub fn reconcile(self, deadline_reached: bool) -> ReconciledReservation {
        let mut result = ReconciledReservation {
            reservation: self,
            expiration: None,
        };
        if self.status == ReservationStatus::Held && deadline_reached {
            let expiration = if self.settlement.paid() == 0 {
                self.transition(ReservationStatus::Expired, StockEffect::Release)
            } else {
                self.transition(ReservationStatus::ReviewRequired, StockEffect::Keep)
            };
            result.reservation.status = expiration.to;
            result.expiration = Some(expiration);
        }
        result
    }

    fn transition(self, to: ReservationStatus, stock: StockEffect) -> StateChange {
        StateChange {
            from: self.status,
            to,
            stock,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReconciledReservation {
    reservation: Reservation,
    expiration: Option<StateChange>,
}

impl ReconciledReservation {
    pub fn reservation(self) -> Reservation {
        self.reservation
    }

    pub fn expiration(self) -> Option<StateChange> {
        self.expiration
    }

    pub fn record(
        self,
        payment: &ManualPayment,
        role: ReservationRole,
        intent: PaymentIntent,
    ) -> Result<Reservation, ReservationError> {
        use PaymentIntent::{Regular, ResolveReview};
        use ReservationStatus::{Held, ReviewRequired};
        let reservation = self.reservation;
        match (reservation.status, intent) {
            (Held, Regular) => {}
            (ReviewRequired, ResolveReview) => role.require_owner()?,
            (ReviewRequired, Regular) => return Err(ReservationError::ReviewRequired),
            _ => return Err(ReservationError::InvalidState),
        }
        let settlement = reservation
            .settlement
            .apply(payment)
            .map_err(ReservationError::Settlement)?;
        Ok(Reservation {
            settlement,
            ..reservation
        })
    }

    pub fn refund(
        self,
        payment: &ManualPayment,
        role: ReservationRole,
    ) -> Result<Reservation, ReservationError> {
        let reservation = self.reservation;
        role.require_owner()?;
        if reservation.status != ReservationStatus::ReviewRequired {
            return Err(ReservationError::InvalidState);
        }
        let settlement = reservation
            .settlement
            .refund(payment.amount())
            .map_err(ReservationError::Settlement)?;
        Ok(Reservation {
            settlement,
            ..reservation
        })
    }

    pub fn confirm(self, role: ReservationRole) -> Result<StateChange, ReservationError> {
        use ReservationStatus::{Confirmed, Held, ReviewRequired};
        let reservation = self.reservation;
        match reservation.status {
            Held => {}
            ReviewRequired => role.require_owner()?,
            _ => return Err(ReservationError::InvalidState),
        }
        if reservation.settlement.balance() != 0 {
            return Err(ReservationError::Unpaid);
        }
        Ok(reservation.transition(Confirmed, StockEffect::Consume))
    }

    pub fn cancel(self, role: ReservationRole) -> Result<StateChange, ReservationError> {
        use ReservationStatus::{Cancelled, Held, ReviewRequired};
        let reservation = self.reservation;
        let funds = reservation.settlement.paid() > 0;
        match reservation.status {
            Held if funds => {
                role.require_owner()?;
                return Ok(reservation.transition(ReviewRequired, StockEffect::Keep));
            }
            Held => {}
            ReviewRequired => {
                role.require_owner()?;
                if funds {
                    return Err(ReservationError::MoneyPending);
                }
            }
            _ => return Err(ReservationError::InvalidState),
        }
        Ok(reservation.transition(Cancelled, StockEffect::Release))
    }
}
