# Adaptadores de chat y hooks

[Guía de complementos](README.md) · [Inicio](startup.md)

El chat combina mensajes procedentes de una fuente estructurada, un editor local y el estado que proporciona el adaptador. La CLI original conserva su autenticación, sus herramientas y el estado de la conversación. **Adaptador** muestra la fuente de eventos, el programa en primer plano, el método de envío, los hooks cargados y los motivos por los que la entrada está en pausa. **Copiar detalles** omite el borrador y el cuerpo de los mensajes.

| Punto de partida | Qué puede hacer GladTerm |
|---|---|
| Una CLI iniciada dentro de un shell existente | [Atajos del shell y programas en primer plano](../agents.md#bash-and-zsh-shortcuts) |
| Una nueva sesión gestionada de Claude Code o Codex | Observar los eventos documentados de la TUI original y condicionar el envío desde el chat a las comprobaciones de pantalla específicas de la aplicación |
| Un programa con su propio JSONL u observador de eventos | Transformar los registros en [Lua](#write-an-adapter), opcionalmente declarar un prompt fijo de entrada de una línea |
| Un registro de notificaciones ACP guardado | Mostrar las actualizaciones y copiar un borrador |
| Un servidor stdio ACP de confianza | Iniciar una sesión [ACP en directo](#live-acp) con mensajes, cancelación y solicitudes de permiso |

Abrir el chat no permite instalar retroactivamente una fuente de eventos en un proceso en ejecución. Los eventos de un archivo no pueden autorizar una acción. Usa **F6** para inspeccionar el programa original o la terminal de diagnóstico en modo ACP.

## Primer adaptador sin modelo

Revisa [length.chat.lua](../../plugins/length.chat.lua). Inicia Bash Readline, cuenta caracteres y registra las longitudes. No evalúa ninguna línea introducida como comando.

```sh
./gladterm plugin install plugins/length.chat.lua
./gladterm run length
```

Escribe `hello` y pulsa Intro. Busca una respuesta que contenga un **5** en negrita. Pulsa **F6**, escribe algunos caracteres en el prompt original y vuelve al chat. El envío debería quedar en pausa. Borra la línea en la pantalla original para reanudarlo. Para abrir otra pestaña local, pulsa **Ctrl+Shift+X**, selecciona `length.chat.lua` y elige **Abrir pestaña de chat**. Los atajos de lanzamiento local se ocultan si se especifica `--socket`.

### Reproducción sin conexión

Mantén instalado el adaptador. Este comando solo utiliza tu archivo de prueba y los hooks de transformación y visualización instalados. Imprime JSON con estado, párrafos y grupos. Nunca llama a `launch`, conecta a un PTY ni envía entrada.

```sh
file=$(mktemp)
printf '%s\n' '{"event":"input"}' '{"event":"length","n":1,"size":5}' '{"event":"ready"}' > "$file"
./gladterm plugin replay length "$file"
rm "$file"
```

Termina la última línea con un salto de línea. Prueba fragmentos seguidos de una instantánea final, eventos de herramientas intercalados, aprobaciones pendientes, turnos interrumpidos y una mezcla de identificadores de sesión. Reproducir una transcripción no permite verificar el reconocimiento de pantalla ni el envío. Para eso, utiliza la [prueba de interfaz gráfica](../../native-ui/tests/harness.py). Al terminar, elimina el ejemplo instalado con `./gladterm plugin remove length.chat.lua`.

## Escribir un adaptador

Llama al archivo `NAME.chat.lua` siguiendo las [reglas de nombres de complementos](README.md#installation-and-recovery). Reserva `claude` y `codex` para sus identidades integradas. Especifica un `chat.title` de una sola línea, con contenido distinto de espacios en blanco y de hasta 48 caracteres, y `chat.program`, el nombre base del ejecutable de hasta 128 bytes, siguiendo las mismas reglas de nombres.

El ejemplo siguiente presupone que **tu propio** programa ya implementa `--events PATH` y emite los campos de origen que se muestran. Adapta el ejecutable y la transformación a su API real. El [ejemplo length](../../plugins/length.chat.lua) es autónomo.

```lua
chat = {title = "My agent", program = "my-agent"}

function launch(ctx)
    return {argv = {"my-agent", "--events", ctx.events}}
end

function handle(row)
    if row.kind == "answer" then
        return {type = "message", session = row.session, id = row.id, text = row.body}
    end
    if row.kind == "heartbeat" then return {type = "skip"} end
    error("Unknown event. Check the original program and update this mapping.")
end
```

Instálalo con `./gladterm plugin install /path/to/NAME.chat.lua` y usa `./gladterm run NAME`. El [contrato de lanzamiento](../chat-adapters.md#minimal-interface) incluye `ctx.cwd`, `ctx.args`, `ctx.events` y `ctx.plugin_dir`. La función de transformación se ejecuta en su propio estado [Lua restringido](README.md#lua-environment-and-trust) y recibe **un registro de origen** por llamada. **F5** recarga la transformación y reproduce el archivo desde la primera línea. Usa una sesión nueva si cambias el lanzamiento o el observador de origen. La entrada automática requiere una pestaña local controlada y, en una TUI Lua, puede esperar al pegado entre marcas. Si la vista sigue vacía, inspecciona el inicio o la autenticación en la cuadrícula.

### Eventos semánticos

Devuelve una tabla plana por registro. Incluye `type` y una cadena `session` no vacía. Mantén una sola sesión por archivo. Usa identificadores de cadena no vacíos. Excepto el texto de los mensajes, los valores deben ser líneas con contenido distinto de espacios en blanco, de hasta 256 caracteres sin caracteres de control ni cambios forzados de dirección del texto. La única excepción es `{type = "skip"}` para una fila que se sabe irrelevante. Conserva el orden de los eventos, mantén estables los identificadores y detente ante un estado desconocido. Un productor de eventos en Rust puede serializar [Record y Event](../../native-ui/plugin-api/src/harness.rs) directamente y usar después `function handle(row) return row end`.

| `type` | Campos adicionales | Significado |
|---|---|---|
| `submitted` | `text` opcional | La aplicación ha observado el envío de un usuario. Es preferible usar un marcador para que la pestaña que realizó el envío pueda aportar su copia local. |
| `message.delta` | `id`, `text` | Añade un fragmento a este mensaje del asistente. |
| `message.end` | `id` | Cierra un flujo existente y conserva el texto acumulado. |
| `message` | `id`, `text` | Instantánea completa que sustituye a todos los fragmentos anteriores. Úsala en lugar de `message.end`. |
| `tool` | `id`, `name`, `phase` | Actualiza una tarjeta de herramienta por identificador. Algunos ejemplos son `pending`, `in_progress`, `completed` y `failed`. |
| `permission` | `id` | Añade una solicitud de permiso pendiente. |
| `resolved` | `id` | Resuelve solo la solicitud correspondiente. |
| `idle`, `busy`, `failed`, `interrupted` | Ninguno | Informa del estado explícito del programa. Solo el estado inactivo sin aprobaciones pendientes permite enviar. |

Un archivo de registros de origen de un adaptador Lua puede tener hasta 1 MiB. Los resultados Lua están limitados a 256 KiB y los datos transformados acumulados, a 4 MiB. Además de los límites de Lua por llamada, la transformación comprueba el tiempo transcurrido antes de cada fila, incluidas las que se omiten. El primer lote dispone de 1 segundo y los siguientes, de 350 ms. Mantén pequeños los registros en el productor. Almacena solo los campos necesarios y evita incluir los mensajes del usuario, argumentos de herramientas, datos de autenticación y razonamientos privados. Los registros de origen son texto plano, aunque la transformación descarte campos.

### Elegir la política de entrada

1. **Solo borrador.** El modo por defecto para una transformación personalizada. Intro inserta una línea nueva. Copia el borrador, usa **F6**, comprueba el destino y pégalo a mano. Es preferible para las TUI de pantalla completa, la entrada oculta o los prompts ambiguos.
2. **Prompt de línea exacto.** Para un editor sencillo de línea, añade `chat.prompt = "Text> "` en el ámbito del archivo. Usa entre 1 y 128 bytes ASCII imprimibles con al menos un carácter que no sea espacio e incluye los espacios finales. Emite `submitted` cuando el programa haya recibido realmente la entrada e `idle` solo cuando esté listo. El host exige una sola línea imprimible de hasta 64 KiB, el proceso correcto en primer plano, un prompt y cursor visibles con entrada vacía, líneas vacías debajo, el estado más reciente de la cuadrícula primaria, pegado entre marcas, ausencia de captura del ratón, ninguna aprobación pendiente, estado de entrada estable y coincidencia de las revisiones de eventos y pantalla. Confirmar envía un único pegado entre marcas protegido, seguido de Intro. El host nunca reintenta los envíos cuya confirmación de recepción se ha perdido. Inspecciona primero el programa original. Esto no permite detectar borradores ocultos ni garantizar la atomicidad del archivo de eventos y el PTY. Los detectores de pantalla complejos siguen necesitando Rust.
3. **Fuente integrada.** Omite `handle` y `prompt` al especificar `chat.source`. `"acp"` lee las notificaciones `session/update` existentes de una sesión y permite copiar un borrador. `"claude"` o `"codex"` exigen que `program` coincida y que se utilice el formato real del observador de [Claude](../../src/bin/gladterm-claude.rs) o de [Codex](../../src/bin/gladterm-codex/events.rs). El lanzador aún debe proporcionar esos datos. Vincular un archivo manualmente no puede conceder el envío directo.

### OpenCode con la TUI original

El [lanzador y la transformación Lua](../../plugins/opencode.chat.lua) usan un [complemento del servidor OpenCode](../../plugins/opencode/index.js) para observar una sola sesión. Revisa ambos archivos. Suponiendo que `config` apunta a la [raíz de configuración](README.md#installation-and-recovery) del escritorio y que el destino es nuevo, ejecuta lo siguiente.

```sh
./gladterm plugin install plugins/opencode.chat.lua
mkdir -p "${config:?}/plugins/opencode"
cp -i plugins/opencode/index.js "$config/plugins/opencode/"
./gladterm run opencode
```

El lanzador define `OPENCODE_CONFIG_CONTENT` para este proceso e inicia una sesión independiente privada. Cambiar de sesión dentro de OpenCode deja el chat vinculado a la sesión original. Copia un borrador y usa **F6** para pegarlo, revisarlo y enviarlo en OpenCode. Gestiona las aprobaciones allí también. Para quitar el complemento, elimina `opencode.chat.lua` mediante el comando de complementos y borra el archivo auxiliar `index.js` instalado. [Ejemplo de integración](../../tests/opencode_live.py)

## Claude Code y Codex gestionados

Usa `./gladterm claude` o `./gladterm codex`. En una pestaña local, pasa el puntero sobre **+** para [elegir un destino](../guide/workspace.md#launch-a-tab-or-split) y haz clic en **Claude Code** o **Codex**. Los atajos **Ctrl+Shift+A** y **Ctrl+Shift+D** lanzan esos agentes en pestañas nuevas. Estos lanzamientos crean PTY separados usando el directorio actual de la pestaña de origen. Para un directorio exacto, pasa `--cd DIR` en la línea de comandos. El servicio debe encontrar la CLI original en su PATH. Completa la configuración, la aceptación de confianza y la autenticación en la interfaz original. Cuando el host reconoce un prompt vacío y listo para la entrada, el chat puede abrirse automáticamente.

- **Claude Code** usa hooks de comandos temporales por sesión mediante `--settings`. El contenido del asistente requiere `MessageDisplay` y permiso para ejecutar los hooks. El [observador](../../src/bin/gladterm-claude.rs) escribe ciertos eventos y omite los registros de los subagentes. Un marcador `UserPromptSubmit` indica que el programa ha recibido el mensaje. No indica nada sobre la finalización del trabajo del modelo. El chat reenvía [comandos](../agents.md#native-commands-in-chat) a la CLI original y muestra la terminal para las decisiones interactivas. Responde a las preguntas y solicitudes de permiso en el [formulario del chat](../agents.md#answer-questions-and-permission-requests-in-chat) o en el programa original. También puedes [detener un turno](../agents.md#stop-a-turn-or-change-the-mode-in-chat) en el chat.
- **Codex** usa un servidor de aplicación privado por sesión y un observador. El ejecutable original necesita compatibilidad con sockets Unix para `app-server --listen` y `--remote`. El [adaptador](../../native-ui/src/worker/adapters.rs) sigue una conversación principal. Cambiar de conversación, desconectarse o recibir eventos en un orden inesperado puede interrumpir su representación. Inicia una nueva sesión gestionada si cambia la conversación. Distinguir un texto de marcador de posición de un borrador real puede requerir información de estilo atenuado, de la que tal vez carezca un servicio antiguo.
- **Envío.** Requiere que la fuente esté lista, que coincida la identidad del programa en primer plano y que se superen las comprobaciones específicas de la aplicación sobre cuadrícula en directo, cursor, estilos y pegado entre marcas. Pulsa **Intro** o **Enviar** para un mensaje normal, y **Shift+Enter** para un salto de línea. Usa como máximo 64 KiB. El chat elimina primero los saltos de línea finales y los caracteres invisibles, pero conserva los emojis y los símbolos de fuentes de iconos. El host vuelve a comprobar los conflictos antes de escribir. El chat nunca responde por sí solo a una solicitud de aprobación. Decide en su formulario o en la TUI original. Un cambio de versión, tema o modo puede pausar el envío.
- **Conflicto de borradores.** Si el host puede leer una sola línea visible con el cursor al final, **Borrador en la terminal** ofrece **Añadir al chat**. Esto añade localmente el texto visible y luego solicita un único **Ctrl+U** en la terminal verificada. Si el original permanece allí, usa **Editar en la terminal** para revisarlo y borrarlo antes de enviar. Es posible que no se puedan reconstruir el texto de varias líneas o plegado, los adjuntos y los valores ocultos.
- **Ciclo de vida.** Usa `--detach` para obtener un identificador y luego `./gladterm attach ID` para conectarte.

[Prueba gráfica de Claude](../../native-ui/tests/claude_chat.py) · [Prueba gráfica de Codex](../../native-ui/tests/codex_chat.py) · [Comprobaciones de pantalla](../../native-ui/src/chat.rs)

## Hooks de chat

Instala archivos Lua UTF-8 de confianza directamente bajo `chat-hooks/` en la raíz de configuración del escritorio. Se ejecutan ordenados por nombre de archivo, con un estado por script y por chat activo. La salida de cada uno se convierte en la entrada del siguiente. Para probar los ejemplos, revisa [privacidad](../../plugins/chat-hooks/10-privacy.lua) e [idioma](../../plugins/chat-hooks/20-language.lua), y luego cópialos.

```sh
case "$XDG_CONFIG_HOME" in
  /*) config="$XDG_CONFIG_HOME/gladterm" ;;
  *)  config="$HOME/.config/gladterm" ;;
esac
mkdir -p "$config/chat-hooks"
cp -i plugins/chat-hooks/10-privacy.lua plugins/chat-hooks/20-language.lua "$config/chat-hooks/"
```

Pulsa **F5** en cada chat gestionado. Un borrador saliente que contenga `private@example.com` cambia para mostrar `[email]`. Si el borrador contiene caracteres Han, se añade una petición de respuesta en chino. Inspecciona y confirma el texto revisado. `PRIVATE:` bloquea el borrador. Estos ejemplos sustituyen una dirección literal y usan una heurística aproximada de caracteres. Para desactivarlos, mueve sus archivos instalados fuera del directorio y recarga.

```lua
function handle(event)
    if event.harness ~= "length" then return {} end
    if event.kind == "before_prompt_send" and event.text:find("PRIVATE:") then
        return {block = "Remove private details and send again."}
    end
    if event.kind == "before_message_display" and event.complete then
        return {text = "**Result**\n" .. event.text}
    end
    return {}
end
```

| `event.kind` | Carga útil y momento de ejecución |
|---|---|
| `before_prompt_send` | `text` es el borrador que se envía. `initial = false` y `complete = true`. Los comandos nativos y las solicitudes de sugerencias de terminal también pasan por este hook. Una reescritura no puede introducir un prefijo de comando nuevo (`!` o `/`). Las demás reescrituras muestran un nuevo borrador para revisión. El siguiente envío vuelve a ejecutar toda la cadena, así que evita repetir prefijos. El chat de solo borrador no tiene acción de envío. |
| `before_message_display` | `text` es el cuerpo acumulado de un mensaje del asistente que ha cambiado y se proporciona una vez por lote, antes de componer el Markdown. `initial` marca la lectura inicial y `complete` un mensaje terminado. Recargar vuelve a procesar el historial. |

El valor de `event.harness` indica el agente:

- `claude`, `codex`, `opencode` o `agy` (Antigravity) en el chat integrado de estos programas
- el nombre de archivo sin `.chat.lua` para un adaptador de chat
- el NAME especificado al iniciar para el [ACP en directo](#live-acp), por ejemplo `claude-agent-acp`. Desde el menú **+** es el ID de la entrada, que en una integrada es el nombre del ejecutable.

Los nombres idénticos comparten hooks entre modos: OpenCode es `opencode` en su terminal y a través de ACP. Un hook que protege texto privado no debería comprobar `event.harness` en absoluto, porque una lista de nombres omite todos los agentes que añadas después.

Devuelve `{}` para conservar el texto, `{text = "..."}` para sustituirlo por hasta 64 KiB o `{block = "reason"}` para detener el procesamiento. Las claves desconocidas provocan un fallo. Los errores de envío conservan el borrador. Si hay errores de visualización, inspecciona la pantalla original con F6. Los hooks pueden ver el texto entrante y saliente. No pueden cambiar las herramientas, los permisos ni las comprobaciones de envío. El contenido de la pantalla, los archivos de eventos sin transformar y los primeros fragmentos del flujo aún pueden contener texto privado. [Implementación de hooks](../../native-ui/src/worker/hooks.rs)

## ACP en directo

Desde una pestaña local, pasa el puntero sobre **+**, haz clic derecho en **OpenCode** y elige **OpenCode ACP**. También puedes buscar **Nueva sesión de OpenCode** en la paleta de comandos o ejecutar `gladterm cli chat opencode`. Selecciona la [barra de estado](../agents.md#reading-live-acp-status) para ver el modelo, nivel de esfuerzo, contexto, uso y actividad indicados. Los valores que proporciona el agente son indicadores. No pueden autorizar una herramienta.

Una conexión stdio ACP v1 local inicia una nueva sesión de agente. En este modo, **F6** muestra una terminal de diagnóstico de solo lectura. El agente se comunica mediante los flujos estándar y no tiene una TUI interactiva en esta sesión. Instala y autentica por separado el programa elegido. Cada programa determina las cuentas y modelos que admite y su facturación.

| Comando | Ejecutable necesario |
|---|---|
| `./gladterm run opencode --acp` | `opencode acp` |
| `./gladterm run claude --acp` | `claude-agent-acp` |
| `./gladterm run codex --acp` | `codex-acp` |
| `./gladterm run my-agent --acp -- --stdio` | Un `my-agent` de confianza que acepte estos argumentos |

El lanzador busca en las entradas absolutas del PATH del proceso que lo invoca. El proceso hijo hereda el entorno del servicio. Usa `--cd DIR` o `--detach` según lo necesites. ACP local no puede usar la redirección de `--socket`. Ejecuta solo agentes de confianza con los permisos adecuados para el proyecto.

- Intro envía una única instrucción de texto de hasta 64 KiB que no conste solo de espacios en blanco. Shift+Enter inserta un salto de línea. Solo puede ejecutarse un turno a la vez. **Detener** solicita la cancelación y cancela las aprobaciones pendientes. Espera a que el agente termine el turno.
- Inspecciona la solicitud completa de permiso en directo, el comando y el directorio antes de elegir **Permitir una vez** o **Rechazar**. La aprobación requiere una opción inequívoca de un solo uso y detalles claros. El rechazo usa una opción de rechazo de un solo uso cuando está disponible; si no, cancela. Los agentes pueden tener permisos previos. Reproducir un registro no puede aprobar nada.
- **F5** reconstruye la vista y los hooks. `./gladterm attach ID` puede volver a conectarse a un agente en ejecución. El socket privado del proceso auxiliar confía en los procesos que se ejecutan como el mismo usuario. El archivo de eventos puede contener salida del asistente, tipos de herramientas, identificadores, estados, errores y una línea abreviada por cada llamada, como su comando o ruta. El [registro gestionado](../agents.md#long-conversations-and-search) rota entre turnos. Si un solo turno agota el registro, comprueba el trabajo antes de iniciar otra sesión.
- El [proceso auxiliar](../../src/bin/gladterm-acp/main.rs) limita las líneas de protocolo a 8 MiB y los permisos pendientes a 16. No se puede aprobar una solicitud que necesite más de 44 000 caracteres para mostrarse. El inicio tiene un tiempo de espera máximo de 90 segundos. Si una cancelación sigue sin confirmarse al cabo de 12 segundos, se cierra la conexión. Comprueba el estado del proyecto antes de continuar.
- Reanuda una [conversación guardada](../agents.md#continuing-a-saved-acp-conversation) con `--resume ID` si el agente lo admite. La autenticación ACP interactiva, las imágenes, la selección de modelos y las solicitudes de archivos o terminales al cliente no forman parte de esta implementación. Consulta las [pruebas de protocolo](../../tests/test_acp.py) y la [integración de OpenCode](../../tests/opencode_acp.py).
