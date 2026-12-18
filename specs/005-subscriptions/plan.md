# Plan de implementación — 005 Suscripciones y lanzamiento

Rama `005-subscriptions` · [Especificación](spec.md) ·
[Gate funcional local de 004](../004-reservations/gate-review.md)

## Primer incremento

T011-A muestra el plan vigente y el uso de variantes activas, pedidos del mes
de Lima y miembros activos. Reutiliza los contadores que aplican las escrituras
actuales. El contrato original de suscripción permanece disponible para los
clientes existentes. T011-A quedó verificada en PostgreSQL, HTTPS y Chrome
locales. [Resultados](quickstart.md).

T011-B unifica la lectura del plan y sus límites efectivos. Al vencer el
último período iniciado, la tienda vuelve a FREE y conserva el consumo y
los pedidos previos. PostgreSQL y HTTPS ya verificaron la transición.

T011-C verificó la concurrencia por el último cupo de variantes, pedidos y
miembros. El alta del pedido y su cupo usan el mismo instante de PostgreSQL
para el corte mensual en Lima. En HTTPS, una tienda al límite de FREE pudo
operar sobre sus pedidos y reservas existentes.

## Operación de plataforma

T012-A implementa la autorización independiente y las rutas de operador para
consultar tiendas, revisar períodos y activar PRO o BUSINESS con auditoría.
La activación comienza al confirmar el abono externo y dura un mes calendario
en Lima. T012-B añadió la consola Leptos en `/admin` y verificó el recorrido
desde el inicio de sesión hasta la activación con MFA en el entorno local.

El operador usa un factor TOTP verificado durante el aprovisionamiento y
aprobado por UUID. El Worker confirma la sesión con Supabase Auth y pide un
código de ese factor antes de acceder a datos administrativos. La verificación
queda ligada a la sesión y a la revisión de la membresía durante 15 minutos.
Para un entorno remoto se requiere un binding PostgreSQL dedicado al rol de
operador y el gate de despliegue.

## Simulacro del piloto

T013-A usa el stack aislado de `cargo xtask verify-clean-foundation` con
Mailpit y cuentas sintéticas. Cuatro clientes por HTTPS registran ventas
y cobros para una tienda, prueban reintentos, exportan el CSV y verifican
el efecto de revocar una membresía. Se mide latencia, volumen de respuestas
y sentencias PostgreSQL del rol comercial en la ventana de carga.

El respaldo lógico de esa base se restaura en una base nueva del mismo
PostgreSQL aislado. La comprobación compara tablas y aplica las políticas RLS
restauradas. Las cuotas publicadas por los proveedores se contrastan con el
simulacro local. T013-A quedó verificada. [Resultados](pilot-local.md).

T013-B documenta la revisión de privacidad, los avisos de cuenta y tienda,
los textos de minimización en la interfaz y la decisión de conservar la demo
local con datos sintéticos. La salida externa requiere cerrar sus condiciones
y registrar la autorización. [Privacidad y avisos](privacy-pilot.md) ·
[Gate 005](gate-review.md).

## Contexto técnico

| Capa | Tecnología y alcance |
| --- | --- |
| Dominio | Rust 1.100.1, céntimos PEN enteros y cuotas no negativas |
| Persistencia | PostgreSQL y tokio-postgres Wasm/nativo, RLS forzada, snapshot de lectura y locks de escritura |
| API comercial | Worker Rust, `/v1/tenants/{tenantId}/subscription`, DTO serde y OpenAPI 3.0.3 |
| Administración | Worker Rust `/v1/operator/*` y consola Leptos independiente en `/admin` |
| Validación | Docker y Supabase locales, HTTPS, Chrome y pruebas Rust por target |

## Constitución

La tabla de planes describe el producto y sus límites. Las pruebas usan
fixtures sintéticas y presupuesto cero. La consulta comercial usa una identidad
verificada y RLS de tienda. Las activaciones administrativas posteriores requieren
membresía de operador, acceso a metadatos mínimos y auditoría transaccional.
El piloto externo exige MFA y aprobación de alojamiento y despliegue.

## Artefactos

- [Decisiones](research.md), [modelo](data-model.md), [contratos](contracts/README.md)
  y [guía de validación](quickstart.md).
- `crates/domain/src/billing.rs`, el puerto de tiendas y el adaptador PostgreSQL
  para obtener el uso consistente con los límites.
- `crates/contracts/src/`, `contracts/openapi.json`, `apps/api/src/tenants.rs`
  y `apps/web/src/console.rs` para la lectura privada y la pantalla de tienda.
- Migración de períodos, proyección del plan efectivo y verificación de cuotas
  al escribir en T011-B.
- Módulo de operador y panel administrativo en T012.

## Secuencia

1. **T011-A.** Exponer plan, uso y límites en la tienda. Probar presupuesto
   disponible, exceso de cuota y acceso entre tiendas.
2. **T011-B/C.** Consolidar períodos, vencimiento y vuelta a FREE. Verificar
   concurrencia con la última unidad de cada cuota y la continuidad de operaciones
   sobre pedidos ya creados.
3. **T012.** Implementar `/v1/operator/*` y `/admin` con rol independiente,
   historial y activación manual auditada por un abono externo verificado.
4. **T013.** Validar restauración, carga, privacidad y condiciones del piloto.
   Registrar el gate funcional y el estado de CI.
5. **T014.** Repetir la demo local con una tienda sintética y registrar los
   comentarios del propietario o equipo piloto. [Recorrido](demo-local.md).
