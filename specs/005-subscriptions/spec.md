# 005 — Suscripciones y lanzamiento
Dependencia: 004 aceptada.
## Aceptación
- FREE automático en alta; mostrar plan, uso y límites (business-model.md).
- Probar 2 solicitudes concurrentes cuando resta una unidad de cuota: solo una crea registro.
- Límites no afectan resolución/consulta de pedidos previos. Cierre/confirmación de reserva ya contada no incrementa el contador.
- Panel /admin desarrollado en Leptos/Rust y módulo operator Rust en /v1/operator/*: listar tiendas paginadas con plan/uso, ver historial y activar manualmente Pro/Business tras verificar abono externo. Auditar período/actor; no almacenar datos de tarjeta. CLI Rust opcional, no sustituye el panel.
- Operador de plataforma es rol separado, verificado en servidor con membresía activa y MFA antes del piloto externo. OWNER/SELLER no puede consultar ni mutar /operator incluso invocando API directa. Admin solo visualiza metadatos necesarios de tienda/planes, no datos de compradores ni pagos de prendas. Probar escalación de rol y revocación.
- Plan vence: degradación a FREE sin borrar datos. Exportación CSV por tienda. No cobrar automáticamente.
- Gate piloto: restaurar respaldo de muestra, verificar correo/invitación, revisar cuota, política privacidad y avisos, prueba de carga razonable, aprobación de despliegue y hosting.
