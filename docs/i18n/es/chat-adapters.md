# Añadir el chat de GladTerm a un programa

Instala un archivo `NAME.chat.lua` para aprovechar la lista de conversaciones integrada, la representación de Markdown, las tarjetas de herramientas, los borradores, las citas, el historial y los [hooks de Chat](worker.md#add-lua-hooks-to-built-in-chat). Puedes hacerlo sin volver a compilar GPUI. El programa sigue ejecutándose en su PTY original. Pulsa **F6** para alternar entre Chat y Terminal.

| Qué tienes o qué necesitas | Por dónde empezar |
|---|---|
| Solo el texto de la pantalla | Quédate en Terminal hasta que el programa ofrezca una [fuente de eventos](#minimal-interface) fiable. |
| Una fuente de eventos independiente para cada sesión y una vista de conversación ya lista para usar | Usa `NAME.chat.lua` como se describe a continuación. |
| Modificaciones de instrucciones o respuestas en un chat existente | Usa [hooks de envío y visualización](worker.md#add-lua-hooks-to-built-in-chat). |

Si el programa ya ofrece un servidor ACP v1 que funciona, puedes [iniciar una sesión ACP bidireccional](agents.md#two-way-acp) sin un adaptador Lua. La opción `source = "acp"` que se describe más abajo solo lee notificaciones de un archivo existente.

## Probar el chat sin un modelo

Revisa [length.chat.lua](../plugins/length.chat.lua) y ejecuta estos comandos desde la raíz del repositorio.

```bash
./gladterm plugin install plugins/length.chat.lua
./gladterm run length
```

Escribe `hello` en el cuadro de redacción y pulsa **Intro**. El ejemplo utiliza Bash Readline para leer una línea y contar sus caracteres. La respuesta muestra el número **5** en negrita. Pulsa **F6**, escribe unos caracteres en Terminal y pulsa **F6** otra vez. Chat pone el envío en pausa hasta que vuelvas a Terminal y borres la línea. El ejemplo nunca ejecuta lo que escribas como un comando.

También puedes pulsar **Ctrl+Shift+X** en una ventana local, seleccionar `length.chat.lua` y hacer clic en **Abrir pestaña de chat**. Para usar el teclado, muévete con las flechas, pulsa **Espacio** para seleccionar e **Intro** para iniciar. La pestaña nueva tiene su propio PTY. El proceso y el borrador de la pestaña original quedan intactos. Las ventanas abiertas con `--socket` omiten la opción de lanzamiento local.

El [ejemplo de OpenCode 2](../plugins/opencode/README.md) combina la interfaz de texto original con un complemento para el servidor. Los eventos disponibles varían según la aplicación. En este ejemplo, OpenCode carga por sí mismo el archivo JavaScript complementario. No lo necesitas para el uso diario, porque [OpenCode cuenta con Chat integrado](agents.md#opencode-in-chat).

## Interfaz mínima

Este ejemplo presupone que el programa acepta `--events FILE` y añade registros JSONL en UTF-8 en ese archivo. Adapta los argumentos y la asignación de eventos a tu CLI. Si el programa no dispone de una interfaz de eventos, busca otra fuente de datos pública y fiable.

```lua
chat = { title = "My Agent", program = "my-agent" }

function launch(ctx)
    return { argv = { "my-agent", "--events", ctx.events } }
end

function handle(row)
    if row.kind == "answer" then
        return { session = row.session, type = "message",
                 id = row.id, text = row.body }
    end
    return { type = "skip" }
end
```

- `NAME` es el nombre del archivo sin `.chat.lua`. Usa un nombre único que empiece por una letra o un dígito ASCII.
- `launch(ctx)` se ejecuta una vez en un PTY nuevo. Puede leer `ctx.cwd`, `ctx.args`, `ctx.events` y `ctx.plugin_dir`. Devuelve un array de argumentos `argv` no vacío y, opcionalmente, una tabla `env` con nombres de variables de entorno y valores de cadena. El lanzador ejecuta el programa directamente desde el array de argumentos. **Puede ejecutar comandos con tus permisos. Instala solo código de confianza.**
- `handle(row)` se ejecuta en un hilo de trabajo separado. Devuelve un evento o `{type="skip"}` por cada registro de origen. Omite únicamente los registros que sepas que no son pertinentes. Nunca deduzcas aprobaciones ni el estado de espera a partir del texto de la pantalla. Si tu adaptador controla el envío y encuentra un estado desconocido, devuelve un evento `busy` o llama a `error("…")`.
- **F5** recarga la copia instalada, crea un estado nuevo de Lua y reproduce el archivo desde la primera línea. Usa la misma asignación determinista para el historial y las actualizaciones en directo. Cambiar a Terminal libera el hilo de trabajo. Inicia una nueva sesión después de cambiar el comando de lanzamiento o el observador de eventos del programa.
- GladTerm instala los complementos en `${XDG_CONFIG_HOME:-$HOME/.config}/gladterm/plugins`. Ejecuta `gladterm plugin remove NAME.chat.lua` para eliminar la copia local. Las vistas abiertas dejan de usarla la próxima vez que cambias de vista o recargas. **Iniciar un programa por su nombre en un shell normal no configura ninguna fuente de eventos.**

## Eventos

Devuelve una tabla plana. Todos los registros excepto `skip` necesitan cadenas no vacías para `session` y `type`. Limita cada archivo de eventos a una sola sesión. Los ID también deben ser cadenas no vacías. Un programa en Rust puede serializar [`Record` y `Event`](../native-ui/plugin-api/src/harness.rs) y pasar cada fila por Lua con `function handle(row) return row end`.

| `type` | Otros campos | Efecto |
|---|---|---|
| `submitted` | `text` opcional | Confirma que el programa recibió un envío del usuario. De forma predeterminada, registra solo el indicador del envío. GladTerm rellena el texto enviado desde esta pestaña. |
| `message.delta` | `id`, `text` | Añade texto al mensaje con este ID. |
| `message.end` | `id` | Finaliza un mensaje recibido de forma incremental y conserva el texto acumulado. |
| `message` | `id`, `text` | Proporciona el mensaje final completo, por sí solo o sustituyendo a los fragmentos anteriores. Termina un flujo con `message` o con `message.end`. |
| `tool` | `id`, `name`, `phase` | Actualiza la misma llamada de herramienta en su sitio. Las fases válidas son `pending`, `in_progress`, `completed` y `failed`. |
| `permission`, `resolved` | `id` | Abre o resuelve una solicitud de permiso. GladTerm sigue las solicitudes simultáneas mediante sus ID. |
| `idle`, `busy`, `failed`, `interrupted` | Ninguno | Actualiza el estado del programa. Para enviar, es necesario un evento `idle` explícito y no tener solicitudes de permiso pendientes. |

De forma predeterminada, no incluyas argumentos de herramientas, credenciales, razonamiento ni entradas literales del usuario en los archivos de eventos. El registro sin procesar existe en texto sin cifrar antes de que lo procese Lua. El servicio elimina el directorio temporal al cerrarse la sesión.

Cada archivo de registro de origen de un adaptador Lua puede contener hasta 1 MiB. Una sola tabla devuelta por Lua puede ocupar hasta 256 KiB y los datos resultantes de las asignaciones pueden sumar un máximo de 4 MiB. Si alcanzas algún límite, sigue en Terminal. Consulta los límites de las llamadas individuales de Lua en la [documentación del hilo de trabajo](worker.md#add-lua-hooks-to-built-in-chat). Antes de procesar cada registro nuevo, el hilo de trabajo comprueba cuánto tiempo queda para el lote. La reproducción inicial tiene 1 segundo y las actualizaciones en directo, 350 ms por lote.

## Opciones de entrada

1. **Solo borradores.** Define únicamente `title` y `program`. **Intro** inserta un salto de línea. Copia el borrador, pulsa **F6**, comprueba el prompt original y pega. Consultar Chat y alternar entre vistas no modifica la entrada del PTY.
2. **Prompt fijo de una sola línea.** Añade `chat.prompt`, por ejemplo `"Text> "`. Úsalo solo para programas que lean una línea cada vez, habiliten el pegado entre delimitadores y tengan un prompt fijo. El prompt debe contener entre 1 y 128 bytes de ASCII imprimible. Incluye todos los espacios finales. Emite `submitted` por cada entrada aceptada e `idle` cuando concluya el trabajo. Si falta la confirmación, GladTerm conserva el borrador y no vuelve a intentarlo. Comprueba Terminal antes de enviar otra vez.
3. **Formatos de eventos integrados.** Define `source = "acp"` en `chat` para leer las notificaciones ACP `session/update` de una sesión. Esto proporciona borradores que solo se pueden copiar y no abre ninguna conexión ACP bidireccional. Con `source = "claude"` o `source = "codex"`, el nombre del programa debe coincidir con la fuente y el archivo debe seguir el formato del observador de [Claude](../src/bin/gladterm-claude.rs) o [Codex](../src/bin/gladterm-codex/events.rs) de GladTerm. Omite `prompt` para los tres formatos. Ninguno requiere `handle`. El lanzador tiene que proporcionar la fuente de eventos de todos modos y la CLI debe admitir el protocolo correspondiente.

Chat puede abrirse automáticamente en una pestaña local que controles. Un adaptador Lua intenta cambiar de vista cuando la aplicación habilita el pegado entre delimitadores. Pulsa **F6** si la vista sigue en Terminal. Si Chat está vacío, pulsa **F6** para comprobar si hay peticiones de inicio de sesión, solicitudes de confianza o errores de la CLI. Solo un adaptador de Chat instalado y vinculado automáticamente por GladTerm puede solicitar el envío directo. Asociar manualmente un registro no concede acceso a la entrada.

Para un prompt fijo, GladTerm comprueba el programa en primer plano, la ventana activa, el estado de edición y del método de entrada, que la línea del prompt esté vacía y la posición del cursor en la cuadrícula original, las líneas en blanco debajo del prompt y las revisiones del archivo de eventos y de la pantalla. El envío se pone en pausa si está activo el modo de pantalla completa, captura del ratón, saltos de línea o un programa sin identificar. Si un hook de envío reescribe el texto, revísalo y confírmalo de nuevo. GladTerm combina el pegado entre delimitadores y **Intro** en una sola escritura sujeta a comprobaciones.

Estas comprobaciones no pueden detectar estados que el programa oculte tanto en la pantalla como en el flujo de eventos. La escritura en el PTY y la actualización del registro aún pueden producirse por separado. Evita las coincidencias genéricas de prompts en programas con borradores ocultos, cuadros de diálogo de aprobación que se parezcan a prompts normales o varios modos de entrada. Los detectores nuevos de cursor y estilo para interfaces de texto complejas siguen necesitando Rust.

## Reproducción sin conexión

```bash
file=$(mktemp)
printf '%s\n' '{"event":"input"}' '{"event":"length","n":1,"size":5}' '{"event":"ready"}' > "$file"
./gladterm plugin replay length "$file"
rm "$file"
```

El comando lee el complemento de Chat instalado y los hooks de visualización actuales, e imprime el estado, los párrafos y los grupos en formato JSON. Omite `launch`, no abre ventanas ni conexiones con PTY y no envía entradas. Termina la última línea del archivo de prueba con un salto de línea.

Usa la reproducción para comprobar los mensajes, las actualizaciones de herramientas y el estado de los permisos. Prueba la detección del proceso en primer plano, el reconocimiento de la pantalla y las entradas en una terminal real. Consulta la [prueba de interfaz gráfica](../native-ui/tests/harness.py).

### Replay Claude Code and Codex

The [desktop samples](../native-ui/tests/chat_samples/) come from stock Claude Code 2.1.353 and Codex 0.179.0 running under GladTerm on Linux. A loopback test server supplied a simulated request to write a file in a temporary project. The installed CLIs displayed the prompts and permission choices. GladTerm recorded the styled terminal rows and its own projected event stream. No signed-in sessions or production model responses are involved.

Run the offline checks from the repository root with the [desktop build dependencies](../native-ui/README.md) installed. They work without either CLI.

```bash
(cd native-ui && cargo test --release --locked recorded_cli_)
```

The tests distinguish an empty prompt from a real draft containing the exact Codex placeholder. Pressing **Home** can make them look identical. In this case Chat pauses sending and leaves the draft in the terminal. The tests also check that the permission request blocks input and that rejecting it leaves the same interrupted state after reopening Chat.

To capture a new CLI version, first build GladTerm and its desktop client. Run each command separately in a checkout with the indicated CLI on your path.

```bash
native-ui/tests/run.sh native-ui/tests/chat_capture.py claude "$(command -v claude)"
native-ui/tests/run.sh native-ui/tests/chat_capture.py codex "$(command -v codex)"
```

[The capture script](../native-ui/tests/chat_capture.py) uses a fresh home directory, control socket and X display. It checks that pressing **Enter** in Chat leaves the request pending. It then opens the full terminal, presses **Escape** and checks that no file was created. Each command writes or replaces the JSON sample for that version. Only three rows per state are retained. Row numbers are relative to that strip, uniform divider cells are combined, and event IDs are replaced with local identifiers. Review the saved data for identifying details before adding a sample to `CAPTURES` in [chat.rs](../native-ui/src/chat.rs).

#### Recorded conversations

The [recordings](../native-ui/tests/chat_replay/) are written by hand after the formats of the versions below. Each step holds one hook of Claude Code or one app-server message of Codex, and says when a dialog opens or closes and when the program can take a prompt. The launchers turn the steps into journals, and the desktop compares what Chat shows with what the program showed. For Claude Code it also reads the transcript, as Chat does when `claude` was typed in a shell. A test fails if Chat or **Sessions** looks free while a dialog waits or the program works, or if Chat shows text marked as private.

```bash
cargo test --release --locked replay
(cd native-ui && cargo test --release --locked replay::)
```

After a deliberate change to a launcher, set `GLADTERM_UPDATE_REPLAY=1` for the first command to write the journals again. Review the difference.

#### Orders of arrival

Events and screens reach Chat separately. The desktop tests replay each recording against the captured screens of every CLI version in `CAPTURES` and vary the order without any randomness:

- After every event, Chat meets every screen: the empty prompt, a permission request, a command to approve, a question, a plan, a draft, a draft with the cursor at its start, earlier output, a half drawn prompt, an unknown screen and an ended program. This covers all delays between the two.
- Each event is lost once and repeated once. Replies and results of Claude Code also arrive late, because it does not wait for those hooks.
- Chat reopens after each event.

A test fails if Chat can send into anything but an empty prompt, can send between a request and its dialog, offers an answer that the program did not ask for, or would send a message into another conversation. It also fails if a turn, a reply or the outcome of a call is lost, repeated or out of order. In the recorded order, the status must match the program after every step: ready, working, waiting, interrupted or failed. The checks call the same functions as the window. A failure names the CLI versions and prints the shortest list of events that still shows the problem.

Chat stops and leaves the conversation in Terminal if an event is repeated that must not be, such as a part of a reply, or if the start of a turn or a conversation is lost. The tests accept that only for these events.

To cover a new kind of dialog, add its screen to `screens` in [replay.rs](../native-ui/src/worker/replay.rs) and name it in `dialog_of`. A step can say `answered` when the dialog closed before any event reports it.

To compare versions, stock CLIs ran the same script against a loopback test server in temporary home directories on Linux. No model was paid for. Claude Code sent the same 77 hooks with the same fields in all four versions.

| Recorded behavior | Claude Code 2.1.354–2.1.357 | Codex 0.179.0 |
| --- | --- | --- |
| Replies, calls and failed calls in the order of the program | Yes, even when hooks finish out of order | Yes |
| Messages typed during a turn | Yes | Yes |
| **Esc** during a call or a reply | Yes | Yes. Chat can send again at once. A command that ends during the next turn keeps its place. |
| Approval, rejection, questions | Yes, with the question and answer | Yes. A question blocks sending. Chat shows it only as a [form](agents.md#answer-questions-and-permission-requests-in-chat) while it is open. |
| Plans | Full plan below the call | Checklist and proposed plan |
| Failed requests | Error of the program | Error of the program. Retries stay **Working**. |
| Compaction | Yes | Yes |
| Subagents and background tasks | One line for each result. Stopping a subagent also ends its request. | Start of each agent |
| Pictures and long output | Name of the call. Output stays in the program. | Same |
| Resumed conversation | New messages. Earlier ones only if `claude` was typed in a shell. | New messages |
| `/compact`, `/init` and `/review` | Yes. Local commands such as `/status` stay in the program. | Yes |
| `!` shell commands | Only if `claude` was typed in a shell | Yes |
| Journal rotation and partial records | Yes | Yes |

Claude Code 2.1.353 has only the drafts and approval sample above. Claude Code runs no hook for a call that it refuses before asking, so a managed session leaves out that call. Codex reports `sleep` and calls between agents that Chat leaves out too.

The orders of arrival leave out OpenCode, whose log has one writer, and Antigravity, which has no log. For OpenCode only the recorded order is checked. The recordings do not cover the keys that answer a dialog, a dialog that opens more than a second after its event, or a program that changes its conversation on screen before it reports the change. When `claude` was typed in a shell, only the transcript is replayed. Separate tests check prompts that wrap, or that a resized program has not drawn again. Sending waits in both cases.
