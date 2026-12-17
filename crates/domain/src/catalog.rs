//! Valores validados de catálogo. Sin DTO HTTP ni entidades de persistencia.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatalogError {
    InvalidSku,
    InvalidProductName,
    InvalidVariantLabel,
    NegativePrice,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sku(String);

impl Sku {
    pub fn new(value: &str) -> Result<Self, CatalogError> {
        let value = value.trim();
        if value.is_empty()
            || value.len() > 64
            || !value
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
        {
            return Err(CatalogError::InvalidSku);
        }
        Ok(Self(value.to_ascii_uppercase()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Precio en céntimos PEN, sin conversión de punto flotante.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PriceMinor(i64);

impl PriceMinor {
    pub fn new(value: i64) -> Result<Self, CatalogError> {
        if value < 0 {
            return Err(CatalogError::NegativePrice);
        }
        Ok(Self(value))
    }

    pub fn get(&self) -> i64 {
        self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductName(String);

impl ProductName {
    pub fn new(value: &str) -> Result<Self, CatalogError> {
        normalized_label(value, 120)
            .map(|value| Self(value.into()))
            .ok_or(CatalogError::InvalidProductName)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Etiqueta requerida de talla o color.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VariantLabel(String);

impl VariantLabel {
    pub fn new(value: &str) -> Result<Self, CatalogError> {
        normalized_label(value, 40)
            .map(|value| Self(value.into()))
            .ok_or(CatalogError::InvalidVariantLabel)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn normalized_label(value: &str, max_chars: usize) -> Option<&str> {
    let value = value.trim();
    if value.is_empty() || value.chars().count() > max_chars || value.chars().any(char::is_control)
    {
        return None;
    }
    Some(value)
}
