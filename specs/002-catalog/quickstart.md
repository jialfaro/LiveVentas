# Validación local — 002

Catálogo, inventario y clientes se pueden usar en el stack local. Entra a
`/tiendas`, selecciona una tienda y abre **Catálogo** o **Clientes**. Sigue el
[arranque HTTPS de 001](../001-foundation/quickstart.md) y usa datos sintéticos.

## Entorno existente

Desde la raíz del repositorio:

```bash
export CARGO_HOME="$PWD/.tools/cargo"
export RUSTUP_HOME="$PWD/.tools/rustup"
export PATH="$PWD/.tools/bin:$CARGO_HOME/bin:$PATH"
export WRANGLER_SEND_METRICS=false
export WRANGLER_WRITE_LOGS=false
```

No instalar otras versiones, activar cloud ni introducir secretos. Setup de Auth,
Supabase y TLS existente en [001 quickstart](../001-foundation/quickstart.md).

## Núcleo de dominio

```bash
cargo test --locked -p liveventas-domain
cargo clippy --locked -p liveventas-domain --all-targets -- -D warnings
cargo check --locked -p liveventas-domain --target wasm32-unknown-unknown
cargo fmt --all -- --check
cargo xtask check-repository
```

Esperado: los tests de catálogo y balance/ajuste pasan junto con los de tenancy,
sin red, Docker ni recursos de pago. Evidencia exacta en `session-t005-domain.md`.
Esto no valida RLS, cuota concurrente ni persistencia de 002.

## Escenarios del gate 002

Alta, cuota, ajuste, aislamiento, reutilización de clientes e idempotencia se
verifican en PostgreSQL, por HTTPS y con la interfaz de escritorio/móvil.

1. Aplicar migración nueva mediante ejecutor Rust/ledger y repetir desde stack
   vacío con SQL presente desde antes de start. No resetear ni borrar volúmenes
   habituales. Primera aplicación y segunda ejecución sin cambios; hashes de
   migraciones 1/2 intactos, runtime sin privilegios elevados y Data API denegada.
2. OWNER A crea producto/variante a S/49.90 (4990 céntimos), inventario 0/0;
   mismo SKU normalizado se rechaza en A y se admite en B. Dos altas por último
   cupo FREE dejan una sola activa; baja libera un cupo y reactivación lo respeta.
3. OWNER A agrega 5 unidades, luego retira 2: físico 3/reservado 0/disponible 3,
   dos movimientos inmutables. Fixture **solo de test** con físico 5/reservado 3:
   retirar 3 da 409 y no altera ninguna tabla; retirar 2 permite físico 3.
4. Repetir ajuste con igual key/payload devuelve snapshot original y no duplica;
   diferente payload da 409. Dos retiros por última unidad dejan un éxito y un
   conflicto. Fallo entre UPDATE e INSERT deja stock/movimientos/auditoría/clave
   sin cambios. Probar overflow y pérdida de membresía antes del reintento.
5. SELLER no crea/modifica catálogo ni ajusta stock; sí consulta y crea clientes.
   Usuario ajeno/inactivo y SQL sin contexto no acceden. FK cruzadas y modificación
   de historial se rechazan. Reusar conexión A→B→sin contexto no filtra identidad.
6. Cliente alias/canal repetido da 409; búsqueda permite reutilizarlo sin editar
   contacto. Otro tenant admite el mismo alias sin exponer el anterior.
7. UI real móvil/escritorio: alta, búsqueda, precio/stock/cuota, ajuste con motivo,
   desactivación/reactivación y cliente/reutilización; teclado y estados. E2E Rust,
   componentes Wasm, errores runtime y endpoints/API sin fallback HTML.

Para ejecutar las pruebas HTTPS y de navegador de catálogo y clientes junto con la regresión 001, usa
`cargo xtask test-auth` con Docker y el entorno local preparados. El harness
inicia y detiene el Worker y ChromeDriver, y usa usuarios sintéticos. La prueba
del contrato se ejecuta con `cargo test --locked -p liveventas-foundation-tests --test openapi`.
Los resultados están en [gate-review.md](gate-review.md).

## CI aplazada

No lanzar Actions mientras persista el bloqueo comunicado por el propietario.
Cuando confirme desbloqueo, validar corrección de arranque 001 y nuevos checks
sobre la rama/commit apropiados, usando solo runners estándar ya autorizados.
Resultados locales no se presentan como CI Linux aprobada. Sin deploy automático.

## Persistencia disponible — avance T005

Con Supabase y TLS preparados según 001, la suite de persistencia se puede
ejecutar de forma independiente.

```bash
cargo xtask check-local-stack
cargo xtask migrate-foundation
cargo test --locked -p liveventas-persistence --features native,test-support --test rls --test onboarding --test catalog
cargo xtask test-data-api
cargo xtask verify-clean-foundation
```

`migrate-foundation` conserva su nombre y ahora registra las tres migraciones:
001, capacidad y catálogo. Una segunda ejecución verifica hashes sin repetir DDL.
`verify-clean-foundation` copia las tres antes de start, aplica con Rust sobre
otro stack vacío, ejecuta también catálogo y la regresión 001, restaura la config
habitual y detiene el temporal conservando volúmenes. Requiere Docker y puertos
locales libres; no realiza reset ni deploy. Usar solo datos sintéticos. Evidencia
en [session-t005-persistence.md](session-t005-persistence.md).
