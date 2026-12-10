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

- [ ] Dar a la barra superior tres responsabilidades visibles. Mostrar la sesión activa, ofrecer nueva sesión y división, y dar acceso a herramientas del espacio. Agrupar las acciones menos frecuentes, como renombrar y guardar, en un menú contextual con acceso por teclado.
- [ ] Mostrar el nombre personalizado o el nombre del proyecto como título. Diferenciar sesiones con nombres iguales mediante su contexto o una numeración estable. La ruta completa estará disponible al enfocar o consultar el título, y se mostrará una sola vez en forma abreviada cuando haya espacio.
- [ ] Hacer el lateral izquierdo plegable. Agrupar sesiones fijadas, sesiones abiertas y espacios guardados. Dejar Ajustes, Asistente y Consumo en una zona de navegación secundaria.
- [ ] Usar un lateral derecho contextual para Explorador, Bloques y Búsqueda. Mantener el encabezado, el botón de cierre y el foco coherentes al cambiar de herramienta. Conservar la búsqueda y el estado de lectura cuando se vuelve a un panel durante la misma sesión.
- [ ] Reducir marcos y líneas repetidas. Mantener la rama y el estado Git cerca del contexto de la sesión y distinguir el foco con una señal que funcione también con temas suaves o de alto contraste.
- [ ] Definir el comportamiento a ancho reducido. Las acciones prioritarias permanecen a mano y el lateral derecho se puede cerrar con Escape, que devuelve el foco al control que lo abrió. [Patrón de barra de herramientas del W3C](https://www.w3.org/WAI/ARIA/apg/patterns/toolbar/)

**Criterio de cierre.** Con dos sesiones de igual nombre y dos paneles, se puede cambiar de sesión, dividir, buscar un archivo y recuperar un espacio guardado usando ratón o teclado.

## 3. Convertir Temas en una herramienta del terminal

- [ ] Mantener Temas en Apariencia, con miniatura de salida ANSI, nombre legible y marca del tema aplicado. Mantener la búsqueda y los filtros claro y oscuro, y valorar un filtro para temas personalizados.
- [ ] Afinar la vista previa en Apariencia. Distinguir la paleta que se está probando de la guardada y recuperar la anterior con «Cancelar».
- [ ] Separar el tema del terminal de las superficies de la aplicación. Por defecto, la paleta cambia fondo, texto, cursor y ANSI del terminal. La ventana conserva su modo claro u oscuro, incluido el modo del sistema. Incluir una opción explícita para usar el acento del tema en la interfaz.
- [x] Ampliar el catálogo a 79 paletas integradas. Se incorporaron las 65 variantes de [Heritage Themes](https://github.com/heritage-themes/heritage-themes/tree/a3e6e495e09c6ecce6ed30163fa332c574761b7c), bajo [licencia MIT](../ui/public/heritage-themes-license.txt), y se conservaron los 14 temas de Weft. Los temas nuevos preservan los colores de terminal de origen y adaptan las superficies y los estados de la interfaz al contraste de Weft.
- [ ] Mantener a mano el tamaño de texto y el editor de temas. Conservar los temas personalizados, las preferencias guardadas y el intercambio TOML. Si una configuración anterior usaba un tema para toda la ventana, conservar su paleta de terminal al actualizar y documentar cómo se elige el nuevo aspecto de la interfaz.

**Criterio de cierre.** En Apariencia se puede filtrar, previsualizar, cancelar y aplicar un tema. Tras reiniciar se recuperan la paleta elegida y la configuración de la ventana. Los colores ANSI se comprueban sobre salida real.

## 4. Validar la ventana nativa y cerrar la revisión

- [ ] Probar tema claro y oscuro a 1× y 2× en Fedora, con la ventana ancha y al mínimo admitido. Verificar contraste, foco visible, navegación por teclado y devolución del foco al cerrar paneles.
- [ ] Recorrer con sesiones existentes el flujo de dividir el terminal, buscar un archivo, revisar un bloque, cambiar de tema y volver al asistente. Comprobar que el proveedor y sus controles de aprobación siguen operativos.
- [ ] Probar la actualización desde un TOML anterior, la reapertura de un espacio guardado y la cancelación de una vista previa. Comparar arranque y eco de teclado con la medición de la versión anterior.
- [ ] Adjuntar capturas nativas y anotar qué se verificó por fase. Ejecutar las comprobaciones del repositorio y revisar los resultados de GitHub cuando se publiquen los cambios.

**Criterio de cierre.** La interfaz conserva las sesiones y las preferencias existentes, y cambiar de tema en Apariencia permite volver a la misma sesión. Las capturas muestran la dirección aprobada en ambos modos de color y escalas.
