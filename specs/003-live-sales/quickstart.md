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
HTTPS de transmisiones, ventas, cobros, despacho y reportes con OWNER/SELLER,
incluido el recorrido de ventas en Chrome de escritorio y móvil.
Las suites PostgreSQL verifican que dos SELLER compitan por la última unidad,
que dos cobros compitan por el mismo saldo y que el resumen respete la
medianoche de Lima. También verifican rollback tras un fallo de auditoría,
protección del stock reservado y aislamiento de datos por tienda.

## Probar desde la tienda

Inicia el entorno HTTPS del [README](../../README.md#probar-auth-y-tiendas-001)
y entra a tu tienda de prueba. Usa un cliente sintético y una variante activa
con stock disponible.

1. Abre **Ventas**. En **Transmisiones**, inicia una sesión y selecciona
   **Vender en esta transmisión**. **Nueva venta** empieza en modo manual.
2. Busca al cliente por alias, agrega variantes por SKU o nombre, indica las
   cantidades y confirma. El pedido muestra los precios que fijó el servidor.
3. Abre el pedido confirmado. Registra el cobro manual. Con saldo cero,
   prepara el pedido y luego marca el despacho o la entrega.
4. En **Resumen diario**, consulta una fecha de Lima y selecciona
   **Preparar CSV de pedidos**. La vista ofrece un enlace de descarga y,
   si corresponde, la opción de preparar la siguiente página.

El [contrato](contracts/README.md) describe las rutas del Worker local y
los parámetros que usa la interfaz para continuar el CSV en el mismo día.
