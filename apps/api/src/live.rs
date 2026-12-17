use crate::{
    auth::body,
    http::{json, AppResult, Failure},
    tenants::{authorize, connect, key},
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use liveventas_application::{
    live::{CloseLive, LiveActor, LivePage, LiveSession, LiveStore, StartLive},
    StoreError,
};
use liveventas_contracts::{
    live::{CloseLiveRequest, LiveList, LiveResponse, StartLiveRequest},
    ErrorCode,
};
use liveventas_domain::sales::{LiveChannel, LiveLabel};
use liveventas_persistence::live::PgLive;
use uuid::Uuid;
use worker::{Context, Env, Method, Request, Response};

fn dto(live: LiveSession) -> LiveResponse {
    LiveResponse {
        id: live.id,
        channel: live.channel,
        label: live.label,
        started_by: live.started_by,
        started_at: live.started_at,
        closed_by: live.closed_by,
        closed_at: live.closed_at,
    }
}

fn page(req: &Request) -> AppResult<LivePage> {
    let url = req.url()?;
    let mut after = None;
    let mut limit = None;
    let mut open = None;
    for (key, value) in url.query_pairs() {
        match key.as_ref() {
            "cursor" if after.is_none() && value.len() == 22 => {
                let bytes = URL_SAFE_NO_PAD
                    .decode(value.as_bytes())
                    .map_err(|_| Failure::invalid())?;
                after = Some(Uuid::from_slice(&bytes).map_err(|_| Failure::invalid())?);
            }
            "limit" if limit.is_none() => {
                let size = value.parse::<i64>().map_err(|_| Failure::invalid())?;
                if !(1..=50).contains(&size) {
                    return Err(Failure::invalid());
                }
                limit = Some(size);
            }
            "open" if open.is_none() => {
                open = Some(value.parse::<bool>().map_err(|_| Failure::invalid())?);
            }
            _ => return Err(Failure::invalid()),
        }
    }
    Ok(LivePage {
        after: after.unwrap_or(Uuid::nil()),
        limit: limit.unwrap_or(20) + 1,
        open,
    })
}

pub async fn handle(
    req: &mut Request,
    env: &Env,
    ctx: &Context,
    request_id: Uuid,
) -> AppResult<Response> {
    let user = authorize(req, env).await?;
    let path = req.path();
    let segments: Vec<_> = path.split('/').collect();
    let tenant = Uuid::parse_str(segments[3]).map_err(|_| Failure::invalid())?;
    if req.method() == Method::Get {
        let page = page(req)?;
        let size = (page.limit - 1) as usize;
        let mut client = connect(env, ctx).await?;
        let mut rows = PgLive::new(&mut client).list(user, tenant, page).await?;
        let has_more = rows.len() > size;
        rows.truncate(size);
        let next_cursor = if has_more {
            rows.last()
                .map(|row| URL_SAFE_NO_PAD.encode(row.id.as_bytes()))
        } else {
            None
        };
        return json(
            &LiveList {
                items: rows.into_iter().map(dto).collect(),
                next_cursor,
            },
            200,
        );
    }
    let actor = LiveActor {
        user,
        tenant,
        request_id,
        key: key(req)?,
    };
    if segments.len() == 5 {
        let request: StartLiveRequest = body(req).await?;
        let channel = LiveChannel::new(&request.channel).map_err(|_| StoreError::Invalid)?;
        let label = LiveLabel::new(&request.label).map_err(|_| StoreError::Invalid)?;
        let mut client = connect(env, ctx).await?;
        let started = PgLive::new(&mut client)
            .start(StartLive {
                actor,
                channel,
                label,
                id: Uuid::new_v4(),
            })
            .await?;
        return json(&dto(started), 201);
    }
    let id = Uuid::parse_str(segments[5]).map_err(|_| Failure::invalid())?;
    let _: CloseLiveRequest = body(req).await?;
    let mut client = connect(env, ctx).await?;
    let closed = PgLive::new(&mut client)
        .close(CloseLive { actor, id })
        .await
        .map_err(|error| {
            if error == StoreError::Conflict {
                Failure {
                    status: 409,
                    code: ErrorCode::Conflict,
                    message: "La transmisión ya cerró o la clave se usó con otra solicitud",
                }
            } else {
                error.into()
            }
        })?;
    json(&dto(closed), 200)
}
