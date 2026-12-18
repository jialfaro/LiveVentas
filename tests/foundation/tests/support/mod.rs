use serde_json::Value;
use std::{
    collections::BTreeMap,
    io::Write,
    process::{Command, Stdio},
};
pub const ORIGIN: &str = "https://127.0.0.1:8788";

#[derive(Clone, Default)]
pub struct Browser {
    pub cookies: BTreeMap<String, String>,
    pub csrf: String,
}
pub struct Reply {
    pub status: u16,
    pub headers: String,
    pub body: Value,
}
pub struct RawReply {
    pub status: u16,
    pub headers: String,
    pub body: String,
}
fn quoted(value: &str) -> String {
    assert!(!value.contains(['\r', '\n']), "Header inesperado");
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}
pub fn request(url: &str, method: &str, headers: &[(&str, String)], body: Option<&Value>) -> Reply {
    let raw = request_raw(url, method, headers, body);
    let reply = Reply {
        status: raw.status,
        headers: raw.headers,
        body: if raw.body.trim().is_empty() {
            Value::Null
        } else {
            serde_json::from_str(&raw.body).unwrap_or_else(|error| {
                let url = url::Url::parse(url).unwrap();
                panic!(
                    "Se esperaba JSON en {method} {} (HTTP {}): {error}",
                    url.path(),
                    raw.status
                )
            })
        },
    };
    validate_public_contract(url, method, body, &reply);
    reply
}
pub fn request_raw(
    url: &str,
    method: &str,
    headers: &[(&str, String)],
    body: Option<&Value>,
) -> RawReply {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut config = format!("url = {}\nrequest = {}\n", quoted(url), quoted(method));
    for (name, value) in headers {
        config.push_str(&format!(
            "header = {}\n",
            quoted(&format!("{name}: {value}"))
        ));
    }
    if let Some(body) = body {
        config.push_str(&format!("data = {}\n", quoted(&body.to_string())));
    }
    let mut child = Command::new("curl")
        .args([
            "--disable",
            "--silent",
            "--noproxy",
            "*",
            "--max-time",
            "20",
            "--include",
            "--cacert",
        ])
        .arg(root.join(".tools/postgres-tls/ca.crt"))
        .args(["--config", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(config.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "HTTPS/servicio local requerido (curl {}); salida omitida",
        output.status
    );
    let text = String::from_utf8(output.stdout).unwrap();
    let (headers, raw) = text
        .split_once("\r\n\r\n")
        .expect("Respuesta HTTP incompleta");
    let status = headers
        .lines()
        .next()
        .unwrap()
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    RawReply {
        status,
        headers: headers.to_owned(),
        body: raw.to_owned(),
    }
}

fn validate_public_contract(url: &str, method: &str, request: Option<&Value>, reply: &Reply) {
    use liveventas_contracts::*;
    let url = url::Url::parse(url).unwrap();
    let path = url.path();
    if !path.starts_with("/v1/") {
        return;
    }
    let valid = if !(200..300).contains(&reply.status) {
        serde_json::from_value::<ApiError>(reply.body.clone()).is_ok()
    } else if path == "/v1/health" {
        serde_json::from_value::<HealthResponse>(reply.body.clone()).is_ok()
    } else if path.starts_with("/v1/auth/") {
        if path.ends_with("/signup") || path.ends_with("/logout") {
            serde_json::from_value::<MessageResponse>(reply.body.clone()).is_ok()
        } else {
            serde_json::from_value::<SessionResponse>(reply.body.clone()).is_ok()
        }
    } else if path == "/v1/tenants" && method == "GET" {
        serde_json::from_value::<TenantList>(reply.body.clone()).is_ok()
    } else if path == "/v1/operator/session" {
        serde_json::from_value::<operator::OperatorSessionResponse>(reply.body.clone()).is_ok()
    } else if path == "/v1/operator/mfa" {
        serde_json::from_value::<SessionResponse>(reply.body.clone()).is_ok()
    } else if path == "/v1/operator/tenants" {
        serde_json::from_value::<operator::OperatorTenantList>(reply.body.clone()).is_ok()
    } else if path.starts_with("/v1/operator/") {
        if method == "GET" {
            serde_json::from_value::<operator::SubscriptionPeriodList>(reply.body.clone()).is_ok()
        } else {
            serde_json::from_value::<operator::SubscriptionPeriodResponse>(reply.body.clone())
                .is_ok()
        }
    } else if path.ends_with("/subscription") {
        if url
            .query_pairs()
            .any(|(key, value)| key == "include" && value == "usage")
        {
            serde_json::from_value::<SubscriptionUsageResponse>(reply.body.clone()).is_ok()
        } else {
            serde_json::from_value::<SubscriptionResponse>(reply.body.clone()).is_ok()
        }
    } else if path.ends_with("/memberships") {
        serde_json::from_value::<MemberResponse>(reply.body.clone()).is_ok()
    } else if path.ends_with("/movements") {
        serde_json::from_value::<catalog::MovementList>(reply.body.clone()).is_ok()
    } else if path.ends_with("/adjustments") {
        serde_json::from_value::<catalog::MovementResponse>(reply.body.clone()).is_ok()
    } else if path.ends_with("/price") {
        serde_json::from_value::<catalog::VariantPriceChangeResponse>(reply.body.clone()).is_ok()
    } else if path.ends_with("/customers") {
        if method == "GET" {
            serde_json::from_value::<catalog::CustomerList>(reply.body.clone()).is_ok()
        } else {
            serde_json::from_value::<catalog::CustomerResponse>(reply.body.clone()).is_ok()
        }
    } else if path.split('/').nth(4) == Some("live-sessions") {
        if method == "GET" {
            serde_json::from_value::<live::LiveList>(reply.body.clone()).is_ok()
        } else {
            serde_json::from_value::<live::LiveResponse>(reply.body.clone()).is_ok()
        }
    } else if path.ends_with("/dashboard") {
        serde_json::from_value::<sales::SalesDashboardResponse>(reply.body.clone()).is_ok()
    } else if path.ends_with("/reservation-settings") {
        serde_json::from_value::<reservations::ReservationSettingsResponse>(reply.body.clone())
            .is_ok()
    } else if path.split('/').nth(4) == Some("orders") {
        let reservation = if method == "GET" {
            url.query_pairs()
                .any(|(key, value)| key == "kind" && value == "RESERVATION")
        } else {
            request.is_some_and(|value| value["kind"] == "RESERVATION")
        };
        if path.ends_with("/payments") {
            if method == "GET" {
                serde_json::from_value::<sales::PaymentList>(reply.body.clone()).is_ok()
            } else {
                serde_json::from_value::<sales::PaymentReceiptResponse>(reply.body.clone()).is_ok()
            }
        } else if path.ends_with("/refunds") {
            if method == "GET" {
                serde_json::from_value::<reservations::RefundList>(reply.body.clone()).is_ok()
            } else {
                serde_json::from_value::<reservations::RefundReceiptResponse>(reply.body.clone())
                    .is_ok()
            }
        } else if path.ends_with("/fulfillment") {
            if method == "GET" {
                serde_json::from_value::<sales::FulfillmentHistory>(reply.body.clone()).is_ok()
            } else {
                serde_json::from_value::<sales::FulfillmentEventResponse>(reply.body.clone())
                    .is_ok()
            }
        } else if method == "GET" && path.ends_with("/orders") {
            if reservation {
                serde_json::from_value::<reservations::ReservationList>(reply.body.clone()).is_ok()
            } else {
                serde_json::from_value::<sales::OrderList>(reply.body.clone()).is_ok()
            }
        } else if reservation || path.ends_with("/confirm") || path.ends_with("/cancel") {
            serde_json::from_value::<reservations::ReservationResponse>(reply.body.clone()).is_ok()
        } else {
            serde_json::from_value::<sales::SaleResponse>(reply.body.clone()).is_ok()
        }
    } else if path.ends_with("/variants") && method == "GET" {
        serde_json::from_value::<catalog::VariantList>(reply.body.clone()).is_ok()
    } else if matches!(path.split('/').nth(4), Some("products" | "variants")) {
        serde_json::from_value::<catalog::VariantResponse>(reply.body.clone()).is_ok()
    } else {
        serde_json::from_value::<TenantResponse>(reply.body.clone()).is_ok()
    };
    assert!(
        valid,
        "Respuesta HTTP no cumple DTO público; contenido omitido"
    );
    assert!(reply
        .headers
        .to_ascii_lowercase()
        .contains("cache-control: no-store"));
    assert!(reply
        .headers
        .to_ascii_lowercase()
        .contains("content-type: application/json"));
}
impl Browser {
    pub fn call(&mut self, method: &str, path: &str, body: Option<Value>) -> Reply {
        self.custom(method, path, body, true, Some(ORIGIN))
    }
    pub fn custom(
        &mut self,
        method: &str,
        path: &str,
        body: Option<Value>,
        csrf: bool,
        origin: Option<&str>,
    ) -> Reply {
        let mut headers = vec![("Content-Type", "application/json".into())];
        if !self.cookies.is_empty() {
            headers.push((
                "Cookie",
                self.cookies
                    .iter()
                    .map(|(k, v)| format!("{k}={v}"))
                    .collect::<Vec<_>>()
                    .join("; "),
            ));
        }
        if let Some(origin) = origin {
            headers.push(("Origin", origin.into()));
        }
        if csrf {
            headers.push(("X-CSRF-Token", self.csrf.clone()));
        }
        let reply = request(&format!("{ORIGIN}{path}"), method, &headers, body.as_ref());
        self.accept(&reply);
        reply
    }
    pub fn accept(&mut self, reply: &Reply) {
        for line in reply.headers.lines() {
            let Some((name, value)) = line.split_once(':') else {
                continue;
            };
            if name.eq_ignore_ascii_case("set-cookie") {
                let (name, value) = value
                    .trim()
                    .split(';')
                    .next()
                    .unwrap()
                    .split_once('=')
                    .unwrap();
                if value.is_empty() {
                    self.cookies.remove(name);
                } else {
                    self.cookies.insert(name.into(), value.into());
                }
            }
            if name.eq_ignore_ascii_case("x-csrf-token") {
                self.csrf = value.trim().into();
            }
        }
    }
    pub fn bootstrap(&mut self) {
        assert_eq!(self.call("GET", "/v1/auth/session", None).status, 200);
        assert!(!self.csrf.is_empty());
    }
}

#[allow(dead_code)] // No todos los escenarios crean cuentas.
pub fn signup(browser: &mut Browser) -> (String, String, uuid::Uuid) {
    let email = format!("foundation-{}@example.test", uuid::Uuid::new_v4().simple());
    let password = format!("Local-{}-aA1!", uuid::Uuid::new_v4().simple());
    browser.bootstrap();
    let reply = browser.call(
        "POST",
        "/v1/auth/signup",
        Some(serde_json::json!({"email": email, "password": password})),
    );
    assert_eq!(
        reply.status,
        202,
        "{}",
        reply.body["message"]
            .as_str()
            .unwrap_or("Error público sin mensaje")
    );
    let mut code = None;
    let start = std::time::Instant::now();
    while start.elapsed().as_secs() < 15 {
        let mailpit = std::env::var("LIVEVENTAS_TEST_MAILPIT_URL")
            .unwrap_or_else(|_| "http://127.0.0.1:54324".into());
        let url = format!("{mailpit}/api/v1/search?query=to:{email}");
        let result = request(&url, "GET", &[], None);
        if let Some(messages) = result.body["messages"].as_array() {
            for message in messages {
                let id = message["ID"].as_str().unwrap();
                let message = request(&format!("{mailpit}/api/v1/message/{id}"), "GET", &[], None);
                if let Some(html) = message.body["HTML"].as_str() {
                    if let Some((_, suffix)) = html.split_once("data-code=\"") {
                        code = suffix.split('"').next().map(str::to_owned);
                    }
                }
            }
        }
        if code.is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    let code = code.expect("Código real no recibido en Mailpit; revisar plantilla local y reiniciar stack sin borrar volúmenes");
    let reply = browser.call(
        "POST",
        "/v1/auth/confirm",
        Some(serde_json::json!({"email": email, "code": code})),
    );
    assert_eq!(reply.status, 200, "Confirmación real requerida");
    let id = uuid::Uuid::parse_str(reply.body["user_id"].as_str().unwrap()).unwrap();
    (email, password, id)
}

#[allow(dead_code)] // Compartido por binarios de integración con escenarios distintos.
pub fn fixture_plan(tenant: uuid::Uuid) {
    let container = std::env::var("LIVEVENTAS_TEST_DB_CONTAINER")
        .unwrap_or_else(|_| "supabase_db_liveventas-foundation-local".into());
    // Solo tenant del usuario sintético creado por esta suite; jamás API privilegiada.
    let sql = format!("BEGIN; INSERT INTO liveventas_private.plans VALUES('TEST_TWO_MEMBERS',0,20,30,2) ON CONFLICT DO NOTHING; UPDATE liveventas_private.subscriptions s SET plan_code='TEST_TWO_MEMBERS' FROM liveventas_private.tenants t,auth.users u WHERE s.tenant_id=t.id AND t.created_by=u.id AND t.id='{tenant}' AND u.email ~ '^foundation-[0-9a-f]{{32}}@example\\.test$'; COMMIT;\n");
    let mut child = Command::new("docker")
        .args([
            "exec",
            "-i",
            &container,
            "psql",
            "-U",
            "supabase_admin",
            "-d",
            "postgres",
            "-X",
            "-A",
            "-t",
            "-v",
            "ON_ERROR_STOP=1",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(sql.as_bytes())
        .unwrap();
    assert!(
        child.wait().unwrap().success(),
        "Fixture de capacidad falló"
    );
}

#[allow(dead_code)] // Solo el escenario API de revocación necesita esta fixture.
pub fn fixture_deactivate(tenant: uuid::Uuid, member: uuid::Uuid) {
    let container = std::env::var("LIVEVENTAS_TEST_DB_CONTAINER")
        .unwrap_or_else(|_| "supabase_db_liveventas-foundation-local".into());
    let sql=format!("BEGIN; WITH removed AS (UPDATE liveventas_private.memberships m SET status='INACTIVE' FROM liveventas_private.tenants t,auth.users u WHERE m.tenant_id=t.id AND t.created_by=u.id AND t.id='{tenant}' AND m.user_id='{member}' AND m.role='SELLER' AND m.status='ACTIVE' AND u.email ~ '^foundation-[0-9a-f]{{32}}@example\\.test$' RETURNING m.tenant_id) UPDATE liveventas_private.member_capacity c SET active_members=active_members-1 FROM removed WHERE c.tenant_id=removed.tenant_id; COMMIT;\n");
    let mut child = Command::new("docker")
        .args([
            "exec",
            "-i",
            &container,
            "psql",
            "-U",
            "supabase_admin",
            "-d",
            "postgres",
            "-X",
            "-A",
            "-t",
            "-v",
            "ON_ERROR_STOP=1",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(sql.as_bytes())
        .unwrap();
    assert!(
        child.wait().unwrap().success(),
        "Fixture de revocación falló"
    );
}

#[allow(dead_code)] // Las suites HTTPS y Chrome de reservas vencen sus propias fixtures.
pub fn fixture_expire(tenant: uuid::Uuid, first: uuid::Uuid, second: uuid::Uuid) {
    let sql = format!(
        "WITH expired AS (
           UPDATE liveventas_private.orders o
           SET created_at=clock_timestamp()-interval '2 hours',expires_at=clock_timestamp()-interval '1 hour'
           FROM liveventas_private.tenants t,auth.users u
           WHERE o.tenant_id=t.id AND t.created_by=u.id AND t.id='{tenant}'
             AND o.id IN ('{first}','{second}') AND o.kind='RESERVATION' AND o.commercial_status='HELD'
             AND u.email ~ '^foundation-[0-9a-f]{{32}}@example\\.test$'
           RETURNING o.id
         ) SELECT count(*) FROM expired"
    );
    assert_eq!(synthetic_fixture_query(&sql).trim(), "2");
}

#[allow(dead_code)] // La suite Chrome coteja el historial de su propia tienda sintética.
pub fn fixture_reservation_audit(tenant: uuid::Uuid) -> Value {
    let sql = format!(
        "SELECT coalesce(jsonb_object_agg(event_type,total),'{{}}'::jsonb)
         FROM (
           SELECT a.event_type,count(*) AS total
           FROM liveventas_private.audit_events a
           JOIN liveventas_private.tenants t ON t.id=a.tenant_id
           JOIN auth.users u ON u.id=t.created_by
           WHERE t.id='{tenant}' AND u.email ~ '^foundation-[0-9a-f]{{32}}@example\\.test$'
           GROUP BY a.event_type
         ) events"
    );
    serde_json::from_str(&synthetic_fixture_query(&sql)).unwrap()
}

#[allow(dead_code)] // Solo la suite HTTPS de tiendas necesita períodos sintéticos.
pub fn fixture_subscription_period(tenant: uuid::Uuid, expired: bool) {
    let (plan, starts, ends) = if expired {
        (
            "BUSINESS",
            "now()-interval '2 hours'",
            "now()-interval '1 hour'",
        )
    } else {
        ("PRO", "now()-interval '1 day'", "now()+interval '1 day'")
    };
    let sql = format!(
        "WITH seeded AS (
            INSERT INTO liveventas_private.subscription_periods(tenant_id,plan_code,starts_at,ends_at)
            SELECT t.id,'{plan}',{starts},{ends} FROM liveventas_private.tenants t
            JOIN auth.users u ON u.id=t.created_by
            WHERE t.id='{tenant}' AND u.email ~ '^foundation-[0-9a-f]{{32}}@example\\.test$'
            RETURNING tenant_id
         ) SELECT count(*) FROM seeded"
    );
    assert_eq!(synthetic_fixture_query(&sql).trim(), "1");
}

#[allow(dead_code)] // Solo se usa en la suite de operador.
pub fn fixture_operator(user: uuid::Uuid, factor: Option<uuid::Uuid>) {
    let status = if factor.is_some() {
        "ACTIVE"
    } else {
        "INACTIVE"
    };
    let factor = factor.map(|id| id.to_string()).unwrap_or_default();
    let sql = include_str!("../../../../xtask/sql/operator_access.sql");
    let output = synthetic_fixture_query(&format!(
        "BEGIN;\n\\set operator_user {user}\n\\set operator_status {status}\n\\set operator_factor '{factor}'\n{sql}\nCOMMIT;\n"
    ));
    assert!(output.lines().any(|line| line == "1"));
}

#[allow(dead_code)] // El simulacro toma el día de Lima y las sentencias del rol comercial.
pub fn pilot_metrics() -> (String, u64) {
    let metrics = synthetic_fixture_query(
        "SELECT to_char(statement_timestamp() AT TIME ZONE 'America/Lima','YYYY-MM-DD') || '|' ||
           coalesce(sum(calls),0)
         FROM extensions.pg_stat_statements
         WHERE userid=(SELECT oid FROM pg_roles WHERE rolname='liveventas_runtime')
           AND dbid=(SELECT oid FROM pg_database WHERE datname=current_database());",
    );
    let (day, calls) = metrics
        .trim()
        .split_once('|')
        .expect("Métricas del simulacro");
    (
        day.into(),
        calls.parse().expect("Contador SQL del rol comercial"),
    )
}

fn synthetic_fixture_query(sql: &str) -> String {
    let container = std::env::var("LIVEVENTAS_TEST_DB_CONTAINER")
        .unwrap_or_else(|_| "supabase_db_liveventas-foundation-local".into());
    assert!(
        container == "supabase_db_liveventas-foundation-local"
            || container
                .strip_prefix("supabase_db_liveventas-clean-")
                .is_some_and(
                    |suffix| suffix.len() == 8 && suffix.bytes().all(|b| b.is_ascii_hexdigit())
                )
    );
    let mut child = Command::new("docker")
        .args([
            "exec",
            "-i",
            &container,
            "psql",
            "-U",
            "supabase_admin",
            "-d",
            "postgres",
            "-X",
            "-At",
            "-v",
            "ON_ERROR_STOP=1",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(sql.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "Consulta de fixture sintética falló"
    );
    String::from_utf8(output.stdout).unwrap()
}
