# Fases de entrega del escritorio Tauri

## Fase 1 — Sesión real

- [ ] Host Tauri compilable en Fedora.
- [ ] Svelte y Tailwind conectados con el motor Rust por IPC tipado.
- [ ] Abrir, escribir, leer salida, redimensionar y cerrar una sesión PTY real.
- [ ] Mantener parser VT, grid y respuestas del terminal en Rust.
- [ ] Pruebas del puente con PTY real y validación de tamaño e identificadores.

Aceptación: una orden escrita desde el WebView produce salida del proceso
real, los programas interactivos reciben teclas y resize, y cerrar libera
el proceso. La interfaz informa fallos de conexión y ejecución.

## Fase 2 — Escritorio de trabajo

- [ ] Navegación lateral, pestañas con nombre, fijación, reordenación y cierre.
- [ ] Selección, copiar/pegar, scrollback e IME en el nuevo render.
- [ ] Splits con foco y resize, nuevos shells con directorio correcto.
- [ ] Espacios guardados y restauración mediante redb.

Aceptación: recuperar un espacio con varias pestañas y paneles y usarlo con
teclado y ratón. Persistencia y procesos pertenecen al backend Rust.

## Fase 3 — Apariencia y bloques

- [ ] Temas, fuentes, cursor, densidad y atajos desde ajustes Svelte.
- [ ] Vista previa, guardar/cancelar e importación/exportación.
- [ ] Bloques de comandos con copiar, contraer, buscar y estado de ejecución.
- [ ] Explorador de proyecto y búsqueda global acotados al espacio actual.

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
- [ ] Adaptar CI, bundles e instalación/actualización conservando datos.
- [ ] Revisión visual real y una semana de uso diario.

Cada fase se verifica antes de marcar sus tareas. La app se considera terminada
al completar las cinco fases. El [plan funcional](UI-ROADMAP.md) mantiene el
detalle y los presupuestos. El render GPU y TUI existentes permiten comparar
regresiones durante la migración.
