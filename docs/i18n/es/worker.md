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

Los archivos normales `.lua` de este directorio se ejecutan por orden de nombre. Cada script recibe como entrada la salida del script anterior. Cada uno tiene un estado Lua independiente en el hilo de trabajo del Chat actual. Al recargar se vuelven a crear los estados y, al salir de la vista, se liberan. El punto de entrada es `function handle(event)`. El valor de `event.harness` es `claude`, `codex` o el nombre del archivo de un adaptador de Chat de terceros sin el sufijo `.chat.lua`. El [modo ACP](agents.md#two-way-acp) utiliza el NAME especificado al iniciar. Ambos modos usan los mismos hooks para un nombre dado. Chat en modo de solo borrador no tiene acción de envío.

| event.kind | event.text | Cuándo se ejecuta el hook |
| --- | --- | --- |
| `before_prompt_send` | Borrador actual | Al hacer clic en Enviar o pulsar Intro. Si un hook modifica el borrador, Chat muestra el texto revisado y vuelve a ejecutar toda la cadena cuando lo confirmas. Al procesar de nuevo el mismo contenido, este no debería cambiar. |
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

## Complementos en carpetas (experimental)

Un complemento en una carpeta tiene sus propias imágenes y puede dibujar en varios lugares. Esta interfaz es un experimento. Tiene la versión `api = 0` y puede cambiar en cualquier versión de GladTerm sin transición.

```sh
plugins="${XDG_CONFIG_HOME:-$HOME/.config}/gladterm/plugins"
mkdir -p "$plugins"
cp -ri plugins/blob "$plugins/"
```

Abre **Complementos** con **Ctrl+Shift+X** y activa **Blob**. El [ejemplo](../plugins/blob/main.lua) se sitúa encima del cuadro de mensaje del chat y en la barra de estado de un panel, y se mueve mientras el agente trabaja. Su panel está en la paleta de comandos como **blob**. Una carpeta nueva siempre está desactivada. Los ajustes muestran los lugares y archivos de un complemento antes de que lo actives.

Para desactivar un complemento, usa su interruptor, **Desactivar este complemento** en el menú contextual de cualquier cosa que dibuje, o `gladterm plugin off blob`. **Desactivar todos los complementos** en la paleta de comandos los detiene todos. `gladterm --no-plugins` y `GLADTERM_NO_STARTUP=1` inician el escritorio sin ninguno.

### Archivos

`plugins/ID/` contiene `plugin.toml`, `main.lua` y las imágenes. El ID es el nombre de la carpeta y tiene de 1 a 32 letras ASCII, dígitos, guiones o guiones bajos.

```toml
id = "blob"
name = "Blob"
version = "1.0"
api = 0
places = ["composer", "status", "dock"]
```

Los cinco campos son obligatorios, y un campo o lugar desconocido es un error. Una carpeta contiene como máximo 256 archivos en cuatro niveles. Los enlaces y los nombres que otro sistema no puede guardar son errores.

| Lugar | Dónde |
| --- | --- |
| `composer` | Encima del cuadro de mensaje del chat, con hasta 96 píxeles de alto. Desaparece mientras el panel espera un permiso o una respuesta. |
| `status` | La barra de estado de un panel. Un panel estrecho la omite. |
| `dock` | Un panel que abres desde la paleta de comandos o con `gladterm plugin open ID` |

Hasta tres complementos comparten `composer` o `status`, en el orden de `enabled_plugins`.

### `view(ctx)` y `on(event)`

`view(ctx)` devuelve lo que se dibuja en un lugar, o `nil` para no mostrar nada. GladTerm lo llama cuando un lugar visible necesita una imagen nueva, y nunca lo llama para animar una imagen.

| Campo | Valor |
| --- | --- |
| `place` | `composer`, `status` o `dock` |
| `width`, `height` | El espacio disponible en píxeles |
| `dark`, `language` | El aspecto y el idioma de la ventana |
| `pane`, `session` | Números, o `nil` |
| `agent` | Por ejemplo `claude`, o `nil` |
| `status` | `ready`, `working`, `approval`, `blocked`, `completed` durante cinco segundos tras un turno, `failed`, `interrupted`, `running`, `exited`, `unavailable` o `unknown` |
| `certain` | Si el propio agente comunicó este estado. En caso contrario, GladTerm lo leyó de la pantalla. |
| `tool` | El tipo de herramienta en ejecución, que es `command`, `read`, `edit`, `search`, `agent` u `other`, o `nil`. Solo el chat lo sabe, y no con todos los agentes. |

Un complemento nunca recibe comandos, rutas, mensajes ni el contenido de una terminal.

`on(event)` es opcional. Al pulsar un botón se llama con `kind = "click"` y el `id` del botón. Después se vuelven a dibujar todos los lugares visibles.

### Qué puede dibujar un complemento

| `kind` | Campos |
| --- | --- |
| `row`, `column` | `children`, `gap`, `align` (`start`, `center`, `end`) |
| `text` | `text`, `style` (`body`, `heading`, `muted`, `code`), `color` |
| `image` | `file`, `label`, `width`, `height` |
| `icon` | `file` (SVG), `label`, `size`, `color` |
| `button` | `id`, `text` o `icon` con `label` |
| `copy` | `text` |
| `progress` | `value` de 0 a 1 |

`color` es `text`, `muted`, `accent`, `warning` o `error`. Una imagen necesita un `label` para los lectores de pantalla. Una imagen animada se repite mientras el estado es `working` y, en otro caso, se reproduce una vez. Permanece quieta si el sistema pide reducir el movimiento.

### Límites

- Un árbol tiene como máximo 200 elementos en 8 niveles y 16 KiB de texto.
- `view` y `on` se ejecutan como máximo diez veces por segundo. Solo cuenta el estado más reciente. Todas las imágenes avanzan a la vez, como máximo cinco veces por segundo. GladTerm no pide nada nuevo mientras no haya ningún lugar visible.
- Cada llamada tiene los límites de una [vista de panel fijo](#add-a-custom-docked-view). Además, un complemento puede usar como máximo un segundo de tiempo de procesador cada diez segundos.
- Un archivo de imagen ocupa como máximo 1 MiB, y todas las imágenes decodificadas de un complemento, como máximo 16 MiB. Un archivo SVG ocupa como máximo 64 KiB, y todos ellos 256 KiB.
- Cualquier error detiene el complemento. Los ajustes y el panel muestran el motivo y **Recargar**. GladTerm nunca lo vuelve a iniciar por sí mismo.

Un complemento no puede enviar mensajes, escribir, responder a una solicitud de permiso ni ejecutar programas. Al pulsar sobre él, el teclado se queda donde estaba, salvo que una pulsación en otro panel selecciona ese panel, como en cualquier parte de él. Aun así, instala solo complementos de confianza, porque Lua se ejecuta en el proceso del escritorio.

`native-ui/tests/run.sh native-ui/tests/plugin_packages.py` prueba el interruptor, el ejemplo y un complemento que ocupa todos los lugares junto a una solicitud de permiso.
