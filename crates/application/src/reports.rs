//! Consultas diarias y exportación privada de pedidos.
use crate::StoreResult;
use liveventas_domain::{report_day::ReportDay, Uuid};
use std::{fmt::Write, future::Future};

pub struct SalesDashboard {
    pub day: String,
    pub confirmed_orders: i64,
    pub sales_minor: i64,
    pub payment_entries: i64,
    pub collected_minor: i64,
    pub pending_orders: i64,
}

pub struct ExportPage {
    pub day: Option<ReportDay>,
    pub after: Uuid,
    pub limit: i64,
}

pub struct DailyExport {
    pub day: String,
    pub items: Vec<ExportOrder>,
}

pub struct ExportOrder {
    pub id: Uuid,
    pub customer_alias: String,
    pub created_at: String,
    pub channel: String,
    pub status: String,
    pub total_minor: i64,
    pub paid_minor: i64,
}

pub trait SalesReports {
    fn dashboard(
        &mut self,
        user: Uuid,
        tenant: Uuid,
        day: Option<ReportDay>,
    ) -> impl Future<Output = StoreResult<SalesDashboard>>;
    fn export_orders(
        &mut self,
        user: Uuid,
        tenant: Uuid,
        page: ExportPage,
    ) -> impl Future<Output = StoreResult<DailyExport>>;
}

fn csv_field(csv: &mut String, value: &str) {
    csv.push('"');
    let first = value.chars().next();
    let meaningful = value.trim_start_matches(|ch: char| {
        ch.is_whitespace() || ch.is_control() || matches!(ch, '\u{feff}' | '\u{200b}')
    });
    if first.is_some_and(char::is_control)
        || meaningful.starts_with(['=', '+', '-', '@', '＝', '＋', '－', '＠'])
    {
        csv.push('\'');
    }
    for ch in value.chars() {
        if ch == '"' {
            csv.push('"');
        }
        csv.push(ch);
    }
    csv.push('"');
}

pub fn order_csv(items: &[ExportOrder]) -> String {
    let mut csv=String::from("pedido_id,alias,fecha_utc,canal,etapa,moneda,total_centimos,cobrado_centimos,saldo_centimos\r\n");
    for row in items {
        let _ = write!(csv, "{},", row.id);
        for field in [
            &row.customer_alias,
            &row.created_at,
            &row.channel,
            &row.status,
        ] {
            csv_field(&mut csv, field);
            csv.push(',');
        }
        let _ = write!(
            csv,
            "PEN,{},{},{}\r\n",
            row.total_minor,
            row.paid_minor,
            row.total_minor - row.paid_minor
        );
    }
    csv
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_text_and_neutralizes_formula_prefixes() {
        for value in ["=1+1", " \t+7", "@alias", "-2", "\r42", "\u{feff}＝1"] {
            let mut output = String::new();
            csv_field(&mut output, value);
            assert_eq!(output, format!("\"'{value}\""));
        }
        let mut output = String::new();
        csv_field(&mut output, "alias, \"A\"");
        assert_eq!(output, "\"alias, \"\"A\"\"\"");
    }
}
