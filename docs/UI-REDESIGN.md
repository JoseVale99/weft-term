# Plan de rediseño de Weft

El objetivo es que la ventana de escritorio se sienta como una herramienta de trabajo: sesiones fáciles de identificar, terminal protagonista, paneles legibles y ajustes coherentes. Este plan desarrolla la mejora visual del [plan funcional](UI-ROADMAP.md). La [certificación del escritorio](DESKTOP-PHASES.md#fase-5--certificación-y-distribución) conserva su propio seguimiento.

## Punto de partida

Ya están disponibles las pestañas, los splits, los espacios guardados, el explorador, los bloques y la búsqueda. Apariencia tiene galería con vista previa, sincronización con el sistema e importación y exportación TOML. Los ajustes de IA ya permiten elegir proveedor, URL y modelo e introducir una clave de sesión.

## 1. Acordar la dirección visual

- [x] Diseñar primero la pantalla de trabajo con un proyecto abierto, dos sesiones, el explorador visible y un comando ya ejecutado.
- [x] Aplicar esa dirección a dos pantallas adicionales: Apariencia y Asistente.
- [x] Unificar tipografía, espaciado, contraste y estados de selección y foco. Usar monoespaciada para comandos, rutas y salida.
- [ ] Revisar las tres pantallas con el usuario y registrar las decisiones antes de extender el diseño.

**Criterio de cierre.** La propuesta permite reconocer la sesión activa, el panel enfocado y las acciones principales sin abrir menús. Las tres pantallas comparten la misma jerarquía visual.

**Evidencia.** El [prototipo navegable](ui-redesign/index.html) tiene tres vistas con datos de ejemplo. Se revisaron sus capturas en Chromium a 1280 × 850. Los enlaces laterales cambian de vista y los controles ilustran el diseño.

**Dirección propuesta.** La terminal ocupa el centro, el nombre de la sesión precede a la ruta y la barra superior reúne las herramientas. En las tres vistas se usa tipografía de sistema para la interfaz y monoespaciada para rutas, comandos y salida. La selección usa fondo y borde con acento. El panel enfocado suma la etiqueta «En foco» y las órdenes pendientes se distinguen con ámbar y texto explícito.

## 2. Rediseñar el espacio de trabajo

- [ ] Dar prioridad al nombre de la sesión o del proyecto y mostrar la ruta como contexto secundario. Mantener visibles los nombres personalizados y las sesiones fijadas.
- [ ] Agrupar búsqueda, explorador, bloques y divisiones en la barra de trabajo, con un estado visible para la herramienta activa.
- [ ] Dar más espacio útil a la terminal y distinguir con claridad el panel enfocado. Mostrar directorio, rama y estado cuando estén disponibles.
- [ ] Mejorar la jerarquía de carpetas, archivos y bloques. Conservar las acciones de copiar, plegar y buscar con ratón y teclado.

**Criterio de cierre.** Desde una ventana con dos sesiones se puede cambiar de sesión, dividir un panel, ubicar un archivo y revisar un bloque. Renombrar, reordenar y restaurar un espacio conserva su comportamiento.

## 3. Ampliar la personalización

- [ ] Organizar los ajustes en Temas, Texto y cursor, Ventana, Paneles y Atajos.
- [ ] Dar acceso directo a la densidad, el tamaño de texto y la visibilidad de los paneles.
- [ ] Añadir un editor de temas para fondo, texto, acento y paleta ANSI, con vista previa y acciones de guardar, cancelar y restablecer.
- [ ] Comprobar que los cambios conviven con el modo del sistema y que la apariencia se puede exportar e importar mediante TOML.

**Criterio de cierre.** Se puede crear un tema, aplicarlo, reiniciar Weft y recuperar la misma apariencia. Cancelar devuelve los valores guardados. Un TOML con valores inválidos informa el error y conserva la configuración vigente.

## 4. Integrar mejor el asistente

- [ ] Mostrar el proveedor y el modelo activos en la conversación, con acceso directo a sus ajustes.
- [ ] Añadir una prueba de conexión que indique si el problema es la credencial, el modelo o el servidor, según la respuesta recibida.
- [ ] Dar estados visuales claros a la respuesta en curso, el error, el reintento y las acciones pendientes de aprobación.

**Criterio de cierre.** Desde el asistente se puede revisar la conexión, enviar un mensaje y reconocer el estado de la respuesta. Las órdenes propuestas siguen requiriendo la aprobación configurada y la prueba de conexión no muestra la clave.

## 5. Validar en la ventana nativa

- [ ] Revisar la ventana de Fedora con temas claro y oscuro, escalas normal y HiDPI, y navegación con teclado.
- [ ] Recorrer el flujo de trabajo completo: abrir un proyecto, dividir el terminal, buscar un archivo, cambiar el tema y consultar al asistente.
- [ ] Comparar arranque y respuesta del teclado con la versión anterior. Registrar resultados y corregir regresiones del recorrido.

**Criterio de cierre.** El recorrido funciona en la ventana nativa, los controles siguen siendo legibles y operables en las escalas revisadas, y quedan registradas las comprobaciones de rendimiento.

## Cómo trabajar el plan

Completar la primera pantalla de la etapa 1 antes de extender el diseño al resto. Para cada etapa, dejar una captura o evidencia del recorrido, anotar qué se verificó y marcar solo las tareas terminadas. Añadir una prueba de comportamiento cuando cambie una interacción o una preferencia persistente.
