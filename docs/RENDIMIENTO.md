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

## Escritorio nativo

La [guía del escritorio](../ui/iced/README.es.md) describe las mediciones
del proceso de Weft y de los procesos iniciados en las terminales. Para
repetirlas en Linux consulta [measure.py](../ui/iced/measure.py) y
[measure_project.py](../ui/iced/measure_project.py).

El lanzador selecciona el adaptador mediante WGPU. Para probar OpenGL
ejecuta `weft-iced --opengl`.
