use super::{audit, check_role};
use crate::transaction::{begin_commerce, db};
use liveventas_application::{
    catalog::{SetVariantPrice, VariantPriceChange},
    StoreError, StoreResult,
};
use tokio_postgres::{types::Type, Client};

// Catálogo y checkout consultan la misma proyección. Las variantes anteriores
// a esta migración usan su precio inicial hasta que OWNER registre un cambio.
const OPERATION: &str = "SET_VARIANT_PRICE";
pub(crate) const EFFECTIVE_PRICE: &str = "coalesce(price.price_minor,v.price_minor) AS price_minor";
pub(crate) const PRICE_HISTORY_JOIN: &str = "LEFT JOIN LATERAL (
        SELECT c.revision,c.price_minor FROM liveventas_private.variant_price_changes c
        WHERE c.tenant_id=v.tenant_id AND c.variant_id=v.id
        ORDER BY c.revision DESC LIMIT 1
    ) price ON true";

pub(super) async fn record(
    client: &mut Client,
    command: SetVariantPrice,
) -> StoreResult<VariantPriceChange> {
    let actor = command.actor;
    let tenant = actor.tenant.to_string();
    let variant = command.variant.to_string();
    let user = actor.user.to_string();
    let key = actor.key.to_string();
    let price_minor = command.price.get();
    let tx = begin_commerce(client, actor.user, actor.tenant).await?;
    check_role(&tx, actor, false).await?;
    let prior = tx
        .query_typed_opt(
            "SELECT variant_id::text,previous_price_minor,price_minor
         FROM liveventas_private.variant_price_changes
         WHERE tenant_id=$1::uuid AND actor_id=$2::uuid AND key=$3::uuid",
            &[
                (&tenant, Type::TEXT),
                (&user, Type::TEXT),
                (&key, Type::TEXT),
            ],
        )
        .await
        .map_err(db)?;
    if let Some(prior) = prior {
        if prior.get::<_, &str>(0) != variant || prior.get::<_, i64>(2) != price_minor {
            return Err(StoreError::Conflict);
        }
        let result = VariantPriceChange {
            variant_id: command.variant,
            previous_price_minor: prior.get(1),
            price_minor,
        };
        tx.commit().await.map_err(db)?;
        return Ok(result);
    }

    let query = format!(
        "SELECT coalesce(price.revision,0) AS revision,{EFFECTIVE_PRICE}
         FROM liveventas_private.variants v {PRICE_HISTORY_JOIN}
         WHERE v.tenant_id=$1::uuid AND v.id=$2::uuid"
    );
    let current = tx
        .query_typed_opt(&query, &[(&tenant, Type::TEXT), (&variant, Type::TEXT)])
        .await
        .map_err(db)?
        .ok_or(StoreError::NotFound)?;
    let previous_price_minor = current.get("price_minor");
    if price_minor == previous_price_minor {
        return Err(StoreError::Conflict);
    }
    let revision = current
        .get::<_, i64>("revision")
        .checked_add(1)
        .ok_or(StoreError::Unavailable)?;
    audit(&tx, actor, OPERATION).await?;
    tx.query_typed(
        "INSERT INTO liveventas_private.variant_price_changes
            (tenant_id,variant_id,actor_id,key,request_id,revision,previous_price_minor,price_minor)
         VALUES($1::uuid,$2::uuid,$3::uuid,$4::uuid,$5::uuid,$6,$7,$8)",
        &[
            (&tenant, Type::TEXT),
            (&variant, Type::TEXT),
            (&user, Type::TEXT),
            (&key, Type::TEXT),
            (&actor.request_id.to_string(), Type::TEXT),
            (&revision, Type::INT8),
            (&previous_price_minor, Type::INT8),
            (&price_minor, Type::INT8),
        ],
    )
    .await
    .map_err(db)?;
    tx.commit().await.map_err(db)?;
    Ok(VariantPriceChange {
        variant_id: command.variant,
        previous_price_minor,
        price_minor,
    })
}
