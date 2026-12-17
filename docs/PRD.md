# LiveVentas — PRD v0.2
Fecha: 2026-12-16 · Estado: propuesta para piloto · Mercado: Perú · Moneda: PEN
## Producto
Micro-SaaS B2B multi-tenant para tiendas de ropa que venden por TikTok Live, Instagram, WhatsApp y atención presencial. Facilita la operación del vendedor; no captura comentarios ni credenciales de redes sociales.
## Problema y segmento
Los pedidos de una transmisión se mezclan en chats, cuadernos y hojas de cálculo. Se pierde la trazabilidad de tallas, stock, anticipos, saldos y despachos. Usuario principal: dueña/vendedora de una tienda pequeña; secundario: asistente de ventas. La persona compradora no requiere cuenta en el MVP.
## Propuesta de valor
Registrar ventas y reservas en segundos, impedir vender stock comprometido, identificar quién pagó y cuánto falta cobrar, y entregar pedidos sin reconciliar chats manualmente.
## Restricción técnica
Código aplicativo propio íntegramente Rust (frontend, backend de comercio, administración, pruebas y automatización). Frameworks iniciales: Leptos CSR/Wasm y workers-rs, infraestructura Cloudflare + Supabase.
## Alcance
- Alta de tienda, autenticación, aislamiento y roles OWNER, SELLER.
- Catálogo: SKU, variantes (talla/color), precio en PEN, stock físico/disponible/reservado, fotos opcionales; ajustes auditados.
- Clientes: alias de red social, nombre y contacto opcional; búsqueda por alias.
- Sesión Live: canal, nombre, inicio/cierre; alta rápida de carrito/pedido, vista de pendientes; canal MANUAL disponible sin live.
- Reservas: vencimiento, stock retenido, pago parcial/total registrado manualmente, saldo calculado, vencimiento y revisión cuando haya un adelanto, confirmación o cancelación con registro de devolución.
- Pedidos: confirmar venta, preparación, despacho y entrega; historial, resumen de ventas.
- Pagos de compradores: Yape, Plin, transferencia, efectivo; registro manual de referencia opcional, importe y operador. No almacenar tarjeta, claves ni capturas en primera versión. No afirmar verificación bancaria automática.
- Suscripción SaaS: planes y entitlements; piloto gratuito y activación manual de plan pagado por operador en panel web de administración Rust, sin débito recurrente hasta integrar una pasarela autorizada. Panel plataforma separado de administración de cada tienda: tiendas, estado de plan, uso, activación y auditoría; acceso exclusivo por rol independiente.
## Exclusiones
Integración directa de TikTok/Instagram/WhatsApp; scraping; checkout público; facturación electrónica; shipping automático; IA de pago; aplicaciones nativas; gateway de pagos y renovación automática; múltiples almacenes. Catálogo público compartible después de validar piloto.
## Historias principales
1. Como propietaria creo mi tienda y registro prendas/tallas para conocer stock.
2. Como vendedora busco una clienta y producto en vivo, guardo una venta en menos de 30 s.
3. Como vendedora reservo una prenda, registro un adelanto, veo saldo y vencimiento.
4. Como propietaria veo reservas por vencer, resuelvo incumplimientos sin perder anticipos ni duplicar stock.
5. Como propietaria reviso ventas, pagos y entregas y exporto datos propios.
6. Como propietaria conozco los límites de mi plan antes de guardar y puedo solicitar mejora.
## Métricas de éxito (objetivos, no evidencia)
Piloto: 1 tienda, 3 sesiones reales, ≥30 pedidos/reservas, mediana de alta <30 segundos, 0 sobreventas en pruebas concurrentes, 0 accesos cross-tenant. Validación comercial: 10 entrevistas, 3 pilotos activos, 2 dispuestos a pagar S/49/mes; luego evaluar 20 clientes.
## Flujos críticos
Live → buscar cliente/variante → cantidad → venta o reserva → registrar abono (opcional) → confirmar/gestionar saldo → preparar → entregar.
Reserva: primero retener stock de forma atómica; pago se registra después o en la misma operación transaccional si el abono se recibió. No emitir un recibo bancario ni comprobar automáticamente dinero externo. Un pago recibido fuera del sistema debe verificarse por la tienda antes de marcarlo como registrado.
## Supuestos a validar con piloto
Nombre LiveVentas provisional; límites comerciales; duración estándar de reserva 24 h editable por OWNER; políticas de cancelación/devolución de cada tienda; necesidad de fotos públicas; modalidad de invitación. El producto calcula saldos y conserva historial, pero no define condiciones legales de retención de anticipos.
