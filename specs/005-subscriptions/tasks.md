# Tareas — 005 Suscripciones

Basadas en la [especificación](spec.md), el [plan](plan.md) y el gate local
de 004. Se marcan tras ejecutar su evidencia.

## Preparación y T011 — Planes y cuotas

- [x] T011-P Preparar plan, contratos, modelo de datos y guía con Spec Kit desde la rama que sigue al gate de 004.
- [x] T011-A Exponer el plan y las tres cuotas de la tienda en API y Leptos. Mantener la consulta de 001 y verificar uso, permisos y cupos restantes.
- [x] T011-B Incorporar períodos de PRO y BUSINESS, vencimiento y vuelta a FREE con reloj PostgreSQL, reconciliación y cobertura de concurrencia.
- [x] T011-C Verificar la última unidad de cada cuota, el cambio de mes en Lima y el acceso a pedidos y reservas previos tras el downgrade.

## T012 — Operación de plataforma

- [x] T012-A Añadir autorización independiente y API de metadatos de tiendas, historial y activación manual idempotente y auditada. Probar escalación y revocación.
- [x] T012-B Implementar `/admin` en Leptos y verificar el recorrido desde sesión a activación. Verificar el requisito de MFA antes del piloto.

## T013 — Gate de piloto

- [x] T013-A Probar restauración, correo y gestión de accesos, exportación, carga y controles de costos con datos sintéticos. [Resultados](pilot-local.md).
- [ ] T013-B Revisar privacidad y avisos, documentar gate y resolver la aprobación específica antes de publicar o desplegar.
  - [x] Revisar datos y avisos, comprobar los textos de la interfaz y registrar la decisión para la demo local. [Privacidad](privacy-pilot.md) · [Gate](gate-review.md).
  - [ ] Cerrar las condiciones externas y registrar la autorización específica del propietario antes de publicar o desplegar.

## T014 — Demo local

- [x] Reproducir con una tienda sintética la activación, venta, reserva, cierre y exportación. Registrar la decisión técnica y la evidencia. [Demo local](demo-local.md).
- [ ] Registrar comentarios del propietario o del equipo piloto tras recorrer la demo.
