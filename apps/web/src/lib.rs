#![cfg(feature = "browser")]
use leptos::prelude::*;

#[component]
pub fn Foundation() -> impl IntoView {
    view! {
        <main id="foundation">
            <h1>"LiveVentas"</h1>
            <p>"Entorno local de fundamentos"</p>
            <p>"Autenticación y tiendas todavía no disponibles."</p>
            <a href="/v1/health">"Comprobar estado del servicio"</a>
        </main>
    }
}
