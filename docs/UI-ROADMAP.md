# Plan de cierre de la interfaz y de la aplicación

Las entregas de mejora visual se siguen en el [plan de rediseño de Weft](UI-REDESIGN.md).

## Objetivo de producto y referencia visual

Entregar una terminal de escritorio profesional, con espacios de proyecto,
navegación lateral, salida organizada en bloques, personalización visual y
asistente integrado. La revisión del 8 de diciembre de 2026 incorpora las
capturas aportadas por el usuario. La captura actual de Weft evidencia texto
demasiado pequeño, pestañas poco reconocibles, escasa jerarquía y una barra
de estado difícil de leer. Esos defectos pasan a ser prioridad de producto.

Las capturas de Warp orientan capacidades y calidad esperada. Weft tendrá
composición, iconografía, textos y temas propios. La calidad se evalúa por
legibilidad, coherencia, interacción y rendimiento de la ventana real.

## Dirección técnica vigente

Por aclaración del usuario, el escritorio pasa a **Tauri + Svelte + TypeScript
+ Tailwind CSS**, con Rust para PTY/ConPTY, motor VT, grid, bloques, historial,
espacios, configuración y agente. La decisión previa de controles GPU propios
queda reemplazada. La arquitectura de limusic sirve como referencia técnica.
El diseño de Weft y sus recursos se desarrollan de forma propia.

[Decisión y migración](ADR-TAURI-UI.md). El orden de trabajo y el estado
por fase se mantienen en [DESKTOP-PHASES.md](DESKTOP-PHASES.md).

### Prioridad de migración

- [x] Scaffold reproducible de Svelte, TypeScript y Tailwind con dependencias
  resueltas mediante el gestor de paquetes y lockfile.
- [ ] Host Tauri reutilizando los crates actuales y sus datos.
- [ ] Contrato IPC tipado para sesiones, entrada, resize, cambios de grid,
  historial, pestañas, espacios, temas y eventos del agente.
- [ ] Sesión real completa desde el WebView con salida incremental agrupada,
  backpressure, cierre y pruebas de teclas/Unicode/IME/pantalla alternativa.
- [ ] Prueba de render del terminal y mediciones antes de elegir su backend
  definitivo. Rust conserva el estado VT autoritativo.
- [ ] Portar la navegación y ajustes ya implementados a componentes Svelte
  con Tailwind, incluyendo accesibilidad y pruebas de comportamiento.
- [ ] Medir conjuntamente procesos Rust y WebView y adaptar CI/paquetes.

## Hito previo obligatorio de diseño

- [ ] Definir tokens de color, separación, tipografía, radios, bordes y estados
  para toda la UI. Definir fuente de interfaz y fuente monoespaciada del terminal.
- [ ] Corregir tamaño inicial de texto, escala HiDPI, contraste y cursor. Probar
  texto de interfaz de 13–14 px lógicos y terminal de 14–16 px como punto de
  partida ajustable, con zoom de teclado y restablecimiento.
- [ ] Diseñar tres pantallas de Weft con contenido representativo: terminal
  trabajando, apariencia y espacio restaurado con asistente abierto.
- [ ] Revisar las tres pantallas con el usuario antes de dar por cerrada la
  dirección visual y extenderla a todas las vistas.
- [ ] Implementar un primer recorrido visual en la ventana de Fedora y
  capturarlo a 1280×800 y 1920×1080, con escalas 100 %, 150 % y 200 %.

Aceptación: texto legible, pestaña y panel activos reconocibles, controles sin
solapamiento y mismas reglas visuales en las tres pantallas. Registrar cada
captura con tamaño de ventana, escala y tema. La revisión visual acompaña
los tests de comportamiento.

## Hitos de interfaz

### 1. Ventana y navegación

- [ ] Barra superior con espacio activo, búsqueda global y accesos a nueva
  pestaña, divisiones y ajustes. Cada icono tiene tooltip y nombre accesible.
- [ ] Lateral redimensionable y plegable con pestañas verticales buscables,
  grupos por espacio y estados de proceso activo, terminado y error.
- [ ] Preferencia persistente para disposición horizontal o vertical.
- [ ] Panel de herramientas con explorador de proyecto de solo lectura,
  historial y conversaciones. Carga de carpetas bajo demanda y exclusión de
  directorios voluminosos por defecto, configurable por proyecto.
- [ ] Barra de pestañas y accesos visibles a apariencia, espacios y asistente.
- [ ] Foco visible y acciones equivalentes desde la paleta.
- [ ] Verificación GPU en Linux, macOS y Windows con escalas 100 % y 200 %.
- [ ] Controles accesibles mediante teclado y lector de pantalla.

Aceptación: abrir pestaña, dividir, cambiar foco, buscar y volver a escribir
usando teclado y ratón en los tres sistemas.

### 1b. Superficie de terminal y bloques

- [ ] Presentar comando, directorio, duración y código de salida con jerarquía
  clara usando los bloques ya existentes del motor y la integración del shell.
- [ ] Acciones de copiar comando, copiar salida, contraer y buscar un bloque.
- [ ] Entrada multilínea legible, historial y completado con foco explícito.
- [ ] Mostrar contexto Git cuando esté disponible mediante consultas asíncronas
  acotadas, actualizadas por cambios relevantes del directorio o del comando.
- [ ] Probar vim, less y otros programas de pantalla alternativa, selección,
  scrollback y programas sin marcadores de integración.

Aceptación: ejecutar, seleccionar, copiar y contraer bloques con teclado y
ratón. La salida a pantalla alternativa conserva su comportamiento y el
render sigue respondiendo bajo salida intensa.

### 2. Pestañas para trabajo diario

- [x] Nombre manual con prioridad sobre el título del shell.
- [ ] Renombrado inline, menú contextual y botón visible para crear pestaña.
- [x] Fijar y desfijar desde la paleta, indicador visible y persistencia.
- [x] Reordenar con teclado conservando el foco.
- [ ] Reordenar mediante arrastre.
- [ ] Color por pestaña y reapertura de la última cerrada.
- [ ] Pestañas fijadas al principio y protegidas de cerrar las demás.

Aceptación: localizar y organizar doce pestañas y recuperar sus nombres,
orden, colores, fijación y foco al reiniciar.

### 3. Apariencia

- [ ] Ajustes con temas claro, oscuro, del sistema y alto contraste.
- [ ] Pantalla de ajustes con categorías, búsqueda, selectores, sliders,
  interruptores y atajos editables con detección de conflictos.
- [ ] Galería de temas propios con miniaturas y vista previa del terminal,
  lateral, pestañas, bloques y asistente.
- [ ] Densidad, padding y opacidad configurables con valores predeterminados
  legibles. Medir el impacto de transparencias antes de incorporarlas.
- [ ] Fuente, tamaño, cursor, selección, fondo y paleta ANSI configurables.
- [ ] Vista previa con salida real, aplicar, cancelar y restablecer.
- [ ] Importar y exportar el formato TOML existente con errores por campo.

Aceptación: cambiar el tema con un proceso activo, cancelar la vista previa
y reproducir un tema exportado al importarlo.

### 4. Espacios guardados

- [ ] Distinguir historial de comandos de espacios de trabajo con nombre.
- [ ] Guardar, duplicar, abrir y recuperar el último espacio.
- [ ] Conservar pestañas, nombres, pines, splits, proporciones, directorios y foco.
- [ ] Recuperación tras cierre abrupto y aviso de directorios inexistentes.
- [ ] Revisar comandos de arranque antes de ejecutarlos al restaurar.

Aceptación: recuperar un espacio Backend con tres pestañas y dos splits,
incluido un cierre abrupto. Restaurar abre shells nuevos. La continuidad
de procesos requiere un diseño posterior de sesiones persistentes.

### 5. Asistente y consumo de IA

- [ ] Proveedor y modelo, contexto visible, cancelación y aprobación de herramientas.
- [ ] Panel gráfico de conversación con respuesta en streaming, bloques de
  código copiables y estado visible de las herramientas.
- [ ] Página de uso con filtros de proyecto, modelo y período, detalles por
  solicitud y avisos de presupuesto.
- [ ] Registro por solicitud con tokens de entrada y salida, caché cuando el
  proveedor la informe, latencia, estado y coste estimado con tarifa fechada.
- [ ] Totales por conversación, proyecto, modelo y período.
- [ ] Reintentos registrados individualmente y streaming sin doble contabilización.
- [ ] Uso no informado y precio desconocido visibles como estados explícitos.
- [ ] Retención y borrado locales, aviso de presupuesto mensual configurable.

Aceptación: proveedor de prueba con éxito, fallo, cancelación, reintento y
respuesta sin uso. Los totales coinciden con las solicitudes enviadas. La
terminal funciona desde el primer arranque sin configurar IA.

## Puertas de lanzamiento

1. Medir la ventana GPU real por plataforma. Objetivos existentes del proyecto:
   arranque frío inferior a 250 ms, memoria en reposo inferior a 120 MB,
   60 FPS bajo salida intensa y búsqueda p95 inferior a 50 ms sobre 100 000
   bloques. Establecer hardware, corpus y condiciones reproducibles.
   Separar memoria de Weft y procesos hijos, medir latencia tecla a pintura
   y repetir con una y doce pestañas y streaming de IA. Estos son objetivos,
   pendientes de certificación en la ventana real.
2. Cinco personas prueban renombrar y fijar, personalizar apariencia, recuperar
   un espacio y consultar consumo. Umbral propuesto: cuatro de cinco completan
   cada tarea sin ayuda. Verificar IME, Unicode, foco, portapapeles y undo/redo GPU.
3. Verificar migraciones, cierres abruptos, segunda ventana y base ocupada.
4. Instalar y actualizar conservando configuración en dos distribuciones Linux,
   macOS y Windows 11. Verificar desinstalación y una semana de uso diario
   sin bloqueos ni pérdida de estado.

## Orden de ejecución

1. Resolver legibilidad y escalado, diseñar las tres pantallas y validar la
   integración Tauri/Svelte/Tailwind con una sesión real medida en Fedora.
2. Construir barra superior, lateral, pestañas y panel de ajustes con el
   sistema visual aprobado. Completar nombres, fijación y reordenación.
3. Integrar bloques, explorador y espacios guardados. Cerrar el recorrido
   crear Backend, renombrar y fijar, dividir, guardar, cerrar y restaurar.
4. Completar galería de temas, tipografía y personalización de todo el escritorio.
5. Completar conversación de IA y página de consumo.
6. Verificar accesibilidad, rendimiento, recuperación y distribución en las
   tres plataformas, además de la revisión visual final.

Cada comportamiento incorpora su prueba y pasa el gate. Las casillas se
marcan al verificar la entrega. UI terminada requiere revisión visual de
terminal, ajustes y asistente, todos los recorridos aceptados y mediciones
del escritorio real en Linux, macOS y Windows.

## Avance verificado

Segunda entrega en curso de revisión visual: el render GPU usa el tamaño de
fuente configurado al dar forma al texto, con base de 15 px y línea de 22 px
lógicos. Recalcula las medidas cuando cambia la escala del monitor y renueva
la caché al cambiar métricas o ancho. La barra admite cambiar de pestaña por
clic con hit testing sobre sus etiquetas visibles. Pruebas de cambio de
métricas y pestañas recortadas incorporadas. Gate completo aprobado en Linux.
Pendientes las capturas y la aceptación visual en Fedora y otros sistemas.

Primera entrega: fijación desde la paleta compartida por GPU y TUI, orden con
las fijadas al principio, foco conservado, indicador `[pin]` y restauración
del estado. Tests de comportamiento cubren fijar, desfijar, restaurar y leer
layouts anteriores. El gate completo pasó en Linux con Bash. Pendiente la
verificación visual en las tres plataformas. Los nombres personalizados se incorporaron en la tercera entrega.

### Tercera entrega funcional

- Barra GPU con accesos a nueva pestaña, división, historial, apariencia y asistente.
- Renombrado, orden por teclado y persistencia de títulos manuales. La tira
  mantiene visible la pestaña activa y la paleta desplaza las acciones en ventanas bajas.
- Espacios con nombre en redb, abrir en nuevas pestañas conservando las actuales.
  Directorio nativo y foco por panel, compatibilidad con datos anteriores.
- Apariencia con cuatro temas propios, tamaño de fuente 8–48, vista previa,
  guardar y cancelar con teclado o ratón, y zoom temporal Ctrl +/-/0.
- Respuestas IA incrementales y uso informado por solicitud en la conversación,
  incluyendo tokens entrada/salida/caché, proveedor y modelo. Datos ausentes
  visibles. Cancelación durante espera de red. Costes y agregación persistente
  por proyecto/período siguen pendientes.

Pendiente para cierre completo: navegación vertical y explorador, bloques con
acciones gráficas, arrastre y reapertura de pestañas, edición completa de temas,
fuentes y atajos, página persistente de consumo, accesibilidad de los controles
GPU y certificación visual, de rendimiento y de paquetes en las tres plataformas.

## Referencias

- [Plan histórico](PLAN.md)
- [Arquitectura](ARCHITECTURE.md)
- [Guía de uso](USER_GUIDE.md)
- [Pestañas de Warp](https://docs.warp.dev/terminal/windows/tabs/)
- [Configuraciones de Warp](https://docs.warp.dev/terminal/windows/tab-configs/)
