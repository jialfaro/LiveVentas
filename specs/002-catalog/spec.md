# 002 — Catálogo, inventario y clientes
Dependencia: 001 aceptada.
## Aceptación
- Alta de producto con talla/color/SKU único en tienda, precio >=0 en céntimos, variante activa.
- Ajuste de stock crea movimiento y actor; si nuevo on_hand < reserved, 409 sin efectos; SELLER no ajusta stock.
- Listado/búsqueda por SKU/nombre, muestra disponible = on_hand - reserved; variantes usadas se desactivan, no se borran.
- Cliente con alias y canal, contacto opcional; duplicado del mismo alias/canal requiere reutilizar registro.
- Aislamiento de producto, stock y clientes entre tiendas; RLS, FK y pruebas de cuota. Foto opcional privada, validar formato/tamaño y acceso; puede posponerse hasta medir almacenamiento.
