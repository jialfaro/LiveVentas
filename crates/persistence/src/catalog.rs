//! Escrituras de catálogo atómicas con RLS, cuota serializada e idempotencia.
use liveventas_application::{catalog::*, StoreError, StoreResult};
use liveventas_domain::{
    inventory::{InventoryBalance, InventoryError},
    Uuid,
};
use sha2::{Digest, Sha256};
use tokio_postgres::{types::Type, Client, Row, Transaction};

pub struct PgCatalog<'a> {
    client: &'a mut Client,
    #[cfg(feature = "test-support")]
    fail_after_write: bool,
}
impl<'a> PgCatalog<'a> {
    pub fn new(client: &'a mut Client) -> Self {
        Self {
            client,
            #[cfg(feature = "test-support")]
            fail_after_write: false,
        }
    }
    #[cfg(feature = "test-support")]
    pub fn fail_after_write(mut self) -> Self {
        self.fail_after_write = true;
        self
    }
}
fn db(error: tokio_postgres::Error) -> StoreError {
    match error.code().map(|c| c.code()) {
        Some("23505") => StoreError::Conflict,
        Some("23503" | "23514") => StoreError::Invalid,
        Some("42501") => StoreError::Forbidden,
        _ => StoreError::Unavailable,
    }
}
fn digest(fields: &[&str]) -> [u8; 32] {
    let mut hash = Sha256::new();
    for field in fields {
        hash.update((field.len() as u64).to_be_bytes());
        hash.update(field.as_bytes());
    }
    hash.finalize().into()
}
fn canonical(fields: &[&str]) -> String {
    digest(fields).iter().map(|b| format!("{b:02x}")).collect()
}
async fn lock(tx: &Transaction<'_>, fields: &[&str]) -> StoreResult<()> {
    let key = i64::from_be_bytes(
        digest(fields)[..8]
            .try_into()
            .map_err(|_| StoreError::Unavailable)?,
    );
    tx.query_typed("SELECT pg_advisory_xact_lock($1)", &[(&key, Type::INT8)])
        .await
        .map_err(db)?;
    Ok(())
}
fn id(row: &Row, column: &str) -> StoreResult<Uuid> {
    Uuid::parse_str(row.get::<_, &str>(column)).map_err(|_| StoreError::Unavailable)
}
fn balance(row: &Row) -> StoreResult<InventoryBalance> {
    InventoryBalance::new(row.get("on_hand"), row.get("reserved"))
        .map_err(|_| StoreError::Unavailable)
}
fn variant(row: &Row) -> StoreResult<VariantView> {
    Ok(VariantView {
        id: id(row, "variant_id")?,
        product_id: id(row, "product_id")?,
        product_name: row.get("product_name"),
        sku: row.get("sku"),
        size: row.get("size"),
        color: row.get("color"),
        price_minor: row.get("price_minor"),
        active: row.get("active"),
        balance: balance(row)?,
        created_at: row.get("result_created_at"),
    })
}
fn movement(row: &Row) -> StoreResult<MovementView> {
    Ok(MovementView {
        id: id(row, "movement_id")?,
        variant_id: id(row, "variant_id")?,
        delta_on_hand: row.get("delta_on_hand"),
        reason: row.get("reason"),
        actor_id: id(row, "actor_id")?,
        balance: balance(row)?,
        created_at: row.get("result_created_at"),
    })
}
fn customer(row: &Row) -> StoreResult<CustomerView> {
    Ok(CustomerView {
        id: id(row, "customer_id")?,
        channel: row.get("channel"),
        handle: row.get("handle"),
        name: row.get("name"),
        contact: row.get("contact"),
        created_at: row.get("result_created_at"),
    })
}
async fn begin<'a>(
    client: &'a mut Client,
    actor: CatalogActor,
    operation: &str,
    hash: &str,
) -> StoreResult<(Transaction<'a>, Option<Row>)> {
    let tx = crate::begin_identity(client, actor.user)
        .await
        .map_err(db)?;
    tx.batch_execute("SET LOCAL statement_timeout='5s'; SET LOCAL lock_timeout='3s';")
        .await
        .map_err(db)?;
    lock(
        &tx,
        &[
            "catalog-request",
            &actor.tenant.to_string(),
            &actor.user.to_string(),
            operation,
            &actor.key.to_string(),
        ],
    )
    .await?;
    let rows=tx.query_typed("SELECT role FROM liveventas_private.memberships WHERE tenant_id=$1::uuid AND user_id=$2::uuid AND status='ACTIVE'",&[(&actor.tenant.to_string(),Type::TEXT),(&actor.user.to_string(),Type::TEXT)]).await.map_err(db)?;
    let own = rows.first().ok_or(StoreError::NotFound)?;
    let role = own.get::<_, &str>(0);
    if role != "OWNER" && !(role == "SELLER" && operation == "CREATE_CUSTOMER") {
        return Err(StoreError::Forbidden);
    }
    let rows = tx.query_typed(
        r#"SELECT request_hash,product_id::text,variant_id::text,movement_id::text,actor_id::text,
                  product_name,sku,size,color,price_minor,active,on_hand,reserved,delta_on_hand,reason,
                  customer_id::text,customer_channel AS channel, customer_handle AS handle,
                  customer_name AS name, customer_contact AS contact,
                  to_char(result_created_at AT TIME ZONE 'UTC','YYYY-MM-DD"T"HH24:MI:SS.US"Z"') AS result_created_at
           FROM liveventas_private.catalog_requests
           WHERE tenant_id=$1::uuid AND actor_id=$2::uuid AND operation=$3 AND key=$4::uuid"#,
        &[
            (&actor.tenant.to_string(), Type::TEXT), (&actor.user.to_string(), Type::TEXT),
            (&operation, Type::TEXT), (&actor.key.to_string(), Type::TEXT),
        ],
    ).await.map_err(db)?;
    let prior = rows.into_iter().next();
    if prior
        .as_ref()
        .is_some_and(|r| r.get::<_, &str>("request_hash") != hash)
    {
        return Err(StoreError::Conflict);
    }
    Ok((tx, prior))
}
async fn capacity(tx: &Transaction<'_>, tenant: Uuid) -> StoreResult<()> {
    lock(tx, &["catalog-capacity", &tenant.to_string()]).await?;
    let rows=tx.query_typed("SELECT p.max_variants,(SELECT count(*) FROM liveventas_private.variants v WHERE v.tenant_id=s.tenant_id AND v.active) AS used FROM liveventas_private.subscriptions s JOIN liveventas_private.plans p ON p.code=s.plan_code WHERE s.tenant_id=$1::uuid AND s.status='ACTIVE'",&[(&tenant.to_string(),Type::TEXT)]).await.map_err(db)?;
    let row = rows.first().ok_or(StoreError::NotFound)?;
    if row.get::<_, i64>("used") >= i64::from(row.get::<_, i32>("max_variants")) {
        return Err(StoreError::Capacity);
    }
    Ok(())
}
const SELECT_VARIANT: &str = r#"SELECT v.id::text AS variant_id,p.id::text AS product_id,
    p.name AS product_name,v.sku,v.size,v.color,v.price_minor,v.active,i.on_hand,i.reserved,
    to_char(v.created_at AT TIME ZONE 'UTC','YYYY-MM-DD"T"HH24:MI:SS.US"Z"') AS result_created_at
    FROM liveventas_private.variants v
    JOIN liveventas_private.products p ON p.tenant_id=v.tenant_id AND p.id=v.product_id
    JOIN liveventas_private.inventory i ON i.tenant_id=v.tenant_id AND i.variant_id=v.id"#;

async fn get_variant(
    tx: &Transaction<'_>,
    tenant: Uuid,
    id: Uuid,
    for_share: bool,
) -> StoreResult<VariantView> {
    let query = format!(
        "{SELECT_VARIANT} WHERE v.tenant_id=$1::uuid AND v.id=$2::uuid {}",
        if for_share { "FOR SHARE OF v" } else { "" }
    );
    let rows = tx
        .query_typed(
            &query,
            &[
                (&tenant.to_string(), Type::TEXT),
                (&id.to_string(), Type::TEXT),
            ],
        )
        .await
        .map_err(db)?;
    variant(rows.first().ok_or(StoreError::NotFound)?)
}

async fn read_catalog(
    client: &mut Client,
    user: Uuid,
    tenant: Uuid,
) -> StoreResult<Transaction<'_>> {
    // Visibilidad, cuota y filas de una página comparten un snapshot.
    let tx = client
        .build_transaction()
        .isolation_level(tokio_postgres::IsolationLevel::RepeatableRead)
        .read_only(true)
        .start()
        .await
        .map_err(db)?;
    tx.batch_execute("SET LOCAL statement_timeout='5s'; SET LOCAL lock_timeout='3s';")
        .await
        .map_err(db)?;
    crate::set_identity(&tx, user).await.map_err(db)?;
    let member = tx
        .query_typed(
            "SELECT 1 FROM liveventas_private.memberships
         WHERE tenant_id=$1::uuid AND user_id=$2::uuid AND status='ACTIVE'",
            &[
                (&tenant.to_string(), Type::TEXT),
                (&user.to_string(), Type::TEXT),
            ],
        )
        .await
        .map_err(db)?;
    if member.is_empty() {
        return Err(StoreError::NotFound);
    }
    Ok(tx)
}

fn search_pattern(query: &str) -> String {
    let mut pattern = String::from("%");
    for ch in query.chars() {
        if matches!(ch, '%' | '_' | '!') {
            pattern.push('!');
        }
        pattern.push(ch);
    }
    pattern.push('%');
    pattern
}
async fn audit(tx: &Transaction<'_>, actor: CatalogActor, event: &str) -> StoreResult<()> {
    tx.query_typed("INSERT INTO liveventas_private.audit_events(id,tenant_id,actor_id,event_type,request_id) VALUES($1::uuid,$2::uuid,$3::uuid,$4,$1::uuid)",&[(&actor.request_id.to_string(),Type::TEXT),(&actor.tenant.to_string(),Type::TEXT),(&actor.user.to_string(),Type::TEXT),(&event,Type::TEXT)]).await.map_err(db)?;
    Ok(())
}
async fn remember_variant(
    tx: &Transaction<'_>,
    actor: CatalogActor,
    operation: &str,
    hash: &str,
    result: &VariantView,
) -> StoreResult<()> {
    let status = if operation == "SET_VARIANT_ACTIVE" {
        200i32
    } else {
        201
    };
    tx.query_typed("INSERT INTO liveventas_private.catalog_requests(tenant_id,actor_id,operation,key,request_hash,response_code,product_id,variant_id,product_name,sku,size,color,price_minor,active,on_hand,reserved,result_created_at) VALUES($1::uuid,$2::uuid,$3,$4::uuid,$5,$6,$7::uuid,$8::uuid,$9,$10,$11,$12,$13,$14,$15,$16,$17::timestamptz)",&[(&actor.tenant.to_string(),Type::TEXT),(&actor.user.to_string(),Type::TEXT),(&operation,Type::TEXT),(&actor.key.to_string(),Type::TEXT),(&hash,Type::TEXT),(&status,Type::INT4),(&result.product_id.to_string(),Type::TEXT),(&result.id.to_string(),Type::TEXT),(&result.product_name,Type::TEXT),(&result.sku,Type::TEXT),(&result.size,Type::TEXT),(&result.color,Type::TEXT),(&result.price_minor,Type::INT8),(&result.active,Type::BOOL),(&result.balance.on_hand(),Type::INT8),(&result.balance.reserved(),Type::INT8),(&result.created_at,Type::TEXT)]).await.map_err(db)?;
    Ok(())
}
impl CatalogStore for PgCatalog<'_> {
    async fn create_customer(&mut self, command: CreateCustomer) -> StoreResult<CustomerView> {
        let data = command.input;
        let channel = data.channel().as_str();
        let handle = data.handle();
        let name = data.name();
        let contact = data.contact();
        let hash = canonical(&[channel, handle, name.unwrap_or(""), contact.unwrap_or("")]);
        let op = "CREATE_CUSTOMER";
        let actor = command.actor;
        let (tx, prior) = begin(self.client, actor, op, &hash).await?;
        if let Some(row) = prior {
            let result = customer(&row)?;
            tx.commit().await.map_err(db)?;
            return Ok(result);
        }
        let rows = tx.query_typed(
            r#"INSERT INTO liveventas_private.customers(id,tenant_id,channel,handle,name,contact)
               VALUES($1::uuid,$2::uuid,$3,$4,$5,$6)
               RETURNING id::text AS customer_id,channel,handle,name,contact,
                  to_char(created_at AT TIME ZONE 'UTC','YYYY-MM-DD"T"HH24:MI:SS.US"Z"') AS result_created_at"#,
            &[
                (&command.id.to_string(), Type::TEXT), (&actor.tenant.to_string(), Type::TEXT),
                (&channel, Type::TEXT), (&handle, Type::TEXT), (&name, Type::TEXT), (&contact, Type::TEXT),
            ],
        ).await.map_err(db)?;
        let result = customer(rows.first().ok_or(StoreError::Unavailable)?)?;
        audit(&tx, actor, op).await?;
        tx.query_typed(
            "INSERT INTO liveventas_private.catalog_requests(
                tenant_id,actor_id,operation,key,request_hash,response_code,customer_id,
                customer_channel,customer_handle,customer_name,customer_contact,result_created_at)
             VALUES($1::uuid,$2::uuid,'CREATE_CUSTOMER',$3::uuid,$4,201,$5::uuid,$6,$7,$8,$9,$10::timestamptz)",
            &[
                (&actor.tenant.to_string(), Type::TEXT), (&actor.user.to_string(), Type::TEXT),
                (&actor.key.to_string(), Type::TEXT), (&hash, Type::TEXT),
                (&result.id.to_string(), Type::TEXT), (&channel, Type::TEXT), (&handle, Type::TEXT),
                (&name, Type::TEXT), (&contact, Type::TEXT), (&result.created_at, Type::TEXT),
            ],
        ).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(result)
    }

    async fn list_customers(
        &mut self,
        user: Uuid,
        tenant: Uuid,
        search: CustomerSearch,
    ) -> StoreResult<Vec<CustomerView>> {
        if !(1..=51).contains(&search.page.limit) {
            return Err(StoreError::Invalid);
        }
        let (value, exact) = match search.filter {
            CustomerFilter::Contains(query) => {
                if query.chars().count() > 120 || query.chars().any(char::is_control) {
                    return Err(StoreError::Invalid);
                }
                (search_pattern(&query.to_lowercase()), false)
            }
            CustomerFilter::Exact(handle) => (
                liveventas_domain::customers::normalize_handle(&handle)
                    .map_err(|_| StoreError::Invalid)?,
                true,
            ),
        };
        let tx = read_catalog(self.client, user, tenant).await?;
        let rows = tx.query_typed(
            r#"SELECT id::text AS customer_id, channel,handle,name,contact,
                  to_char(created_at AT TIME ZONE 'UTC','YYYY-MM-DD"T"HH24:MI:SS.US"Z"') AS result_created_at
               FROM liveventas_private.customers
               WHERE tenant_id=$1::uuid AND id>$2::uuid AND ($3::text IS NULL OR channel=$3)
                 AND CASE WHEN $4 THEN handle=$5 ELSE handle LIKE $5 ESCAPE '!' END
               ORDER BY id LIMIT $6"#,
            &[
                (&tenant.to_string(), Type::TEXT), (&search.page.after.to_string(), Type::TEXT),
                (&search.channel.map(|channel| channel.as_str()), Type::TEXT),
                (&exact, Type::BOOL), (&value, Type::TEXT), (&search.page.limit, Type::INT8),
            ],
        ).await.map_err(db)?;
        let result = rows.iter().map(customer).collect::<StoreResult<Vec<_>>>()?;
        tx.commit().await.map_err(db)?;
        Ok(result)
    }

    async fn list_variants(
        &mut self,
        user: Uuid,
        tenant: Uuid,
        search: VariantSearch,
    ) -> StoreResult<VariantPage> {
        if !(1..=51).contains(&search.page.limit)
            || search.query.chars().count() > 120
            || search.query.chars().any(char::is_control)
        {
            return Err(StoreError::Invalid);
        }
        let tx = read_catalog(self.client, user, tenant).await?;
        let tenant = tenant.to_string();
        let query = format!(
            "{SELECT_VARIANT}
             WHERE v.tenant_id=$1::uuid AND v.id>$2::uuid AND v.active=$3
               AND (v.sku ILIKE $4 ESCAPE '!' OR p.name ILIKE $4 ESCAPE '!')
             ORDER BY v.id LIMIT $5"
        );
        let rows = tx
            .query_typed(
                &query,
                &[
                    (&tenant, Type::TEXT),
                    (&search.page.after.to_string(), Type::TEXT),
                    (&search.active, Type::BOOL),
                    (&search_pattern(&search.query), Type::TEXT),
                    (&search.page.limit, Type::INT8),
                ],
            )
            .await
            .map_err(db)?;
        let items = rows.iter().map(variant).collect::<StoreResult<Vec<_>>>()?;
        let quota = tx
            .query_typed(
                "SELECT (SELECT count(*) FROM liveventas_private.variants v
                       WHERE v.tenant_id=$1::uuid AND v.active) AS used,
                    coalesce((SELECT p.max_variants FROM liveventas_private.subscriptions s
                       JOIN liveventas_private.plans p ON p.code=s.plan_code
                       WHERE s.tenant_id=$1::uuid AND s.status='ACTIVE'),0) AS max_variants",
                &[(&tenant, Type::TEXT)],
            )
            .await
            .map_err(db)?;
        let quota = quota.first().ok_or(StoreError::Unavailable)?;
        let result = VariantPage {
            items,
            active_variants: quota.get("used"),
            max_variants: quota.get("max_variants"),
        };
        tx.commit().await.map_err(db)?;
        Ok(result)
    }

    async fn list_movements(
        &mut self,
        user: Uuid,
        tenant: Uuid,
        variant: Uuid,
        page: CatalogPage,
    ) -> StoreResult<Vec<MovementView>> {
        if !(1..=51).contains(&page.limit) {
            return Err(StoreError::Invalid);
        }
        let tx = read_catalog(self.client, user, tenant).await?;
        get_variant(&tx, tenant, variant, false).await?;
        let rows = tx.query_typed(
            r#"SELECT id::text AS movement_id,variant_id::text,delta_on_hand,reason,actor_id::text,
                      resulting_on_hand AS on_hand,resulting_reserved AS reserved,
                      to_char(created_at AT TIME ZONE 'UTC','YYYY-MM-DD"T"HH24:MI:SS.US"Z"') AS result_created_at
               FROM liveventas_private.stock_movements
               WHERE tenant_id=$1::uuid AND variant_id=$2::uuid AND id>$3::uuid
               ORDER BY id LIMIT $4"#,
            &[
                (&tenant.to_string(), Type::TEXT),
                (&variant.to_string(), Type::TEXT),
                (&page.after.to_string(), Type::TEXT),
                (&page.limit, Type::INT8),
            ],
        ).await.map_err(db)?;
        let result = rows.iter().map(movement).collect::<StoreResult<Vec<_>>>()?;
        tx.commit().await.map_err(db)?;
        Ok(result)
    }

    async fn create_variant(&mut self, command: CreateVariant) -> StoreResult<VariantView> {
        let (operation, product, payload) = match &command.product {
            ProductTarget::New { id, name } => ("CREATE_PRODUCT", *id, name.as_str().to_string()),
            ProductTarget::Existing { id } => ("ADD_VARIANT", *id, id.to_string()),
        };
        let hash = canonical(&[
            &payload,
            command.input.sku.as_str(),
            command.input.size.as_str(),
            command.input.color.as_str(),
            &command.input.price.get().to_string(),
        ]);
        let (tx, prior) = begin(self.client, command.actor, operation, &hash).await?;
        if let Some(row) = prior {
            let result = variant(&row)?;
            tx.commit().await.map_err(db)?;
            return Ok(result);
        }
        capacity(&tx, command.actor.tenant).await?;
        if let ProductTarget::New { name, .. } = &command.product {
            tx.query_typed("INSERT INTO liveventas_private.products(id,tenant_id,name) VALUES($1::uuid,$2::uuid,$3)",&[(&product.to_string(),Type::TEXT),(&command.actor.tenant.to_string(),Type::TEXT),(&name.as_str(),Type::TEXT)]).await.map_err(db)?;
        } else {
            let rows=tx.query_typed("SELECT id FROM liveventas_private.products WHERE tenant_id=$1::uuid AND id=$2::uuid",&[(&command.actor.tenant.to_string(),Type::TEXT),(&product.to_string(),Type::TEXT)]).await.map_err(db)?;
            if rows.is_empty() {
                return Err(StoreError::NotFound);
            }
        }
        tx.query_typed("INSERT INTO liveventas_private.variants(id,tenant_id,product_id,sku,size,color,price_minor) VALUES($1::uuid,$2::uuid,$3::uuid,$4,$5,$6,$7)",&[(&command.id.to_string(),Type::TEXT),(&command.actor.tenant.to_string(),Type::TEXT),(&product.to_string(),Type::TEXT),(&command.input.sku.as_str(),Type::TEXT),(&command.input.size.as_str(),Type::TEXT),(&command.input.color.as_str(),Type::TEXT),(&command.input.price.get(),Type::INT8)]).await.map_err(db)?;
        tx.query_typed("INSERT INTO liveventas_private.inventory(tenant_id,variant_id) VALUES($1::uuid,$2::uuid)",&[(&command.actor.tenant.to_string(),Type::TEXT),(&command.id.to_string(),Type::TEXT)]).await.map_err(db)?;
        #[cfg(feature = "test-support")]
        if self.fail_after_write {
            return Err(StoreError::Unavailable);
        }
        let result = get_variant(&tx, command.actor.tenant, command.id, false).await?;
        audit(&tx, command.actor, operation).await?;
        remember_variant(&tx, command.actor, operation, &hash, &result).await?;
        tx.commit().await.map_err(db)?;
        Ok(result)
    }
    async fn set_active(&mut self, command: SetVariantActive) -> StoreResult<VariantView> {
        let op = "SET_VARIANT_ACTIVE";
        let hash = canonical(&[
            &command.variant.to_string(),
            if command.active { "true" } else { "false" },
        ]);
        let (tx, prior) = begin(self.client, command.actor, op, &hash).await?;
        if let Some(row) = prior {
            let result = variant(&row)?;
            tx.commit().await.map_err(db)?;
            return Ok(result);
        }
        lock(
            &tx,
            &["catalog-capacity", &command.actor.tenant.to_string()],
        )
        .await?;
        let before = get_variant(&tx, command.actor.tenant, command.variant, false).await?;
        if command.active != before.active {
            if command.active {
                capacity(&tx, command.actor.tenant).await?;
            }
            let rows=tx.query_typed("UPDATE liveventas_private.variants SET active=$3 WHERE tenant_id=$1::uuid AND id=$2::uuid RETURNING active",&[(&command.actor.tenant.to_string(),Type::TEXT),(&command.variant.to_string(),Type::TEXT),(&command.active,Type::BOOL)]).await.map_err(db)?;
            if rows.len() != 1 {
                return Err(StoreError::Forbidden);
            }
            audit(&tx, command.actor, op).await?;
        }
        let result = get_variant(&tx, command.actor.tenant, command.variant, false).await?;
        remember_variant(&tx, command.actor, op, &hash, &result).await?;
        tx.commit().await.map_err(db)?;
        Ok(result)
    }
    async fn adjust_stock(&mut self, command: AdjustStock) -> StoreResult<MovementView> {
        if command.delta == 0 {
            return Err(StoreError::Invalid);
        }
        let op = "ADJUST_STOCK";
        let hash = canonical(&[
            &command.variant.to_string(),
            &command.delta.to_string(),
            command.reason.as_str(),
        ]);
        let (tx, prior) = begin(self.client, command.actor, op, &hash).await?;
        if let Some(row) = prior {
            let result = movement(&row)?;
            tx.commit().await.map_err(db)?;
            return Ok(result);
        }
        let value = get_variant(&tx, command.actor.tenant, command.variant, true).await?;
        if !value.active {
            return Err(StoreError::Conflict);
        }
        let rows=tx.query_typed("SELECT on_hand,reserved FROM liveventas_private.inventory WHERE tenant_id=$1::uuid AND variant_id=$2::uuid FOR UPDATE",&[(&command.actor.tenant.to_string(),Type::TEXT),(&command.variant.to_string(),Type::TEXT)]).await.map_err(db)?;
        let before = balance(rows.first().ok_or(StoreError::NotFound)?)?;
        let after = before.adjust_on_hand(command.delta).map_err(|e| match e {
            InventoryError::InsufficientStock | InventoryError::Overflow => StoreError::Conflict,
            _ => StoreError::Invalid,
        })?;
        let rows=tx.query_typed("UPDATE liveventas_private.inventory SET on_hand=$3 WHERE tenant_id=$1::uuid AND variant_id=$2::uuid RETURNING on_hand,reserved",&[(&command.actor.tenant.to_string(),Type::TEXT),(&command.variant.to_string(),Type::TEXT),(&after.on_hand(),Type::INT8)]).await.map_err(db)?;
        if rows.len() != 1 || balance(&rows[0])? != after {
            return Err(StoreError::Forbidden);
        }
        #[cfg(feature = "test-support")]
        if self.fail_after_write {
            return Err(StoreError::Unavailable);
        }
        let rows=tx.query_typed(r#"INSERT INTO liveventas_private.stock_movements(id,tenant_id,variant_id,delta_on_hand,resulting_on_hand,resulting_reserved,reason,actor_id,request_id) VALUES($1::uuid,$2::uuid,$3::uuid,$4,$5,$6,$7,$8::uuid,$9::uuid) RETURNING id::text AS movement_id,variant_id::text,delta_on_hand,reason,actor_id::text,resulting_on_hand AS on_hand,resulting_reserved AS reserved,to_char(created_at AT TIME ZONE 'UTC','YYYY-MM-DD"T"HH24:MI:SS.US"Z"') AS result_created_at"#,&[(&command.id.to_string(),Type::TEXT),(&command.actor.tenant.to_string(),Type::TEXT),(&command.variant.to_string(),Type::TEXT),(&command.delta,Type::INT8),(&after.on_hand(),Type::INT8),(&after.reserved(),Type::INT8),(&command.reason.as_str(),Type::TEXT),(&command.actor.user.to_string(),Type::TEXT),(&command.actor.request_id.to_string(),Type::TEXT)]).await.map_err(db)?;
        let result = movement(rows.first().ok_or(StoreError::Unavailable)?)?;
        audit(&tx, command.actor, op).await?;
        tx.query_typed("INSERT INTO liveventas_private.catalog_requests(tenant_id,actor_id,operation,key,request_hash,response_code,variant_id,movement_id,on_hand,reserved,delta_on_hand,reason,result_created_at) VALUES($1::uuid,$2::uuid,'ADJUST_STOCK',$3::uuid,$4,201,$5::uuid,$6::uuid,$7,$8,$9,$10,$11::timestamptz)",&[(&command.actor.tenant.to_string(),Type::TEXT),(&command.actor.user.to_string(),Type::TEXT),(&command.actor.key.to_string(),Type::TEXT),(&hash,Type::TEXT),(&result.variant_id.to_string(),Type::TEXT),(&result.id.to_string(),Type::TEXT),(&result.balance.on_hand(),Type::INT8),(&result.balance.reserved(),Type::INT8),(&result.delta_on_hand,Type::INT8),(&result.reason,Type::TEXT),(&result.created_at,Type::TEXT)]).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(result)
    }
}
