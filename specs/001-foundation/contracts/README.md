# Contrato propuesto — API 001

Estado: health, Auth y tenancy implementados en [OpenAPI](../../../contracts/openapi.json): once paths, doce operaciones, parser Rust y referencias comprobadas. Respuestas HTTP reales se deserializan contra DTO estrictos. Cookies, CSRF, límites, cursores e idempotencia: [diseño T004](../design-t004.md); resultados: [evidencia T004](../session-t004.md).

## Endpoints

| Método/ruta | Resultado y seguridad | Backlog |
|---|---|---|
| GET /v1/health | 200 JSON mínimo sin secretos, sin depender de login | T002 |
| POST /v1/auth/signup | Auth REST; no devolver tokens. Confirmación de correo local mediante bandeja de prueba; no invitaciones externas | T004 |
| POST /v1/auth/confirm | Verifica código por POST y establece cookies; sin JWT en URL | T004 |
| POST /v1/auth/login | Auth REST; establecer cookies, resultado público mínimo; credenciales erróneas 401 | T004 |
| POST /v1/auth/refresh | Rotar sesión y cookies; sesión no renovable 401; protección CSRF | T004 |
| POST /v1/auth/logout | Revocar renovación y limpiar cookies; respuesta JSON sin tokens; protección CSRF | T004 |
| GET /v1/auth/session | 200 con authenticated=false sin datos privados cuando no hay sesión; con sesión, perfil mínimo y mecanismo CSRF sin revelar JWT | T004 |
| POST /v1/tenants | Body de nombre y datos permitidos; crea tenant+OWNER+FREE; Idempotency-Key UUID obligatorio | T004 |
| GET /v1/tenants | Lista paginada de membresías activas/tiendas propias; sin sesión 401 | T004 |
| GET /v1/tenants/{tenantId} | Selección propia; membresía activa, ajena/inactiva 404 | T004 |
| GET /v1/tenants/{tenantId}/subscription | Proyección mínima del plan/capacidad propia; ninguna mutación de plan | T004 |
| POST /v1/tenants/{tenantId}/memberships | P2 aprobado/verificado: solo OWNER, usuario existente, siempre SELLER, cuota e idempotencia; sin invitación externa | T004 |

`/v1` y `/v1/*` son manejados por Worker primero, sin fallback HTML. Ruta API inexistente: 404 JSON. Método no permitido: 405 JSON. Rutas futuras de negocio/operador no se implementan; su ausencia jamás debe servir la SPA como respuesta API.

## Contratos transversales

- JSON y errores `{code,message,request_id}` coherentes. 400 formato; 401 sesión; 403 permiso sobre recurso visible; 404 recurso no visible; 409 colisión/idempotencia; 422 validación de dominio; 429 límite de solicitudes. Códigos estables definidos en OpenAPI; no filtrar existencia ajena por errores.
- UUID en IDs/clave idempotente y timestamps UTC. Paginación con límite máximo y cursor UUID base64url opaco verificado. DTO serde compartidos en `crates/contracts`; no serializar entidades internas ni datos Auth privilegiados.
- Idempotencia de alta: ámbito usuario verificado+operación+clave, hash normalizado; primera creación 201, repetición devuelve el resultado/status almacenado, payload distinto 409. TTL de retención se documenta y no se borra a ciegas.
- Auth no usa Idempotency-Key de negocio: cuenta con CSRF, manejo de errores y límites propios. Mutaciones de negocio restantes requieren clave y validación server-side.
- Cookies HttpOnly para access/refresh; Secure en HTTPS, SameSite, Path y caducidad explícitos. Validar tamaños reales, rotación y concurrencia. Ningún DTO contiene access_token/refresh_token ni lee cookies HttpOnly desde el frontend.
- CSRF implementado: token ligado al contexto de sesión o previo al login, entregado sin JWT por una lectura same-origin y enviado en header en las mutaciones; origen validado en Worker. Detalle implementado/probado en diseño T004; SameSite es una capa adicional.
- Respuestas de auth/tenant: `Cache-Control: no-store`. No CORS abierto con credenciales. Sin tokens, contraseñas, URLs DB ni PII en logs o errores.

## Interfaz UI 001

Rutas implementadas `/login`, `/registro`, `/onboarding`, `/tiendas` y `/tiendas/{tenantId}` para contexto de tienda. Idioma español, estado de carga/error/sesión vencida, selector y logout accesibles. Se comprueba recarga directa de rutas válidas y estado vacío sin tiendas. `/admin` queda reservado a fase 005; no construir su panel en 001.

## Pruebas contractuales

Validar esquema OpenAPI mediante librería Rust compatible en harness, referencias resueltas, operationId únicos, esquemas de error/cookies/CSRF y respuestas HTTP reales. Probar navegación directa a API con headers de navegador y fetch; Content-Type API siempre JSON para respuestas generadas por la aplicación. Fallos de plataforma externos al Worker se registran como tales, sin prometer controlar su formato.
