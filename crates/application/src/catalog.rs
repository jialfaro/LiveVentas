//! Puerto transaccional de catálogo; actor proviene exclusivamente de Auth verificado.
use crate::StoreResult;
use liveventas_domain::{
    catalog::{PriceMinor, ProductName, Sku, VariantLabel},
    customers::{Channel, CustomerInput},
    inventory::{AdjustmentReason, InventoryBalance},
    Uuid,
};
use std::future::Future;

#[derive(Clone, Copy)]
pub struct CatalogActor {
    pub user: Uuid,
    pub tenant: Uuid,
    pub key: Uuid,
    pub request_id: Uuid,
}
#[derive(Clone)]
pub enum ProductTarget {
    New { id: Uuid, name: ProductName },
    Existing { id: Uuid },
}
#[derive(Clone)]
pub struct VariantInput {
    pub sku: Sku,
    pub size: VariantLabel,
    pub color: VariantLabel,
    pub price: PriceMinor,
}
#[derive(Clone)]
pub struct CreateVariant {
    pub actor: CatalogActor,
    pub id: Uuid,
    pub product: ProductTarget,
    pub input: VariantInput,
}
#[derive(Clone)]
pub struct SetVariantActive {
    pub actor: CatalogActor,
    pub variant: Uuid,
    pub active: bool,
}
#[derive(Clone, Copy)]
pub struct SetVariantPrice {
    pub actor: CatalogActor,
    pub variant: Uuid,
    pub price: PriceMinor,
}
#[derive(Debug, PartialEq, Eq)]
pub struct VariantPriceChange {
    pub variant_id: Uuid,
    pub previous_price_minor: i64,
    pub price_minor: i64,
}
#[derive(Clone)]
pub struct AdjustStock {
    pub actor: CatalogActor,
    pub variant: Uuid,
    pub id: Uuid,
    pub delta: i64,
    pub reason: AdjustmentReason,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VariantView {
    pub id: Uuid,
    pub product_id: Uuid,
    pub product_name: String,
    pub sku: String,
    pub size: String,
    pub color: String,
    pub price_minor: i64,
    pub active: bool,
    pub balance: InventoryBalance,
    pub created_at: String,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MovementView {
    pub id: Uuid,
    pub variant_id: Uuid,
    pub delta_on_hand: i64,
    pub reason: String,
    pub actor_id: Uuid,
    pub balance: InventoryBalance,
    pub created_at: String,
}

pub struct CatalogPage {
    pub after: Uuid,
    pub limit: i64,
}

pub struct VariantSearch {
    pub page: CatalogPage,
    pub active: bool,
    pub query: String,
}

pub struct VariantPage {
    pub items: Vec<VariantView>,
    pub active_variants: i64,
    pub max_variants: i32,
}

#[derive(Clone)]
pub struct CreateCustomer {
    pub actor: CatalogActor,
    pub id: Uuid,
    pub input: CustomerInput,
}

#[derive(Clone, PartialEq, Eq)]
pub struct CustomerView {
    pub id: Uuid,
    pub channel: String,
    pub handle: String,
    pub name: Option<String>,
    pub contact: Option<String>,
    pub created_at: String,
}

pub struct CustomerSearch {
    pub page: CatalogPage,
    pub channel: Option<Channel>,
    pub filter: CustomerFilter,
}

pub enum CustomerFilter {
    Contains(String),
    Exact(String),
}

pub trait CatalogStore {
    fn create_customer(
        &mut self,
        command: CreateCustomer,
    ) -> impl Future<Output = StoreResult<CustomerView>>;
    fn list_customers(
        &mut self,
        user: Uuid,
        tenant: Uuid,
        search: CustomerSearch,
    ) -> impl Future<Output = StoreResult<Vec<CustomerView>>>;
    fn list_variants(
        &mut self,
        user: Uuid,
        tenant: Uuid,
        search: VariantSearch,
    ) -> impl Future<Output = StoreResult<VariantPage>>;
    fn list_movements(
        &mut self,
        user: Uuid,
        tenant: Uuid,
        variant: Uuid,
        page: CatalogPage,
    ) -> impl Future<Output = StoreResult<Vec<MovementView>>>;
    fn create_variant(
        &mut self,
        command: CreateVariant,
    ) -> impl Future<Output = StoreResult<VariantView>>;
    fn set_active(
        &mut self,
        command: SetVariantActive,
    ) -> impl Future<Output = StoreResult<VariantView>>;
    fn set_price(
        &mut self,
        command: SetVariantPrice,
    ) -> impl Future<Output = StoreResult<VariantPriceChange>>;
    fn adjust_stock(
        &mut self,
        command: AdjustStock,
    ) -> impl Future<Output = StoreResult<MovementView>>;
}
