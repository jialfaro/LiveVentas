# 002 — Catálogo, inventario y clientes
Dependencia: 001 aceptada.
## Aceptación
- Alta de producto con talla/color/SKU único en tienda, precio >=0 en céntimos, variante activa.
- Ajuste de stock crea movimiento y actor; si nuevo on_hand < reserved, 409 sin efectos; SELLER no ajusta stock.
- Listado/búsqueda por SKU/nombre, muestra disponible = on_hand - reserved; variantes usadas se desactivan, no se borran.
- Cliente con alias y canal, contacto opcional; duplicado del mismo alias/canal requiere reutilizar registro.
- Aislamiento de producto, stock y clientes entre tiendas; RLS, FK y pruebas de cuota. Foto opcional privada, validar formato/tamaño y acceso; puede posponerse hasta medir almacenamiento.

## Historias y trazabilidad de la aceptación

Detalle de implementación 2026-12-17; conserva los cinco criterios anteriores.

- **US1 / P1 — Catálogo**: como OWNER doy de alta un producto con una variante
  activa y agrego otras tallas/colores con SKU único. OWNER/SELLER activos buscan
  por SKU/nombre y ven precio y stock disponible. El SKU sigue ocupado al
  desactivar; no hay borrado. FREE permite hasta 20 variantes activas. Al competir
  dos altas por el último cupo, solo una se confirma; la otra recibe 409 sin restos.
- **US2 / P1 — Ajustes**: como OWNER ajusto cantidades físicas indicando motivo.
  Cada éxito deja movimiento, actor, auditoría y resultado idempotente en la misma
  transacción. Si on_hand nuevo queda por debajo de reserved o hay overflow,
  responder 409 sin cambiar inventario ni insertar movimiento. SELLER recibe 403.
  Dos ajustes concurrentes se serializan sin pérdida ni balance inválido.
- **US3 / P2 — Clientes**: como miembro activo registro/busco alias y canal con
  nombre/contacto opcionales. El mismo alias normalizado/canal en mi tienda da
  409; selecciono el registro existente sin sobrescribirlo. Otra tienda puede
  usar el mismo alias. Ningún endpoint permite leer compradores ajenos.

## Requisitos transversales y límites

- **FR-001**: producto/variante y validación de SKU/precio; **FR-002**: búsqueda,
  paginación y disponible; **FR-003**: desactivar/reactivar sin borrar y cuota activa.
- **FR-004**: ajuste atómico auditable con stock físico >= reservado >=0;
  **FR-005**: rol y reintentos idempotentes; **FR-006**: clientes únicos por tienda/canal.
- **FR-007**: RLS forzada, FK compuestas, privilegios mínimos, denegación cross-tenant
  por SQL y API, tablas fuera de Data API, sesión/CSRF y secretos fuera de logs.
- **FR-008**: UI Leptos en español, móvil/escritorio, teclado/foco y estados
  carga/vacío/error/cuota; API /v1 y contratos serde/OpenAPI comprobados.
- Fotos aplazadas expresamente en 002; no se anuncia una función de subida.
  No se crean pedidos, reservas, pagos, lives ni endpoints de operador.

## Gate 002

Evidencia real de las tres historias por API y UI, pruebas negativas SQL/API,
cuota/ajustes concurrentes, rollback y reintentos; checks nativo/Wasm, componentes,
E2E y arranque limpio. CI remoto se conserva pendiente mientras dure el bloqueo
administrativo de 001; no declarar un gate 002 completo sin registrar su estado.
No iniciar 003 sin revisión del gate 002 ni desplegar por aprobar pruebas locales.
