use crate::{tenancy::id, transaction::ORDER_MONTH};
use liveventas_application::{StoreError, StoreResult};
use liveventas_domain::billing::{QuotaUsage, SubscriptionUsage};
use tokio_postgres::Row;

pub(super) fn usage_query() -> String {
    format!(
        "SELECT t.id::text AS tenant_id,t.name,s.plan_code,s.price_minor,s.max_variants,
                s.max_orders,s.max_members,to_char({ORDER_MONTH},'YYYY-MM-DD') AS order_month_start,
                c.active_members,coalesce(u.used,0) AS used_orders,
                (SELECT count(*) FROM liveventas_private.variants v
                 WHERE v.tenant_id=t.id AND v.active) AS active_variants
         FROM liveventas_private.tenants t
         JOIN liveventas_private.effective_subscriptions s ON s.tenant_id=t.id
         JOIN liveventas_private.member_capacity c ON c.tenant_id=t.id
         LEFT JOIN liveventas_private.order_usage u ON u.tenant_id=t.id AND u.month_start={ORDER_MONTH}"
    )
}

pub(super) fn usage(row: &Row) -> StoreResult<SubscriptionUsage> {
    let quota = |used: i64, limit: &str| {
        QuotaUsage::new(used, i64::from(row.get::<_, i32>(limit))).ok_or(StoreError::Unavailable)
    };
    Ok(SubscriptionUsage {
        tenant_id: id(row, "tenant_id")?,
        plan_code: row.get("plan_code"),
        price_minor: row.get("price_minor"),
        order_month_start: row.get("order_month_start"),
        variants: quota(row.get("active_variants"), "max_variants")?,
        orders: quota(i64::from(row.get::<_, i32>("used_orders")), "max_orders")?,
        members: quota(
            i64::from(row.get::<_, i32>("active_members")),
            "max_members",
        )?,
    })
}
