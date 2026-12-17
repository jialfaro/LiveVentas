# Constitución de LiveVentas
Versión 0.2.0 · 2026-12-16
## I. Valor antes de complejidad
Monolito modular para el MVP. Toda dependencia, servicio y proceso adicional debe resolver una historia verificable. Prohibido introducir Kubernetes, mensajería distribuida o IA de pago sin ADR aprobado.
## II. Seguridad y aislamiento no negociables
Todo dato operativo tiene tenant_id y políticas RLS. La identidad proviene de token validado, pertenencia/rol de la BD. Identificadores del cliente no confieren autorización. Usar permisos mínimos, pruebas negativas cross-tenant, secretos fuera del repo y de logs, TLS, validación de entradas y control de abuso. No utilizar claves privilegiadas en frontend ni para operaciones rutinarias del tenant. Nunca usar datos personales reales en seed o tests.
## III. Integridad de dinero e inventario
PEN en céntimos enteros, tiempos UTC con presentación America/Lima. Stock jamás negativo; transacciones atómicas en PostgreSQL con locks ordenados. Idempotencia de compras, reservas y registros de pago. Historial inmutable de movimientos y transiciones. Pagos manuales no equivalen a confirmación bancaria.
## IV. SDD y calidad medible
Cada cambio comienza con especificación, aceptación, plan y tareas. Unit tests de dominio; integración con PostgreSQL real, RLS, concurrencia y contratos; smoke E2E. Toda tarea terminada exige evidencias, sin declarar pruebas que no se ejecutaron. CI: build, formato, lint, pruebas, auditoría de dependencias y secretos.
## V. Zero spend hasta autorización
Desarrollo local primero. Prohibido aprovisionar infraestructura real, agregar tarjeta, plan pago, usar proveedores con sobrecostos automáticos o publicar datos sin permiso explícito del propietario. Para piloto verificar cuotas y términos. Antes de cobrar, definir respaldo/restauración, monitoreo, privacidad, soporte y autenticación de producción.
## VI. UX operativa
Responsive mobile/tablet/desktop, español peruano, navegación accesible con teclado, foco visible; estados vacío/error/carga; formularios rápidos durante live, confirmación para cancelaciones y devoluciones. No exponer PII en pantalla pública.
## VII. Lenguaje único
Todo código propio de aplicación y automatización se escribe en Rust: frontend y backoffice web, API de comercio y administrativa, herramientas CLI, integraciones y tests. No añadir otro lenguaje de programación propio. HTML/CSS, SQL declarativo y consultas de persistencia/seguridad transaccional (control de transacciones Rust; cualquier excepción procedimental requiere aprobación), configuración declarativa y artefactos JS autogenerados de interoperabilidad Wasm son excepciones técnicas, no capas de lógica de negocio. Mantener el workspace reproducible y validar compatibilidad por target.
## Gobernanza
AGENTS.md obliga a aplicar estos principios. Todo cambio a esta constitución debe documentarse mediante ADR, actualizar especificaciones afectadas y contar con aprobación. Ante conflicto: seguridad e integridad por encima del plazo; pedir decisión si cambia alcance o gasto. No inventar resultados.
