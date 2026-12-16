# Backlog secuencial MVP
Estimaciones orientativas en sesiones de trabajo, no plazo garantizado.
| ID | Entregable verificable | Bloquea | Estimación |
|---|---|---|---|
| T001 | Repo privado local, toolchains y Spec Kit, AGENTS y CI mínimos | todos | 1 sesión |
| T002 | Spike Rust end-to-end: Trunk/Leptos frontend Wasm + worker-build/wrangler dev Rust + assets same-origin; health | T003 | 1 |
| T003 | Supabase CLI, adaptador tokio-postgres/Hyperdrive local, migración tenant/membership/plan; seed A/B, rollback y RLS | T004 | 2 |
| T004 | Login, onboarding idempotente, selector tenant, RBAC, pruebas negativas | gate 001 | 2 |
| T005 | Modelo catálogo, variante, inventario y ledger; transacciones de ajuste y pruebas | T006 | 2 |
| T006 | UI catálogo, clientes y búsqueda SKU; pruebas de cuotas | gate 002 | 2 |
| T007 | Live session, alta pedido, idempotencia y concurrencia; API/contratos | T008 | 3 |
| T008 | UI de venta rápida, registro pago, despacho, dashboard, CSV | gate 003 | 3 |
| T009 | Retener stock, adelanto, vencimiento y devolución registrada; tests race | T010 | 3 |
| T010 | UI reservas/saldos/revisión; E2E reserva–pago–confirmación | gate 004 | 2 |
| T011 | Cuotas atómicas para variantes/pedidos/miembros; periodos y downgrade | T012 | 2 |
| T012 | Panel /admin Leptos + API operator Rust + CLI Rust opcional; pruebas de separación de roles y MFA | T013 | 2 |
| T013 | Docs operativas, seguridad, restore, pruebas carga, egress/costos | gate 005 | 2 |
| T014 | Demo local con tienda piloto, feedback, decisión go/no-go | aprobación despliegue | 2 |
Todos los gates exigen evidencia de ejecución, casos cross-tenant, fallos y UI usable. No iniciar tareas dependientes sin pasar gate. T011 diseño desde T003; cada cuota debe aplicarse desde el primer flujo donde exista, T011 consolida periodos y downgrade. 
