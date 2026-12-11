# Plan de rediseño de Weft · Segunda revisión

La meta es que el terminal siga ocupando el centro y que la parte superior y los laterales tengan una jerarquía propia de Weft. Cambiar de tema debe sentirse tan directo como cambiar de sesión. El [plan funcional](UI-ROADMAP.md) y la [certificación del escritorio](DESKTOP-PHASES.md#fase-5--certificación-y-distribución) mantienen su seguimiento.

El rediseño previo dejó operativos las sesiones, las divisiones, la búsqueda, los bloques, el editor de temas, el intercambio TOML y el asistente. La versión anterior del plan y sus comprobaciones quedan registradas en el commit `1488b2c`. Las capturas de esta revisión muestran tres problemas concretos. La barra superior da el mismo peso a casi todas las acciones, el lateral izquierdo ocupa espacio aun cuando hay pocas sesiones y los temas cambian superficies extensas de la ventana cuando la intención puede ser cambiar solo el terminal.

Las referencias de Termius aportadas por el usuario orientan la variedad de paletas y las miniaturas. El catálogo vive en Apariencia. De Warp se toma como referencia funcional el acceso rápido a sesiones, divisiones y acciones del terminal. Weft tendrá su propia composición, iconografía y paletas, con las convenciones de cada plataforma para los controles de ventana. [Organización de pestañas en Warp](https://docs.warp.dev/terminal/windows/tabs/)

## 1. Aprobar la nueva dirección visual

- [x] Preparar dos composiciones propias de la misma escena, con dos sesiones que comparten carpeta, un split y un comando ejecutado. Probar una barra de pestañas superior con lateral plegable y una variante con sesiones agrupadas en el lateral.
- [x] Mostrar cada composición con un tema claro y uno oscuro. Revisar por separado la galería de Apariencia con la ampliación del catálogo.
- [x] Definir superficies, contraste, separadores, tipografía de interfaz y monoespaciada, iconos, densidad y estados de selección, foco de teclado y error.
- [x] Revisar las propuestas con el usuario y registrar la dirección elegida antes de extenderla al código de la aplicación.

**Criterio de cierre.** Se distingue a primera vista la sesión activa, el panel enfocado y el tema aplicado. Las acciones de abrir una sesión, buscar y dividir tienen una ubicación inequívoca.

**Evidencia.** El [prototipo de la segunda revisión](ui-redesign/revision-2.html) compara dos distribuciones a 1280 × 780 en Chromium. La opción A coloca las pestañas arriba y deja un lateral izquierdo estrecho. La opción B agrupa las sesiones y espacios guardados a la izquierda. Ambas comparten la franja de contexto con ruta y Git, el explorador derecho y la galería de Apariencia con ocho muestras del catálogo integrado.

**Dirección elegida.** El diseño combinado conserva las pestañas superiores y el lateral compacto de A, junto con el panel derecho de B. El panel derecho agrupa Archivos y Bloques bajo un encabezado propio y puede cerrarse para recuperar espacio. Apariencia conserva la galería de temas. Se mantienen las superficies neutras, el acento verde, los separadores finos y la etiqueta de foco sobre el terminal activo.

## 2. Rediseñar la barra superior y los laterales

- [x] Dar a la barra superior tres responsabilidades visibles. Mostrar la sesión activa, ofrecer nueva sesión y división, y dar acceso a herramientas del espacio. Agrupar las acciones menos frecuentes, como renombrar y guardar, en un menú contextual con acceso por teclado.
- [x] Mostrar el nombre personalizado o el nombre del proyecto como título. Diferenciar sesiones con nombres iguales mediante un número estable mientras están abiertas. Mostrar una ruta abreviada y ofrecer la ruta completa en el título de la pestaña y en la franja de contexto.
- [x] Hacer el lateral izquierdo plegable. Agrupar sesiones fijadas, sesiones abiertas y espacios guardados. Dejar Ajustes, Asistente y Consumo en una zona de navegación secundaria.
- [x] Usar un lateral derecho contextual para Explorador, Bloques y Búsqueda. Mantener el encabezado, el botón de cierre y el foco coherentes al cambiar de herramienta. Conservar la búsqueda y la posición de lectura al volver a la herramienta dentro del espacio.
- [x] Reducir marcos y líneas repetidas. Mantener la rama y el estado Git cerca del contexto de la sesión y distinguir el foco con una franja de acento y una etiqueta.
- [x] Definir el comportamiento a ancho reducido. Las acciones prioritarias permanecen a mano y el lateral derecho puede cerrarse con Escape desde la interfaz, que devuelve el foco al control que lo abrió. Con el foco en la terminal, Escape se envía al shell.

**Criterio de cierre.** Con dos sesiones de igual nombre y dos paneles, se puede cambiar de sesión, dividir, buscar un archivo y recuperar un espacio guardado usando ratón o teclado.

**Evidencia.** En Fedora se abrieron dos pestañas del mismo proyecto, se dividió una con el atajo, se localizó y previsualizó un archivo, y se volvió de Bloques a Búsqueda con la consulta y la vista previa conservadas. Escape cerró el panel. Se guardó y reabrió el espacio desde el lateral izquierdo.

## 3. Convertir Temas en una herramienta del terminal

- [x] Mantener Temas en Apariencia, con miniatura de salida ANSI, nombre legible y marca del tema seleccionado. Mantener la búsqueda y añadir el filtro para temas personalizados a los filtros claro y oscuro.
- [x] Afinar la vista previa en Apariencia. Distinguir la paleta que se está probando de la guardada y recuperar la anterior con «Cancelar».
- [x] Separar el tema del terminal de las superficies de la aplicación. Por defecto, la paleta cambia fondo, texto, cursor y ANSI del terminal. La ventana conserva su modo claro u oscuro, incluido el modo del sistema. Incluir una opción explícita para usar el acento del tema en la interfaz.
- [x] Ampliar el catálogo a 79 paletas integradas. Se incorporaron las 65 variantes de [Heritage Themes](https://github.com/heritage-themes/heritage-themes/tree/a3e6e495e09c6ecce6ed30163fa332c574761b7c), bajo [licencia MIT](../ui/public/heritage-themes-license.txt), y se conservaron los 14 temas de Weft. Los temas nuevos preservan los colores de terminal de origen y adaptan las superficies y los estados de la interfaz al contraste de Weft.
- [x] Mantener a mano el tamaño de texto y el editor de temas. Conservar los temas personalizados, las preferencias guardadas y el intercambio TOML. Al actualizar, se conserva la paleta guardada del terminal. El ajuste anterior de seguir el sistema controla ahora la ventana. Los perfiles sin modo del sistema usan la ventana oscura inicialmente y pueden elegir Clara en Apariencia → Ventana.

**Criterio de cierre.** En Apariencia se puede filtrar, previsualizar, cancelar y aplicar un tema. Tras reiniciar se recuperan la paleta elegida y la configuración de la ventana. Los colores ANSI se comprueban sobre salida real.

**Evidencia.** En Apariencia se previsualizó Paper con Carbon todavía aplicado. Cancelar recuperó Carbon. Guardar y reiniciar recuperó Paper en el terminal con la ventana oscura. Las pruebas del escritorio comprueban la paleta guardada en un TOML anterior, la validación y el intercambio de las nuevas preferencias. Las pruebas del catálogo comprueban los valores ANSI importados.

## 4. Validar la ventana nativa y cerrar la revisión

- [x] Probar tema claro y oscuro a 1× y 2× en Fedora, con la ventana ancha y al mínimo admitido. Verificar contraste, foco visible, navegación por teclado y devolución del foco al cerrar paneles.
- [x] Recorrer con sesiones existentes el flujo de dividir el terminal, buscar un archivo, revisar un bloque, cambiar de tema y volver al asistente. Comprobar que el proveedor y sus controles de aprobación siguen operativos.
- [x] Probar la actualización desde un TOML anterior, la reapertura de un espacio guardado y la cancelación de una vista previa. Comparar arranque y eco de teclado con la medición de la versión anterior.
- [x] Adjuntar capturas nativas al recorrido y anotar qué se verificó por fase. Ejecutar las comprobaciones del repositorio. La revisión en GitHub corresponde al momento de publicar los cambios.

**Criterio de cierre.** La interfaz conserva las sesiones y las preferencias existentes, y cambiar de tema en Apariencia permite volver a la misma sesión. Las capturas muestran la dirección aprobada en ambos modos de color y escalas.

**Validación local.** Fedora 42, WebKitGTK y un compositor virtual. Se comprobó la ventana de 1.280 × 800 y el mínimo lógico de 640 × 400 a escalas 1× y 2×. Se consultó un proveedor simulado y el archivo de prueba solo apareció después de aprobar la orden. Pasaron `cargo xtask gate`, Clippy del escritorio con advertencias como errores, 37 pruebas del escritorio, 24 pruebas de interfaz y la compilación de escritorio.

**Rendimiento.** Se alternaron la compilación anterior a los cambios de barra (`791079a`) y la compilación nueva, ambas con la interfaz empaquetada. El primer contraste detectó un eco más lento en la nueva ventana. El renderizado ahora reutiliza el texto de las filas intactas y omite las filas sin texto visible ni fondo propio. En la última muestra, con cinco arranques y 25 pulsaciones por versión, la mediana de arranque fue de 902 a 963 ms y la de eco de 32,8 a 33,4 ms. Son cifras orientativas de X11 a 1× con una muestra pequeña. El tiempo de arranque varió entre corridas.

**GitHub.** Tras publicar la implementación de la barra, los paneles y los temas, aprobaron los seis trabajos de la matriz en `b232309`. La optimización posterior del renderizado también pasó el chequeo de Svelte, las pruebas de interfaz, la compilación nativa y una comprobación visual de los espacios con fondo ANSI. [Ejecución de CI](https://github.com/JoseVale99/weft-term/actions/runs/48464362762)

## 5. Disciplina de controles: Guardar, Cancelar y desplegables

Regla vigente para toda la interfaz (Apariencia, Atajos de teclado, Proveedor de IA, panel de herramientas y cualquier par Guardar/Cancelar futuro):

- **Dos clases de control.** Los ajustes que se previsualizan en vivo (opacidad, idioma, selección de tema) se aplican **al instante y se persisten solos** (auto-guardado con debounce de 400 ms vía `instantApply`); no participan en Guardar/Cancelar y no marcan la página como "con cambios". Los ajustes de comportamiento o de texto (tamaño de letra, fuente, cursor, símbolos del prompt, atajos) mantienen el flujo de borrador con Guardar/Cancelar.
- **Salir de Ajustes con cambios pregunta primero.** Cualquier salida (clic en una pestaña, nueva pestaña, reabrir, asistente, consumo de IA, abrir un espacio) con el borrador sucio abre el diálogo "¿Desea guardar los cambios?" con Guardar, Descartar o Quedarse; al elegir, la navegación continúa. La salida limpia no pregunta.
- **Cancelar solo existe cuando hay algo que cancelar.** El botón se oculta mientras el borrador coincida con lo guardado; no es un botón de salida.
- **Guardar solo se habilita con cambios reales.** El botón primario queda deshabilitado cuando no hay nada que guardar (además de las condiciones propias de cada formulario). Nada de habilitarlo siempre "por si acaso".
- **Ninguno de los dos navega.** Guardar aplica y permanece en la página (los cambios llegan al espacio en segundo plano; las terminales se reinician en su sitio sin cerrar pestañas). Cancelar descarta el borrador y permanece. Para salir de Ajustes se hace clic en una pestaña de sesión.
- **El estado "con cambios" se calcula contra una línea base.** En Apariencia se compara el borrador con la configuración guardada (comparación profunda e insensible al orden de claves, `appearanceDirty` en `App.svelte`); en Proveedor de IA, la conexión contra la última cargada o guardada (`connectionDirty`). El editor de archivos del panel derecho ya seguía este patrón con su flag `dirty`.
- **Los desplegables usan `Choice`.** No queda ningún `<select>` nativo: el componente `lib/Choice.svelte` (botón con chevron, listbox con marca en la opción activa, teclado completo) es el único desplegable de la app.
- **Los controles de ventana comparten el hover neutro** de `weft-button--icon`; el botón de cerrar no lleva hover rojo especial.
- **El fondo translúcido es una sola capa en toda la app.** El glass compartido del `.workbench` (`--weft-surface` a la opacidad elegida) es el fondo de la terminal: el canvas no lo vuelve a pintar (solo rellena opaco cuando la opacidad es 100 %); pinta exclusivamente los fondos de celda ANSI explícitos con alfa. Si el canvas rellenara su propio fondo translúcido sobre el glass compondría dos capas (0,8² ≈ 0,96 de cobertura) y la terminal se vería mucho más opaca que el resto de la app, sobre todo a opacidades bajas.

**Criterio de cierre.** La terminal y las zonas planas de la app translucen idéntico a cualquier valor de opacidad (una sola capa de glass). En una página limpia solo se ve "Guardar cambios" deshabilitado; con un cambio real aparecen "Cancelar" y "Guardar cambios" habilitado; tras guardar o cancelar, la página vuelve al estado limpio y los botones se calman, sin navegar. Los controles de vista previa en vivo (opacidad, idioma) ni siquiera llegan a ese estado: se aplican y persisten al instante.
