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
