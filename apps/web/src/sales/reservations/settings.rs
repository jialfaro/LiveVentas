use super::*;
use liveventas_contracts::reservations::{
    ReservationSettingsResponse, SetReservationSettingsRequest,
};

const PATH: &str = "/reservation-settings";

pub(super) async fn load_ttl(work: Workspace, ttl: RwSignal<Option<i32>>) -> Result<(), String> {
    let settings: ReservationSettingsResponse = read(work, PATH).await?;
    ttl.try_set(Some(settings.reservation_ttl_minutes));
    Ok(())
}

#[component]
pub(super) fn ReservationSettings(
    work: Workspace,
    ttl: RwSignal<Option<i32>>,
    owner: bool,
) -> impl IntoView {
    let minutes = RwSignal::new(String::new());
    let intent = Intent::new();
    Effect::new(move |_| {
        if let Some(ttl) = ttl.get() {
            minutes.set(ttl.to_string());
        }
    });
    let save = move |event: web_sys::SubmitEvent| {
        event.prevent_default();
        let Some(value) = minutes
            .get_untracked()
            .trim()
            .parse::<i32>()
            .ok()
            .filter(|value| *value > 0)
        else {
            work.message
                .set("Ingresa un plazo en minutos mayor que cero.".into());
            return;
        };
        work.run(async move {
            let result: ReservationSettingsResponse = intent
                .send_with_method(
                    work,
                    "PATCH",
                    PATH,
                    SetReservationSettingsRequest {
                        reservation_ttl_minutes: value,
                    },
                )
                .await?;
            ttl.try_set(Some(result.reservation_ttl_minutes));
            let message = if load_ttl(work, ttl).await.is_ok() {
                "Plazo actualizado para las próximas reservas."
            } else {
                "Plazo guardado. Actualiza las reservas para consultar el plazo vigente."
            };
            work.message.try_set(message.into());
            Ok(())
        });
    };
    view! {
        <Show when=move || ttl.get().is_some()>
            <details class="commerce-form reservation-settings">
                <summary>"Plazo de reserva de la tienda"</summary>
                <p id="reservation-ttl-current">
                    {move || ttl.get().map(|value| format!("{} minutos para las reservas nuevas.", value))}
                </p>
                {owner.then(|| view! {
                    <form on:submit=save>
                        <fieldset disabled=move || work.busy.get()>
                            <label for="reservation-ttl">"Nuevo plazo en minutos"</label>
                            <input id="reservation-ttl" type="number" inputmode="numeric" required
                                min="1" max="2147483647" step="1"
                                prop:value=move || minutes.get()
                                on:input=move |ev| minutes.set(event_target_value(&ev)) />
                            <button id="save-reservation-ttl">"Guardar plazo"</button>
                        </fieldset>
                    </form>
                })}
            </details>
        </Show>
    }
}
