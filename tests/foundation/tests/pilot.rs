//! Simulacro acotado sobre un stack nuevo con Mailpit y datos sintéticos.
mod support;

use serde_json::{json, Value};
use std::{
    collections::BTreeSet,
    sync::Barrier,
    time::{Duration, Instant},
};
use support::{Browser, RawReply, Reply, ORIGIN};
use uuid::Uuid;

const CLIENTS: usize = 4;
const ORDERS_PER_CLIENT: usize = 8;
const ORDERS: usize = CLIENTS * ORDERS_PER_CLIENT;
const PRICE_MINOR: i64 = 4900;

fn cookie(browser: &Browser) -> String {
    browser
        .cookies
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join("; ")
}

fn post(browser: &Browser, path: &str, data: &Value, key: Uuid) -> Reply {
    support::request(
        &format!("{ORIGIN}{path}"),
        "POST",
        &[
            ("Cookie", cookie(browser)),
            ("Origin", ORIGIN.into()),
            ("Content-Type", "application/json".into()),
            ("X-CSRF-Token", browser.csrf.clone()),
            ("Idempotency-Key", key.to_string()),
        ],
        Some(data),
    )
}

fn created(browser: &Browser, path: &str, data: &Value) -> Value {
    let reply = post(browser, path, data, Uuid::new_v4());
    assert_eq!(reply.status, 201, "{}", reply.body["code"]);
    reply.body
}

fn csv(browser: &Browser, path: &str) -> RawReply {
    support::request_raw(
        &format!("{ORIGIN}{path}"),
        "GET",
        &[("Cookie", cookie(browser))],
        None,
    )
}

fn header<'a>(reply: &'a RawReply, name: &str) -> Option<&'a str> {
    reply
        .headers
        .lines()
        .filter_map(|line| line.split_once(':'))
        .find_map(|(key, value)| key.eq_ignore_ascii_case(name).then(|| value.trim()))
}

fn mail_count(email: &str) -> usize {
    let reply = support::request(
        &format!("http://127.0.0.1:54334/api/v1/search?query=to:{email}"),
        "GET",
        &[],
        None,
    );
    assert_eq!(reply.status, 200);
    reply.body["messages"].as_array().map_or(0, Vec::len)
}

fn measured_post(browser: &Browser, path: &str, payload: &Value, key: Uuid) -> (Reply, Duration) {
    let start = Instant::now();
    let reply = post(browser, path, payload, key);
    assert_eq!(reply.status, 201, "{}", reply.body["code"]);
    (reply, start.elapsed())
}

#[test]
fn pilot_sells_under_load_exports_scoped_csv_and_revokes_access() {
    let stack = std::env::var("LIVEVENTAS_TEST_DB_CONTAINER")
        .expect("Ejecutar cargo xtask verify-clean-foundation");
    assert!(stack
        .strip_prefix("supabase_db_liveventas-clean-")
        .is_some_and(
            |suffix| suffix.len() == 8 && suffix.bytes().all(|byte| byte.is_ascii_hexdigit())
        ));
    assert_eq!(
        std::env::var("LIVEVENTAS_TEST_MAILPIT_URL").as_deref(),
        Ok("http://127.0.0.1:54334")
    );

    let mut owner = Browser::default();
    let mut seller = Browser::default();
    let mut foreign = Browser::default();
    support::signup(&mut owner);
    let (seller_email, _, seller_id) = support::signup(&mut seller);
    support::signup(&mut foreign);
    let confirmed_mail = mail_count(&seller_email);
    assert_eq!(confirmed_mail, 1);
    let shop = created(&owner, "/v1/tenants", &json!({"name":"Simulacro piloto"}));
    let tenant: Uuid = serde_json::from_value(shop["id"].clone()).unwrap();
    support::fixture_subscription_period(tenant, false);
    let root = format!("/v1/tenants/{tenant}");
    let members = format!("{root}/memberships");
    let membership = created(&owner, &members, &json!({"user_id":seller_id}));
    assert_eq!(membership["role"], "SELLER");
    assert_eq!(mail_count(&seller_email), confirmed_mail);
    let sku = created(
        &owner,
        &format!("{root}/products"),
        &json!({
            "name":"Producto del simulacro",
            "variant":{"sku":"PILOTO","size":"M","color":"Azul","price_minor":PRICE_MINOR}
        }),
    );
    let variant = sku["id"].as_str().unwrap();
    created(
        &owner,
        &format!("{root}/variants/{variant}/adjustments"),
        &json!({
            "delta_on_hand": ORDERS, "reason":"Stock para simulacro"
        }),
    );
    let buyer = created(
        &owner,
        &format!("{root}/customers"),
        &json!({"handle":"@comprador-piloto","channel":"MANUAL"}),
    );
    let payload = json!({"customer_id":buyer["id"], "items":[{"variant_id":variant,"qty":1}]});
    let receipt = json!({"method":"EFECTIVO","amount_minor":PRICE_MINOR});
    let orders = format!("{root}/orders");
    let gate = Barrier::new(CLIENTS);
    let (first_day, sql_before) = support::pilot_metrics();
    let load_started = Instant::now();
    let stats = std::thread::scope(|scope| {
        let handles: Vec<_> = [&owner, &seller, &owner, &seller]
            .into_iter()
            .map(|browser| {
                let (gate, orders, payload, receipt) = (&gate, &orders, &payload, &receipt);
                scope.spawn(move || {
                    let mut samples = Vec::new();
                    let mut ids = Vec::new();
                    gate.wait();
                    for iteration in 0..ORDERS_PER_CLIENT {
                        let key = Uuid::new_v4();
                        let (sale, elapsed) = measured_post(browser, orders, payload, key);
                        samples.push(elapsed);
                        let id = sale.body["order"]["id"].as_str().unwrap().to_owned();
                        if iteration == 0 {
                            let (retry, elapsed) = measured_post(browser, orders, payload, key);
                            assert_eq!(retry.body, sale.body);
                            samples.push(elapsed);
                        }
                        if iteration % 2 == 0 {
                            let path = format!("{orders}/{id}/payments");
                            let (_, elapsed) =
                                measured_post(browser, &path, receipt, Uuid::new_v4());
                            samples.push(elapsed);
                        }
                        ids.push(id);
                    }
                    (ids, samples)
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|handle| handle.join().unwrap())
            .collect::<Vec<_>>()
    });
    let load_ms = load_started.elapsed().as_millis();
    let (last_day, sql_after) = support::pilot_metrics();
    let sql_calls = sql_after
        .checked_sub(sql_before)
        .expect("Contador SQL estable durante la carga");
    assert!(
        sql_calls >= 52,
        "PostgreSQL debe contabilizar las consultas del rol comercial"
    );
    let ids: BTreeSet<_> = stats
        .iter()
        .flat_map(|(ids, _)| ids.iter())
        .map(String::as_str)
        .collect();
    let mut samples: Vec<_> = stats
        .iter()
        .flat_map(|(_, samples)| samples.iter().copied())
        .collect();
    samples.sort_unstable();
    assert_eq!(samples.len(), 52);
    assert_eq!(ids.len(), ORDERS);
    let p95 = samples[(samples.len() * 95).div_ceil(100) - 1];
    assert!(
        p95 <= Duration::from_secs(3),
        "p95 local por encima de 3 s: {p95:?}"
    );
    println!(
        "Carga HTTPS: {CLIENTS} clientes, {ORDERS} ventas, 4 reintentos, 16 cobros, {} mutaciones en {load_ms} ms, p50 {} ms, p95 {} ms, máx {} ms, {sql_calls} sentencias/controles PostgreSQL.",
        samples.len(), samples[samples.len().div_ceil(2) - 1].as_millis(),
        p95.as_millis(), samples.last().unwrap().as_millis()
    );

    let stock = owner.call("GET", &format!("{root}/variants?q=PILOTO"), None);
    assert_eq!(stock.status, 200);
    assert_eq!(stock.body["items"][0]["on_hand"], 0);
    assert_eq!(stock.body["items"][0]["reserved"], 0);
    let list = owner.call("GET", &format!("{orders}?limit=50"), None);
    assert_eq!(list.status, 200);
    assert_eq!(list.body["items"].as_array().unwrap().len(), ORDERS);
    if first_day.get(..7) == last_day.get(..7) {
        assert_eq!(list.body["quota"]["used"], ORDERS);
    }

    let mut exported = BTreeSet::new();
    let mut bytes = 0;
    let mut pages = 0;
    let mut paid = 0;
    for day in BTreeSet::from([first_day.as_str(), last_day.as_str()]) {
        let mut next = None;
        loop {
            let base = format!("{orders}/export?limit=10&day={day}");
            let path = match next.as_deref() {
                Some(cursor) => format!("{base}&cursor={cursor}"),
                None => base,
            };
            let reply = csv(&seller, &path);
            assert_eq!(reply.status, 200);
            assert_eq!(header(&reply, "Cache-Control"), Some("no-store"));
            assert_eq!(
                header(&reply, "Content-Type"),
                Some("text/csv; charset=utf-8")
            );
            assert_eq!(header(&reply, "X-Report-Day"), Some(day));
            bytes += reply.body.len();
            pages += 1;
            assert!(
                pages <= ORDERS.div_ceil(10) + 1,
                "Paginación CSV fuera del volumen esperado"
            );
            for line in reply.body.lines().skip(1) {
                let (id, _) = line.split_once(',').expect("Fila CSV");
                assert!(ids.contains(id) && exported.insert(id.to_owned()));
                assert!(line.contains("\"'@comprador-piloto\""));
                if line.ends_with(",PEN,4900,4900,0") {
                    paid += 1;
                } else {
                    assert!(line.ends_with(",PEN,4900,0,4900"));
                }
            }
            next = header(&reply, "X-Next-Cursor").map(str::to_owned);
            if next.is_none() {
                break;
            }
        }
    }
    assert_eq!(exported.len(), ORDERS);
    assert_eq!(paid, ORDERS / 2);
    let export = format!("{orders}/export");
    assert_eq!(foreign.call("GET", &export, None).status, 404);
    support::fixture_deactivate(tenant, seller_id);
    assert_eq!(seller.call("GET", &export, None).status, 404);
    assert_eq!(
        seller.call("GET", "/v1/auth/session", None).body["authenticated"],
        true
    );
    assert_eq!(csv(&owner, &export).status, 200);
    println!("Exportación: {ORDERS} filas, {pages} páginas, {bytes} bytes de CSV, 16 cobros. Correo confirmado por Mailpit y revocación de SELLER verificadas.");
}
