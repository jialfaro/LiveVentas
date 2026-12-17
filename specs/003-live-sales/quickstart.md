# Verificación local de ventas rápidas

Usar [entorno Rust original](../002-catalog/quickstart.md) con CARGO_HOME,
RUSTUP_HOME y PATH locales. Pruebas solo con fixtures sintéticas.

```bash
cargo fmt --all -- --check
cargo test --locked --offline -p liveventas-domain --test sales
cargo check --locked --offline -p liveventas-domain --target wasm32-unknown-unknown
```

Estos comandos verifican cantidades, variantes únicas, stock disponible y
aritmética en céntimos. Para transmisiones, con Docker y TLS preparados:

```bash
cargo xtask migrate-foundation
cargo test --locked --offline -p liveventas-persistence --features native --test live
cargo test --locked --offline -p liveventas-foundation-tests --test openapi
cargo xtask test-data-api
cargo xtask verify-clean-foundation
```

La última prueba inicia Supabase aislado, compila el Worker y ejecuta la suite
HTTPS con OWNER/SELLER, reintentos y aislamiento. La venta completa, los cobros
y su interfaz tienen sus comprobaciones pendientes en el plan.
