//! Reglas portables para transmisiones y carritos de venta inmediata.
use crate::{
    catalog::PriceMinor,
    inventory::{InventoryBalance, InventoryError},
    Uuid,
};

pub const MAX_LINES: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaleError {
    InvalidQuantity,
    InvalidVariant,
    InvalidLineCount,
    DuplicateVariant,
    InvalidChannel,
    InvalidLabel,
    InsufficientStock,
    VariantUnavailable,
    AmountOverflow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SaleQuantity(i64);

impl SaleQuantity {
    pub fn new(units: i64) -> Result<Self, SaleError> {
        if units <= 0 {
            return Err(SaleError::InvalidQuantity);
        }
        Ok(Self(units))
    }

    pub fn get(self) -> i64 {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineItem {
    variant: Uuid,
    quantity: SaleQuantity,
}

impl LineItem {
    pub fn new(variant: Uuid, quantity: SaleQuantity) -> Result<Self, SaleError> {
        if variant.is_nil() {
            return Err(SaleError::InvalidVariant);
        }
        Ok(Self { variant, quantity })
    }

    pub fn variant(self) -> Uuid {
        self.variant
    }

    pub fn quantity(self) -> SaleQuantity {
        self.quantity
    }

    pub fn deduct(self, balance: InventoryBalance) -> Result<InventoryBalance, SaleError> {
        balance
            .adjust_on_hand(-self.quantity.get())
            .map_err(|error| match error {
                InventoryError::InsufficientStock => SaleError::InsufficientStock,
                InventoryError::Overflow => SaleError::AmountOverflow,
                _ => SaleError::InvalidQuantity,
            })
    }
}

/// El orden de las líneas determina tanto el hash como el orden de locks.
#[derive(Debug, PartialEq, Eq)]
pub struct Cart(Vec<LineItem>);

impl Cart {
    pub fn new(mut items: Vec<LineItem>) -> Result<Self, SaleError> {
        if items.is_empty() || items.len() > MAX_LINES {
            return Err(SaleError::InvalidLineCount);
        }
        items.sort_unstable_by_key(|line| line.variant());
        if items
            .windows(2)
            .any(|pair| pair[0].variant() == pair[1].variant())
        {
            return Err(SaleError::DuplicateVariant);
        }
        Ok(Self(items))
    }

    pub fn items(&self) -> &[LineItem] {
        &self.0
    }

    /// La función de precio recibe el UUID y devuelve el precio vigente en servidor.
    pub fn total_minor(
        &self,
        mut price: impl FnMut(Uuid) -> Option<PriceMinor>,
    ) -> Result<i64, SaleError> {
        self.0.iter().try_fold(0i64, |subtotal, line| {
            let price = price(line.variant()).ok_or(SaleError::VariantUnavailable)?;
            let line_total = price
                .get()
                .checked_mul(line.quantity().get())
                .ok_or(SaleError::AmountOverflow)?;
            subtotal
                .checked_add(line_total)
                .ok_or(SaleError::AmountOverflow)
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiveChannel {
    TikTok,
    Instagram,
    WhatsApp,
}

impl LiveChannel {
    pub fn new(value: &str) -> Result<Self, SaleError> {
        match value {
            "TIKTOK" => Ok(Self::TikTok),
            "INSTAGRAM" => Ok(Self::Instagram),
            "WHATSAPP" => Ok(Self::WhatsApp),
            _ => Err(SaleError::InvalidChannel),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::TikTok => "TIKTOK",
            Self::Instagram => "INSTAGRAM",
            Self::WhatsApp => "WHATSAPP",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveLabel(String);

impl LiveLabel {
    pub fn new(value: &str) -> Result<Self, SaleError> {
        let value = value.trim();
        if value.is_empty()
            || value.chars().take(121).count() > 120
            || value.chars().any(char::is_control)
        {
            return Err(SaleError::InvalidLabel);
        }
        Ok(Self(value.into()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}
