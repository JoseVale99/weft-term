# Plan de rediseño de Weft

El objetivo es que la ventana de escritorio se sienta como una herramienta de trabajo: sesiones fáciles de identificar, terminal protagonista, paneles legibles y ajustes coherentes. Este plan desarrolla la mejora visual del [plan funcional](UI-ROADMAP.md). La [certificación del escritorio](DESKTOP-PHASES.md#fase-5--certificación-y-distribución) conserva su propio seguimiento.

## Punto de partida

Ya están disponibles las pestañas, los splits, los espacios guardados, el explorador, los bloques y la búsqueda. Apariencia tiene galería con vista previa, sincronización con el sistema e importación y exportación TOML. Los ajustes de IA ya permiten elegir proveedor, URL y modelo e introducir una clave de sesión.

## 1. Acordar la dirección visual

- [x] Diseñar primero la pantalla de trabajo con un proyecto abierto, dos sesiones, el explorador visible y un comando ya ejecutado.
- [x] Aplicar esa dirección a dos pantallas adicionales: Apariencia y Asistente.
- [x] Unificar tipografía, espaciado, contraste y estados de selección y foco. Usar monoespaciada para comandos, rutas y salida.
- [x] Revisar las tres pantallas con el usuario y registrar las decisiones antes de extender el diseño.

**Criterio de cierre.** La propuesta permite reconocer la sesión activa, el panel enfocado y las acciones principales sin abrir menús. Las tres pantallas comparten la misma jerarquía visual.

**Evidencia.** El [prototipo navegable](ui-redesign/index.html) tiene tres vistas con datos de ejemplo. Se revisaron sus capturas en Chromium a 1280 × 850. Los enlaces laterales cambian de vista y los controles ilustran el diseño.

**Dirección aprobada.** La terminal ocupa el centro, el nombre de la sesión precede a la ruta y la barra superior reúne las herramientas. En las tres vistas se usa tipografía de sistema para la interfaz y monoespaciada para rutas, comandos y salida. La selección usa fondo y borde con acento. El panel enfocado suma la etiqueta «En foco» y las órdenes pendientes se distinguen con ámbar y texto explícito.

## 2. Rediseñar el espacio de trabajo

- [x] Dar prioridad al nombre de la sesión o del proyecto y mostrar la ruta como contexto secundario. Mantener visibles los nombres personalizados y las sesiones fijadas.
- [x] Agrupar búsqueda, explorador, bloques y divisiones en la barra de trabajo, con un estado visible para la herramienta activa.
- [x] Dar más espacio útil a la terminal y distinguir con claridad el panel enfocado. Mostrar directorio, rama y estado cuando estén disponibles.
- [x] Mejorar la jerarquía de carpetas, archivos y bloques. Conservar las acciones de copiar, plegar y buscar con ratón y teclado.

**Criterio de cierre.** Desde una ventana con dos sesiones se puede cambiar de sesión, dividir un panel, ubicar un archivo y revisar un bloque. Renombrar, reordenar y restaurar un espacio conserva su comportamiento.

**Evidencia.** En la ventana nativa de Fedora 42 a 1280 × 800 se verificó el cambio entre dos sesiones, su renombrado y reordenado, la fijación, la división horizontal y el foco. Se abrió la carpeta `docs`, se buscó y previsualizó `informe-weft.md`, se desplegó un bloque y se comprobó el comando copiado en el portapapeles. El espacio guardado recuperó los nombres, el orden, la sesión fijada y la división. La barra mostró la rama de prueba y el paso de árbol limpio a cambios locales.

La interfaz usa el directorio que reporta el terminal. El estado Git corresponde al panel enfocado y se actualiza en segundo plano cada cinco segundos. Los cambios internos de los submódulos quedan fuera de ese indicador.

## 3. Ampliar la personalización

- [x] Organizar los ajustes en Temas, Texto y cursor, Ventana, Paneles y Atajos.
- [x] Dar acceso directo a la densidad, el tamaño de texto y la visibilidad de los paneles.
- [x] Añadir un editor de temas para fondo, texto, acento y paleta ANSI, con vista previa y acciones de guardar, cancelar y restablecer.
- [x] Comprobar que los cambios conviven con el modo del sistema y que la apariencia se puede exportar e importar mediante TOML.

**Criterio de cierre.** Se puede crear un tema, aplicarlo, reiniciar Weft y recuperar la misma apariencia. Cancelar devuelve los valores guardados. Un TOML con valores inválidos informa el error y conserva la configuración vigente.

**Evidencia.** En la ventana nativa se creó y guardó un tema con un fondo personalizado, se reinició Weft y se recuperaron el tema y el explorador abierto. Al probar otro tema y cancelar se recuperó el aspecto guardado. Las pruebas automatizadas verifican el intercambio TOML, el rechazo de colores inválidos y la selección de temas personalizados con el modo del sistema activo.

## 4. Integrar mejor el asistente

- [x] Mostrar el proveedor y el modelo activos en la conversación, con acceso directo a sus ajustes.
- [x] Añadir una prueba de conexión que indique si el problema es la credencial, el modelo o el servidor, según la respuesta recibida.
- [x] Dar estados visuales claros a la respuesta en curso, el error, el reintento y las acciones pendientes de aprobación.

**Criterio de cierre.** Desde el asistente se puede revisar la conexión, enviar un mensaje y reconocer el estado de la respuesta. Las órdenes propuestas siguen requiriendo la aprobación configurada y la prueba de conexión no muestra la clave.

**Evidencia.** Se probó la conexión, el intercambio de mensajes y la aprobación en la ventana con un proveedor compatible simulado en localhost. La orden de prueba solo creó el archivo de verificación después de aprobarla. La comprobación consulta `GET /models` con la configuración guardada y clasifica problemas de acceso, disponibilidad del servidor y ausencia del modelo en el catálogo. Los errores de la comprobación usan mensajes propios y omiten el contenido devuelto por el proveedor.

## 5. Validar en la ventana nativa

- [x] Revisar la ventana de Fedora con temas claro y oscuro, escalas normal y HiDPI, y navegación con teclado.
- [x] Recorrer el flujo de trabajo completo: abrir un proyecto, dividir el terminal, buscar un archivo, cambiar el tema y consultar al asistente.
- [x] Comparar arranque y respuesta del teclado con la versión anterior. Registrar resultados y corregir regresiones del recorrido.

**Criterio de cierre.** El recorrido funciona en la ventana nativa, los controles siguen siendo legibles y operables en las escalas revisadas, y quedan registradas las comprobaciones de rendimiento.

**Evidencia.** En Fedora 42 con WebKitGTK y un compositor virtual se revisaron los temas Carbon y Paper a 1× (1280 × 800) y 2× (2560 × 1600). Se abrió un proyecto de prueba, se dividió el terminal por teclado, se abrió la vista previa de un archivo encontrado, se cambió el tema y se obtuvo una respuesta del asistente. El recorrido detectó que faltaba registrar en Tauri el emisor de eventos del asistente. Tras corregirlo se repitieron el intercambio de mensajes y la aprobación de una orden.

**Rendimiento.** Se alternaron la compilación de la fase 2 y la del rediseño con el mismo proyecto y tema oscuro. En tres arranques por versión, la mediana desde el lanzamiento hasta el primer prompt visible pasó de 1.523 a 1.204 ms. En 15 pulsaciones por versión, la mediana hasta el eco visible pasó de 45,1 a 33,2 ms. Son mediciones orientativas a escala 1×, con entrada X11 y detección de cambios en pantalla.

## Cómo trabajar el plan

Completar la primera pantalla de la etapa 1 antes de extender el diseño al resto. Para cada etapa, dejar una captura o evidencia del recorrido, anotar qué se verificó y marcar solo las tareas terminadas. Añadir una prueba de comportamiento cuando cambie una interacción o una preferencia persistente.
