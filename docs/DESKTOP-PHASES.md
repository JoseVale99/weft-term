# Fases de entrega del escritorio Tauri

## Fase 1 — Sesión real

- [x] Host Tauri compilable en Fedora.
- [x] Svelte y Tailwind conectados con el motor Rust por IPC tipado.
- [x] Abrir, escribir, leer salida, redimensionar y cerrar una sesión PTY real.
- [x] Mantener parser VT, grid y respuestas del terminal en Rust.
- [x] Pruebas del puente con PTY real y validación de tamaño e identificadores.

Aceptación: una orden escrita desde el WebView produce salida del proceso
real, los programas interactivos reciben teclas y resize, y cerrar libera
el proceso. La interfaz informa fallos de conexión y ejecución.

## Fase 2 — Escritorio de trabajo

- [x] Navegación lateral, pestañas con nombre, fijación y cierre.
- [x] Reordenación con controles y reapertura de la última pestaña cerrada.
- [x] Arrastre para reordenar y comprobación de atajos en la ventana nativa de Fedora.
- [x] Selección, copiar/pegar y scrollback desde el estado Rust.
- [x] Verificar composición Unicode, portapapeles y selección en la ventana Tauri nativa de Fedora.
- [x] Splits con foco y resize, nuevos shells con directorio correcto.
- [x] Espacios de pestañas guardados y restaurados mediante redb.
- [x] Restauración de espacios con splits anteriores.

Aceptación: recuperar un espacio con varias pestañas y paneles y usarlo con
teclado y ratón. Persistencia y procesos pertenecen al backend Rust.

## Fase 3 — Apariencia y bloques

- [x] Galería de doce temas propios con búsqueda, filtros oscuro/claro y paletas ANSI compartidas con Rust.
- [x] Iconografía Lucide coherente en navegación, pestañas y acciones con nombres accesibles.

- [x] Temas, fuentes, cursor, densidad y atajos desde ajustes Svelte.
- [x] Vista previa, guardar/cancelar e importación/exportación TOML de apariencia.
- [x] Bloques de comandos con copiar, contraer, buscar y estado de ejecución.
- [x] Explorador de proyecto y búsqueda global acotados al espacio actual.

Aceptación: las pantallas de terminal, ajustes y espacio restaurado tienen
un diseño propio coherente, legible y accesible a diferentes escalas.

## Fase 4 — IA y consumo

- [x] Conversación con streaming, contexto visible y aprobación de herramientas.
- [x] Cancelación, reintento, errores y modelos locales/remotos.
- [x] Tokens y solicitudes persistidos por conversación, proyecto y modelo.
- [x] Costes estimados con tarifas fechadas y estados de datos desconocidos.
- [x] Filtros temporales, retención y presupuesto configurable.

Aceptación: un proveedor de prueba demuestra éxito, error, reintento y
cancelación. Los totales coinciden con solicitudes y respuestas reales.
La aprobación y el registro están verificados con un servidor de prueba
local en las pruebas del puente; falta el recorrido con un proveedor real
en la ventana de Fedora, que pertenece a la revisión de la fase 5.

## Fase 5 — Certificación y distribución

- [ ] Corpus VT y pruebas del bridge en Linux, Windows y macOS.
- [ ] Pruebas de interacción frontend y controles accesibles.
- [ ] Medir memoria Rust + WebView, arranque, frame time y latencia de teclado.
- [x] Añadir CI de frontend y host Tauri para Linux, macOS y Windows.
- [ ] Verificar ese CI en runners reales y completar bundles e instalación/actualización conservando datos.
- [ ] Revisión visual real y una semana de uso diario.

Cada fase se verifica antes de marcar sus tareas. La app se considera terminada
al completar las cinco fases. El [plan funcional](UI-ROADMAP.md) mantiene el
detalle y los presupuestos. El render GPU y TUI existentes permiten comparar
regresiones durante la migración.

## Comprobaciones locales de esta entrega

La ventana nativa de Fedora se probó con WebKitGTK sobre un compositor virtual
y un perfil temporal. Se comprobó entrada y salida del PTY, el directorio de
un nuevo panel después de un `cd`, el cambio de foco por teclado y el ajuste del
PTY de 39 a 27 columnas al arrastrar. La selección de salida llegó al
portapapeles del sistema. El pegado ejecutado desde el terminal escribió el texto
esperado en un archivo. GTK compuso y envió `日` al PTY mediante su entrada Unicode.
Se verificó que cerrar el panel termina su proceso, que arrastrar una pestaña
cambia su posición y que restaurar el espacio recupera las dos pestañas y
sus paneles con el foco guardado. En la misma ventana se localizaron archivos
por nombre y se expandió un bloque real para ver su comando, salida y estado.
La importación TOML cambió la vista previa y el atajo de búsqueda. Se comprobó
que la exportación al portapapeles contiene los mismos valores que quedaron
guardados en el perfil.

## Fase 4 en esta entrega

La conversación vive en el panel Asistente: responde en streaming, muestra
proveedor y modelo, guarda cada solicitud con sus tokens, latencia y coste
estimado, y propone órdenes que requieren aprobación explícita. Una orden
aprobada se envía a la terminal activa; una rechazada se informa al modelo.
El asistente se abastece del directorio del espacio y de los comandos
recientes del panel enfocado. La cancelación corta la espera del proveedor
sin contabilizar dos veces y el reintento reenvía el último mensaje sin
duplicarlo.

El consumo se persiste en redb con retención configurable
(`agent.retention_days`), tarifas fechadas (`[[agent.rate]]` con `since`),
presupuesto mensual (`agent.monthly_budget`) y estados explícitos cuando el
proveedor no informa tokens o no hay tarifa para el modelo. La vista Consumo
de IA agrega totales por modelo y por proyecto con filtros de período.

Las pruebas del puente cubren con un servidor de prueba local el streaming
con usage, el error HTTP, la cancelación con la conexión abierta, el bucle
de herramientas con aprobación, el reintento sin duplicado, la estimación
de costes con tarifas fechadas y el registro de cada solicitud en redb.
Las pruebas de interfaz cubren el reducer de la conversación y la
agregación y formato del consumo. La comprobación con un proveedor real en
la ventana de Fedora queda para la revisión visual de la fase 5.

Las comprobaciones automatizadas incluyen 12 pruebas de interfaz y 20 del
host Tauri, con PTY y redb reales. También pasaron la comprobación de tipos
de Svelte, Clippy, el build con recursos embebidos y `cargo xtask gate`.
La certificación en macOS y Windows pertenece a la fase 5.

Para abrir la aplicación desde una sesión gráfica de Fedora:

```sh
cd ui
npm run desktop -- dev
```

El servidor `npm run dev` sirve la interfaz en un navegador. Las sesiones
reales se ejecutan en el host Tauri. Solo una instancia puede abrir la
misma base redb.
