# Automatizar GladTerm

Usa la [línea de comandos](cli.md) para controlar las ventanas, las terminales y los agentes; una [acción de ventana](actions.md) para una tecla o la paleta de comandos, o un [complemento](extensions/README.md) para cambiar la presentación del contenido. Una ventana y el servicio de un host tienen ciclos de vida distintos. Una acción que reorganiza los paneles necesita que el escritorio esté en ejecución. Un comando que inicia un PTY desvinculado puede ejecutarse en un host sin interfaz gráfica.

## Empezar con una sola ventana

Ejecuta estos comandos desde un shell local de GladTerm. Si dispones de una copia de trabajo del código fuente, usa la ruta absoluta al lanzador compilado o `./gladterm` desde la raíz del repositorio.

```bash
pane=$(gladterm tab new --title Monitor --json -- top | jq .pane)
gladterm pane split right --pane "$pane"
gladterm pane split down --whole-tab --size 25% --pane "$pane"
gladterm window rename Monitoring
```

El primer comando inicia `top` en una nueva pestaña en segundo plano. La primera división abre un shell a su derecha y la segunda, un shell debajo de ambos. El nombre te ayuda a encontrar la ventana en el selector de ventanas del escritorio. `gladterm window rename --reset` restablece el título automático. Desde fuera de GladTerm, añade `--window N` con un número obtenido de `gladterm window list` si hay varias ventanas abiertas. Los nombres de los comandos y las acciones son los mismos en todos los idiomas de la interfaz.

Puedes usar [Lua](cli.md#trusted-lua-scripts) para guardar el número de panel devuelto, elegir el destino siguiente y construir una disposición completa. Prueba [el ejemplo de tres paneles](../examples/window.lua) en una ventana local que puedas cerrar sin consecuencias.

```bash
gladterm lua examples/window.lua "$PWD"
```

## Abrir varios proyectos a la vez

Usa [project.lua](../examples/project.lua) con uno o varios directorios existentes expresados como rutas absolutas. Desde la raíz del repositorio, prueba con los proyectos del núcleo y del escritorio en una sola ventana local.

```bash
./gladterm lua examples/project.lua "$PWD/control" "$PWD/native-ui"
```

Cada directorio recibe una pestaña con nombre y dos paneles iguales en los que se ejecuta el shell del host. El foco vuelve al panel izquierdo del primer proyecto. Vuelve a tu pestaña original para terminar cualquier comando pendiente. El script pasa las rutas literalmente y nunca envía entradas a los shells.

Si hay varias ventanas, coloca `--window ID` después de `lua`. Deja el foco en las pestañas nuevas de la ventana hasta que termine el script. Los comandos de título y división actúan en el panel activo. Si falta una carpeta o un panel es demasiado pequeño para dividirlo, consulta `./gladterm cli list` antes de volver a ejecutar el script. Las pestañas ya creadas permanecen abiertas.

## Iniciar sesiones sin ventana

Para crear sesiones independientes del escritorio, usa los comandos del servicio. El ejemplo siguiente crea dos sesiones desvinculadas. Abre Sesiones con Ctrl+Shift+O para vincularte a cualquiera de ellas.

```bash
gladterm open --workspace Web --cd "$PWD" --detach
gladterm open --workspace Web --cd "$PWD" --detach -- top
gladterm list --details
gladterm list --json
```

`gladterm terminal new --wait -- make test` ejecuta un programa en una sesión propia e imprime su salida y código de salida. El comando en sí también termina con éxito si el programa falla, así que un script debe leer `.finished.exit_code` con `--json`. Consulta [Terminales](cli.md#terminals) para escribir en ellas y esperar.

Para actuar cuando un agente necesite tu intervención, espera a que llegue a un [estado](cli.md#wait-for-a-status) determinado. Esto nunca envía entradas. Para seguir numerosos cambios, usa [`gladterm events`](cli.md#events).

```bash
if state=$(gladterm wait "$id" --until ready,approval --timeout 900); then
  notify-send "Session $id" "$state"
fi
```

El estado `ready` puede deducirse de [lo que muestra el agente](agents.md#status-of-agents-without-events) y no demuestra que una tarea haya terminado con éxito. El [servidor MCP](mcp.md) no ofrece esta función, pues no da acceso a las sesiones.

## Elegir un desencadenante

| Desencadenante | Dónde se ejecuta el código | Para qué sirve |
|---|---|---|
| Un nuevo PTY | [Inicio del servicio](startup.md) mediante Lua o un ejecutable | Define el directorio de trabajo, los argumentos y el entorno. Al volver a vincularte, no se ejecuta el hook de inicio. |
| Una ventana local nueva abierta con `gladterm open` o `gladterm` sin ninguna disposición que restaurar | [window.lua](cli.md) en un proceso lanzador independiente | Crea una disposición una sola vez. Las pestañas adicionales, las operaciones de vinculación o restauración, el Chat gestionado y los servicios indicados explícitamente omiten este hook. |
| Cambios de pestaña, panel, foco, título y tamaño | [Eventos de ventana](#format-a-running-window-with-lua) en un hilo de trabajo Lua dedicado | Da formato a la pestaña activa, al título de la ventana y a un breve estado de la barra de herramientas. |
| Entrada del usuario | [Atajos de teclado y paleta](actions.md) | Asigna una tecla o busca un comando. Se siguen comprobando las condiciones del contexto. |
| Automatización local explícita | [Línea de comandos, Lua](cli.md) o el cliente Rust | Organiza ventanas, ejecuta programas, lee y escribe en terminales, trabaja con agentes y archivos. |
| Un cambio en una ventana o sesión | [`gladterm events`](cli.md#events) en líneas JSON | Reacciona desde tu programa a un comando que termina, un nuevo estado de agente o un panel cerrado. |
| Chat y paneles fijos | [API de complementos](extensions/README.md) | Representa un documento, procesa clics en botones, transforma un borrador local o filtra un evento de Chat compatible. |
| Un cliente MCP | [Entrada y salida estándar locales](mcp.md) | Enumera metadatos limitados de las ventanas. Permite habilitar un conjunto fijo de acciones de disposición para un solo ID de ventana. |

## Dar formato a una ventana en ejecución con Lua

Crea `~/.config/gladterm/window-events.lua` en el escritorio. Usa `$XDG_CONFIG_HOME/gladterm` si has definido un directorio de configuración absoluto. Abre Ajustes con «**Ctrl+,**» y guárdalos con **Ctrl+S**, o ejecuta `gladterm plugin reload window-events` para cargar o recargar este archivo sin cerrar tus sesiones. Cada ventana tiene su propio estado de Lua. Por ejemplo, cuenta los cambios de pestaña sin dejar de mostrar los nombres originales en la [búsqueda de ventanas](guide/terminal.md#scroll-and-find) (**Ctrl+Alt+P**) y en la CLI.

```lua
local switches = 0

function window(e)
  if e.kind == "tab-changed" then switches = switches + 1 end
  local prefix = e.focused and "● " or "○ "
  return {
    title = prefix .. (e.title or "GladTerm") .. " · " .. e.tab_title,
    tab_title = string.format("%d/%d", e.tab, e.tabs),
    status = string.format("Pane %d · %d switches", e.pane, switches),
  }
end
```

Devuelve una tabla en cada llamada. Todos los campos son opcionales. Omite un campo para restaurar su aspecto habitual o devuelve `{}` para restablecer los tres. Usa de 1 a 80 caracteres imprimibles por etiqueta. `title` se envía al gestor de ventanas del escritorio y conserva el sufijo **Observando** en el modo de solo lectura. `tab_title` cambia la etiqueta de la pestaña activa. `status` aparece junto a las pestañas en ventanas de al menos 1050 píxeles lógicos de ancho. Las etiquetas largas se pueden truncar.

La función de devolución de llamada recibe una tabla nueva con los valores actuales. Genera siempre las etiquetas a partir de esos valores. Los cambios rápidos pueden reunirse en una sola actualización.

| Campo | Significado |
|---|---|
| `kind` | `window-opened` al abrir el primer panel local o `window-config-reloaded` después de guardar los ajustes. Los eventos posteriores son `tab-changed`, `pane-changed`, `window-focus-changed`, `access-changed`, `window-resized`, `layout-changed` o `title-changed`. |
| `pane`, `session`, `tab` | ID del panel activo de la ventana, número de sesión del servicio y posición de la pestaña (contada desde 1). Al cambiar entre paneles divididos puede cambiar el panel sin que cambie la pestaña. |
| `tabs`, `panes` | Recuentos en la ventana, incluidas las pestañas inactivas y sus paneles. |
| `title`, `tab_title` | Nombre personalizado original de la ventana o `nil`, y etiqueta original de la pestaña activa. Las etiquetas devueltas nunca sustituyen esos valores. |
| `focused`, `watching` | Indicadores de ventana activa del escritorio y acceso de solo lectura. |
| `width`, `height` | Dimensiones de la ventana en píxeles lógicos. |

El escritorio local comprueba este archivo al iniciarse, al guardar los ajustes y con `gladterm plugin reload window-events`. Al recargar se vuelve a crear el estado de Lua. Para dejar de ejecutarlo, elimina el archivo y guarda los ajustes. Los lanzamientos con `--socket` o `GLADTERM_NO_STARTUP=1` omiten el script. Los cuadros de diálogo y los paneles SSH tienen sus títulos habituales. Los controladores no reciben la salida de la terminal ni las pulsaciones de teclas, y no pueden ejecutar comandos. Usa [scripts de disposición](cli.md) para realizar acciones.

Usa solo scripts de confianza. Cuando está activo, un hilo de trabajo permanece en espera entre cambios y utiliza el mismo [entorno restringido de Lua](../shared/lua_script.rs) que los hooks de Chat, con un límite de código fuente de 256 KiB, un límite de memoria de Lua de 8 MiB y comprobaciones de ejecución cada 1000 instrucciones. El hook no puede interrumpir las funciones nativas. Un error en el script detiene el hilo de trabajo y restablece las etiquetas normales. Corrige el archivo y guarda los ajustes para volver a intentarlo.

## API de Rust

El [crate de control](../control/src/lib.rs) define los ID, grupos, etiquetas, descripciones y valores predeterminados de las acciones. La paleta, el editor de atajos, la CLI, Lua, las comprobaciones de acciones de MCP y la [referencia generada](actions.md) comparten ese catálogo. Vuelve a generar la referencia desde el lanzador compilado con `./gladterm actions --markdown > docs/actions.md`. Los [tipos de solicitudes y el cliente](../control/src/client.rs) también admiten operaciones con argumentos. Se trata de un crate local, no publicado. Un proyecto de Cargo en un directorio hermano puede añadir `gladterm-control = { path = "../gladterm/control" }` en `[dependencies]`.

```rust
use gladterm_control::{Action, Client, Request};

fn main() -> std::io::Result<()> {
    let window = Client::connect(None)?;
    let pane = window.call(Request::Spawn { cwd: None, argv: vec![] })?;
    println!("Opened pane {}", pane["pane"]);
    window.call(Request::Perform { action: Action::Rename })?;
    Ok(())
}
```

Cada solicitud utiliza una conexión Unix de corta duración con un [controlador de ventana](../native-ui/src/tabs/control.rs). El controlador aplica los cambios en el hilo del escritorio. Crear una pestaña o división espera hasta que se vincule el panel. Un pegado espera a la decisión del host. Una acción de cuadro de diálogo devuelve el control cuando se invoca y puede necesitar que una persona la complete. Un programa que se inicia puede terminar inmediatamente. Una desconexión o el agotamiento del tiempo de espera puede dejar el resultado sin confirmar. Comprueba la ventana antes de emitir otro comando.

## Identidad y confianza

- El estado del PTY pertenece al servicio. Usa su identificador de instancia junto con el número de sesión. Los números de panel y las posiciones de pestaña (contadas desde 1) pertenecen a la ventana. La posición cambia después de reordenar las pestañas.
- Un ID de ventana explícito tiene prioridad, seguido de `GLADTERM_WINDOW` del script de ventana y, después, la ventana que controla el PTY de la variable `GLADTERM_SESSION` del proceso que realiza la llamada. Sin ninguna indicación, se puede seleccionar una sola ventana local. Si hay varias, indica cuál quieres. El cliente fija el inodo del socket durante toda la ejecución del script.
- Los escritorios locales publican un punto de conexión dentro del directorio privado de ejecución del usuario. Un proceso que se ejecute como el mismo usuario puede acceder a esta API. Trata como código de confianza a los procesos que llaman a la CLI, los complementos locales con acceso a procesos y los scripts de disposición. Los comandos de un agente reconocido están sujetos a los [permisos de agentes](cli.md#permissions-of-agents), que no constituyen una barrera de seguridad. El proceso MCP ofrece un conjunto más limitado de operaciones. Sus restricciones solo se aplican a las llamadas a través de MCP.
- Las ventanas iniciadas con `--socket` explícito omiten la automatización de ventanas. `gladterm cli` y las llamadas de Lua antiguas excluyen los paneles SSH de los metadatos y de la lectura de la cuadrícula. Para sus acciones relativas, como ir a la pestaña siguiente, usa una ventana completamente local o selecciona explícitamente paneles locales. Controla los servicios remotos mediante el [procedimiento de acceso remoto](remote.md).
- Las lecturas de pantalla devuelven el texto de la terminal, que puede contener datos sensibles. `gladterm cli get-text` puede devolver datos antiguos de los paneles ocultos, `gladterm terminal read` no. Ningún comando pega el contenido del portapapeles. `gladterm cli send-text` requiere la terminal local activa y rechaza los caracteres de control y las entradas mientras haya una composición del método de entrada o una revisión en curso. Una sola tecla imprimible puede responder a una solicitud de una aplicación de interfaz de texto. Nunca autorices operaciones basándote en el texto de la pantalla, la reproducción de un registro o las notificaciones.

## Límites actuales

Los scripts de disposición se ejecutan hasta el final. La función de devolución de llamada persistente de la ventana solo puede devolver etiquetas. Ningún comando responde a las solicitudes de aprobación de un agente. `gladterm agent draft` rellena el cuadro de mensaje de un chat y [nunca lo envía](cli.md#agents). `gladterm editor save-as` crea un archivo a partir de un documento sin nombre o de una imagen editada. La creación de otros archivos y la copia de rutas se dejan al shell. Las entradas del usuario pueden intercalarse en una secuencia de solicitudes. Actualiza los identificadores antes de actuar sobre una selección antigua. Consulta [la guía de migración desde WezTerm](wezterm.md) para ver las equivalencias individuales y las funciones sin equivalente.

[La prueba de integración de ventanas](../native-ui/tests/automation.py) pone a prueba la CLI real, Lua, MCP por stdio y dos ventanas de escritorio. Ejecútala desde una copia compilada del repositorio en Linux con `native-ui/tests/run.sh native-ui/tests/automation.py`. Usa `native-ui/tests/run.sh native-ui/tests/window_events.py` para comprobar los cambios de foco, las etiquetas dinámicas, las recargas y la recuperación de un script que entra en bucle.
