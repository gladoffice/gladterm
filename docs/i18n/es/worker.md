# Ampliar GladTerm

## Puntos de extensión

Usa un [adaptador de Chat](chat-adapters.md) para iniciar un programa y mostrar sus mensajes. La [guía de extensiones](extensions/README.md) explica los hooks de Chat, los scripts de inicio y las vistas de los paneles fijos.

### Chat integrado y los programas originales

Las sesiones gestionadas de Claude Code y Codex utilizan adaptadores integrados escritos en Rust. Consulta la [integración de agentes](agents.md) para conocer cómo se determina quién controla la sesión, las solicitudes de permiso y el tratamiento de eventos. Lo que un agente puede hacer desde la línea de comandos se rige por [sus propias reglas](cli.md#permissions-of-agents).

### Añadir hooks de Lua a Chat integrado

Ejecuta estos comandos desde la raíz del repositorio para probar los ejemplos en tu Chat local. GladTerm deja los ejemplos desactivados de forma predeterminada.

```sh
dir="${XDG_CONFIG_HOME:-$HOME/.config}/gladterm/chat-hooks"
mkdir -p "$dir"
cp -i plugins/chat-hooks/10-privacy.lua "$dir/"
cp -i plugins/chat-hooks/20-language.lua "$dir/"
```

Vuelve a una sesión de Chat gestionada y pulsa **F5**. Escribe `你好`, un espacio y `private@example.com`, y pulsa Intro. El borrador debería mostrar ahora `请用中文回答。` en la primera línea y `你好 [email]` en la siguiente. Revísalo y vuelve a enviarlo. Los hooks bloquean las instrucciones que contienen `PRIVATE:`. Para desactivarlos, mueve los scripts fuera del directorio y pulsa F5 en cada Chat abierto. El [ejemplo del correo electrónico](../plugins/chat-hooks/10-privacy.lua) sustituye una dirección de correo electrónico concreta. El [ejemplo de idioma](../plugins/chat-hooks/20-language.lua) busca un intervalo habitual de caracteres Han y puede confundir texto japonés o código con chino.

Los archivos normales `.lua` de este directorio se ejecutan por orden de nombre. Cada script recibe como entrada la salida del script anterior. Cada uno tiene un estado Lua independiente en el hilo de trabajo del Chat actual. Al recargar se vuelven a crear los estados y, al salir de la vista, se liberan. El punto de entrada es `function handle(event)`. El valor de `event.harness` indica el agente:

- `claude`, `codex`, `opencode` o `agy` (Antigravity) en el chat integrado de estos programas
- el nombre de archivo sin `.chat.lua` para un adaptador de Chat
- el NAME especificado al iniciar para el [modo ACP](agents.md#two-way-acp), por ejemplo `claude-agent-acp`. Desde el menú **+** es el ID de la entrada, que en una integrada es el nombre del ejecutable.

El mismo nombre puede valer para ambos modos: OpenCode es `opencode` en su terminal y a través de ACP. Un hook que protege texto privado no debería comprobar `event.harness` en absoluto, porque una lista de nombres omite todos los agentes que añadas después. Chat en modo de solo borrador no tiene acción de envío.

| event.kind | event.text | Cuándo se ejecuta el hook |
| --- | --- | --- |
| `before_prompt_send` | Borrador actual | Al hacer clic en Enviar o pulsar Intro. Si un hook modifica el borrador, Chat muestra el texto revisado y vuelve a ejecutar toda la cadena cuando lo confirmas. Al procesar de nuevo el mismo contenido, este no debería cambiar. `gladterm agent message` ejecuta la misma cadena, también cuando no hay ningún Chat abierto, y no envía nada si un hook cambia o bloquea el texto. |
| `before_message_display` | Texto completo del mensaje del asistente acumulado hasta el momento | Una vez por mensaje modificado en cada lote de eventos, antes de componer el texto Markdown. Al recargar también se procesan los registros existentes. |

`event.initial` indica si Chat está leyendo los registros iniciales. `event.complete` indica si el adaptador ha marcado el mensaje como completo. En el caso del envío del borrador, estos valores son `false` y `true`, respectivamente. Devuelve `{}` para conservar el texto original, `{text = "…"}` para sustituirlo o `{block = "reason"}` para detener el procesamiento. Los hooks pueden devolver hasta 64 KiB de texto. El envío sigue requiriendo un borrador de un máximo de 64 KiB y un estado adecuado de la pantalla original. Si falla un script de entrada, Chat conserva el borrador. Si falla el procesamiento de salida, pulsa F6 para ver la pantalla original. Los scripts no pueden modificar las herramientas, las aprobaciones ni las condiciones de envío.

Los hooks se ejecutan en [Lua restringido](../shared/lua_script.rs), con 8 MiB por estado. Cada llamada tiene un límite de unos 2 millones de instrucciones o 100 ms de tiempo de procesador, que se comprueba a intervalos de instrucciones. Los scripts no tienen acceso a los archivos ni a la red. Carga únicamente scripts de confianza, ya que pueden leer las instrucciones y las respuestas. La pantalla original y el archivo de eventos pueden seguir conteniendo respuestas sin filtrar, y el texto sensible puede aparecer en los fragmentos recibidos antes del filtrado. Los filtros de visualización no establecen una barrera de seguridad.

### Añadir traducción u ocultación de datos

Si amplías los hooks, deja primero que los usuarios elijan el idioma que prefieren. Para la detección automática, ten en cuenta solo el lenguaje natural y excluye el código, las rutas y las citas. Da prioridad al idioma preferido de la sesión cuando las instrucciones sean breves o combinen varios idiomas. Para que el modelo original responda en un idioma determinado, añade esa preferencia mediante el hook de envío del programa original. Para preservar la conversación original, traduce los pasajes de prosa completos de forma asíncrona, un párrafo cada vez. Conserva el texto original, el código, los destinos de los enlaces y la redacción exacta de las solicitudes de aprobación. Al reproducir el historial nunca se debería enviar otra instrucción al modelo original.

Revisa los cambios en el texto saliente antes de enviarlo.

## Añadir una vista personalizada a un panel fijo

Una vista en un panel fijo puede mostrar una lista de comprobación o una lista de comandos habituales. Tiene su propio estado Lua.

```sh
views="${XDG_CONFIG_HOME:-$HOME/.config}/gladterm/views"
mkdir -p "$views"
cp -i plugins/views/snippets.lua "$views/"
```

Pulsa **Ctrl+Shift+P**, busca **snippets** y pulsa **Intro**. Haz clic en **Show Rust checks** para cambiar de lista de comandos y, a continuación, haz clic en **Copiar** en una fila para copiar ese comando. Copiar un comando no modifica el terminal. Después de editar la copia instalada, haz clic en **Recargar** para volver a cargarla y restablecer el estado temporal de la vista. Haz clic en el botón de cierre de la barra de título de la vista para liberar la instancia. Para desinstalar la vista, ciérrala y borra la copia instalada.

Usa la paleta de comandos o `gladterm plugin open snippets` para abrir una vista. `gladterm plugin reload snippets` muestra un error que haya en el archivo. Consulta los [comandos de complementos](cli.md#plugins-ssh-hosts-and-updates).

Por ejemplo, guarda este archivo como `review.lua` en el mismo directorio, vuelve a abrir la paleta de comandos y selecciona **review**.

```lua
local checked = false
function view(event)
    if event.id == "check" then checked = not checked end
    return {
        {kind = "heading", text = "Pre-commit checks"},
        {kind = "text", text = event.root},
        {kind = "copy", text = "git diff --cached --check"},
        {kind = "button", id = "check", text = checked and "Checked, click to undo" or "Mark as checked"},
    }
end
```

La primera llamada a `view(event)` recibe `kind = "open"`. Al hacer clic en un botón normal se desencadena una llamada con `kind = "click"` y el `id` del botón. Devuelve cada vez la nueva disposición completa. Las filas aparecen de arriba abajo en el orden de la matriz y puedes desplazarte si no caben. El host dibuja y gestiona directamente los botones Copiar, sin ninguna función de devolución de llamada de Lua ni valor oculto que copiar.

- Devuelve entre 1 y 64 filas. Define el `kind` de cada fila como `heading`, `text`, `copy` o `button`. El campo `text` debe ser una sola línea no vacía, de hasta 1024 caracteres imprimibles. Cada botón también necesita un `id` único dentro de la disposición, de 1 a 32 letras ASCII, dígitos, guiones o guiones bajos.
- `event.root` es la ruta del proyecto en el controlador local.
- Cada vista abierta tiene su propio hilo de trabajo Lua. Los scripts pueden ocupar hasta 256 KiB y la memoria dinámica de Lua está limitada a 8 MiB. La carga y cada función de devolución de llamada tienen límites independientes de unos 2 millones de instrucciones o 100 ms de tiempo de procesador, lo que se alcance primero. Si se alcanza un límite o se produce otro error, la vista muestra la causa. Corrige el problema y haz clic en **Recargar**. El shell sigue disponible. Instala únicamente scripts de confianza. Los hooks de Lua no pueden interrumpir una función de C en ejecución y un fallo de la máquina virtual puede afectar a todo el proceso.

Una vez compilado el programa, ejecuta `native-ui/tests/run.sh native-ui/tests/dock_plugin.py` para comprobar la instalación, el cambio de lista de comandos, la copia, los tiempos de espera, la recarga tras una corrección y el cierre de la vista en Xvfb con un HOME aislado.

## Recuperarse de un fallo de un script

Una vista fija, un mapeador de Chat y sus hooks conservan el código cargado cuando sustituyes o eliminas un archivo. **Recargar** en un panel fijo o **F5** en el chat inicia un proceso de trabajo nuevo con los archivos que hay ahora en el disco. Un hook eliminado sale de la cadena. Si falta una vista o un adaptador, restaura el archivo antes de recargar o cierra la vista. Si falla un hook de envío, revisa el borrador antes de volver a enviarlo. El motivo de un bloqueo indica qué cambiar en el borrador.

Un [productor de eventos en Rust](chat-adapters.md#events) se ejecuta como programa original en su PTY. El escritorio lee sus eventos en un hilo de trabajo del Chat. Cerrar el chat detiene ese hilo y deja el programa en ejecución. Inicia una sesión nueva para usar una función de inicio modificada. Si el archivo de eventos supera 1 MiB, continúa en la terminal y acorta el registro en el origen.

GladTerm muestra hasta 512 caracteres de un error de script o de un motivo de bloqueo en una sola línea.

Después de compilar, ejecuta `python3 native-ui/tests/plugin_offline.py` para probar los fallos del lanzador y de la reproducción sin pantalla ni servicio. Ejecuta `native-ui/tests/run.sh native-ui/tests/plugin_stress.py` para probar diez vistas abiertas, actualizaciones, eliminación, entrada de teclado y limpieza de los procesos de trabajo.

## Complementos en carpetas (experimental)

Un complemento en una carpeta tiene sus propias imágenes y puede dibujar en varios lugares. Esta interfaz es un experimento. Tiene la versión `api = 0` y puede cambiar en cualquier versión de GladTerm sin transición.

```sh
gladterm plugin install plugins/blob
gladterm plugin list
```

Abre **Complementos** con **Ctrl+Shift+X** y activa **Blob**. El [ejemplo](../plugins/blob/main.lua) se sitúa encima del cuadro de mensaje del chat y en la barra de estado de un panel, y se mueve mientras el agente trabaja. También se añade a la página de bienvenida del chat. Su panel está en la paleta de comandos como **blob**. Una carpeta nueva siempre está desactivada. Los ajustes muestran el nombre, la versión, el ID, los lugares, las [partes que sustituye](#replace-a-part-of-the-window), los eventos y los archivos de un complemento antes de que lo actives.

**Instalar y actualizar.** El comando instala una carpeta nueva. Lee los archivos antes de pedir permiso para un agente. Para revisar tú mismo una carpeta o actualizar una copia existente, copia su ruta absoluta, abre **Complementos** y elige **Pegar ruta**. Revisa las líneas eliminadas y añadidas y los tamaños y sumas de comprobación de los recursos binarios o grandes. **Atrás** cancela. **Instalar** o **Actualizar** escribe solo los bytes revisados. Si los archivos instalados cambiaron durante la revisión, empieza de nuevo.

GladTerm comprueba una copia temporal junto al destino y la coloca en su sitio cambiándole el nombre. La última versión se queda en `plugins/.ID.previous`. Actualizar un complemento activado lo recarga en este escritorio. Otros escritorios en ejecución pueden usar `gladterm plugin reload ID`. Para eliminar la carpeta, su copia de seguridad y su [estado guardado](#saved-state), desactiva primero el complemento y ejecuta `gladterm plugin remove ID`. Esto también funciona si la carpeta ya no existe. Escribe el ID exactamente como lo muestra **Complementos**, incluidas las mayúsculas y minúsculas. Si la carpeta, su copia de seguridad o los ajustes no se pueden cambiar, GladTerm lo devuelve todo a su sitio. Si eso falla, o algo no se puede eliminar, el error nombra lo que queda. Compruébalo allí. Una copia instalada con un error en `plugin.toml` o para otra `api` también se puede actualizar y eliminar. Si la carpeta de un complemento activado ha desaparecido, **Complementos** sigue mostrando su ID para que puedas desactivarlo. Instalar, actualizar, eliminar y activar un complemento olvidan todas sus respuestas [**Permitir siempre**](#buttons-that-run-a-command), porque los archivos con este ID pueden ser distintos.

Para desactivar un complemento, usa su interruptor, **Desactivar este complemento** en el menú contextual de sus zonas (excepto la esquina del chat, transparente al ratón), o `gladterm plugin off blob`. **Desactivar todos los complementos** en la paleta de comandos los detiene todos. `gladterm --no-plugins` y `GLADTERM_NO_STARTUP=1` inician el escritorio sin ninguno.

**Escribe el tuyo.** Crea su carpeta dentro de la que imprime `gladterm plugin folder` y actívalo en **Complementos**. Ejecuta `gladterm plugin reload ID` después de cada cambio en sus archivos. `gladterm plugin status` muestra el error de un complemento que se ha detenido.

### Archivos

`plugins/ID/` contiene `plugin.toml`, `main.lua` y las imágenes. El ID es el nombre de la carpeta y tiene de 1 a 32 letras ASCII, dígitos, guiones o guiones bajos.

```toml
id = "blob"
name = "Blob"
version = "1.0"
api = 0
places = ["composer", "status", "dock"]
```

Estos campos son obligatorios, salvo que un complemento con [`replaces`](#replace-a-part-of-the-window) puede omitir `places`. `events` es opcional; consulta los [eventos](#events). Un campo, lugar o evento desconocido es un error. Usa como máximo 256 archivos y 256 subcarpetas, hasta cuatro niveles de profundidad. El instalador acepta hasta 16 MiB en total, 16 KiB para el manifiesto, 256 KiB para `main.lua` y 1 MiB para cada uno de los demás archivos. Usa archivos normales y nombres portables. Los enlaces, los archivos especiales, las barras invertidas y los nombres de dispositivo de Windows son errores.

Añade una línea como `refresh = 5` para llamar a `view` cada cinco segundos para cada lugar visible de la ventana activa. Usa un número entero de segundos, como mínimo uno. Sin ella, `view` solo se ejecuta cuando algo cambia.

Añade `themes = ["colors/night.json"]` para ofrecer archivos de tema de la carpeta. Elige **Importar tema** junto a un archivo en **Complementos** para verlo en el importador de temas habitual. Instalar, actualizar o activar un complemento nunca aplica un tema.

| Lugar | Dónde |
| --- | --- |
| `composer` | Encima del cuadro de mensaje del chat, con hasta 96 píxeles de alto. Desaparece mientras el panel espera un permiso o una respuesta. |
| `status` | La barra de estado de un panel. Un panel estrecho la omite. |
| `dock` | Un panel que abres desde la paleta de comandos o  con `gladterm plugin open ID`. No vuelve después de reiniciar, y **Reiniciar ventana** te pide que lo cierres antes. |
| `tab` | Junto al punto de actividad de una pestaña de terminal visible. Cada complemento dispone como máximo de 24 píxeles de ancho. Las pestañas estrechas lo omiten. |
| `toolbar` | Junto al estado de la ventana cuando esta tiene al menos 1050 píxeles de ancho y queda espacio después de los controles de pestañas. Los botones se incorporan al orden de teclado de la barra. |
| `strip` | Debajo de la cuadrícula de una terminal que controlas. Elige **Ajustes → Terminal → Altura de la franja de complementos** (de 24 a 96 píxeles, 48 por defecto). Los paneles bajos la omiten. |
| `corner` | Abajo a la derecha de la lista de mensajes del chat. Solo `image`, `icon` y `text`, opcionalmente en filas o columnas. Los clics y el desplazamiento llegan a los mensajes. Desaparece mientras hay una respuesta pendiente. |

Hasta tres complementos comparten cada lugar fuera de un panel fijo, en el orden de `enabled_plugins`. La franja solo quita filas a la terminal después de que un complemento devuelva allí un árbol por primera vez. Los resultados `nil` posteriores y las preguntas pendientes dejan vacío el espacio reservado para que la terminal conserve su tamaño. Al desactivar el último complemento que usa la franja, el espacio vuelve a la cuadrícula.

### Sustituir una parte de la ventana

Un complemento puede dibujar algunas partes de la ventana en lugar de GladTerm:

```toml
replaces = ["empty-window", "chat-welcome", "tab-content", "status-content"]
```

| Parte | Qué es |
| --- | --- |
| `empty-window` | La página de una ventana sin pestañas y el espacio junto a un panel fijo |
| `chat-welcome` | La página de un chat sin mensajes. GladTerm la dibuja mientras el panel espera una respuesta o tiene poco espacio. |
| `tab-content` | La marca y el título de una pestaña de terminal visible, pero no de una estrecha. Solo `image`, `icon`, `text` y `original`, opcionalmente en filas o columnas. Los clics, el arrastre, la descripción emergente, el punto de actividad y el botón de cerrar siguen siendo los de la pestaña. El menú de la pestaña puede desactivar el complemento. |
| `status-content` | La parte izquierda de la barra de estado con el número de la terminal. GladTerm la dibuja mientras hay un mensaje o algo espera una respuesta, en un panel estrecho y para una terminal remota. |

Activar el complemento en **Complementos** le da todas las partes de su `replaces` para las que no hayas elegido nada. De varios complementos para una misma parte, la dibuja el último que hayas activado. Los interruptores debajo de un complemento activado muestran qué partes tiene. Activa uno para dar la parte a este complemento, o desactívalo para que la dibuje GladTerm. Tu elección se mantiene cuando activas otro complemento. Es `plugin_parts` en `settings.json`, por ejemplo `{"chat-welcome": "blob"}`, con un nombre vacío para GladTerm. Si el complemento elegido está desactivado, vuelve a contar el orden. Si el complemento que tiene la parte se detiene, GladTerm dibuja la parte. Un agente no puede cambiar tu elección.

`view(ctx)` recibe el nombre de la parte como `ctx.place`. La parte puede contener una vez `{kind = "original"}`, que es lo que GladTerm dibujaría ahí. GladTerm dibuja él mismo toda la parte mientras el complemento se carga y arranca, cuando `view` devuelve `nil`, y después de un error o cuando desactivas el complemento. Si una vista está en espera y no llega nada del complemento durante cinco segundos, GladTerm dibuja todas sus partes hasta la siguiente respuesta. La página de `empty-window` tiene desplazamiento. Las demás partes recortan lo que supere `width` y `height`.

La cuadrícula de la terminal, el cuadro de mensaje, las aprobaciones y otras preguntas, las comprobaciones antes de pegar y los ajustes no se pueden sustituir.

### `view(ctx)` y `on(event)`

`view(ctx)` devuelve lo que se dibuja en un lugar, o `nil` para no mostrar nada. GladTerm lo llama cuando un lugar visible necesita una imagen nueva, y nunca lo llama para animar una imagen.

| Campo | Valor |
| --- | --- |
| `place` | Uno de los nombres de lugares y partes anteriores |
| `width`, `height` | El espacio disponible en píxeles |
| `dark`, `language` | El aspecto y el idioma de la ventana |
| `pane`, `session` | Números, o `nil` |
| `agent` | Por ejemplo `claude`, o `nil` |
| `status` | `ready`, `working`, `approval`, `blocked`, `completed` durante cinco segundos tras un turno, `failed`, `interrupted`, `running`, `exited`, `unavailable` o `unknown` |
| `certain` | Si el propio agente comunicó este estado. En caso contrario, GladTerm lo leyó de la pantalla. |
| `tool` | El tipo de herramienta en ejecución, que es `command`, `read`, `edit`, `search`, `agent` u `other`, o `nil`. Solo el chat lo sabe, y no con todos los agentes. |
| `folder`, `branch` | Solo en `tab-content`, `status-content` y `chat-welcome`, y `nil` si se desconoce. Ver abajo. |
| `time`, `offset` | Los segundos desde 1970 y lo que hay que sumar para obtener la hora local. Todos los eventos los tienen también. Indican cuándo se llama a Lua. |
| `refresh` | `true` si `refresh` en el manifiesto es el motivo de esta llamada |

`folder` es la carpeta del agente en el chat y, en otro caso, la de la descripción emergente de la pestaña. Para un shell se conoce, y está actualizada tras `cd`, una vez que el puntero entra en su pestaña o Sesiones la muestra. `branch` solo se conoce mientras un panel de Archivos visible muestra la misma carpeta o vigila allí el repositorio, y nunca para una terminal remota. GladTerm no busca ninguno de los dos para un complemento. Ambos necesitan el permiso [de disposición](cli.md#permissions-of-agents), que también abarca `terminal list` y `git status`. Son `nil` a menos que ese ajuste sea **Permitir**, que es el valor predeterminado. Un nodo `text` rechaza los caracteres de control, que un nombre de carpeta puede contener, así que comprueba `folder` antes de mostrarlo.

Por lo demás, un complemento nunca recibe comandos, rutas, mensajes ni el contenido de una terminal.

`on(event)` es opcional. Al pulsar un botón se llama con `kind = "click"` y el `id` del botón, pero sin el panel. Después se vuelven a dibujar todos los lugares visibles.

Todos los lugares y paneles comparten un único estado Lua, así que guarda lo que pertenece a un panel bajo su `ctx.pane`. Lua tiene `math`, `string`, `table` y `utf8`. No tiene archivos, `require` ni `pcall`, ni patrones, así que `string.find` busca texto sin formato. Para medir el tiempo, guarda `time` y réstalo después. Las llamadas de `refresh` solo llegan en la ventana activa, así que no las cuentes.

### Eventos

Nombra en `plugin.toml` los demás eventos que quiere el complemento, por ejemplo `events = ["agent.status", "pane.focused"]`. `click` y `result` no necesitan entrada. `event.kind` es el nombre.

| Evento | Campos |
| --- | --- |
| `agent.status` | `session`, `agent`, `status`, `previous`. Para cada sesión local, con las palabras de `gladterm events`. Un turno terminado informa `ready`, nunca `completed`, y `previous` suele ser `working`. El servicio comprueba una vez por segundo, así que un turno más corto puede pasar inadvertido. |
| `agent.tool` | `session`, `pane`, `agent` y `tool`, que es `nil` una vez que la herramienta terminó. Solo para el agente de un lugar donde el complemento es visible, y una vez por cada uno de esos lugares |
| `command.finished` | `session` y `exit_code`, si se conoce. Necesita la integración con el shell |
| `pane.focused` | `pane` y `session`, que es `nil` para una herramienta o una terminal remota |
| `theme.changed` | `dark` |
| `result` | `command`, `id` del botón si tiene uno, `ok`, y `value` o `error` |

Un complemento solo recibe eventos mientras alguno de sus lugares esté visible, excepto `result`, que también llega más tarde. Un lugar vacío también cuenta, así que `view` puede devolver `nil` hasta que pase algo. GladTerm solo pide `agent.status` y `command.finished` al servicio mientras un complemento visible los quiera, y para `agent.status` el servicio comprueba todas las sesiones una vez por segundo. De varios eventos del mismo tipo y sesión que esperan a un complemento lento, solo llega el más reciente.

`pane.focused` solo informa de los cambios, así que no se notifica el panel que tiene el foco al principio.

Los eventos solo informan. No pueden detener ni cambiar nada, y no contienen ningún comando, ruta ni texto. La única excepción es el `value` de un comando que ejecutó el propio complemento.

### Estado guardado

Un complemento puede conservar un pequeño valor, como un contador o lo que eligió el usuario:

```lua
function on(event)
    if event.id == "add" then saved.set({count = (saved.get() or {count = 0}).count + 1}) end
end
```

`saved.set(value)` admite texto, un número, un booleano o una tabla, hasta 64 KiB como JSON y 16 niveles, y `nil` lo elimina. Una tabla es una lista sin huecos o tiene texto como claves. `saved.get()` devuelve el último valor o `nil`. Usa ambos dentro de `view` y `on`. GladTerm escribe el valor después de cada llamada que no haya fallado, en un archivo que solo tú puedes leer. Es `~/.local/state/gladterm/plugins/ID.json` o bajo `XDG_STATE_HOME`, y `%LOCALAPPDATA%\gladterm\plugins\ID.json` en Windows. Ahí, una letra mayúscula del ID se escribe como `+` y la minúscula, así que el archivo de `Cat` es `+cat.json`. No guardes contraseñas ahí.

El valor sobrevive a las actualizaciones, a las instalaciones fallidas y a la desactivación del complemento. `gladterm plugin remove ID` lo elimina. Con varios escritorios, gana el último que escribe. Si el archivo está dañado o no se puede leer, el complemento se detiene indicando el motivo cuando usa el valor, y el archivo se queda como está. Repáralo o elimínalo y elige **Recargar**. Un complemento que defina su propia variable global `saved` conserva la suya.

### Botones que ejecutan un comando

Un botón con `run` en lugar de `on(event)` ejecuta un [comando de GladTerm](commands.md):

```lua
{kind = "button", text = "Split", run = {"pane split", side = "right"}}
{kind = "button", text = "Read", id = "read", run = {"terminal read", {pane = 3}}}
{kind = "button", text = "Notes", run = {"tab new", {focus = true}, directory = "/home/me/notes"}}
{kind = "button", text = "Review", run = {"agent draft", text = "Review the uncommitted changes."}}
{kind = "button", text = "Monitor", run = {"tab new", {focus = true}, argv = {"top"}}}
```

Tiene la forma de `gladterm.command`: el nombre, una tabla con `pane`, `session`, `tab` o `focus` si la necesitas, y los argumentos por nombre. El nombre de un argumento es el de la [referencia](commands.md) en minúsculas, con `_` en lugar de un guion interior. `TEXT` es `text`, `--ignore-case` es `ignore_case`, `-- COMMAND ...` es la lista `argv` y `PATH ...` es la lista `paths`. Algunos difieren, como `file` para el `PATH` de un comando de editor o de Git. Escribe rutas absolutas, ya que `~` no funciona. Sin destino, actúa sobre el panel del lugar. La descripción emergente muestra el comando completo. Mientras la ventana muestra una cuadrícula de terminal, solo contiene el nombre del comando, o el ID del complemento en los demás botones. Mientras hay una respuesta pendiente, los complementos no tienen descripciones emergentes. Los lectores de pantalla siempre oyen el comando completo.

- Solo lo ejecuta tu propia pulsación, con el ratón, el teclado o un lector de pantalla. Lua, un evento y `gladterm plugin press` no pueden. Una tecla mantenida cuenta una vez, al soltarla. Una pulsación en los 0,4 segundos siguientes a la aparición o el cambio del comando no cuenta, ni tampoco una en una vista que todavía pertenezca al panel que acabas de dejar. El teclado llega a los botones de `toolbar`; consulta su lugar más arriba.
- Quien llama es el complemento, como `plugin:ID`, y no tú. Se le aplican los [permisos de los agentes](cli.md#permissions-of-agents): la disposición está permitida, y la lectura, la entrada y la gestión preguntan. No puede escribir en la carpeta de ajustes de GladTerm.
- La entrada en una terminal existente pregunta cada vez, aunque la entrada esté permitida en Ajustes. La pregunta muestra el texto completo y la terminal. Se rechaza mientras un agente de esa terminal espera una aprobación.
- `agent draft` en un botón dentro de un chat pone su texto en el cuadro de mensaje de ese chat, también en uno nuevo. No pregunta nada si el cuadro puede mostrar todo el texto sin desplazarse, porque lo ves antes de enviarlo. Esto depende del tamaño del panel y de la fuente. Una o dos frases cortas suelen caber. Un texto con caracteres invisibles se rechaza. GladTerm nunca lo envía y nunca sustituye un texto que ya esté ahí. Con un texto más largo o con `replace`, para otro panel, mientras algo espera una respuesta o si la entrada está en **Denegar**, es un comando como los demás. Para enviar una instrucción después de una pregunta, usa `agent message`.
- **Permitir siempre** pertenece al ID y dura hasta que actualices, elimines o actives el complemento. Una respuesta a la pregunta de una versión anterior no se guarda. Si editas tú mismo los archivos de un complemento activado, se mantiene. También puedes quitarla en Ajustes.
- Los botones no pueden ejecutar `events`, `permission`, comandos del lanzador como `guide`, comandos con contraseña ni nada fuera del catálogo. Un comando tiene como máximo 1024 caracteres.
- Si el complemento se detiene, su pregunta abierta desaparece y GladTerm deja de esperar su comando. Lo que el comando ya hizo se mantiene. Un fallo aparece en la ventana, y `result` se lo comunica al complemento.
- Como máximo ocho comandos de un complemento pueden estar en ejecución o tener un resultado que aún no haya leído.

### Qué puede dibujar un complemento

| `kind` | Campos |
| --- | --- |
| `row`, `column` | `children`, `gap` (hasta 64), `align` (`start`, `center`, `end`) |
| `text` | `text`, `style` (`body`, `heading`, `muted`, `code`), `color` |
| `image` | `file`, `label`, `width`, `height` |
| `icon` | `file` (SVG), `label`, `size` (de 8 a 96, 16 de forma predeterminada), `color` |
| `button` | `id` o `run`, `text` o `icon` (un archivo SVG) con `label` |
| `copy` | `text` |
| `progress` | `value` de 0 a 1 |
| `original` | Ninguno. Solo en una [parte que el complemento sustituye](#replace-a-part-of-the-window) |

`color` es `text`, `muted`, `accent`, `warning` o `error`. Una imagen necesita un `label` para los lectores de pantalla. Una imagen animada se repite mientras el estado es `working` y, en otro caso, se reproduce una vez. Permanece quieta si el sistema pide reducir el movimiento.

### Límites

- Un árbol tiene como máximo 200 elementos en 8 niveles y 16 KiB de texto.
- `view` y `on` se ejecutan como máximo diez veces por segundo. Solo cuenta el estado más reciente. Todas las imágenes avanzan a la vez, como máximo cinco veces por segundo. Cada paso vuelve a dibujar toda la ventana, así que da pocos fotogramas a una imagen animada. Las imágenes se quedan quietas en una ventana que no está activa. GladTerm no pide nada nuevo mientras no haya ningún lugar visible.
- Cada llamada tiene los límites de una [vista de panel fijo](#add-a-custom-docked-view). Además, un complemento puede usar como máximo un segundo de tiempo de procesador cada diez segundos.
- Un archivo de imagen ocupa como máximo 1 MiB, y todas las imágenes decodificadas de un complemento, como máximo 16 MiB. Un archivo SVG ocupa como máximo 64 KiB, y todos ellos 256 KiB.
- Cualquier error detiene el complemento. Los ajustes y el panel muestran el motivo y **Recargar**. GladTerm nunca lo vuelve a iniciar por sí mismo.

Un complemento no puede enviar mensajes, escribir, responder a una solicitud de permiso ni ejecutar programas por sí mismo. Solo tu pulsación en un [botón con un comando](#buttons-that-run-a-command) puede hacerlo, con tu permiso. Al pulsarlo, el foco del teclado permanece donde estaba, salvo si pulsas en otro panel, en cuyo caso se selecciona ese panel. Un complemento puede dibujar algo que parezca una pregunta de GladTerm, pero pulsar ahí no permite nada: un comando que necesita tu permiso siempre muestra la pregunta real. Aun así, instala solo complementos de confianza, porque Lua se ejecuta en el proceso del escritorio.

`native-ui/tests/run.sh native-ui/tests/plugin_packages.py` prueba el interruptor, el ejemplo y un complemento que ocupa todos los lugares junto a una solicitud de permiso. Con `--work`, un complemento falla, cambia y desaparece mientras un agente trabaja en el chat, también con dos ventanas y dos procesos. `plugin_parts.py`, en la misma carpeta, sustituye todas las partes, las recupera después de errores y comprueba el estado guardado.
