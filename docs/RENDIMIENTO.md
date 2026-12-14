# Memoria y renderizado de la terminal

## Historial

La prueba siguiente genera tres paneles de 160 × 40, cada uno con 10.000
filas de historial de 21 caracteres. Informa de los bytes de celdas almacenadas
y verifica la profundidad de los tres historiales.

```sh
cargo test -p weft-term --test engine three_full_histories -- --ignored --nocapture
```

Con la misma carga en Linux, las celdas pasaron de 115.200.000 a 15.120.000
bytes. El pico RSS del ejecutable de prueba, medido por separado de Cargo con
`getrusage(RUSAGE_CHILDREN)`, pasó de 117.616 a 19.456 KiB. La diferencia
depende del ancho de las filas y del contenido. Una línea llena no ofrece
relleno para ahorrar. Se conservan los espacios con atributos y los tramos
con salto automático. El lector que necesita una fila completa usa
`view_cell` o añade celdas por defecto hasta el ancho de la pantalla.

## Escritorio

Rust compara las filas antes de convertirlas para la interfaz. La interfaz
reutiliza las referencias de filas sin cambios y repinta la franja modificada
con margen para los glifos. El cursor usa una capa CSS independiente.
Las pruebas habituales de CI comprueban el relleno del historial, las
actualizaciones incrementales y los cuadros que solo mueven el cursor.

Para comparar versiones de escritorio en Linux, usar la misma compilación de
producción, tamaño de ventana, escala, tema y carga en los tres paneles.
Sumar el campo Pss de /proc/<pid>/smaps_rollup del anfitrión y sus procesos
WebKit, y registrar por separado los shells y sus procesos hijos. Comparar
en reposo y tras acumular la misma salida. Las mediciones del motor anteriores
no permiten deducir el consumo total del escritorio.

## OpenCode en Linux

Para iniciar una sesión con menos memoria desde la raíz del repositorio:

```sh
./scripts/opencode-low-memory
```

También se puede ejecutar `BUN_JSC_useJIT=false opencode` desde el directorio
del proyecto. El lanzador conserva los argumentos y aplica el ajuste al proceso
de OpenCode y a sus descendientes. No modifica el perfil del shell. Para volver
al modo habitual, iniciar otra sesión con `opencode`. El ajuste depende del
motor que incluye OpenCode y puede variar con su versión. Desactivar el JIT
puede ralentizar el inicio y el trabajo intensivo de JavaScript.

En Fedora con OpenCode 1.19.0, se usó un perfil temporal con dependencias ya
instaladas, un directorio de proyecto vacío y un panel. Se deshabilitaron las
actualizaciones, la descarga del catálogo y los plugins predeterminados en
ambas pruebas. Se escribieron 80 caracteres y se borraron 20 sin enviar el
mensaje. Los valores son medias de PSS en MiB durante el intervalo de escritura,
muestreadas aproximadamente cada 250 ms. El total incluye unos 4 MiB del
proceso de prueba.

| Modo | Weft y WebKit | OpenCode | Total |
| --- | ---: | ---: | ---: |
| Habitual | 236 | 639 | 878 |
| Sin JIT en OpenCode | 236 | 420 | 660 |

El tiempo hasta recibir los primeros 12.000 bytes de la interfaz por la PTY
pasó de 5,7 a 18,2 segundos. Esta aproximación no mide la latencia de respuesta
del modelo. Solo se probó una sesión por modo en esta comparación. Los
servidores de lenguaje, herramientas, plugins y conversaciones largas pueden
cambiar el resultado. No hay un límite de memoria impuesto.

## Renderizado en Linux

El renderizado predeterminado conserva la política de aceleración de WebKit.
Para probar el modo por software en la nueva compilación se puede iniciar
`WEFT_RENDERER=software weft-desktop` con Weft cerrado. El cambio se aplica
solo a la ventana de la aplicación. En una prueba de 300 actualizaciones de
una línea a 60 Hz, el consumo inicial bajó de 224 a 201 MiB. El tiempo de CPU
acumulado del anfitrión y WebKit subió de 1,71 a 6,50 segundos.

Cuando el WebView notifica que el documento está oculto, Weft libera el
búfer de Canvas y espacia las consultas para seguir recibiendo cambios de
estado. Al recuperar la visibilidad, redibuja la pantalla y consulta el estado
inmediatamente. El motor mantiene la PTY, el historial y la selección.
