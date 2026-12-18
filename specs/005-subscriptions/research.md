# Decisiones de diseño — 005

- **Contadores existentes.** Contar variantes activas desde el catálogo, tomar
  los miembros del contador transaccional y usar el ledger de pedidos y reservas
  del mes calendario de Lima. Una consulta en el mismo snapshot muestra el plan y
  sus tres cuotas bajo RLS. Se calcula el saldo de cuota en Rust.
- **Compatibilidad.** El recurso de suscripción entrega la forma que ya usan
  los clientes de 001. La UI solicita el desglose con `include=usage` y
  actualiza los miembros tras añadir un vendedor.
- **Bajada de plan.** Mantener el uso real por encima del límite y mostrar cero
  cupos disponibles. Las operaciones sobre pedidos existentes y la reducción de
  variantes quedan disponibles. El último período iniciado rige hasta su fin
  exclusivo, medido con el reloj de PostgreSQL. Un período nuevo sustituye al
  anterior. Cuando vence, se aplica FREE aunque un período anterior todavía
  tenga una fecha de fin posterior. Un período futuro entra en vigor al empezar.
  Las escrituras de cuota comparten el lock de comercio de la tienda y comprueban
  el límite vigente en la sentencia que utiliza el cupo.
- **Planes comerciales.** FREE sigue asignado en el alta. Los valores de PRO y
  BUSINESS se toman del [modelo comercial](../../docs/business-model.md) para
  la implementación posterior de períodos. La activación será manual, respaldada
  por verificación externa y trazabilidad por operador.
- **Separación del operador.** Usar una membresía independiente, DTO con
  metadatos de comercio y acceso SQL limitado a esos datos. La fase documentará
  la verificación de MFA antes de cualquier piloto externo.
