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

### Reproducir Claude Code y Codex

Las [muestras del escritorio](../native-ui/tests/chat_samples/) proceden de Claude Code 2.1.353 y Codex 0.179.0 sin modificar, ejecutados en GladTerm sobre Linux. Un servidor de pruebas en la interfaz de bucle local suministró una solicitud simulada para escribir un archivo en un proyecto temporal. Las CLI instaladas mostraron los prompts y las opciones de permiso. GladTerm grabó las filas de la terminal con su estilo y su propio flujo de eventos proyectado. No intervienen sesiones con cuenta iniciada ni respuestas de modelos en producción.

Ejecuta las comprobaciones sin conexión desde la raíz del repositorio con las [dependencias de compilación del escritorio](../native-ui/README.md) instaladas. Funcionan sin ninguna de las dos CLI.

```bash
(cd native-ui && cargo test --release --locked recorded_cli_)
```

Las pruebas distinguen un prompt vacío de un borrador real que contiene exactamente el texto de marcador de posición de Codex. Al pulsar **Home** pueden verse idénticos. En ese caso, el chat pausa el envío y deja el borrador en la terminal. Las pruebas también comprueban que la solicitud de permiso bloquea la entrada y que rechazarla deja el mismo estado interrumpido al volver a abrir el chat.

Para capturar una versión nueva de una CLI, compila primero GladTerm y su cliente de escritorio. Ejecuta cada comando por separado en una copia del repositorio, con la CLI indicada en tu `PATH`.

```bash
native-ui/tests/run.sh native-ui/tests/chat_capture.py claude "$(command -v claude)"
native-ui/tests/run.sh native-ui/tests/chat_capture.py codex "$(command -v codex)"
```

[El script de captura](../native-ui/tests/chat_capture.py) usa un directorio personal, un socket de control y una pantalla X nuevos. Comprueba que al pulsar **Intro** en el chat la solicitud sigue pendiente. Después abre la terminal completa, pulsa **Escape** y comprueba que no se ha creado ningún archivo. Cada comando escribe o sustituye la muestra JSON de esa versión. Solo se conservan tres filas por estado. Los números de fila son relativos a esa franja, las celdas divisorias uniformes se combinan y los ID de eventos se sustituyen por identificadores locales. Revisa que los datos guardados no contengan detalles identificativos antes de añadir una muestra a `CAPTURES` en [chat.rs](../native-ui/src/chat.rs).

#### Comparar con el programa real

[agent_replay.py](../native-ui/tests/agent_replay.py) mantiene una conversación con una CLI original en una ventana real. Un servidor en bucle local hace de modelo. Úsalo para comprobar una versión nueva de una CLI.

```bash
native-ui/tests/run.sh native-ui/tests/agent_replay.py claude "$(command -v claude)"
native-ui/tests/run.sh native-ui/tests/agent_replay.py codex "$(command -v codex)"
```

Los seis turnos contienen una pregunta repetida, una lectura correcta y otra fallida, un archivo aprobado y otro rechazado. La prueba lee el chat como lo haría un lector de pantalla y lo compara con el registro de la conversación de la propia CLI, antes y después de **F5**:

- El número y el orden de los mensajes y las llamadas, el texto de cada mensaje, y el nombre, el destino y el resultado de cada llamada. El chat omite la salida de una llamada, así que la prueba no la compara.
- Cada cambio de estado en el chat y del estado del servicio: listo, trabajando, esperando aprobación e interrumpido. Ninguno de los dos puede parecer listo mientras el modelo todavía deba una respuesta.
- Si el chat puede enviar mientras la CLI muestra una solicitud, u ofrece una respuesta cuando no hay ninguna. La prueba toma una muestra varias veces por segundo. En cuanto la solicitud aparece en pantalla, también pulsa **Intro** con un borrador y ejecuta `gladterm agent message`. Ninguna de las dos cosas puede responder a la solicitud ni enviar el borrador. Antes de permitir un archivo, la prueba comprueba que el chat nombra ese archivo y selecciona la opción válida solo para esta vez.

El resultado indica la versión de la CLI. La CI ejecuta la prueba con las [versiones fijadas](../tests/agents/package.json).

#### Conversaciones grabadas

Las [grabaciones](../native-ui/tests/chat_replay/) están escritas a mano según los formatos de las versiones siguientes. Cada paso contiene un hook de Claude Code o un mensaje del servidor de aplicación de Codex, e indica cuándo se abre o se cierra un cuadro de diálogo y cuándo el programa puede recibir un prompt. Los lanzadores convierten los pasos en registros, y el escritorio compara lo que muestra el chat con lo que mostró el programa. Para Claude Code lee además la transcripción, como hace el chat cuando `claude` se escribió en un shell. Una prueba falla si el chat o **Sesiones** parece libre mientras un cuadro de diálogo espera o el programa trabaja, o si el chat muestra texto marcado como privado.

```bash
cargo test --release --locked replay
(cd native-ui && cargo test --release --locked replay::)
```

Las cuatro versiones de Claude Code enviaron los mismos hooks, por lo que comparten un solo conjunto de grabaciones, escrito a mano. Que la prueba pase no dice nada sobre las diferencias entre ellas. Para listar el número de eventos, mensajes, llamadas y cambios de estado que se compararon en cada programa, añade `-- --show-output` al segundo comando.

Después de un cambio intencionado en un lanzador, define `GLADTERM_UPDATE_REPLAY=1` en el primer comando para volver a escribir los registros. Revisa la diferencia.

#### Órdenes de llegada

Los eventos y las pantallas llegan al chat por separado. Las pruebas del escritorio reproducen cada grabación frente a las pantallas capturadas de cada versión de CLI de `CAPTURES` y varían el orden sin ninguna aleatoriedad:

- Después de cada evento, el chat se encuentra con todas las pantallas: el prompt vacío, una solicitud de permiso, un comando por aprobar, una pregunta, un plan, un borrador, un borrador con el cursor al principio, salida anterior, un prompt dibujado a medias, una pantalla desconocida y un programa finalizado. Esto cubre todos los retrasos entre ambos.
- Cada evento se pierde una vez y se repite una vez. Las respuestas y los resultados de Claude Code también llegan tarde, porque no espera a esos hooks.
- El chat se vuelve a abrir después de cada evento. Una prueba aparte escribe además el registro byte a byte y lo corta antes y después del final de cada entrada. Una entrada parcial nunca cuenta.

Una prueba falla si el chat puede enviar a algo que no sea un prompt vacío, puede enviar entre una solicitud y su cuadro de diálogo, retiene un mensaje aunque Claude Code vuelva a mostrar su prompt vacío, ofrece una respuesta que el programa no pidió o enviaría un mensaje a otra conversación. También falla si un turno, una respuesta o el resultado de una llamada se pierde, se repite o queda fuera de orden. En el orden grabado, el estado debe coincidir con el del programa después de cada paso: listo, trabajando, en espera, terminado, interrumpido o fallido. Las comprobaciones llaman a las mismas funciones que la ventana. Un fallo nombra las versiones de las CLI e imprime la lista de eventos más corta que aún muestra el problema.

El chat se detiene y deja la conversación en la terminal si se repite un evento que no debe repetirse, como una parte de una respuesta, o si se pierde el inicio de un turno o de una conversación. Las pruebas solo lo aceptan para esos eventos.

Para cubrir un tipo nuevo de cuadro de diálogo, añade su pantalla a `screens` en [replay.rs](../native-ui/src/worker/replay.rs) y nómbralo en `dialog_of`. Un paso puede indicar `answered` cuando el cuadro de diálogo se cerró antes de que ningún evento lo comunique.

Para comparar versiones, las CLI sin modificar ejecutaron el mismo script contra un servidor de pruebas en la interfaz de bucle local, en directorios personales temporales sobre Linux. No se pagó ningún modelo. Claude Code envió los mismos 77 hooks con los mismos campos en las cuatro versiones.

| Comportamiento grabado | Claude Code 2.1.354–2.1.357 | Codex 0.179.0 |
| --- | --- | --- |
| Respuestas, llamadas y llamadas fallidas en el orden del programa | Sí, incluso cuando los hooks terminan fuera de orden | Sí |
| Mensajes escritos durante un turno | Sí | Sí |
| **Esc** durante una llamada o una respuesta | Sí | Sí. El chat puede volver a enviar de inmediato. Un comando que termina durante el turno siguiente conserva su lugar. |
| Aprobación, rechazo, preguntas | Sí, con la pregunta y la respuesta | Sí. Una pregunta bloquea el envío. El chat solo la muestra como [formulario](agents.md#answer-questions-and-permission-requests-in-chat) mientras está abierta. |
| Planes | Plan completo debajo de la llamada | Lista de tareas y plan propuesto |
| Peticiones fallidas | Error del programa | Error del programa. Los reintentos siguen en **Trabajando**. |
| Advertencias de Codex | — | Una línea por cada una que Codex añade a su conversación una vez iniciado un turno, como un rechazo de su revisión automática |
| Compactación | Sí | Sí |
| Subagentes y tareas en segundo plano | Una línea por cada resultado. Detener un subagente también termina su solicitud. | Inicio de cada agente |
| Imágenes | Vistas previas pequeñas de las imágenes que el programa leyó o envió. Las que pegaste, solo si `claude` se escribió en un shell. | Nombre de la llamada |
| Salidas largas | Nombre de la llamada. La salida se queda en el programa. | Igual |
| Saltos de línea en mensajes y respuestas | Se conservan, como en el programa | Igual |
| Conversación reanudada | Mensajes nuevos. Los anteriores solo si `claude` se escribió en un shell. | Mensajes nuevos |
| `/compact`, `/init` y `/review` | Sí. Un comando como `/context` solo muestra su salida si `claude` se escribió en un shell. | Sí |
| Comandos de shell `!` | Solo si `claude` se escribió en un shell | Sí |
| Rotación del registro y entradas parciales | Sí | Sí |

Las [conversaciones largas](../native-ui/tests/long_agents.py) se ejecutan con los programas reales y un modelo de prueba local. Claude Code 2.1.357 y Codex 0.179.0 realizaron 300 turnos cada uno, uno de cada tres con más de 1000 líneas de salida. La prueba se desplaza hasta la línea más antigua, copia, busca, corta en fragmentos un registro de Claude Code y reinicia la ventana mientras hay una aprobación en espera.

Claude Code 2.1.353 solo cuenta con los borradores y la muestra de aprobación anteriores. Claude Code no ejecuta ningún hook para una llamada que rechaza antes de preguntar, así que una sesión gestionada omite esa llamada. Codex comunica `sleep` y llamadas entre agentes que el chat también omite.

Los órdenes de llegada dejan fuera OpenCode, cuyo registro tiene un solo escritor, y Antigravity, que no tiene registro. Para OpenCode solo se comprueba el orden grabado. Las grabaciones no cubren las teclas que responden a un cuadro de diálogo, un cuadro de diálogo que se abre más de un segundo después de su evento, ni un programa que cambia de conversación en pantalla antes de comunicar el cambio. Cuando `claude` se escribió en un shell, solo se reproduce la transcripción. Pruebas aparte comprueban los prompts que ocupan varias líneas, o que un programa redimensionado no ha vuelto a dibujar. El envío espera en ambos casos.
