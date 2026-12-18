//! Balance físico y ajustes; la autorización y atomicidad pertenecen al caso de uso.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InventoryError {
    InvalidBalance,
    ZeroAdjustment,
    InsufficientStock,
    InsufficientReserved,
    Overflow,
    InvalidQuantity,
    InvalidReason,
}

/// Solo se construye si `on_hand >= reserved >= 0`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InventoryBalance {
    on_hand: i64,
    reserved: i64,
}

impl InventoryBalance {
    pub fn new(on_hand: i64, reserved: i64) -> Result<Self, InventoryError> {
        if reserved < 0 || on_hand < reserved {
            return Err(InventoryError::InvalidBalance);
        }
        Ok(Self { on_hand, reserved })
    }

    pub fn on_hand(&self) -> i64 {
        self.on_hand
    }

    pub fn reserved(&self) -> i64 {
        self.reserved
    }

    pub fn available(&self) -> i64 {
        self.on_hand - self.reserved
    }

    pub fn reserve(&self, quantity: i64) -> Result<Self, InventoryError> {
        if quantity <= 0 {
            return Err(InventoryError::InvalidQuantity);
        }
        if quantity > self.available() {
            return Err(InventoryError::InsufficientStock);
        }
        Ok(Self {
            reserved: self.reserved + quantity,
            ..*self
        })
    }

    pub fn release(&self, quantity: i64) -> Result<Self, InventoryError> {
        if quantity <= 0 {
            return Err(InventoryError::InvalidQuantity);
        }
        if quantity > self.reserved {
            return Err(InventoryError::InsufficientReserved);
        }
        Ok(Self {
            reserved: self.reserved - quantity,
            ..*self
        })
    }

    pub fn consume_reserved(&self, quantity: i64) -> Result<Self, InventoryError> {
        let released = self.release(quantity)?;
        Ok(Self {
            on_hand: self.on_hand - quantity,
            ..released
        })
    }

    /// Calcula un balance nuevo; nunca modifica el original ni las reservas.
    /// El adaptador debe leer bajo lock y confirmar el movimiento en transacción.
    pub fn adjust_on_hand(&self, delta: i64) -> Result<Self, InventoryError> {
        if delta == 0 {
            return Err(InventoryError::ZeroAdjustment);
        }
        let on_hand = self
            .on_hand
            .checked_add(delta)
            .ok_or(InventoryError::Overflow)?;
        if on_hand < self.reserved {
            return Err(InventoryError::InsufficientStock);
        }
        Ok(Self {
            on_hand,
            reserved: self.reserved,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdjustmentReason(String);

impl AdjustmentReason {
    pub fn new(value: &str) -> Result<Self, InventoryError> {
        let value = value.trim();
        if value.is_empty() || value.chars().count() > 200 || value.chars().any(char::is_control) {
            return Err(InventoryError::InvalidReason);
        }
        Ok(Self(value.into()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}
