//! PoC de compilación CSR. No implementa funciones de LiveVentas.
use leptos::prelude::*;
use leptos_router::{
    components::{Route, Router, Routes},
    path,
};

#[component]
fn CompileSpike() -> impl IntoView {
    view! {
        <main>
            <h1>"LiveVentas — prueba técnica"</h1>
            <p>"Leptos CSR y WebAssembly. Sin datos ni funciones de negocio."</p>
        </main>
    }
}

fn main() {
    leptos::mount::mount_to_body(|| {
        view! {
            <Router>
                <Routes fallback=|| "Ruta de prueba no encontrada">
                    <Route path=path!("/") view=CompileSpike />
                    <Route path=path!("/prueba") view=CompileSpike />
                </Routes>
            </Router>
        }
    });
}
