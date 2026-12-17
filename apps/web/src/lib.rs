#![cfg(feature = "browser")]
use leptos::prelude::*;
pub mod catalog;
pub mod console;
pub mod sales;
mod store;

#[component]
pub fn Foundation() -> impl IntoView {
    view! {
        <main id="foundation">
            <h1>"LiveVentas"</h1>
            <p>"Entorno local de fundamentos"</p>
            <p>"Accede a tus tiendas desde una sesión segura."</p>
            <a href="/v1/health">"Comprobar estado del servicio"</a>
            <nav aria-label="Acceso"><a href="/login">"Iniciar sesión"</a><a href="/registro">"Crear cuenta"</a></nav>
        </main>
    }
}
