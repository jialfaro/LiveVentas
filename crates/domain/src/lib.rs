//! Reglas de negocio independientes del transporte y persistencia.
pub mod billing;
pub mod catalog;
pub mod customers;
pub mod inventory;
pub mod report_day;
pub mod reservations;
pub mod sales;
pub mod settlement;

pub use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct TenantName(String);
impl TenantName {
    pub fn new(value: &str) -> Result<Self, &'static str> {
        let value = value.trim();
        if value.is_empty() || value.chars().count() > 80 || value.chars().any(char::is_control) {
            return Err("Nombre de tienda inválido");
        }
        Ok(Self(value.into()))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
pub fn remaining_capacity(current: i32, max: i32) -> Option<i32> {
    if current < 0 || max < 0 || current > max {
        None
    } else {
        Some(max - current)
    }
}
#[derive(Clone)]
pub struct Tenant {
    pub id: Uuid,
    pub name: String,
    pub slug: String,
    pub created_at: String,
    pub role: String,
}
pub struct Subscription {
    pub tenant_id: Uuid,
    pub plan_code: String,
    pub price_minor: i64,
    pub max_members: i32,
    pub active_members: i32,
}
pub struct Member {
    pub tenant_id: Uuid,
    pub user_id: Uuid,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tenant_name_is_normalized_and_bounded() {
        assert_eq!(
            TenantName::new("  Tienda Perú  ").unwrap().as_str(),
            "Tienda Perú"
        );
        for name in ["", "  ", "a\nb", &"a".repeat(81)] {
            assert!(TenantName::new(name).is_err());
        }
        assert!(TenantName::new(&"ñ".repeat(80)).is_ok());
    }
    #[test]
    fn owner_consumes_free_capacity_and_last_slot_is_bounded() {
        assert_eq!(remaining_capacity(1, 1), Some(0));
        assert_eq!(remaining_capacity(2, 3), Some(1));
        assert_eq!(remaining_capacity(4, 3), None);
        assert_eq!(remaining_capacity(-1, 3), None);
    }
}
