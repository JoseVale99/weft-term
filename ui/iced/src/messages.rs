use crate::App;

impl App {
    pub(super) fn tr<'a>(&self, message: &'a str) -> &'a str {
        if !self.prefs.english {
            return match message {
                "Ctrl Shift" => "Ctrl Mayús",
                "Ctrl Alt Shift" => "Ctrl Alt Mayús",
                "Shift" => "Mayús",
                _ => message,
            };
        }
        match message {
            "  Fijadas" => "  Pinned",
            "  Abiertas" => "  Open",
            "  Espacios guardados" => "  Saved workspaces",
            "Espacios guardados" => "Saved workspaces",
            "Cerrar sesión" => "Close session",
            "Renombrar sesión" => "Rename session",
            "  Sesiones" => "  Sessions",
            "Abrir Ajustes" => "Open settings",
            "Abrir espacio guardado" => "Open saved workspace",
            "Abrir o cerrar el explorador" => "Toggle explorer",
            "Abrir o cerrar los bloques" => "Toggle blocks",
            "Ajustes" => "Settings",
            "Ajustes guardados" => "Settings saved",
            "Archivos" => "Files",
            "Asistente" => "Assistant",
            "Bajar por el historial" => "Scroll history down",
            "Bloques" => "Blocks",
            "Borrar historial de consumo" => "Clear usage history",
            "Buscando…" => "Searching…",
            "Buscar" => "Search",
            "Buscar archivos…" => "Search files…",
            "Buscar carpetas" => "Search folders",
            "Buscar en el espacio" => "Search workspace",
            "Buscar ramas locales" => "Search local branches",
            "Árbol limpio" => "Clean working tree",
            "Estado de Git" => "Git status",
            "Cambios locales" => "Local changes",
            "Cancelar" => "Cancel",
            "Cancelar selección de terminal" => "Clear terminal selection",
            "Cerrar archivo en el editor" => "Close file in editor",
            "Cerrar panel dividido" => "Close split pane",
            "Cerrar pestaña" => "Close tab",
            "Clave de sesión" => "Session key",
            "Confirmar borrado" => "Confirm deletion",
            "Consumo de IA" => "AI usage",
            "Copiar" => "Copy",
            "Pegar" => "Paste",
            "Copiar selección de terminal" => "Copy terminal selection",
            "Copiar terminal" => "Copy terminal",
            "Descartar" => "Discard",
            "Dividir" => "Split",
            "Dividir a la derecha" => "Split right",
            "Dividir abajo" => "Split down",
            "Dividir terminal" => "Split terminal",
            "Enfocar siguiente panel" => "Focus next pane",
            "Espacio de trabajo" => "Workspace",
            "Espacio guardado" => "Workspace saved",
            "Espacio predeterminado" => "Default workspace",
            "Espera a que el prompt esté vacío" => "Wait for an empty prompt",
            "Guarda o descarta el borrador antes de salir" => {
                "Save or discard the draft before exiting"
            }
            "Guardado" => "Saved",
            "Guardar" => "Save",
            "Guardar archivo en el editor" => "Save file in editor",
            "Guardar espacio" => "Save workspace",
            "Guardar proveedor" => "Save provider",
            "Modelo" => "Model",
            "Mostrar u ocultar sesiones" => "Toggle sessions",
            "Nombre" => "Name",
            "Nombre de pestaña" => "Tab name",
            "Nueva pestaña" => "New tab",
            "Pegar en la terminal" => "Paste into terminal",
            "Probar configuración guardada" => "Test saved settings",
            "Proveedor" => "Provider",
            "Proveedor de IA" => "AI provider",
            "Reabrir pestaña" => "Reopen tab",
            "Reabrir última pestaña" => "Reopen last tab",
            "Renombrar pestaña" => "Rename tab",
            "Ruta fuera del proyecto" => "Path outside the project",
            "Se muestran los primeros 300 cambios" => "Showing the first 300 changes",
            "Anterior" => "Previous",
            "Siguiente" => "Next",
            "Sin archivos" => "No files",
            "Sin cambios" => "No changes",
            "Sin coincidencias" => "No matches",
            "Sin opciones disponibles" => "No options available",
            "Sin sesiones abiertas" => "No open sessions",
            "Subir por el historial" => "Scroll history up",
            "Terminal dividida" => "Split terminal",
            "Texto en las terminales…" => "Search terminal output…",
            "URL base opcional" => "Optional base URL",
            "Versión de Node" => "Node version",
            "Volver" => "Back",
            "Volver al asistente" => "Back to assistant",
            "Volver al final de la terminal" => "Return to live output",
            "Vuelve a abrir el menú con el prompt vacío" => "Reopen the menu at an empty prompt",
            "panel" => "pane",
            "paneles" => "panes",
            "●  En foco" => "●  Focused",
            "Fijar sesión" => "Pin session",
            "Desfijar sesión" => "Unpin session",
            "Mover a la izquierda" => "Move left",
            "Mover a la derecha" => "Move right",
            "Instaladas" => "Installed",
            "Carpetas" => "Folders",
            "Ramas" => "Branches",
            "Cambios sin guardar" => "Unsaved changes",
            "Confirmar descarte" => "Confirm discard",
            "línea" => "line",
            "líneas" => "lines",
            "Buscando archivos…" => "Searching files…",
            "Filtrar bloques…" => "Filter blocks…",
            "Carpeta de proyecto" => "Project folder",
            "Interrumpido" => "Interrupted",
            "En ejecución" => "Running",
            "Salida" => "Exit",
            "Finalizado" => "Finished",
            "Copiar comando" => "Copy command",
            "Copiar salida" => "Copy output",
            "Ir al panel" => "Go to pane",
            "Comando sin nombre" => "Unnamed command",
            "Busca archivos, comandos y salida en tus terminales." => {
                "Search files, commands and terminal output."
            }
            "Los bloques requieren integración del shell." => "Blocks require shell integration.",
            "Ajustes sin cambios" => "Settings unchanged",
            "Importar apariencia" => "Import appearance",
            "Exportar apariencia" => "Export appearance",
            "Pega el TOML o arrastra un archivo de hasta 64 KiB." => {
                "Paste TOML or drop a file up to 64 KiB."
            }
            "Solo se incluyen los ajustes de apariencia y atajos." => {
                "Includes appearance and keyboard shortcuts only."
            }
            "Cargar vista previa" => "Load preview",
            "Copiar TOML" => "Copy TOML",
            "Seleccionando archivo…" => "Selecting file…",
            "Seleccionar archivo TOML" => "Select a TOML file",
            "Panel derecho" => "Right panel",
            "Seleccionar vista" => "Select viewport",
            "Completar comando" => "Complete command",
            "Insertar sin ejecutar" => "Insert without running",
            "Historial" => "History",
            "Selección" => "Selection",
            "Clic derecho o" => "Right-click or",
            "para copiar" => "to copy",
            "volver" => "return",
            "Guardar espacio de trabajo" => "Save workspace",
            "Guarda las pestañas de este espacio, sus divisiones y directorios. Un nombre existente actualiza ese espacio." => {
                "Save this workspace’s tabs, splits and directories. Using an existing name updates that workspace."
            }
            "Un nombre vacío recupera el título del shell." => {
                "Leave the name blank to restore the shell title."
            }
            "Escribe un nombre para el espacio" => "Enter a workspace name",
            "Se guardan directorios, pestañas y divisiones. Cada pestaña inicia sus procesos al seleccionarla." => {
                "Directories, tabs and splits are saved. Each tab starts its shells when selected."
            }
            "Distribución no válida" => "Invalid workspace layout",
            "Máximo 32 paneles por pestaña" => "Up to 32 panes per tab",
            "Máximo 64 pestañas por distribución" => "Up to 64 tabs per layout",
            "Terminal cerrada" => "Terminal closed",
            "Terminal no disponible" => "Terminal unavailable",
            "Consulta interrumpida" => "Request interrupted",
            "Resultados parciales" => "Partial results",
            "Búsqueda interrumpida" => "Search interrupted",
            "Consultando Git…" => "Checking Git…",
            "Ruta no válida" => "Invalid path",
            "Vista previa" => "Preview",
            "Archivo fuera del proyecto o no regular" => {
                "File outside the project or not a regular file"
            }
            "Demasiados cambios para mostrar" => "Too many changes to display",
            "Directorio modificado" => "Directory changed",
            "El archivo cambió en disco. Se conserva el borrador." => {
                "The file changed on disk. Your draft has been kept."
            }
            "El texto supera los límites del editor" => "Text exceeds the editor limits",
            "Formato de líneas incompatible" => "Unsupported line endings",
            "No se pudo consultar el repositorio Git" => "Could not read the Git repository",
            "Solo lectura" => "Read only",
            "Solo texto UTF-8 de hasta 2 MiB y 64 KiB por línea" => {
                "UTF-8 only, up to 2 MiB and 64 KiB per line"
            }
            "El archivo supera los 64 KiB" => "File exceeds 64 KiB",
            "Se requiere un archivo de texto" => "Select a text file",
            "TOML copiado al portapapeles" => "TOML copied to clipboard",
            "TOML importado. Guarda para conservarlo." => {
                "TOML imported. Save to keep these changes."
            }
            "TOML vacío o demasiado grande" => "Empty or oversized TOML",
            "Tema no disponible" => "Theme unavailable",
            "Ya existe un tema con ese nombre" => "A theme with this name already exists",
            "El nombre debe tener entre 1 y 64 caracteres" => {
                "The name must be between 1 and 64 characters"
            }
            "Identificador de tema no válido" => "Invalid theme ID",
            "Reinicia Weft para cargar los temas nuevos" => "Restart Weft to load the new themes",
            "Ese atajo ya está en uso" => "This shortcut is already in use",
            "Abre una terminal para iniciar el chat" => "Open a terminal to start chatting",
            "Probando…" => "Testing…",
            "Proveedor guardado" => "Provider saved",
            "Agente no disponible" => "Agent unavailable",
            "Clave no válida" => "Invalid key",
            "Claves no disponibles" => "Keys unavailable",
            "Contexto no disponible" => "Context unavailable",
            "Orden con caracteres de control o herramientas desactivadas" => {
                "Command contains control characters or tools are disabled"
            }
            "Prueba interrumpida" => "Test interrupted",
            "Termina el turno antes de cambiar de proveedor" => {
                "Finish the current turn before changing providers"
            }
            "Configura el modelo en Ajustes → Proveedor de IA" => {
                "Set a model in Settings → AI provider"
            }
            "Indica la URL del servidor compatible" => "Enter the compatible server URL",
            "La URL debe ser una URL base sin credenciales, parámetros ni espacios" => {
                "Use a base URL without credentials, parameters or spaces"
            }
            "Usa HTTPS para servidores remotos" => "Use HTTPS for remote servers",
            "Servidor: revisa la URL del proveedor" => "Check the provider URL",
            "Servidor: usa una URL base válida y HTTPS para conexiones remotas" => {
                "Use a valid base URL and HTTPS for remote connections"
            }
            "Credencial: la clave contiene caracteres no válidos" => {
                "The key contains invalid characters"
            }
            "Servidor: no se pudo conectar o la respuesta quedó incompleta" => {
                "Connection failed or the server response was incomplete"
            }
            "Servidor: la lista de modelos supera el tamaño admitido" => {
                "The model list exceeds the size limit"
            }
            "Servidor: la lista de modelos no es JSON válido" => {
                "The model list is not valid JSON"
            }
            "Servidor: la respuesta no contiene una lista de modelos compatible" => {
                "The response does not contain a compatible model list"
            }
            "Conexión correcta. El servidor lista el modelo configurado." => {
                "Connected. The configured model is available."
            }
            "Modelo: el servidor respondió, pero no lista el modelo configurado" => {
                "The server responded but did not list the configured model"
            }
            "No hay ningún mensaje que reintentar" => "No message to retry",
            "No hay ninguna orden pendiente de aprobación" => "No command awaiting approval",
            "Administrar espacios" => "Manage workspaces",
            "Importar espacios de Weft 0.1.x" => "Import workspaces from Weft 0.1.x",
            "Conserva los espacios existentes. Cierra la versión anterior antes de importar." => {
                "Existing workspaces are preserved. Close the previous version before importing."
            }
            "Importando espacios…" => "Importing workspaces…",
            "No hay espacios nuevos" => "No new workspaces",
            "No se encontró el perfil anterior" => "Previous profile not found",
            "Espacios importados" => "Workspaces imported",
            "Cierra Weft 0.1.x antes de importar" => "Close Weft 0.1.x before importing",
            "Sesión terminada" => "Session ended",
            "Carpeta no disponible. Se abrió la carpeta de inicio." => {
                "Directory unavailable. Opened the starting directory."
            }
            "Terminales reiniciadas" => "Terminals restarted",
            "No se pudieron reiniciar todas las terminales" => "Some terminals could not restart",
            other => other,
        }
    }
}

#[test]
fn translated_notices_follow_language_without_changing_unknown_messages() {
    let mut app = App::empty();
    app.prefs.english = true;
    for (message, expected) in [
        ("Panel derecho", "Right panel"),
        ("Administrar espacios", "Manage workspaces"),
        ("Solo lectura", "Read only"),
        ("TOML copiado al portapapeles", "TOML copied to clipboard"),
        ("Terminal cerrada", "Terminal closed"),
        ("Vista previa", "Preview"),
        ("user/data.txt", "user/data.txt"),
    ] {
        assert_eq!(app.tr(message), expected);
    }
    app.prefs.english = false;
    assert_eq!(app.tr("Vista previa"), "Vista previa");
}
