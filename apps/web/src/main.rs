use leptos::prelude::*;
use leptos_router::{
    components::{Route, Router, Routes},
    path,
};
use liveventas_web::Foundation;

fn main() {
    leptos::mount::mount_to_body(|| {
        view! {
            <Router>
                <Routes fallback=|| view! { <main><h1>"Página no encontrada"</h1><a href="/">"Volver al inicio"</a></main> }>
                    <Route path=path!("/") view=Foundation />
                    <Route path=path!("/fundamentos") view=Foundation />
                    <Route path=path!("/admin") view=liveventas_web::admin::Admin />
                    <Route path=path!("/login") view=liveventas_web::console::Console />
                    <Route path=path!("/registro") view=liveventas_web::console::Console />
                    <Route path=path!("/onboarding") view=liveventas_web::console::Console />
                    <Route path=path!("/tiendas") view=liveventas_web::console::Console />
                    <Route path=path!("/tiendas/:tenant_id") view=liveventas_web::console::Console />
                    <Route path=path!("/tiendas/:tenant_id/catalogo") view=liveventas_web::catalog::Catalog />
                    <Route path=path!("/tiendas/:tenant_id/clientes") view=liveventas_web::catalog::Customers />
                    <Route path=path!("/tiendas/:tenant_id/ventas") view=liveventas_web::sales::Sales />
                </Routes>
            </Router>
        }
    });
}
