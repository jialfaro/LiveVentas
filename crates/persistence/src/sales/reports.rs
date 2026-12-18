use super::{parse_id, PgSales};
use crate::transaction::{db, read_member};
use liveventas_application::{
    reports::{DailyExport, ExportOrder, ExportPage, SalesDashboard, SalesReports},
    StoreError, StoreResult,
};
use liveventas_domain::{report_day::ReportDay, settlement::Settlement};
use tokio_postgres::types::Type;
use uuid::Uuid;

// La fecha viene validada por ReportDay. Para el default se usa el reloj de
// PostgreSQL, en el mismo snapshot que los importes y sus límites.
const LIMA_WINDOW: &str = "
    WITH selected AS (SELECT coalesce($2::date,(now() AT TIME ZONE 'America/Lima')::date) AS day),
    bounds AS (SELECT day, day::timestamp AT TIME ZONE 'America/Lima' AS begins,
        (day+1)::timestamp AT TIME ZONE 'America/Lima' AS ends FROM selected)
";

impl SalesReports for PgSales<'_> {
    async fn dashboard(
        &mut self,
        user: Uuid,
        tenant: Uuid,
        day: Option<ReportDay>,
    ) -> StoreResult<SalesDashboard> {
        let tx = read_member(self.client, user, tenant).await?;
        let day = day.map(|value| value.to_string());
        let query=format!("{LIMA_WINDOW}
            SELECT to_char(b.day,'YYYY-MM-DD') AS day, sales.confirmed_orders, sales.sales_minor,
                   sales.pending_orders, payments.payment_entries, payments.collected_minor
            FROM bounds b
            CROSS JOIN LATERAL (
                SELECT count(*) AS confirmed_orders, coalesce(sum(o.total_minor),0)::bigint AS sales_minor,
                       count(*) FILTER (WHERE o.fulfillment_status<>'DELIVERED') AS pending_orders
                FROM liveventas_private.orders o LEFT JOIN liveventas_private.reservation_status_history h
                  ON h.tenant_id=o.tenant_id AND h.order_id=o.id AND h.to_status='CONFIRMED'
                WHERE o.tenant_id=$1::uuid AND o.commercial_status='CONFIRMED'
                  AND coalesce(h.created_at,o.created_at)>=b.begins AND coalesce(h.created_at,o.created_at)<b.ends
            ) sales
            CROSS JOIN LATERAL (
                SELECT count(*) AS payment_entries, coalesce(sum(p.amount_minor),0)::bigint AS collected_minor
                FROM liveventas_private.payment_entries p WHERE p.tenant_id=$1::uuid AND p.kind='RECEIPT'
                  AND p.created_at>=b.begins AND p.created_at<b.ends
            ) payments");
        let rows = tx
            .query_typed(
                &query,
                &[(&tenant.to_string(), Type::TEXT), (&day, Type::TEXT)],
            )
            .await
            .map_err(db)?;
        let row = rows.first().ok_or(StoreError::Unavailable)?;
        let result = SalesDashboard {
            day: row.get("day"),
            confirmed_orders: row.get("confirmed_orders"),
            sales_minor: row.get("sales_minor"),
            payment_entries: row.get("payment_entries"),
            collected_minor: row.get("collected_minor"),
            pending_orders: row.get("pending_orders"),
        };
        tx.commit().await.map_err(db)?;
        Ok(result)
    }

    async fn export_orders(
        &mut self,
        user: Uuid,
        tenant: Uuid,
        page: ExportPage,
    ) -> StoreResult<DailyExport> {
        if !(1..=1001).contains(&page.limit) {
            return Err(StoreError::Invalid);
        }
        let tx = read_member(self.client, user, tenant).await?;
        let day = page.day.map(|value| value.to_string());
        let query = format!(
            r#"{LIMA_WINDOW}
            SELECT to_char(b.day,'YYYY-MM-DD') AS day, rows.*
            FROM bounds b LEFT JOIN LATERAL (
                SELECT o.id::text, c.handle, o.channel, o.fulfillment_status, o.total_minor,
                       to_char(coalesce(h.created_at,o.created_at) AT TIME ZONE 'UTC','YYYY-MM-DD"T"HH24:MI:SS.US"Z"') AS created_at,
                       coalesce((SELECT p.paid_after_minor FROM liveventas_private.payment_entries p
                                 WHERE p.tenant_id=o.tenant_id AND p.order_id=o.id
                                 ORDER BY p.entry_number DESC LIMIT 1),0) AS paid_minor
                FROM liveventas_private.orders o
                JOIN liveventas_private.customers c ON c.tenant_id=o.tenant_id AND c.id=o.customer_id
                LEFT JOIN liveventas_private.reservation_status_history h
                  ON h.tenant_id=o.tenant_id AND h.order_id=o.id AND h.to_status='CONFIRMED'
                WHERE o.tenant_id=$1::uuid AND o.commercial_status='CONFIRMED'
                  AND o.id>$3::uuid AND coalesce(h.created_at,o.created_at)>=b.begins
                  AND coalesce(h.created_at,o.created_at)<b.ends
                ORDER BY o.id LIMIT $4
            ) rows ON true ORDER BY rows.id"#
        );
        let rows = tx
            .query_typed(
                &query,
                &[
                    (&tenant.to_string(), Type::TEXT),
                    (&day, Type::TEXT),
                    (&page.after.to_string(), Type::TEXT),
                    (&page.limit, Type::INT8),
                ],
            )
            .await
            .map_err(db)?;
        let day = rows.first().ok_or(StoreError::Unavailable)?.get("day");
        let mut items = Vec::with_capacity(rows.len());
        for row in rows {
            let Some(id) = row.get::<_, Option<&str>>("id") else {
                continue;
            };
            let total_minor = row.get("total_minor");
            let paid_minor = row.get("paid_minor");
            Settlement::new(total_minor, paid_minor).map_err(|_| StoreError::Unavailable)?;
            items.push(ExportOrder {
                id: parse_id(id)?,
                customer_alias: row.get("handle"),
                created_at: row.get("created_at"),
                channel: row.get("channel"),
                status: row.get("fulfillment_status"),
                total_minor,
                paid_minor,
            });
        }
        tx.commit().await.map_err(db)?;
        Ok(DailyExport { day, items })
    }
}
