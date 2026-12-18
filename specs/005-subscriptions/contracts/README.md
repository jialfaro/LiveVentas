# Contratos de 005

- `GET /v1/tenants/{tenantId}/subscription` conserva el DTO de 001.
  `?include=usage` devuelve el mismo plan y añade el inicio del mes de Lima y
  los bloques `variants`, `orders` y `members`, cada uno con `used`, `limit`
  y `remaining`. Requiere una sesión y membresía activa.
  Ambas formas devuelven el plan efectivo al momento de la consulta. Al vencer
  el último período iniciado, el plan efectivo vuelve a FREE y el uso sigue
  reflejando los registros de la tienda.
- `GET /v1/operator/tenants` lista UUID, nombre y uso del plan de cada tienda.
  `GET /v1/operator/tenants/{tenantId}/subscriptions` lista los períodos
  pagados de más reciente a más antiguo. Ambas rutas aceptan `limit`
  (1 a 50, por defecto 20) y `cursor` devuelto como `next_cursor`.
- `POST /v1/operator/tenants/{tenantId}/subscriptions` requiere sesión,
  CSRF e `Idempotency-Key` UUID. Recibe `plan_code` (PRO o BUSINESS) y
  `external_payment_verified: true` como constancia del operador. Activa un
  mes calendario contado desde el instante de alta en Lima y devuelve el
  período con su operador y UUID de solicitud. Repetir clave y plan devuelve
  el período original. Reutilizar la clave para otro plan devuelve 409.
- `GET /v1/operator/session` informa si el operador activo tiene una
  verificación vigente. `POST /v1/operator/mfa` recibe un código TOTP de
  seis dígitos y exige sesión y CSRF. El Worker desafía el factor aprobado
  en Supabase Auth y renueva las cookies HttpOnly al verificarlo.
- Los tres endpoints de datos requieren una membresía activa de operador,
  una sesión AAL2 y la cookie de verificación vigente. Devuelven
  `403 MFA_REQUIRED` si el operador debe verificar el código. Las
  respuestas incluyen metadatos de tienda y suscripción. Los períodos
  preexistentes pueden tener operador y UUID de solicitud nulos.
  En un entorno remoto, el Worker necesita `OPERATOR_HYPERDRIVE` con
  el rol `liveventas_operator` y caché desactivada.

[OpenAPI principal](../../../contracts/openapi.json).
