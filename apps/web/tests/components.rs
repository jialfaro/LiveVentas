#![cfg(all(feature = "browser", target_arch = "wasm32"))]
use leptos::prelude::*;
use leptos::wasm_bindgen::JsCast;
use liveventas_web::Foundation;
use wasm_bindgen_test::*;

wasm_bindgen_test_configure!(run_in_browser);

#[wasm_bindgen_test]
fn foundation_renders_accessible_health_link() {
    let document = web_sys::window().unwrap().document().unwrap();
    let host = document.create_element("div").unwrap();
    document.body().unwrap().append_child(&host).unwrap();
    let handle =
        leptos::mount::mount_to(host.clone().unchecked_into(), || view! { <Foundation /> });
    let link = host.query_selector("main a").unwrap().unwrap();
    assert_eq!(link.get_attribute("href").as_deref(), Some("/v1/health"));
    assert_eq!(
        link.text_content().as_deref(),
        Some("Comprobar estado del servicio")
    );
    assert_eq!(
        host.query_selector("h1")
            .unwrap()
            .unwrap()
            .text_content()
            .as_deref(),
        Some("LiveVentas")
    );
    drop(handle);
    host.remove();
}

#[wasm_bindgen_test]
fn login_labels_and_keyboard_focus_are_accessible() {
    let document = web_sys::window().unwrap().document().unwrap();
    let host = document.create_element("div").unwrap();
    document.body().unwrap().append_child(&host).unwrap();
    let handle = leptos::mount::mount_to(
        host.clone().unchecked_into(),
        || view! { <leptos_router::components::Router><liveventas_web::console::Console/></leptos_router::components::Router> },
    );
    for id in ["email", "password"] {
        assert!(host
            .query_selector(&format!("label[for='{id}']"))
            .unwrap()
            .is_some());
        let input: web_sys::HtmlElement = host
            .query_selector(&format!("#{id}"))
            .unwrap()
            .unwrap()
            .unchecked_into();
        input.focus().unwrap();
        assert_eq!(document.active_element().unwrap().id(), id);
    }
    assert!(host
        .query_selector("#feedback[aria-live='polite']")
        .unwrap()
        .is_some());
    drop(handle);
    host.remove();
}

#[wasm_bindgen_test]
fn price_entry_preserves_exact_centimos_and_rejects_overflow() {
    use liveventas_web::catalog::parse_price;
    for (text, cents) in [
        (" 49,90 ", 4990),
        ("1.2", 120),
        ("0", 0),
        ("92233720368547758.07", i64::MAX),
    ] {
        assert_eq!(parse_price(text), Some(cents));
    }
    for text in ["-1", "1.234", "12,00.5", "1e2", "92233720368547758.08"] {
        assert_eq!(parse_price(text), None);
    }
}
