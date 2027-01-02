# Migrar de WezTerm a GladTerm

Empieza con [una sola ventana local de Linux](guide/README.md#first-launch). Conserva tu configuración del shell. Vuelve a crear los atajos en GladTerm y adapta los scripts según lo que hacen. GladTerm no carga `wezterm.lua`, no acepta conexiones al multiplexor de WezTerm ni comparte PTY activos con otras terminales.

- **Busca un comando** con Ctrl+Shift+P. Busca por etiqueta, identificador de acción o atajo. Ctrl+Shift+X abre Complementos.
- **Cambia los atajos** con Ctrl+Alt+K. Ctrl+Alt+H abre Ayuda. Usa `gladterm actions` para obtener los identificadores de acción de tu compilación instalada.
- **Mantén un programa en ejecución** con Ctrl+Shift+W y **Mantener en ejecución**, o elige **Desvincular panel** en la paleta de comandos. Ctrl+Shift+O enumera las sesiones del host activo para que puedas volver a vincularte a ellas.
- **Vuelve a la pantalla original** con F6 en una sesión TUI gestionada. Una [sesión ACP en directo](extensions/chat.md#live-acp) abre en su lugar el diagnóstico. Si iniciaste una conversación ACP separada desde una TUI en ejecución, vuelve a su pestaña original.

Ve a los [scripts](#port-a-script), los [atajos](#move-your-key-bindings), la [CLI](#control-a-window-from-the-shell), los [eventos](#replace-window-event-handlers), las [sesiones remotas](#move-between-machines) o el [comportamiento de la terminal](#check-terminal-behavior).

## Adaptar un script

Elige primero a qué elemento afecta el cambio. Una **sesión** reside en un host. Un **panel** puede mostrar una sesión de terminal o una herramienta. Una **pestaña** contiene una [disposición de divisiones y pilas](guide/workspace.md#arrange-existing-views). Al volver a abrir una sesión, esta puede tener un panel y una pestaña distintos. Un número de sesión del host solo tiene significado en la instancia del servicio que lo asignó. Un número de panel pertenece a su ventana. El índice de pestaña remite a una posición que puede cambiar.

| Función de WezTerm | Por dónde empezar en GladTerm |
|---|---|
| [Mux](https://wezterm.org/config/lua/wezterm.mux/index.html) para mantener las tareas en ejecución | `gladterm open --detach -- top` inicia un PTY sin ventana. `gladterm list --json` enumera las sesiones del host, incluidas las desvinculadas. `gladterm attach ID --watch` abre una vista de solo lectura. |
| [MuxWindow](https://wezterm.org/config/lua/mux-window/index.html) y [MuxTab](https://wezterm.org/config/lua/MuxTab/index.html) para organizar un proyecto | Usa [`gladterm cli`](cli.md#control-a-running-desktop) o ejecuta un archivo Lua sobre una ventana abierta. GladTerm guarda la geometría de las divisiones en la aplicación de escritorio. Crear dos sesiones desvinculadas, sin más, no las coloca en ninguna disposición. |
| [Window](https://wezterm.org/config/lua/window/index.html) para ejecutar acciones | Usa `gladterm.perform("pane.balance")` en un script de ventana. La colocación, las tablas de teclas, el estado del IME y las sustituciones arbitrarias de la configuración por ventana no tienen un objeto Lua equivalente. |
| [Pane](https://wezterm.org/config/lua/pane/index.html) para inspeccionar un programa | Enumera los paneles y lee expresamente el texto de las terminales. Para obtener información de los procesos del host, prueba `gladterm list --details`. No existe una API completa de zonas semánticas, selección que conserve secuencias de escape ni inyección de salida. |
| [Inicio de la interfaz gráfica](https://wezterm.org/config/lua/gui-events/gui-startup.html) para organizar las pestañas | Ejecuta manualmente [un script de ventana](cli.md#trusted-lua-scripts) con `gladterm lua FILE`. Consulta las [reglas de inicio](cli.md#on-startup) antes de automatizarlo. Cada nuevo PTY que cree tiene su propio hook de inicio. |
| Configurar el entorno de los procesos hijos | El [inicio en el host](extensions/startup.md#global-startup) se ejecuta una vez por cada **nuevo PTY**, incluidas las divisiones. Puede cambiar `argv`, `cwd` y `env`. Al volver a vincularse a una sesión, se omite el script. Evita iniciar nuevas terminales desde él. |
| Acciones dependientes del contenido | Los [adaptadores de chat](extensions/chat.md#write-an-adapter) reciben eventos explícitos de los agentes. |

### Abrir una pestaña y dividirla

Abre una ventana local de GladTerm. Ejecuta estos comandos desde otra terminal para poder escribir el siguiente comando después de que GladTerm cambie el foco. Si trabajas con una copia del código fuente, usa `./gladterm` en la raíz del repositorio.

```sh
gladterm cli list-windows
gladterm cli spawn --cwd "$PWD"
gladterm cli set-tab-title "Build"
gladterm cli split-pane --right --cwd "$PWD" -- top
gladterm cli perform pane.balance
gladterm cli list --json
```

Deberías ver un shell y `top`, uno al lado del otro, en **Build**. Pulsa `q` en `top` para salir del programa. Si tienes varias ventanas, elige un identificador de ventana de `list-windows` y añade `--window ID` justo después de `cli` en los comandos restantes. Cada comando usa el panel que tiene el foco al ejecutarse. Evita cambiar de panel en mitad de un script.

Para agrupar estas operaciones, guarda lo siguiente como `layout.lua` y ejecuta `gladterm lua layout.lua` una vez con una ventana local abierta. El [ejemplo con tres shells](../examples/window.lua) usa la misma API sin iniciar `top`.

```lua
local shell = gladterm.spawn({cwd = "/tmp"})
gladterm.set_tab_title("Monitor")
gladterm.split_pane({direction = "right", cwd = "/tmp", argv = {"top"}})
gladterm.perform("pane.balance")
gladterm.activate_pane(shell.pane)
```

Pasa el programa como un vector de argumentos para iniciarlo. Así evitas escribir un comando de shell en el programa que coincida en ese momento con el que está leyendo el PTY. Ejecuta solo scripts de confianza.

Para las integraciones en Rust, asigna los mismos identificadores de acción al [catálogo compartido de Rust](../control/src/lib.rs). Por ejemplo, `pane.balance` es `Action::Balance`. Recorre `Action::ALL` para crear un selector con etiquetas, atajos por defecto y descripciones.

## Migrar tus atajos de teclado

El [índice de asignaciones de teclas de WezTerm](https://wezterm.org/config/lua/keyassignment/index.html) enumera 84 nombres, incluidos alias y entradas de versiones concretas. La columna izquierda agrupa esos nombres por tarea. La derecha propone el flujo de trabajo más parecido y señala las diferencias. Consulta el [catálogo de acciones del escritorio](cli.md#actions) para ver los comandos que admiten un atajo. Los gestos con el ratón y los comandos de shell que aparecen debajo son alternativas.

Algunos [atajos por defecto de WezTerm](https://wezterm.org/config/default-keys.html) requieren especial atención.

- Pasa el puntero sobre **+**, elige una dirección de división y selecciona **Terminal** para iniciar un shell. Usa **Ctrl+Alt+arrow** para mover el foco.
- **Ctrl+Shift+K** abre o da el foco al [Editor](guide/workspace.md#edit-a-local-file). El historial permanece intacto. **Ctrl+Shift+R** abre la opción Cambiar nombre.
- **Ctrl+Shift+Space** recorre los paneles. **Ctrl+Shift+P** abre la paleta de comandos.
- **Ctrl+Alt+9** selecciona la novena pestaña, aunque haya más detrás. Para encontrar la última pestaña por su nombre, pulsa Ctrl+Alt+P y elige la que corresponda. `tab.last` se refiere a la pestaña que usaste antes.

### Pestañas, paneles y espacios de trabajo

| Asignación de WezTerm | Flujo de trabajo en GladTerm |
|---|---|
| [`SpawnTab`](https://wezterm.org/config/lua/keyassignment/SpawnTab.html), [`SpawnCommandInNewTab`](https://wezterm.org/config/lua/keyassignment/SpawnCommandInNewTab.html) | `tab.new` (Ctrl+Shift+T) inicia un shell en el directorio actual de la terminal seleccionada. Usa `cli spawn` para especificar un directorio y un programa. |
| [`SpawnWindow`](https://wezterm.org/config/lua/keyassignment/SpawnWindow.html), [`SpawnCommandInNewWindow`](https://wezterm.org/config/lua/keyassignment/SpawnCommandInNewWindow.html) | `window.new` (Ctrl+Shift+N) abre una ventana con un shell. Usa `gladterm open -- top` para otro programa. |
| [`ShowTabNavigator`](https://wezterm.org/config/lua/keyassignment/ShowTabNavigator.html), [`ActivateTab`](https://wezterm.org/config/lua/keyassignment/ActivateTab.html) | `terminal.search_window` (Ctrl+Alt+P) busca en pestañas, paneles y la salida de terminal. Ctrl+Alt+1 a 9 saltan por posición. GladTerm empieza a contar desde 1. |
| [`ActivateTabRelative`](https://wezterm.org/config/lua/keyassignment/ActivateTabRelative.html), [`ActivateTabRelativeNoWrap`](https://wezterm.org/config/lua/keyassignment/ActivateTabRelativeNoWrap.html), [`ActivateLastTab`](https://wezterm.org/config/lua/keyassignment/ActivateLastTab.html) | `tab.next` y `tab.previous` recorren las pestañas de forma circular. `tab.last` vuelve a la pestaña que estaba activa antes. No hay un atajo independiente que se detenga en los extremos. |
| [`MoveTab`](https://wezterm.org/config/lua/keyassignment/MoveTab.html), [`MoveTabRelative`](https://wezterm.org/config/lua/keyassignment/MoveTabRelative.html) | Arrastra la pestaña a cualquier línea de inserción. `tab.move_left` y `tab.move_right` la mueven una posición. No hay un argumento de índice absoluto. |
| [`SplitHorizontal`](https://wezterm.org/config/lua/keyassignment/SplitHorizontal.html), [`SplitVertical`](https://wezterm.org/config/lua/keyassignment/SplitVertical.html), [`SplitPane`](https://wezterm.org/config/lua/keyassignment/SplitPane.html) | Usa `pane.split_right`, `pane.split_down`, `pane.split_left` o `pane.split_up`. Usa `cli split-pane` para pasar un comando. |
| [`ActivatePaneDirection`](https://wezterm.org/config/lua/keyassignment/ActivatePaneDirection.html), [`ActivatePaneByIndex`](https://wezterm.org/config/lua/keyassignment/ActivatePaneByIndex.html), [`PaneSelect`](https://wezterm.org/config/lua/keyassignment/PaneSelect.html) | Ctrl+Alt+arrow da el foco a un panel vecino. `pane.next` y `pane.previous` recorren los paneles siguiendo el orden de la disposición. Usa `cli activate-pane` con un **ID de panel**. No hay una capa de selección numerada. |
| [`AdjustPaneSize`](https://wezterm.org/config/lua/keyassignment/AdjustPaneSize.html) | Arrastra el separador o usa `pane.widen`, `pane.narrow`, `pane.taller` y `pane.shorter`. Mueven el separador correspondiente más cercano en intervalos de cinco puntos porcentuales, sujetos a los límites de tamaño. `pane.balance` reparte cada división por mitades. |
| [`RotatePanes`](https://wezterm.org/config/lua/keyassignment/RotatePanes.html) | `pane.rotate` desplaza cada terminal a la siguiente posición de la disposición. No hay argumento de dirección. |
| [`TogglePaneZoomState`](https://wezterm.org/config/lua/keyassignment/TogglePaneZoomState.html), [`SetPaneZoomState`](https://wezterm.org/config/lua/keyassignment/SetPaneZoomState.html) | `pane.zoom` (Ctrl+Shift+Z) activa o desactiva el zoom. No repitas a ciegas una operación de alternancia. |
| [`CloseCurrentPane`](https://wezterm.org/config/lua/keyassignment/CloseCurrentPane.html), [`CloseCurrentTab`](https://wezterm.org/config/lua/keyassignment/CloseCurrentTab.html) | Usa `pane.close` para un panel y `tab.close` para toda la pestaña. El [menú de pestaña](guide/workspace.md#close-panes-and-tabs) también ofrece `tab.close_others` y `tab.close_right`. Estas acciones respetan los [ajustes de cierre](guide/configuration.md#closing). Usa `pane.detach` para mantener siempre la sesión en ejecución. |
| [`SwitchToWorkspace`](https://wezterm.org/config/lua/keyassignment/SwitchToWorkspace.html), [`SwitchWorkspaceRelative`](https://wezterm.org/config/lua/keyassignment/SwitchWorkspaceRelative.html) | Abre `session.list` (Ctrl+Shift+O) y pulsa G para agrupar por proyecto, directorio o nombre del espacio de trabajo (`--workspace NAME`). Elige una sesión a la que vincularte. Los grupos no ocultan ni alternan ventanas enteras. |
| [`AttachDomain`](https://wezterm.org/config/lua/keyassignment/AttachDomain.html), [`DetachDomain`](https://wezterm.org/config/lua/keyassignment/DetachDomain.html) | `host.connect` (Ctrl+Shift+H) abre Hosts. Desvincula las vistas por separado. Consulta las [sesiones remotas](#move-between-machines). |

### Selección, entrada e historial

| Asignación de WezTerm | Flujo de trabajo en GladTerm |
|---|---|
| [`SelectTextAtMouseCursor`](https://wezterm.org/config/lua/keyassignment/SelectTextAtMouseCursor.html), [`ExtendSelectionToMouseCursor`](https://wezterm.org/config/lua/keyassignment/ExtendSelectionToMouseCursor.html), [`ClearSelection`](https://wezterm.org/config/lua/keyassignment/ClearSelection.html) | Arrastra para seleccionar, haz doble clic en una unidad de texto, haz triple clic en una línea lógica visible o haz un solo clic para borrar la selección. Mantén Mayús para seleccionar cuando la aplicación controla el ratón. |
| [`CompleteSelection`](https://wezterm.org/config/lua/keyassignment/CompleteSelection.html), [`Copy`](https://wezterm.org/config/lua/keyassignment/Copy.html), [`CopyTo`](https://wezterm.org/config/lua/keyassignment/CopyTo.html) | Suelta el botón del ratón para establecer la selección primaria de Linux. `terminal.copy` (Ctrl+Shift+C o Ctrl+Insert) escribe en el portapapeles. Es posible que otras aplicaciones del escritorio puedan leer el texto seleccionado. |
| [`Paste`](https://wezterm.org/config/lua/keyassignment/Paste.html), [`PasteFrom`](https://wezterm.org/config/lua/keyassignment/PasteFrom.html), [`PastePrimarySelection`](https://wezterm.org/config/lua/keyassignment/PastePrimarySelection.html) | `terminal.paste` (Ctrl+Shift+V) usa el portapapeles. `terminal.primary` (Shift+Insert) usa la selección primaria. Revisa cualquier aviso de pegado. |
| [`OpenLinkAtMouseCursor`](https://wezterm.org/config/lua/keyassignment/OpenLinkAtMouseCursor.html), [`CompleteSelectionOrOpenLinkAtMouseCursor`](https://wezterm.org/config/lua/keyassignment/CompleteSelectionOrOpenLinkAtMouseCursor.html) | Haz Ctrl+clic (Cmd+clic en macOS) en un enlace OSC 8 a una página web o a un archivo de este equipo, o en una ruta con número de línea, como `src/main.rs:12`, para abrirlo. En los programas a pantalla completa solo se abren páginas web. Pasa el puntero para inspeccionar el destino. |
| [`ActivateCopyMode`](https://wezterm.org/config/lua/keyassignment/ActivateCopyMode.html) | Usa la selección con ratón o **Buscar en la terminal** para copiar un resultado. No hay un cursor de selección modal por teclado. |
| [`QuickSelect`](https://wezterm.org/config/lua/keyassignment/QuickSelect.html), [`QuickSelectArgs`](https://wezterm.org/config/lua/keyassignment/QuickSelectArgs.html) | Sin equivalente. Busca en la salida con `terminal.find` y copia la línea, o selecciona el texto en la cuadrícula. |
| [`Search`](https://wezterm.org/config/lua/keyassignment/Search.html) | En Terminal, `terminal.find` (Ctrl+Shift+F) busca texto literal de la terminal actual en otra ventana. [Marca más sesiones](guide/terminal.md#choose-sessions) para buscar en varios paneles. Alt+C activa o desactiva la distinción de mayúsculas y minúsculas; Alt+R hace lo mismo con las expresiones regulares. Ctrl+Shift+C copia la línea del resultado. Intro salta al resultado cuando controlas la sesión y mantiene abierta la búsqueda. |
| [`ScrollByPage`](https://wezterm.org/config/lua/keyassignment/ScrollByPage.html), [`ScrollToTop`](https://wezterm.org/config/lua/keyassignment/ScrollToTop.html), [`ScrollToBottom`](https://wezterm.org/config/lua/keyassignment/ScrollToBottom.html) | Shift+PageUp o Shift+PageDown, Shift+Home o Shift+End. Se aplican al historial normal. Los programas que usan la pantalla alternativa controlan su propio desplazamiento. |
| [`ScrollByCurrentEventWheelDelta`](https://wezterm.org/config/lua/keyassignment/ScrollByCurrentEventWheelDelta.html), [`ScrollByLine`](https://wezterm.org/config/lua/keyassignment/ScrollByLine.html) | Asigna atajos a `scroll.line_up` y `scroll.line_down` para desplazarte una fila cada vez. Define la distancia de desplazamiento de la rueda en Ajustes. |
| [`ScrollToPrompt`](https://wezterm.org/config/lua/keyassignment/ScrollToPrompt.html) | Ctrl+Shift+Up y Ctrl+Shift+Down saltan entre los prompts del shell. Las nuevas pestañas de Bash y Zsh [los marcan](startup.md#marks-of-prompts-and-commands). |
| [`ClearScrollback`](https://wezterm.org/config/lua/keyassignment/ClearScrollback.html), [`ResetTerminal`](https://wezterm.org/config/lua/keyassignment/ResetTerminal.html) | Elige **Borrar historial de desplazamiento** en la paleta de comandos o asigna un atajo a `terminal.clear_scrollback`. Elimina las filas anteriores de la sesión del host para todos y conserva la cuadrícula activa. El reinicio no tiene acción de escritorio. Ejecuta `gladterm terminal reset --session N`, que borra la pantalla y el historial y deja el programa en ejecución. |
| [`SendKey`](https://wezterm.org/config/lua/keyassignment/SendKey.html), [`SendString`](https://wezterm.org/config/lua/keyassignment/SendString.html) | Usa el teclado para las teclas de aplicación. `cli send-text` dirige un texto a un panel con comprobaciones de entrada específicas. No hay un atajo general para simular pulsaciones. |
| [`CharSelect`](https://wezterm.org/config/lua/keyassignment/CharSelect.html) | Usa el método de entrada del escritorio o pega desde el selector de caracteres del sistema. |

### Paleta de comandos, mapas de teclas y avisos

| Asignación de WezTerm | Flujo de trabajo en GladTerm |
|---|---|
| [`ActivateCommandPalette`](https://wezterm.org/config/lua/keyassignment/ActivateCommandPalette.html) | `commands.open` (Ctrl+Shift+P). Algunas acciones requieren Terminal, una conexión activa o una división. |
| [`ShowLauncher`](https://wezterm.org/config/lua/keyassignment/ShowLauncher.html), [`ShowLauncherArgs`](https://wezterm.org/config/lua/keyassignment/ShowLauncherArgs.html) | Usa la paleta para los comandos registrados, `session.list` para vincularte a una sesión, o `chat.claude` y `chat.codex` para lanzadores locales. No hay opciones configurables del lanzador. |
| [`DisableDefaultAssignment`](https://wezterm.org/config/lua/keyassignment/DisableDefaultAssignment.html), [`Nop`](https://wezterm.org/config/lua/keyassignment/Nop.html) | Elimina un atajo en `keys.open` para liberarlo. La aplicación puede recibir la tecla. No se crea una acción que absorba la tecla. |
| [`ActivateKeyTable`](https://wezterm.org/config/lua/keyassignment/ActivateKeyTable.html), [`PopKeyTable`](https://wezterm.org/config/lua/keyassignment/PopKeyTable.html), [`ClearKeyTableStack`](https://wezterm.org/config/lua/keyassignment/ClearKeyTableStack.html) | Asigna atajos a acciones individuales. No hay pila modal, secuencia con tecla líder ni tiempo de espera que puedas definir. |
| [`Multiple`](https://wezterm.org/config/lua/keyassignment/Multiple.html), [`EmitEvent`](https://wezterm.org/config/lua/keyassignment/EmitEvent.html) | Llama a varias acciones en un script Lua explícito. Las llamadas son operaciones separadas. No hay un bus general de eventos de usuario ni un atajo para varias acciones. |
| [`PromptInputLine`](https://wezterm.org/config/lua/keyassignment/PromptInputLine.html), [`InputSelector`](https://wezterm.org/config/lua/keyassignment/InputSelector.html), [`Confirmation`](https://wezterm.org/config/lua/keyassignment/Confirmation.html) | Los avisos integrados de cambio de nombre, búsqueda y revisión se encargan de tareas concretas. No hay callbacks generales de diálogo que se puedan asociar a teclas. |
| [`ReloadConfiguration`](https://wezterm.org/config/lua/keyassignment/ReloadConfiguration.html) | Las ventanas abiertas aplican al instante los cambios en ajustes, atajos y temas. F5 recarga los hooks de chat. Los archivos de inicio del host se aplican a los futuros PTY. No existe una única recarga global de Lua. |
| [`ShowDebugOverlay`](https://wezterm.org/config/lua/keyassignment/ShowDebugOverlay.html) | Inicia GladTerm desde un shell para ver los diagnósticos. No hay consola interactiva de Lua dentro de la ventana. |

### Ventanas de escritorio y fuentes

| Asignación de WezTerm | Flujo de trabajo en GladTerm |
|---|---|
| [`ActivateWindow`](https://wezterm.org/config/lua/keyassignment/ActivateWindow.html), [`ActivateWindowRelative`](https://wezterm.org/config/lua/keyassignment/ActivateWindowRelative.html), [`ActivateWindowRelativeNoWrap`](https://wezterm.org/config/lua/keyassignment/ActivateWindowRelativeNoWrap.html) | Cambia de ventana mediante el escritorio. `cli --window ID` selecciona dónde actuar, pero no funciona como atajo de foco del escritorio. |
| [`ToggleFullScreen`](https://wezterm.org/config/lua/keyassignment/ToggleFullScreen.html), [`StartWindowDrag`](https://wezterm.org/config/lua/keyassignment/StartWindowDrag.html) | Usa `window.fullscreen` para la pantalla completa. Arrastra una parte vacía de la barra de título para mover la ventana. |
| [`SetWindowLevel`](https://wezterm.org/config/lua/keyassignment/SetWindowLevel.html), [`ToggleAlwaysOnBottom`](https://wezterm.org/config/lua/keyassignment/ToggleAlwaysOnBottom.html), [`ToggleAlwaysOnTop`](https://wezterm.org/config/lua/keyassignment/ToggleAlwaysOnTop.html) | Usa los controles de orden de superposición de tu gestor de ventanas cuando sean compatibles. |
| [`Hide`](https://wezterm.org/config/lua/keyassignment/Hide.html), [`HideApplication`](https://wezterm.org/config/lua/keyassignment/HideApplication.html), [`Show`](https://wezterm.org/config/lua/keyassignment/Show.html), [`QuitApplication`](https://wezterm.org/config/lua/keyassignment/QuitApplication.html) | Usa `window.minimize` o `window.maximize` para la ventana actual del escritorio. Al cerrar una ventana se [pregunta qué hacer con sus sesiones](guide/configuration.md#closing). No hay un atajo global para ocultar o salir de la aplicación. |
| [`IncreaseFontSize`](https://wezterm.org/config/lua/keyassignment/IncreaseFontSize.html), [`DecreaseFontSize`](https://wezterm.org/config/lua/keyassignment/DecreaseFontSize.html), [`ResetFontSize`](https://wezterm.org/config/lua/keyassignment/ResetFontSize.html) | Ctrl+=, Ctrl+- y Ctrl+0 cambian o restauran el tamaño del texto de la cuadrícula activa. Define el valor por defecto en `settings.open` (Ctrl+,). |
| [`ResetFontAndWindowSize`](https://wezterm.org/config/lua/keyassignment/ResetFontAndWindowSize.html) | `font.reset` restaura el tamaño configurado. Cambia el tamaño de la ventana por separado. |

## Controlar una ventana desde el shell

El [índice de la CLI de WezTerm](https://wezterm.org/cli/cli/index.html) enumera 17 subcomandos de `wezterm cli`. En la tabla, añade el código que empieza por un subcomando a `gladterm cli --window ID`. Los comandos que empiezan por `gladterm` se ejecutan de forma independiente. Consulta `gladterm cli list-windows --json` para identificar los destinos antes de copiar un script entre ventanas.

| Subcomando de WezTerm | Equivalente o alternativa en GladTerm |
|---|---|
| [`list`](https://wezterm.org/cli/cli/list.html) | `list --json` devuelve una ventana y sus paneles. Usa `gladterm list --json` para consultar el inventario independiente de sesiones del host. |
| [`list-clients`](https://wezterm.org/cli/cli/list-clients.html) | `gladterm cli list-windows --json` muestra las ventanas locales. Omite los clientes de otros equipos. |
| [`spawn`](https://wezterm.org/cli/cli/spawn.html) | `spawn --cwd /tmp -- top` abre una pestaña. Para otra ventana, usa `gladterm open --cd /tmp -- top`. |
| [`split-pane`](https://wezterm.org/cli/cli/split-pane.html) | `split-pane --right --cwd /tmp -- top` divide el panel activo. Las otras direcciones son `--left`, `--top` o `--bottom` (por defecto). Las operaciones de creación y división devuelven números de panel. |
| [`activate-tab`](https://wezterm.org/cli/cli/activate-tab.html) | `activate-tab --tab-index 1` selecciona la primera pestaña. Convierte los índices de WezTerm, que empiezan por cero. Para un desplazamiento relativo, usa `perform tab.next` o `perform tab.previous`. |
| [`activate-pane`](https://wezterm.org/cli/cli/activate-pane.html) | `activate-pane --pane-id N` recibe el número de panel de la ventana. Vuelve a consultarlo después de desvincular o restaurar una sesión. |
| [`get-pane-direction`](https://wezterm.org/cli/cli/get-pane-direction.html) | `get-pane-direction left` consulta el panel vecino del panel activo. |
| [`activate-pane-direction`](https://wezterm.org/cli/cli/activate-pane-direction.html) | `activate-pane-direction right` da el foco a ese panel vecino. |
| [`adjust-pane-size`](https://wezterm.org/cli/cli/adjust-pane-size.html) | `adjust-pane-size wider`. Las demás opciones son `narrower`, `taller` y `shorter`. Usan incrementos proporcionales. |
| [`zoom-pane`](https://wezterm.org/cli/cli/zoom-pane.html) | `zoom-pane` activa o desactiva el zoom del panel con el foco. |
| [`move-pane-to-new-tab`](https://wezterm.org/cli/cli/move-pane-to-new-tab.html) | `move-pane-to-new-tab` saca un panel de una división y lo coloca en su propia pestaña sin reiniciar su programa. |
| [`set-tab-title`](https://wezterm.org/cli/cli/set-tab-title.html) | `set-tab-title "Tests"` asigna una etiqueta a la pestaña activa. |
| [`set-window-title`](https://wezterm.org/cli/cli/set-window-title.html) | Usa `gladterm cli set-window-title "Build"` para esta ventana. Pasa `""` para volver al título automático. |
| [`rename-workspace`](https://wezterm.org/cli/cli/rename-workspace.html) | Elige un nombre de grupo al crear una sesión con `gladterm open --workspace Web`. No hay cambio de nombre en bloque. |
| [`get-text`](https://wezterm.org/cli/cli/get-text.html) | `get-text --pane-id N` lee la última instantánea de la cuadrícula visible. Los paneles inactivos pueden estar desactualizados. Para obtener el historial, intervalos o `--ansi`, usa `gladterm terminal read`. |
| [`send-text`](https://wezterm.org/cli/cli/send-text.html) | `send-text --pane-id N "hello"` se dirige al panel activo. No admite saltos de línea ni añade Intro. Para otros paneles, varias líneas o teclas, usa [`gladterm terminal send`](cli.md#terminals). Hasta un solo carácter puede desencadenar un comando en una TUI. Comprueba el destino antes de enviarlo. |
| [`kill-pane`](https://wezterm.org/cli/cli/kill-pane.html) | `gladterm pane close --pane N --keep` mantiene el programa. `--end` finaliza la sesión para todos los clientes vinculados. |

Para un cliente de IA local, [`gladterm mcp`](mcp.md) ofrece una interfaz más restringida a través de stdio. Su herramienta por defecto enumera metadatos de ventanas y paneles sin títulos ni texto de la terminal. `gladterm mcp --window ID --layout` también permite determinados cambios de disposición y foco. Esas herramientas no pueden escribir, iniciar programas ni finalizar sesiones.

## Sustituir los gestores de eventos de ventana

Los [12 eventos de ventana de WezTerm](https://wezterm.org/config/lua/window-events/index.html) son distintos de los [eventos de la interfaz gráfica](https://wezterm.org/config/lua/gui-events/index.html). El [callback de ventana de GladTerm](automation.md#format-a-running-window-with-lua) recibe instantáneas cuando cambia el estado visible. Adapta tus funciones de formato a `function window(e)`. GladTerm no carga los gestores de `wezterm.on`.

| Evento de WezTerm | Qué usar u omitir |
|---|---|
| [`augment-command-palette`](https://wezterm.org/config/lua/window-events/augment-command-palette.html) | La paleta lee el catálogo de acciones compartido del escritorio. Los scripts de usuario no pueden añadir comandos a la paleta. |
| [`format-tab-title`](https://wezterm.org/config/lua/window-events/format-tab-title.html) | Devuelve `tab_title` desde el callback para la pestaña local activa. Usa Ctrl+Shift+R o `gladterm.set_tab_title` para cambiar el nombre guardado. |
| [`format-window-title`](https://wezterm.org/config/lua/window-events/format-window-title.html) | Devuelve `title`. Usa `e.title` para incluir un nombre estático definido mediante `gladterm.set_window_title`. Los indicadores de observación y de SSH siguen bajo el control del escritorio. |
| [`new-tab-button-click`](https://wezterm.org/config/lua/window-events/new-tab-button-click.html) | Asigna un atajo a `tab.new` o usa un script de lanzamiento. No se puede interceptar el clic. |
| [`update-status`](https://wezterm.org/config/lua/window-events/update-status.html), [`update-right-status`](https://wezterm.org/config/lua/window-events/update-right-status.html) | Devuelve `status` para una etiqueta breve en las ventanas anchas. Las actualizaciones siguen los eventos sin temporizador periódico. |
| [`open-uri`](https://wezterm.org/config/lua/window-events/open-uri.html) | Haz Ctrl+clic (Cmd+clic en macOS) en un [enlace](guide/terminal.md). No se puede sustituir globalmente el mecanismo de apertura de URI. |
| [`bell`](https://wezterm.org/config/lua/window-events/bell.html) | No hay un callback de usuario para la campana de la terminal. Las [notificaciones](guide/workspace.md#read-notifications) funcionan por separado. |
| [`user-var-changed`](https://wezterm.org/config/lua/window-events/user-var-changed.html) | Usa los [eventos semánticos](extensions/chat.md#semantic-events) en el chat para los programas que colaboran. No hay suscripción a cambios en las variables de panel. |
| [`window-config-reloaded`](https://wezterm.org/config/lua/window-events/window-config-reloaded.html) | Guarda Ajustes o ejecuta `gladterm plugin reload window-events` para recargar el archivo Lua. El nuevo estado recibe `window-config-reloaded`. |
| [`window-focus-changed`](https://wezterm.org/config/lua/window-events/window-focus-changed.html) | Comprueba `e.focused` en `window-focus-changed` o en cualquier otra actualización. |
| [`window-resized`](https://wezterm.org/config/lua/window-events/window-resized.html) | Usa `e.width` y `e.height` para los píxeles lógicos. Lee las dimensiones de las celdas del PTY con `cli list --json`. |

## Cambiar de equipo

WezTerm ofrece [dominios de multiplexación](https://wezterm.org/multiplexing.html) y un [cliente SSH](https://wezterm.org/ssh.html). Para un shell remoto normal, sigue usando `ssh host` en Terminal. Para mantener sesiones en ejecución independientemente de esa conexión, usa la [configuración de hosts remotos de GladTerm](guide/remote.md).

1. Ejecuta la misma versión de GladTerm en dos ordenadores de confianza. Consulta [qué sistemas pueden ser el host y el escritorio](guide/remote.md). En el host, inicia un servicio y una sesión con `gladterm open --detach` si hace falta. El PTY, el historial, el shell y la aplicación residen en el host.
2. Verifica la clave del host y configura tu alias de OpenSSH en el escritorio. Abre Hosts con Ctrl+Shift+H e indica el alias y la ruta del socket de control del host. La conexión utiliza la redirección de sockets Unix.
3. Vincúlate a una sesión u obsérvala desde Sesiones. Varios observadores pueden compartir la pantalla. Un cliente controla la entrada y el tamaño de la terminal. Elige **Ceder control** en ese cliente y luego **Tomar el control** en el otro para cambiar. Las nuevas pestañas siguen al host activo. Las vistas de Archivos y Git siguen haciendo referencia al proyecto del escritorio.
4. Si se desconecta, pulsa F5 en el panel desconectado para reconectar. Inspecciona la pantalla antes de reanudar la entrada. Nunca repitas un comando anterior solo porque se perdió la respuesta.

Un cliente puede desconectarse y volver mientras el servicio del host siga activo. Para [guardar una disposición](guide/workspace.md#restore-a-window), cierra toda la ventana con las pestañas abiertas. Ejecuta `gladterm` para restaurarla automáticamente. Vuelve a conectar por separado los destinos SSH adicionales. Un servicio reiniciado no puede resucitar esos procesos. Mantén en local la interfaz de control de ventanas del escritorio. Redirigir el socket del host concede acceso a las sesiones y debe limitarse a una cuenta de confianza.

## Comprobar el comportamiento de la terminal

**Renderizado.** GladTerm dibuja con GPUI, con disposiciones separadas para Terminal y chat. La aplicación activa ve filas y columnas. Las tarjetas del chat pueden ajustar el texto a varias líneas sin mover el cursor de la aplicación. Usa [Ajustes](guide/configuration.md) para elegir una familia monoespaciada instalada, el tamaño del texto, el comportamiento de la rueda y los colores. [Importa colores](theme.md#save-and-exchange-colors) de WezTerm o de muchas otras terminales. La [configuración de fuentes](https://wezterm.org/config/lua/config/font.html) y la [opción del renderizador](https://wezterm.org/config/lua/config/front_end.html) de WezTerm son específicas de su motor.

**Protocolos.** La [cuadrícula](../src/screen.rs) informa de `TERM=xterm-256color` a través del [lanzador de sesiones](../src/session.rs). Prueba las teclas de cursor en modo aplicación, los informes de ratón SGR, el foco y el pegado entre marcas con los programas que usas. Los programas del panel con el foco pueden copiar mediante OSC 52, pero nunca leer el portapapeles. GladTerm admite SIXEL, gráficos Kitty enviados por la terminal incluidas las animaciones, PNG en línea de iTerm2, negociación de teclado Kitty y modifyOtherKeys de xterm. El mero hecho de que `TERM` coincida no demuestra la compatibilidad.

**Historial e integración del shell.** La cuadrícula conserva 4.000 filas de historial y limita la instantánea de búsqueda de cada terminal a 4 MiB. La búsqueda reúne las líneas partidas visualmente. Si tu flujo de trabajo depende de un [historial](https://wezterm.org/config/lua/config/scrollback_lines.html) más amplio, captura de forma explícita la salida importante. La [integración del shell de WezTerm](https://wezterm.org/shell-integration.html) usa OSC 7 para los directorios de trabajo, OSC 133 para los límites de los prompts del shell y OSC 1337 para las variables de panel. GladTerm usa OSC 133 para saltar entre prompts y para [`gladterm events`](cli.md#events). Nunca utiliza OSC 7 para elegir una carpeta y no tiene variables de panel. Las sesiones se pueden [agrupar por proyecto, carpeta actual o espacio de trabajo](guide/workspace.md#how-groups-work). Después de un `cd`, una sesión pasa a su nuevo proyecto o carpeta con la siguiente actualización. Usa `gladterm cli spawn --cwd "$PWD"` desde un shell local para pasar expresamente su directorio actual.
