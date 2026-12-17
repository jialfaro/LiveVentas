# Verificación local de ventas rápidas

Usar [entorno Rust original](../002-catalog/quickstart.md) con CARGO_HOME,
RUSTUP_HOME y PATH locales. Pruebas solo con fixtures sintéticas.

```bash
cargo fmt --all -- --check
cargo test --locked --offline -p liveventas-domain --test sales --test settlement
cargo test --locked --offline -p liveventas-application
cargo check --locked --offline -p liveventas-domain --target wasm32-unknown-unknown
```

Estos comandos verifican cantidades, variantes únicas, stock disponible y
aritmética en céntimos, saldo, transiciones y escape CSV. Con Docker y TLS
preparados:

```bash
cargo xtask migrate-foundation
cargo test --locked --offline -p liveventas-persistence --features native --test live --test sales
cargo test --locked --offline -p liveventas-foundation-tests --test openapi
cargo xtask test-data-api
cargo xtask verify-clean-foundation
```

La última prueba inicia Supabase aislado, compila el Worker y ejecuta las suites
HTTPS de transmisiones, ventas, cobros, despacho y reportes con OWNER/SELLER.
Las suites PostgreSQL verifican que dos SELLER compitan por la última unidad,
que dos cobros compitan por el mismo saldo y que el resumen respete la
medianoche de Lima. También verifican rollback tras un fallo de auditoría,
protección del stock reservado y aislamiento de datos por tienda.

El [contrato](contracts/README.md) describe las rutas del Worker local. Para
continuar una descarga de pedidos, enviar el `X-Next-Cursor` previo como
`cursor` y el `X-Report-Day` como `day`. La interfaz de operación corresponde
a T008-C.
