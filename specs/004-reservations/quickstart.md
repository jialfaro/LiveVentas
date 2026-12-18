# Verificación local de reservas

Usar CARGO_HOME, RUSTUP_HOME y PATH del [README](../../README.md).
La especificación contiene el flujo de aceptación y la propuesta de OpenAPI
se verifica antes de conectar la API.

```bash
cargo fmt --all -- --check
cargo test --locked --offline -p liveventas-domain --test reservations
cargo test --locked --offline -p liveventas-foundation-tests --test openapi
cargo check --locked --offline -p liveventas-domain --target wasm32-unknown-unknown
```

## Evidencia de T009-A/B

- Los scripts de Spec Kit prepararon el plan, resolvieron la plantilla de
  tareas y verificaron los artefactos de 004 en su rama. OpenAPI pasó las
  pruebas del contrato vigente y del propuesto, con siete rutas y once
  operaciones en el recorte 004. El test compara los formatos de venta y
  cobro que usan los clientes de 003.
- Las siete pruebas de reservas pasaron junto con la regresión de dominio
  y aplicación. Cubren el ejemplo de stock 5 y venta de 4 rechazada, la
  confirmación con saldo cero, el vencimiento, los permisos de OWNER, los
  extremos de stock, el tope de devolución y el TTL.
- La regresión PostgreSQL de 002/003 pasó con 13 pruebas de catálogo y 10
  de ventas mediante `cargo test --locked --offline -p liveventas-persistence --features native,test-support --test sales --test catalog`.
- Pasaron el check de dominio Wasm y del adaptador nativo, Clippy de dominio,
  aplicación, Worker Wasm y contrato, formato y guardas del repositorio.

## Integración prevista

T009-C/D incorpora la evidencia de PostgreSQL y T009-E la de HTTPS. Tras esas
entregas, el arranque limpio debe probar una reserva sobre stock físico 5 que
retiene 2, registra S/ 20 de adelanto y S/ 60 de saldo, y al confirmarse deja
físico 3 y reservado 0. En el mismo conjunto se prueban vencimientos sin abono,
revisión de una reserva pagada, devoluciones externas, competencia entre
sesiones e idempotencia.

T010 añade el recorrido en Chrome local, con datos sintéticos, en móvil y
escritorio. [Contrato propuesto](contracts/README.md).
