# Stack técnico

El escritorio de Weft se compila con Rust y Cargo. La única interfaz está en
`ui/iced`. Iced administra los widgets y eventos de teclado y ratón. WGPU
renderiza la ventana y `cosmic-text` procesa el texto y las ligaduras.

El motor de terminal, las sesiones, la configuración y el agente residen en
`crates/`. Las pruebas del motor funcionan sin abrir una ventana. La integración
del escritorio con los shells, el explorador, el agente y los temas está en
`ui/iced/support`.

## Compilación y pruebas

El escritorio mantiene su propio archivo de bloqueo. Desde la raíz del repositorio:

```sh
cargo xtask gate
cargo test --locked --manifest-path ui/iced/Cargo.toml
cargo run --release --locked --manifest-path ui/iced/Cargo.toml
```

Consulta la [guía del escritorio](../ui/iced/README.md) y las
[notas de la versión estable](releases/v0.2.0.md).
