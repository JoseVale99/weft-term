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

- [ ] Conversación con streaming, contexto visible y aprobación de herramientas.
- [ ] Cancelación, reintento, errores y modelos locales/remotos.
- [ ] Tokens y solicitudes persistidos por conversación, proyecto y modelo.
- [ ] Costes estimados con tarifas fechadas y estados de datos desconocidos.
- [ ] Filtros temporales, retención y presupuesto configurable.

Aceptación: un proveedor de prueba demuestra éxito, error, reintento y
cancelación. Los totales coinciden con solicitudes y respuestas reales.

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
