//! Saldos de ventas y transiciones posteriores a la confirmación.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettlementError {
    InvalidBalance,
    InvalidPayment,
    InvalidRefund,
    InvalidReference,
    InvalidMethod,
    ExceedsBalance,
    ExceedsPaid,
    InvalidTransition,
    Unpaid,
}

#[derive(Clone, Copy)]
pub enum PaymentMethod {
    Yape,
    Plin,
    Transfer,
    Cash,
}

impl PaymentMethod {
    pub fn parse(method: &str) -> Result<Self, SettlementError> {
        match method {
            "YAPE" => Ok(Self::Yape),
            "PLIN" => Ok(Self::Plin),
            "TRANSFERENCIA" => Ok(Self::Transfer),
            "EFECTIVO" => Ok(Self::Cash),
            _ => Err(SettlementError::InvalidMethod),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Yape => "YAPE",
            Self::Plin => "PLIN",
            Self::Transfer => "TRANSFERENCIA",
            Self::Cash => "EFECTIVO",
        }
    }
}

#[derive(Clone)]
pub struct ManualPayment {
    method: PaymentMethod,
    amount: i64,
    reference: Option<String>,
}

impl ManualPayment {
    pub fn new(
        method: PaymentMethod,
        amount: i64,
        reference: Option<&str>,
    ) -> Result<Self, SettlementError> {
        if amount <= 0 {
            return Err(SettlementError::InvalidPayment);
        }
        let reference = reference
            .map(|value| {
                let value = value.trim();
                if value.is_empty()
                    || value.chars().take(121).count() > 120
                    || value.chars().any(char::is_control)
                {
                    return Err(SettlementError::InvalidReference);
                }
                Ok(value.to_owned())
            })
            .transpose()?;
        Ok(Self {
            method,
            amount,
            reference,
        })
    }

    pub fn method(&self) -> PaymentMethod {
        self.method
    }
    pub fn amount(&self) -> i64 {
        self.amount
    }
    pub fn reference(&self) -> Option<&str> {
        self.reference.as_deref()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settlement {
    total: i64,
    paid: i64,
}

impl Settlement {
    pub fn new(total: i64, paid: i64) -> Result<Self, SettlementError> {
        if paid < 0 || paid > total {
            return Err(SettlementError::InvalidBalance);
        }
        Ok(Self { total, paid })
    }

    pub fn paid(self) -> i64 {
        self.paid
    }
    pub fn balance(self) -> i64 {
        self.total - self.paid
    }

    pub fn apply(self, payment: &ManualPayment) -> Result<Self, SettlementError> {
        if payment.amount() > self.balance() {
            return Err(SettlementError::ExceedsBalance);
        }
        Ok(Self {
            total: self.total,
            paid: self.paid + payment.amount(),
        })
    }

    pub fn refund(self, amount: i64) -> Result<Self, SettlementError> {
        if amount <= 0 {
            return Err(SettlementError::InvalidRefund);
        }
        if amount > self.paid {
            return Err(SettlementError::ExceedsPaid);
        }
        Ok(Self {
            paid: self.paid - amount,
            ..self
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fulfillment {
    Pending,
    Preparing,
    Shipped,
    Delivered,
}

impl Fulfillment {
    pub fn parse(stage: &str) -> Result<Self, SettlementError> {
        match stage {
            "PENDING" => Ok(Self::Pending),
            "PREPARING" => Ok(Self::Preparing),
            "SHIPPED" => Ok(Self::Shipped),
            "DELIVERED" => Ok(Self::Delivered),
            _ => Err(SettlementError::InvalidTransition),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "PENDING",
            Self::Preparing => "PREPARING",
            Self::Shipped => "SHIPPED",
            Self::Delivered => "DELIVERED",
        }
    }

    pub fn advance(self, to: Self, settlement: Settlement) -> Result<(), SettlementError> {
        if settlement.balance() != 0 {
            return Err(SettlementError::Unpaid);
        }
        if !matches!(
            (self, to),
            (Self::Pending, Self::Preparing)
                | (Self::Preparing, Self::Shipped | Self::Delivered)
                | (Self::Shipped, Self::Delivered)
        ) {
            return Err(SettlementError::InvalidTransition);
        }
        Ok(())
    }
}
