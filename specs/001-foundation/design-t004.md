# Diseño ejecutable T004

Alcance aprobado: P1 y P2 restringido; solo local, Rust, sin nuevos proveedores.
No modificar migraciones aplicadas ni abrir 002. Commit/push autorizados a origin.

## Auth BFF

Worker llama Auth REST con clave publicable y token del usuario, nunca service_role.
Antes de autorizar consulta `/auth/v1/user`; no confía en decodificar claims sin
verificación. Signup requiere confirmar correo: código OTP de Mailpit local por
POST `/v1/auth/confirm`, sin JWT en URL ni respuestas públicas. Contraseñas 12–128
bytes, email ASCII normalizado hasta 254 bytes, JSON estricto hasta 4096 bytes.

Cookies `__Host-lv_access`, `__Host-lv_refresh`, `__Host-lv_csrf`: Secure, HttpOnly,
SameSite=Strict, Path=/, sin Domain. Access con vencimiento del proveedor (máximo
3600 s), refresh y nonce CSRF con máximo 7 días. Nunca localStorage. Rechazar valores
de cookie mayores de 3800 bytes, duplicados o caracteres no permitidos.
Todo endpoint Auth requiere HTTPS y APP_ORIGIN configurado. Supabase solo HTTPS;
HTTP se admite únicamente en feature local-development y host 127.0.0.1.

GET session entrega un token CSRF HMAC-SHA256 del nonce secreto en cookie HttpOnly.
Todas las mutaciones, incluso signup/login/confirm/refresh/logout, exigen Origin
exacto y header X-CSRF-Token válido en tiempo constante. Login/confirm rotan nonce;
refresh lo conserva para tolerar pestañas concurrentes. No CORS con credenciales.
GET session con credencial inválida devuelve 401 y header CSRF para renovar;
sin credenciales devuelve authenticated=false. No renovación implícita en GET.
Logout revoca refresh mediante Auth y limpia cookies; un access JWT capturado
puede seguir vigente hasta expirar. No se afirma revocación inmediata.

Binding rate limit de Auth, por IP con hash HMAC y sin PII, y límite nativo de
Supabase. No es límite global estricto: el binding aplica por ubicación. Fallos
de proveedor/configuración son 503, nunca autorizan ni revelan respuesta cruda.
Pruebas con HTTPS local y CA explícita; no cambiar confianza global del sistema.

## Contratos de tienda

Nombre normalizado trim, 1–80 caracteres; slug generado con UUID por servidor;
timezone Lima y TTL 1440 iniciales. Body solo name, rechaza campos desconocidos.
Idempotency-Key UUID obligatorio; hash SHA256 de DTO normalizado; ámbito usuario
verificado/operación/key. Sin borrado automático del registro en 001.
Primera creación 201; repetición 201 mismo resultado; cuerpo diferente 409.
Listas con limit 1–50 (20 por defecto), cursor UUID base64url opaco, orden por UUID.
GET tienda/suscripción solo con membresía activa, recurso ajeno 404.

P2 usa usuario existente por UUID, siempre SELLER, OWNER revalidado en BD.
La cuota se serializa bloqueando la misma fila de capacidad por tenant; el contador
se mantiene en la misma transacción que membresía, auditoría e idempotencia.
No usar SELECT de memberships como conteo total: su RLS solo ve filas propias.
Una nueva migración define capacidad mínima sin dar acceso a usuarios ajenos ni
modificar planes. FREE+OWNER rechaza cualquier miembro adicional.

## Evidencia prevista

Tests antes del adaptador: CSRF/cookies/DTO; luego HTTPS Worker+Auth local real,
signup/confirm/login/refresh concurrente/logout y falsos/expirados. Integración
PostgreSQL real: atomicidad, fallo intermedio, reintentos/concurrencia y A/B.
OpenAPI incremental, UI Leptos y E2E Rust. Casillas solo con ejecución real.

Fuentes consultadas: [sesiones y reutilización de refresh](https://supabase.com/docs/guides/auth/sessions),
[Auth REST](https://github.com/supabase/auth/blob/master/openapi.yaml),
[plantillas locales](https://supabase.com/docs/guides/local-development/customizing-email-templates),
[binding rate limit](https://developers.cloudflare.com/workers/runtime-apis/bindings/rate-limit/).
