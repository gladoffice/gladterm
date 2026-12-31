# Ampliar GladTerm

Empieza por los datos que ofrece tu programa. Un PTY normal proporciona a GladTerm el estado de la terminal y las celdas que se muestran. Un programa que también publique eventos estructurados puede proporcionar dónde empieza y termina cada mensaje, los identificadores de las herramientas y las señales de finalización. Una conexión activa al protocolo puede transmitir solicitudes en ambos sentidos. Cada una de las extensiones siguientes tiene su propio ciclo de vida y sus propios permisos.

| Objetivo | Punto de entrada | Dónde se ejecuta |
|---|---|---|
| Establecer el entorno, el comando o el directorio de trabajo de cada PTY nuevo | [Inicio global](startup.md#global-startup), `startup.lua` o un ejecutable | Host del servicio, una vez por cada PTY nuevo |
| Mantener una lista de comprobación o fragmentos de comandos junto a la terminal | [Vista de panel fijo](#dock-views), `views/NAME.lua` | Escritorio, mientras la vista esté abierta |
| Dibujar un acompañante, una insignia o un panel que siga al agente, o sustituir una parte de la ventana | [Complemento en una carpeta](../worker.md#plugins-in-folders-experimental), `plugins/ID/`, experimental | Escritorio, mientras uno de sus lugares esté visible |
| Mostrar los mensajes estructurados, las herramientas y la información de estado con un editor independiente | [Chat gestionado o `NAME.chat.lua`](chat.md) | Lanzador local y escritorio |
| Revisar las instrucciones salientes o transformar el Markdown del asistente | [Hooks del chat](chat.md#chat-hooks), `chat-hooks/*.lua` | Escritorio, por cada chat abierto |
| Conectar directamente un agente de protocolo | [ACP en directo](chat.md#live-acp) | Host ACP local y proceso del agente |

Ejecuta los comandos desde la raíz del repositorio tras [compilar el servicio y el cliente nativo](../../native-ui/README.md). Inicia el servicio correspondiente con `./gladterm serve` si es necesario. Evita reiniciar un servicio con sesiones activas. [Aísla un experimento](startup.md#try-global-startup-in-isolation) en su propio socket.

## Instalación y recuperación

La **raíz de configuración** es `$XDG_CONFIG_HOME/gladterm` cuando `XDG_CONFIG_HOME` es una ruta absoluta; en caso contrario, es `$HOME/.config/gladterm` o, en Windows, `%APPDATA%\gladterm`. Los procesos de escritorio y del servicio pueden tener entornos y directorios personales diferentes. El escritorio utiliza `plugins/` dentro de su raíz de configuración. Pon nombres de archivo con letras ASCII, dígitos, puntos, guiones bajos o guiones, empezando por una letra o un dígito. Mantén el directorio privado e instala solo archivos regulares de fuentes de confianza.

```sh
./gladterm plugin install plugins/length.chat.lua
./gladterm plugin list
```

Ejecuta `./gladterm run length` para iniciar el adaptador de chat instalado. Para desinstalarlo, ejecuta `./gladterm plugin remove length.chat.lua`. Los hooks, las vistas de panel fijo y los scripts de inicio tienen sus propios directorios.

## Vistas de panel fijo

Una vista es una columna local que se puede desplazar y que conserva su propio estado al cambiar de pestaña. Para probar el [ejemplo de fragmentos](../../plugins/views/snippets.lua), establece la ruta de configuración del escritorio en el shell actual.

```sh
case "$XDG_CONFIG_HOME" in
  /*) config="$XDG_CONFIG_HOME/gladterm" ;;
  *)  config="$HOME/.config/gladterm" ;;
esac
mkdir -p "$config/views"
cp -i plugins/views/snippets.lua "$config/views/"
```

Pulsa **Ctrl+Shift+P**, busca **snippets**, pulsa **Intro**, haz clic en **Show Rust checks** y después en el botón **Copiar** de una fila. Pega el contenido en un lugar seguro para examinarlo. El control copia solo el texto mostrado. Para crear tu propia vista, guarda lo siguiente como `$config/views/review.lua` y busca **review** en la paleta de comandos.

```lua
local done = false
function view(event)
    if event.id == "check" then done = not done end
    return {
        {kind = "heading", text = "Before commit"},
        {kind = "text", text = event.root},
        {kind = "copy", text = "git diff --cached --check"},
        {kind = "button", id = "check", text = done and "Undo" or "Mark checked"},
    }
end
```

`view` recibe `kind = "open"` una vez; al hacer clic en un botón, recibe `kind = "click"` y el identificador de ese botón en `id`. Cada llamada devuelve la disposición completa y ordenada. `event.root` es la ruta del proyecto del escritorio, incluso para las pestañas remotas. La copia se realiza íntegramente en el host. Aquí Lua no tiene acceso a la pantalla, al teclado, a la lectura del portapapeles ni a la ejecución de comandos.

Arrastra el encabezado de la vista hasta un borde del panel para dividirlo, o al centro para apilarla con la vista de destino. Al mover la vista se conserva el estado de Lua. Volver a abrir una ventana guardada no inicia las vistas personalizadas.

Devuelve entre 1 y 64 filas de los cuatro tipos anteriores. Utiliza una sola línea no vacía de hasta 1.024 caracteres imprimibles por `text`. Asigna a cada botón un ID único de entre 1 y 32 letras ASCII, dígitos, guiones bajos o guiones. En la lista solo aparecen los archivos regulares. Al seleccionar una vista, se inicia su proceso de trabajo. **Recargar** restablece el estado y vuelve a intentar cargar el archivo corregido. Cierra la vista para liberarla y elimina después la copia instalada para desinstalarla. Consulta el [host](../../native-ui/src/dock_plugin.rs) y la [prueba de interacción](../../native-ui/tests/dock_plugin.py).

## Entorno Lua y confianza

El [host de scripts restringido](../../shared/lua_script.rs) ejecuta el código Lua de los paneles fijos, hooks y adaptadores. Acepta código fuente Lua 5.4 en UTF-8 de hasta 256 KiB. Cada estado tiene 8 MiB de memoria dinámica para Lua. La carga y cada llamada disponen de unos dos millones de instrucciones de la máquina virtual o 100 ms de tiempo de procesador, con comprobaciones cada 1.000 instrucciones. Mantén breves las funciones de devolución de llamada. Un hook no puede interrumpir una función C en ejecución. La memoria que asigna el host queda fuera de la memoria dinámica de Lua. Los fallos dentro del proceso pueden afectar al escritorio.

Las variables globales disponibles son `assert`, `error`, `ipairs`, `next`, `pairs`, `select`, `tonumber`, `tostring`, `type`, `math`, `utf8` y las versiones reducidas de `string` y `table`. `string.find` busca bytes literales. No están disponibles `string.match`, `gmatch`, `gsub`, `dump`, `table.move`, `pcall`, `xpcall`, las corrutinas, la carga de módulos, la configuración de metatablas por el usuario ni las API de archivos, procesos o red.

**Revisa todos los lanzadores.** Una función `launch` restringida puede elegir cualquier programa, que se ejecutará con los permisos del usuario. Los scripts Lua de inicio global tienen un entorno distinto, con acceso al sistema. Trata el texto de la terminal, la entrada remota y los archivos de eventos como datos no fiables. Un filtro de visualización no puede borrar secretos del PTY, de los registros originales ni del portapapeles. No incluyas credenciales, rutas privadas ni el contenido de las instrucciones en los datos de prueba o los registros.
