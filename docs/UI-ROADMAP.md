# Plan de cierre de la interfaz y de la aplicación

## Dirección técnica

Mantener la aplicación de escritorio en Rust con winit, wgpu y glyphon.
El motor de terminal permanece independiente de la interfaz. Evaluar widgets
Rust si los controles propios dificultan accesibilidad, foco o mantenimiento.
Comprobar esa decisión con teclado, ratón, escalado y lector de pantalla.

## Hitos de interfaz

### 1. Ventana y navegación

- [ ] Barra de pestañas y accesos visibles a apariencia, espacios y asistente.
- [ ] Foco visible y acciones equivalentes desde la paleta.
- [ ] Verificación GPU en Linux, macOS y Windows con escalas 100 % y 200 %.
- [ ] Controles accesibles mediante teclado y lector de pantalla.

Aceptación: abrir pestaña, dividir, cambiar foco, buscar y volver a escribir
usando teclado y ratón en los tres sistemas.

### 2. Pestañas para trabajo diario

- [ ] Nombre manual con prioridad sobre el título del shell.
- [x] Fijar y desfijar desde la paleta, indicador visible y persistencia.
- [ ] Reordenar con teclado y arrastre conservando el foco.
- [ ] Color por pestaña y reapertura de la última cerrada.
- [ ] Pestañas fijadas al principio y protegidas de cerrar las demás.

Aceptación: localizar y organizar doce pestañas y recuperar sus nombres,
orden, colores, fijación y foco al reiniciar.

### 3. Apariencia

- [ ] Ajustes con temas claro, oscuro, del sistema y alto contraste.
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

Primero cerrar el recorrido crear Backend, renombrar y fijar, dividir,
guardar, cerrar y restaurar. Seguir con apariencia, consumo de IA y las
puertas de lanzamiento. Cada comportamiento incorpora su prueba y pasa
el gate. Las casillas se marcan al verificar la entrega.

Las pestañas horizontales son la propuesta inicial. Evaluar pestañas verticales
y grupos después de probar doce pestañas. La referencia funcional a otros
terminales se implementa con diseño, textos y recursos propios de Weft.

## Avance verificado

Primera entrega: fijación desde la paleta compartida por GPU y TUI, orden con
las fijadas al principio, foco conservado, indicador `[pin]` y restauración
del estado. Tests de comportamiento cubren fijar, desfijar, restaurar y leer
layouts anteriores. El gate completo pasó en Linux con Bash. Pendiente la
verificación visual en las tres plataformas. Renombrar pestañas sigue pendiente.

## Referencias

- [Plan histórico](PLAN.md)
- [Arquitectura](ARCHITECTURE.md)
- [Guía de uso](USER_GUIDE.md)
- [Pestañas de Warp](https://docs.warp.dev/terminal/windows/tabs/)
- [Configuraciones de Warp](https://docs.warp.dev/terminal/windows/tab-configs/)
