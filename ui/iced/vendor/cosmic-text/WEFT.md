# cosmic-text 0.15.0

Fuentes de la distribución de crates.io, con las licencias originales. El
manifiesto omite pruebas, documentación y bancos de rendimiento externos.
En src/shape.rs se descartan los cortes de línea internos de operadores
como ->, != y !== antes de formar los glifos. Se conservan los espacios,
los saltos explícitos y la separación por atributos. Al actualizar Iced,
probar con Fira Code instalada y retirar el parche cuando la versión de
origen supere programming_operators_use_contextual_glyphs_without_moving_cells.
