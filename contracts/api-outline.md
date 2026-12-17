# Contratos HTTP iniciales (diseño; generar OpenAPI en implementación)
Prefijo /v1; JSON; sesión navegador mediante cookie HttpOnly Auth/BFF Rust con CSRF en mutaciones; bearer Supabase validado para CLI operador autorizado y propagado a Supabase desde Worker; rutas tenant-scoped /tenants/{tenantId}. Validar membership para cada operación, no autorizar por tenantId solo. Correlación request_id; errores {code,message,request_id}; 400 validación, 401 token, 403 rol, 404 recurso no visible, 409 stock/estado/idempotencia, 429 rate limit, 422 dominio. POST mutación de negocio con Idempotency-Key UUID y hash canónico (auth tiene sus propias protecciones).
| Método /ruta relativa | Acción |
|---|---|
| GET /health | health técnico sin secretos |
| POST /auth/signup | registro mediante Auth REST |
| POST /auth/confirm | verificar código de correo por BFF, establecer cookies sin JWT en URL |
| POST /auth/login | inicio de sesión, cookies seguras |
| POST /auth/refresh | renovar sesión |
| POST /auth/logout | cerrar y eliminar sesión |
| GET /auth/session | perfil mínimo y estado de sesión |
| POST /tenants | crear tienda + OWNER + FREE |
| GET /tenants | tiendas propias |
| GET /tenants/{tenantId} | selección de tienda con membresía activa |
| POST /tenants/{tenantId}/memberships | OWNER añade SELLER existente por UUID, cuota e idempotencia; sin invitaciones |
| GET/POST /tenants/{tenantId}/products | catálogo |
| PATCH /tenants/{tenantId}/variants/{id} | actualizar variante |
| POST /tenants/{tenantId}/inventory/adjustments | ajustar stock (OWNER) |
| GET/POST /tenants/{tenantId}/customers | buscar/crear |
| POST /tenants/{tenantId}/live-sessions | iniciar |
| POST /tenants/{tenantId}/live-sessions/{id}/close | cerrar |
| POST /tenants/{tenantId}/orders | venta o reserva |
| GET /tenants/{tenantId}/orders | listar y filtros, paginar |
| POST /tenants/{tenantId}/orders/{id}/payments | registrar abono manual |
| POST /tenants/{tenantId}/orders/{id}/refunds | registrar devolución (OWNER, reserva en revisión/cancelación) |
| POST /tenants/{tenantId}/orders/{id}/confirm | confirmar reserva |
| POST /tenants/{tenantId}/orders/{id}/cancel | cancelar reserva |
| POST /tenants/{tenantId}/orders/{id}/fulfillment | cambiar etapa |
| GET /tenants/{tenantId}/dashboard | KPIs |
| GET /tenants/{tenantId}/subscription | plan y uso |
| GET /operator/tenants | listar tiendas, plan y uso (sin PII compradores) |
| GET /operator/tenants/{tenantId}/subscriptions | historial de planes |
| POST /operator/tenants/{tenantId}/subscriptions | activar plan manual (operador verificado, separado) |
## Ejemplo pedido
```json
{
  "kind": "RESERVATION",
  "customer_id": "uuid",
  "live_session_id": "uuid",
  "channel": "TIKTOK",
  "items": [{"variant_id":"uuid","qty":2}]
}
```
API obtiene precio y vencimiento, devuelve id, status, total_minor, net_paid_minor, balance_minor, expires_at en ISO UTC. Idempotencia scope tenant+usuario+operación+key. Si se confirma venta inmediata sin reserva, kind SALE. POST payment body: {"method":"YAPE","amount_minor":2000,"reference":"opcional"}; respuesta deja claro registro manual y saldo. No recibir datos tarjeta.
