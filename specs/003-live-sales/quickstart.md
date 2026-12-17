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
cargo test --locked --offline -p liveventas-persistence --features native --test live --test sales
cargo test --locked --offline -p liveventas-foundation-tests --test openapi
cargo xtask test-data-api
cargo xtask verify-clean-foundation
```

La última prueba inicia Supabase aislado, compila el Worker y ejecuta las suites
HTTPS de transmisiones y ventas con OWNER/SELLER, reintentos, aislamiento y
cupo FREE. Las suites de PostgreSQL prueban dos SELLER por la última unidad,
rollback tras un fallo de auditoría y protección del stock reservado. Los
cobros, despacho y su interfaz corresponden a T008.
