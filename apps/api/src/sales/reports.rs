use super::paginate;
use crate::{
    http::{json, AppResult, Failure},
    tenants::connect,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use liveventas_application::reports::{order_csv, ExportPage, SalesReports};
use liveventas_contracts::sales::SalesDashboardResponse;
use liveventas_domain::report_day::ReportDay;
use liveventas_persistence::sales::PgSales;
use uuid::Uuid;
use worker::{Context, Env, Request, Response};

fn query(req: &Request, export: bool) -> AppResult<ExportPage> {
    let url = req.url()?;
    let mut day = None;
    let mut limit = None;
    let mut cursor = None;
    for (key, value) in url.query_pairs() {
        match key.as_ref() {
            "day" if day.is_none() => {
                day = Some(ReportDay::parse(&value).ok_or_else(Failure::invalid)?);
            }
            "limit" if export && limit.is_none() => {
                let value = value.parse::<i64>().map_err(|_| Failure::invalid())?;
                if !(1..=1000).contains(&value) {
                    return Err(Failure::invalid());
                }
                limit = Some(value);
            }
            "cursor" if export && cursor.is_none() && value.len() == 22 => {
                let bytes = URL_SAFE_NO_PAD
                    .decode(value.as_bytes())
                    .map_err(|_| Failure::invalid())?;
                cursor = Some(Uuid::from_slice(&bytes).map_err(|_| Failure::invalid())?);
            }
            _ => return Err(Failure::invalid()),
        }
    }
    // Fijar el día de la primera respuesta incluso si la consulta cruza medianoche.
    if cursor.is_some() && day.is_none() {
        return Err(Failure::invalid());
    }
    Ok(ExportPage {
        day,
        after: cursor.unwrap_or(Uuid::nil()),
        limit: limit.unwrap_or(500) + 1,
    })
}

pub(super) async fn dashboard(
    req: &Request,
    env: &Env,
    ctx: &Context,
    user: Uuid,
    tenant: Uuid,
) -> AppResult<Response> {
    let day = query(req, false)?.day;
    let mut client = connect(env, ctx).await?;
    let report = PgSales::new(&mut client)
        .dashboard(user, tenant, day)
        .await?;
    json(
        &SalesDashboardResponse {
            day: report.day,
            confirmed_orders: report.confirmed_orders,
            sales_minor: report.sales_minor,
            payment_entries: report.payment_entries,
            collected_minor: report.collected_minor,
            pending_orders: report.pending_orders,
        },
        200,
    )
}

pub(super) async fn export(
    req: &Request,
    env: &Env,
    ctx: &Context,
    user: Uuid,
    tenant: Uuid,
) -> AppResult<Response> {
    let page = query(req, true)?;
    let limit = (page.limit - 1) as usize;
    let mut client = connect(env, ctx).await?;
    let mut data = PgSales::new(&mut client)
        .export_orders(user, tenant, page)
        .await?;
    let next = paginate(&mut data.items, limit, |row| row.id);
    let mut response = Response::ok(order_csv(&data.items))?;
    let headers = response.headers_mut();
    headers.set("Content-Type", "text/csv; charset=utf-8")?;
    headers.set(
        "Content-Disposition",
        &format!("attachment; filename=\"pedidos-{}.csv\"", data.day),
    )?;
    headers.set("X-Report-Day", &data.day)?;
    if let Some(cursor) = next {
        headers.set("X-Next-Cursor", &cursor)?;
    }
    Ok(response)
}
