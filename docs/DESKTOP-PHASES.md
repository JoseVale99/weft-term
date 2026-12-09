# Fases de entrega del escritorio Tauri

## Fase 1 — Sesión real

- [x] Host Tauri compilable en Fedora.
- [x] Svelte y Tailwind conectados con el motor Rust por IPC tipado.
- [ ] Abrir, escribir, leer salida, redimensionar y cerrar una sesión PTY real.
- [x] Mantener parser VT, grid y respuestas del terminal en Rust.
- [x] Pruebas del puente con PTY real y validación de tamaño e identificadores.

Aceptación: una orden escrita desde el WebView produce salida del proceso
real, los programas interactivos reciben teclas y resize, y cerrar libera
el proceso. La interfaz informa fallos de conexión y ejecución.

## Fase 2 — Escritorio de trabajo

- [x] Navegación lateral, pestañas con nombre, fijación y cierre.
- [x] Reordenación con controles y reapertura de la última pestaña cerrada.
- [ ] Arrastre para reordenar y comprobación de atajos en la ventana nativa.
- [x] Selección, copiar/pegar y scrollback desde el estado Rust.
- [ ] Certificar IME, portapapeles y selección en la ventana Tauri nativa.
- [ ] Splits con foco y resize, nuevos shells con directorio correcto.
- [x] Espacios de pestañas guardados y restaurados mediante redb.
- [ ] Restauración de espacios con splits anteriores.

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
- [x] Añadir CI de frontend y host Tauri para Linux, macOS y Windows.
- [ ] Verificar ese CI en runners reales y completar bundles e instalación/actualización conservando datos.
- [ ] Revisión visual real y una semana de uso diario.

Cada fase se verifica antes de marcar sus tareas. La app se considera terminada
al completar las cinco fases. El [plan funcional](UI-ROADMAP.md) mantiene el
detalle y los presupuestos. El render GPU y TUI existentes permiten comparar
regresiones durante la migración.

## Comprobaciones locales de esta entrega

El host se compila con WebKitGTK de Fedora. Cinco pruebas iniciales del puente
usan PTY real. La interfaz pasa comprobación de tipos y compilación de Vite,
y el codificador de teclado y pegado tiene pruebas ejecutables con Node.
La página de apariencia fue revisada en el navegador con selección de temas
y cancelación de cambios. El binario nativo falla al inicializar GTK en la
sesión del agente, que carece de DISPLAY y WAYLAND_DISPLAY. La comprobación
interactiva de entrada y salida desde la ventana nativa sigue pendiente.

Para abrir la aplicación desde una sesión gráfica de Fedora:

```sh
cd ui
npm run desktop -- dev
```

El servidor `npm run dev` permite revisar la interfaz en el navegador. Las
sesiones reales se ejecutan a través del host Tauri, iniciado con `desktop dev`.
Cerrar otras instancias de Weft libera el acceso exclusivo a la base redb.

Actualización de verificación: las pruebas del host incluyen ocho casos de
sesiones y cinco de espacios con PTY/redb reales. La escritura PTY usa una
cola acotada y un writer independiente para mantener cierre y snapshots
responsivos cuando el hijo deja de leer. La interfaz tiene seis pruebas de
teclas, pegado y extracción de selección. Los builds frontend y del host
con assets embebidos compilan en Fedora. Las fases 3–5 siguen pendientes de
sus entregas y de la certificación nativa.
