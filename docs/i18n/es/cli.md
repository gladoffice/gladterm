# Línea de comandos y Lua de GladTerm

La idea es que cada operación disponible en la ventana tenga un comando. Las personas, los scripts y los agentes de IA usan los mismos comandos. Usa `gladterm` tras instalar la aplicación o `./gladterm` desde [una copia compilada del repositorio](guide/README.md). Dentro de una terminal de GladTerm, `GLADTERM_CLI` contiene la ruta del programa que le corresponde.

```sh
gladterm window list
gladterm tab new --title Tests -- cargo test
gladterm pane split right --size 40%
gladterm terminal read --session 3 --lines 50
```

`gladterm --help` enumera los grupos; `gladterm GROUP --help`, los comandos de un grupo; y `gladterm GROUP COMMAND --help`, todas las opciones. La [referencia de comandos](commands.md) reúne el mismo texto en una página, con los campos JSON. Esta guía amplía lo que no explica la referencia.

- **Ventana.** Dentro de una terminal de GladTerm, un comando utiliza la ventana que controla esa terminal. Si lo ejecutas desde fuera de GladTerm o en una terminal que no está visible en ninguna ventana, utiliza la única ventana abierta. Si hay varias, añade `--window N` con un número de `window list`. Si no hay ninguna, abre una con `gladterm open`. `status`, `permission`, `agent wait` y la mayoría de los comandos de `terminal` se comunican con el servicio en segundo plano. Con `--session N` no necesitan ventana.
- **Destino.** Sin un destino, el comando actúa sobre la terminal desde la que lo llamas, o sobre el panel activo si lo ejecutas fuera de GladTerm. Si la ventana no muestra la terminal desde la que lo ejecutas, debes especificar el destino de los comandos de `pane` y `tab`, así como de `notification mute` y `unmute`. Elige otro con `--pane N`, `--session N` o `--tab N`.
- **Números.** Una **sesión** es un programa con su terminal. Vive en el servicio incluso sin ventana, y su número no se reutiliza hasta que el servicio se reinicia. Un **panel** muestra una sesión o herramienta. Conserva su número mientras permanece en su ventana. El número de una **pestaña** es su posición a partir del 1 y cambia al mover pestañas. Para un script, guarda el número del panel o de la sesión.
- **Foco.** Los comandos no cambian el foco del teclado ni la pestaña visible. Añade `--focus` para pasar al resultado. Los comandos que tienen esa finalidad, como `tab focus`, no necesitan la opción.
- **Salida.** La salida que se muestra a las personas es texto. En los comandos del [catálogo](commands.md), `--json` imprime un valor JSON en la salida estándar, o uno por línea si es un flujo. Un comando sin resultado imprime `null`. Con `--json`, los errores se escriben como `{"error":TEXT,"code":NAME}` en la salida de error estándar.

## Códigos de salida

| Código de salida | Código de error JSON | Significado |
|---|---|---|
| 0 |  | Completado |
| 1 | `failed` | Falló |
| 2 | `timeout` | Se agotó el tiempo de espera |
| 3 | `missing` | El destino no existe o se ha cerrado |
| 4 | `unknown` | El resultado es desconocido. Puede que el comando se haya ejecutado; compruébalo antes de repetirlo. |
| 5 | `denied` | No está permitido o la terminal espera la intervención de una persona |
| 6 | `usage` | Argumentos incorrectos |
| 77 |  | Solo en Windows: GladTerm [no se ejecuta como administrador](windows.md#administrator-rights). |

Si una ventana o el servicio no responde, el código depende de si se había enviado el comando. Antes de enviarlo, no ha ocurrido nada y el código es 1. Después, es 4. `agent start --message` es una excepción: el agente puede estar en ejecución aunque no se haya enviado su mensaje, y así lo indica el texto. `gladterm wait`, `cli`, `lua` y `actions` son anteriores. `wait` tiene [sus propios códigos](#wait-for-a-status); los demás usan 1 para todos los errores, excepto el 4 si se pierde una respuesta a `cli`. Consulta la [compatibilidad](compatibility.md) para saber qué puede cambiar entre versiones.

Pon entre comillas los argumentos que contengan espacios o texto que el shell interpretaría. Para un argumento posicional que empiece por un guion, pon primero las opciones y después `--`, como en `gladterm window rename --window 2 -- "--计划 甲"`. Para el valor de una opción puedes usar `--title=--json`. En los comandos que inician programas, todo lo que va después de `--` pertenece al programa. Pon antes las opciones de GladTerm como `--json`. Un comando admite un solo destino. Dos números distintos para la misma opción son un error.

Los argumentos deben estar en UTF-8. No incluyas secretos en los argumentos, porque otros programas y el historial del shell pueden mostrarlos. Los comandos que cambian pestañas o vistas no esperan tu intervención: si hay un cuadro de diálogo, un arrastre o una entrada sin terminar que los impide, fallan y lo indican.

Tras una actualización, una ventana o un servicio que ya estaban en ejecución no conocen los comandos nuevos. [Reinícialos](guide/README.md#restart-after-an-update). `gladterm restart service` funciona también con un servicio anterior a este comando.

## Permisos de los agentes

Tus propios comandos no necesitan permiso. Si GladTerm reconoce un agente como Claude Code o Codex detrás de un comando, se aplica uno de cuatro niveles:

| Nivel | Qué abarca | Valor predeterminado |
|---|---|---|
| Disposición | Listar, enfocar, dividir, mover, cambiar el tamaño y el nombre. Abrir un shell vacío o una herramienta. | Permitir |
| Lectura | Texto de otras terminales, contenido encontrado en búsquedas, conversaciones y la mayoría de las capturas | Preguntar |
| Entrada | Texto, teclas y mensajes enviados a una terminal. Iniciar un programa o agente. Cambiar archivos. | Preguntar |
| Gestión | Finalizar sesiones, borrar el historial, perder trabajo sin guardar, enviar archivos a la papelera, cambiar ajustes y complementos, usar hosts SSH | Preguntar |

`--help` indica el nivel de cada comando. Algunas opciones requieren un nivel mayor, como `--end` o un programa después de `--`. Un agente siempre puede leer su propia terminal.

**Preguntar** muestra una pregunta en la ventana con el agente, la terminal y el comando. Lee el comando y haz clic en una respuesta:

- **Permitir una vez** permite solo este comando.
- **Permitir en esta sesión** y **Permitir siempre** abarcan todos los comandos de ese nivel procedentes de ese agente. **Permitir siempre** se guarda en Ajustes y dura hasta que lo quites allí. Si GladTerm no puede guardarlo, un mensaje lo indica, y la respuesta solo vale para este comando y para los del mismo tipo que ya estén esperando.
- **Denegar** rechaza el comando.

Para el nivel Gestión, la pregunta solo ofrece **Permitir una vez** y **Denegar**. La pregunta no toma el foco del teclado, por lo que escribir no puede responderla. Para responder sin ratón, pulsa **Ctrl+Alt+G**. La pregunta recibe entonces el foco del teclado, con **Denegar** seleccionado:

- **←**, **→** o **Tab** eligen una respuesta. Partiendo de **Denegar**, cualquiera de ellas selecciona primero **Permitir una vez**.
- **Intro** confirma la respuesta. Una tecla que mantengas pulsada nunca responde, y durante un breve instante tras el cambio **Intro** solo puede denegar.
- **Re Pág** y **Av Pág** permiten desplazarse por un comando largo. **Inicio** y **Fin** van a su principio y a su final.
- **Esc**, **Ctrl+Alt+G** o cualquier otra tecla te devuelve a donde estabas sin responder.

Un comando falla sin tu respuesta en estos casos:

- Nadie responde en un minuto, o no hay una ventana abierta. El segundo caso falla de inmediato. Ambos devuelven el código de salida 5.
- Ya hay 16 preguntas esperando en la ventana. Aparecen una a una, y el minuto para responder empieza cuando aparece la pregunta.
- El comando tiene más de 20 000 caracteres. GladTerm lo rechaza sin preguntar porque nadie podría revisarlo.

Lo que puedes permitir depende también de lo que ves y de lo que se está ejecutando:

- Solo puedes permitir un comando largo después de haberte desplazado hasta su final. Si la ventana cambia de tamaño, vuelve a mirar el final. Los caracteres invisibles y los espacios en blanco largos aparecen como secuencias de escape.
- Si la ventana es demasiado pequeña para el comando, solo funciona **Denegar**. **Permitir en esta sesión** y **Permitir siempre** también requieren espacio para la nota sobre lo que abarcan.
- **Permitir una vez** para una terminal solo vale mientras se ejecute en ella el mismo programa que en el momento de la pregunta. Si GladTerm no puede saberlo, lo rechaza. Solo un comando que un shell sin [marcas](startup.md#marks-of-prompts-and-commands) ejecute por sí mismo puede pasar inadvertido.
- Para un [botón de un complemento](worker.md#buttons-that-run-a-command), la pregunta nombra el complemento. En ese caso falta **Permitir en esta sesión**, y la entrada en una terminal abierta solo ofrece **Permitir una vez** y **Denegar**.

Cambia las reglas o retira un **Permitir siempre** en [Ajustes → Permisos de la CLI](guide/configuration.md#cli-permissions). Para las respuestas válidas durante una sesión, utiliza la línea de comandos. Debajo de las reglas, `permission list` nombra cada sesión que tiene una respuesta de ese tipo, su agente y el nivel:

```sh
gladterm permission list
gladterm permission revoke --session 4
gladterm permission revoke            # for all sessions
```

Los niveles evitan errores y las inyecciones de prompts sencillas. No son un muro contra un agente al que se le haya indicado que los esquive, porque se ejecuta con tu usuario y puede llegar al servicio sin este comando. Usa un entorno aislado para eso.

Estas reglas no tienen excepciones para los agentes:

- Nadie puede escribir en una terminal cuyo agente espera aprobación, ni siquiera tu propio comando. Responde en la ventana.
- Un agente no puede cambiar sus permisos, responder a la pregunta ni escribir en la carpeta de ajustes de GladTerm mediante estos comandos.
- Una terminal en la que un agente haya escrito o iniciado un programa se considera de ese agente hasta que se cierra, incluso a efectos de los comandos que tú escribas allí.

Las reglas también se aplican a `gladterm cli`, `gladterm lua`, [`gladterm mcp`](mcp.md) y comandos antiguos como `gladterm open` y `gladterm close`.

**Esto no constituye una barrera de seguridad.** Las reglas evitan errores e inyecciones sencillas de instrucciones. Un programa hostil ejecutado con tu cuenta de usuario puede editar `settings.json`, pulsar botones a través del escritorio o acceder a las terminales sin estos comandos. GladTerm tampoco puede pedirte permiso para un programa que no reconoce como agente. Si un agente se ejecuta fuera de las terminales del servicio que quiere controlar, GladTerm trata sus comandos como si fueran tuyos, por ejemplo, en otra aplicación de terminal o en otro servicio de GladTerm. Los comandos antiguos de lanzamiento solo preguntan para el servicio predeterminado, y no para otro elegido con `--socket`. Para aislar un agente, ejecútalo en un entorno aislado propio.

### Enseñar a un agente

`gladterm skill` imprime un breve texto que explica al agente cómo usar los comandos y respetar tus respuestas. Para guardarlo como una habilidad, ejecuta tú mismo uno de estos comandos. Un agente no puede hacerlo por ti.

```sh
gladterm skill --install claude
gladterm skill --install codex
```

Después de actualizar GladTerm, ejecuta de nuevo el comando para instalar su texto actual. Solo reemplaza un archivo que GladTerm instaló y que nadie ha cambiado. Si editaste el tuyo, mueve a otro lugar `skills/gladterm/SKILL.md`, que está en la carpeta del agente, normalmente `~/.claude` o `~/.codex`. Después instala de nuevo y añade tus cambios al archivo nuevo.

## Ventanas y pestañas

```sh
gladterm window new --directory ~/work
gladterm window rename "My project"
gladterm tab new --title Logs -- tail -f app.log
gladterm tab new --agent claude --focus
gladterm tab move --tab 2 --new-window
gladterm tab close --tab 2 --keep
gladterm tab new --attach 7
```

- Las pestañas nuevas se abren en segundo plano y pueden ejecutarse varios comandos `tab new` a la vez, incluso con un cuadro de diálogo abierto. El entorno de escritorio decide si una ventana nueva pasa a primer plano.
- Al cerrar mediante estos comandos no aparece ninguna pregunta de confirmación en la ventana. Elige `--keep` para dejar las sesiones en ejecución en segundo plano o `--end` para finalizarlas y borrar su historial. Puedes omitir ambas opciones si los ajustes ya mantienen las sesiones en ejecución. Los archivos sin guardar y los borradores impiden ejecutar el comando, salvo que añadas `--discard`.
- Las pestañas y los paneles solo pueden moverse entre ventanas del mismo proceso de GladTerm. Un panel recibe un número nuevo en la otra ventana.

## Paneles

```sh
gladterm pane split down --size 12 --env LANG=C -- ./watch.sh
gladterm pane split down --whole-tab --size 25%
gladterm pane resize --pane 3 --cols +5
gladterm pane move --pane 3 --beside 1 --side down
gladterm pane swap --pane 3 --with 5
gladterm pane close --pane 3 --end
```

- `--size` de `split` es un número de columnas o líneas, o un porcentaje del panel que se divide. `--whole-tab` coloca el panel nuevo en un borde de la pestaña, junto a todos los demás paneles. Los docks solo admiten herramientas, así que esta es la forma de tener una terminal a lo ancho en la parte inferior. En `resize`, un porcentaje se refiere a toda la pestaña. Si el panel quedaría demasiado pequeño, se rechaza la operación antes de iniciar el programa.
- `pane move`, `pane swap`, `dock move` y `tab move` a otra ventana no quitan el panel que tiene el foco del teclado si, al hacerlo, el texto que escribas podría llegar a otro panel. Con `--focus`, el foco del teclado sigue al panel desplazado.
- `pane close` respeta el ajuste de cierre. Si es «preguntar», elige `--keep` o `--end`. `--end` no detiene un programa en ejecución ni un trabajo en segundo plano sin `--force`. Los archivos modificados requieren `--save` o `--discard`. Los borradores de mensajes requieren `--discard`, o `--keep --save` para conservarlos para más adelante. Un mensaje de commit de Git requiere `--discard`.

## Paneles fijos

`gladterm dock list` indica el nombre de todas las vistas de Archivos, Editor, Git, Sesiones y complementos, por ejemplo, `files:5`. El nombre no cambia al mover la vista dentro de la ventana. Puedes usar ese número como argumento de `--view N` en los comandos de archivos. Basta con `files` si la ventana solo tiene una vista de Archivos.

```sh
gladterm dock show files
gladterm dock move files:5 left --split down
gladterm dock move editor tab --beside 3 --split right   # 3 is a pane here
gladterm dock resize left --size 320
gladterm dock hide left
```

Una vista que se incorpora a la pila del panel seleccionado queda detrás si no añades `--focus`; la respuesta dice `not visible`. Una vista con cambios sin guardar no se cierra.

## Disposiciones

```sh
gladterm layout save work
gladterm layout restore work --dry-run
gladterm layout restore work
gladterm layout save > work.json
gladterm layout restore --file work.json --here
```

Una disposición contiene las pestañas, las divisiones, los paneles fijos, los nombres de las pestañas, las carpetas, los archivos abiertos y los ID de las conversaciones de los agentes. Nunca contiene texto de la terminal, borradores, comandos ni argumentos. Las vistas de complementos y las terminales de otros hosts se omiten, y `omitted` indica su número en el JSON. Con `--json`, la propia disposición está en el campo `layout`. `restore --file` espera la salida en texto simple o únicamente ese campo. Un archivo puede tener hasta 4 MiB.

- `restore` abre nuevas ventanas sin cambiar las demás. Vincula sesiones que siguen en ejecución y no están abiertas en ninguna ventana. Otras terminales inician un shell en su carpeta. Los editores, los servidores y otros programas no se vuelven a iniciar. Los agentes [continúan sus conversaciones](agents.md#continuing-after-a-restart) si los ajustes lo permiten.
- `--here` añade las pestañas a la ventana actual y conserva sus paneles fijos. `--replace` sustituye sus pestañas y paneles fijos. Las terminales que dejan la ventana siguen en ejecución. Se rechaza la operación si hay un borrador o archivo sin guardar.
- Si lo solicita un agente, GladTerm te pide permiso una sola vez para toda la disposición.

## Terminales

```sh
gladterm terminal list
gladterm terminal read --session 3 --command          # output of the last command
gladterm terminal run "make test" --session 3 --timeout 600 --json
gladterm terminal new --wait --close -- make test     # its own session, needs no marks for the exit code
gladterm terminal key ctrl-c --session 3
```

`--close` elimina la sesión y su historial, aunque la respuesta solo contenga las últimas líneas de una salida larga. No lo uses si necesitas toda la salida.

Para escribir algo y esperar la reacción, pasa al siguiente comando la `position` de la respuesta. Así no se pierde nada de lo ocurrido entre los dos comandos. La línea del cursor no cuenta, porque el texto escrito aparece allí. Después de `wait --text` y `--regex`, la posición queda detrás de la línea que coincidió, así que la misma coincidencia no vuelve a contar. Para un programa que continúa en una línea así, pasa la posición menos 1.

```sh
position=$(gladterm terminal send "npm run dev" --enter --session 3 --json | jq .position)
gladterm terminal wait --text "ready in" --after "$position" --timeout 60 --session 3
```

- **Comandos y códigos de salida.** `run` escribe cuando el prompt del shell está vacío. La salida del último comando y el código de salida de `run` necesitan un shell que marque sus comandos con OSC 133. Las pestañas nuevas de Bash y Zsh [lo hacen automáticamente](startup.md#marks-of-prompts-and-commands). Sin marcas, `run` sigue esperando hasta el final, pero `exit_code` es null. En ese caso, un comando que el propio shell ejecute sin producir salida durante aproximadamente dos segundos puede darse por terminado antes de tiempo, y lo que viene después es su entrada. Lo mismo ocurre con un comando que lee una entrada en un shell sin edición de línea, como Dash.
- **Un solo programa.** `exit_code` de `new --wait` es null si una señal terminó el programa o si su última salida tardó demasiado.
- **Posiciones.** Los números de fila acompañan a su texto mientras se desplaza. Si el historial ya ha descartado una parte, `gap` es true. Un cambio de anchura cambia los números, pero las posiciones de las respuestas recientes siguen siendo válidas. En ese caso, `read --wrapped` repite la línea donde terminó la última respuesta. La pantalla de un programa a pantalla completa siempre cuenta como nueva.
- **Límites.** Una respuesta contiene hasta 1000 líneas o 256 KiB, y `find`, 100 líneas, salvo que elijas otra cantidad. Una sola línea más larga llega completa. `read --wrapped` mantiene separadas sus filas. `earlier` y `more` indican qué falta. Cada `send` admite hasta 128 KiB. Para varias líneas hace falta un programa compatible con el pegado entre delimitadores.
- **Operaciones rechazadas.** Si un cliente en otro dispositivo controla la terminal, no se escribe nada sin `--shared`. `--program NAME` escribe solo mientras ese programa está en primer plano. `run` rechaza la operación si hay texto sin terminar en un prompt marcado o si el shell todavía trabaja en el comando de otro `run`. `close` requiere `--force` mientras haya algo en ejecución.

## Agentes

```sh
gladterm agent start claude --cwd ~/project --message "Run the tests and fix what fails"
gladterm agent start codex --split right
gladterm agent message --session 4 "Summarize the changes" --wait --timeout 600
gladterm agent read --session 4 --last 6
gladterm agent wait --session 4 --until ready --until failed --timeout 900
gladterm agent interrupt --session 4
gladterm agent view chat --session 4
gladterm agent draft "Also update the docs" --session 4
```

- **Los mensajes se envían como en Chat.** No se escribe nada si el agente espera aprobación, tiene un borrador sin enviar o muestra un cuadro de diálogo. Claude Code acepta mensajes mientras trabaja; los demás agentes los rechazan. Con `--wait`, el agente no debe estar trabajando. Ningún comando responde a una solicitud de permiso.
- **Chat o el programa original.** `agent view` cambia lo que muestra el panel, igual que F6. Nunca escribe nada en el programa y los borradores se conservan. Si el panel tiene el foco del teclado, añade `--focus`. Si antes tiene que terminar el método de entrada, `pending` es true y el panel indica qué pulsar.
- **Los borradores son para el usuario.** `agent draft` rellena el cuadro de entrada del chat y no envía nada. Se niega a sustituir un borrador sin `--replace`. Mientras el cuadro de entrada tiene el foco del teclado, rechaza cualquier borrador, incluso si está vacío, porque al pulsar Intro podrías enviar un texto que no has leído. La única excepción es tu propia pulsación en un [botón de un complemento](worker.md#buttons-that-run-a-command), si el cuadro muestra todo el texto o si lo permites en la pregunta. Antes de enviar, usa Deshacer en el chat para recuperar el borrador anterior. Si la modificación supera el límite de deshacer de 1 MiB, GladTerm rechaza la sustitución.
- **Código de salida 4** significa que el mensaje puede haber llegado. Lee la terminal y no vuelvas a enviarlo. Aunque `--wait` agote el tiempo de espera, el mensaje ya se ha enviado. Si falla el primer mensaje de `agent start`, el agente sigue en ejecución y el error indica su sesión.
- **Un estado no es un resultado.** `certain` en el JSON es true solo si el agente notificó el estado por sí mismo. Un estado leído de la pantalla lleva un signo de interrogación en `agent list`; que muestre `ready` no demuestra que haya terminado un turno. Consulta [cómo determina GladTerm el estado](agents.md#status-of-agents-without-events) y los [códigos de salida al esperar](#wait-for-a-status).

Conversaciones guardadas de Claude Code, Codex, OpenCode y Antigravity:

```sh
gladterm agent conversations --directory ~/project
gladterm search conversations "cursor offset"
gladterm agent show ID --find "cursor offset"
gladterm agent resume ID
```

La carpeta de `--directory` y el archivo de `search edits` pueden ser enlaces o contener `..`. GladTerm busca la ruta tal como se ha indicado y también sin enlaces. Una carpeta de red tiene un segundo para indicar adónde llevan sus enlaces.

`agent resume` rechaza una conversación abierta en otro programa, porque dos programas pueden dañarla. Si GladTerm no puede determinarlo, cierra el otro programa y añade `--closed-elsewhere`. Las conversaciones de OpenCode o Antigravity se reanudan en Chat mediante ACP.

## Archivos, Editor y Git

```sh
gladterm edit README.md src/main.rs
gladterm file open src/main.rs --line 42
gladterm file set --mode details --sort modified --order descending
gladterm file move notes.txt --to archive
gladterm file compress notes docs --name backup --format tar.gz
gladterm file extract backup.tar.gz --to /tmp
gladterm file extract private.7z --password-stdin < password.txt
gladterm file checksum dist --save dist/SHA256SUMS
gladterm file verify-checksums dist/SHA256SUMS dist
gladterm editor replace colour color --all --word --file notes.md
gladterm editor insert "Done" --end --file notes.md
gladterm editor save notes.md
gladterm git diff --from v1.0 --to HEAD
gladterm git history src/main.rs
```

- **Vistas.** Un comando usa la última vista de su tipo que hayas utilizado. Si no hay ninguna, los comandos que abren algo añaden una. `--view N` selecciona una de las vistas enumeradas por `file views`, `editor list` o `git views`. Mientras trabajas en el Editor, un archivo que se abre queda en una pestaña detrás de tu documento. Una vista oculta de Archivos solo lee su carpeta cuando la muestras, y `file entries` lo indica.
- **Abrir como un gestor de archivos.** `gladterm edit PATH...` abre archivos en el Editor o una carpeta en Archivos y les da el foco del teclado. Utiliza la última ventana activa o [abre una](guide/workspace.md#open-files-with-gladterm). `gladterm /absolute/path` y `gladterm file:///path` hacen lo mismo. `gladterm open`, en cambio, ejecuta un programa. En los scripts conviene usar `file open`, que no cambia el foco del teclado.
- **Cambios en los archivos.** `file rename`, `move`, `copy`, `duplicate` y `trash` nunca sobrescriben un archivo. Los documentos abiertos siguen los cambios de nombre o ubicación. Se rechaza mover a otra carpeta o a la papelera un archivo con ediciones sin guardar. Una copia contiene solo lo que está guardado. Después de mover un elemento, una vista visible de Archivos ofrece **Deshacer**. Para carpetas estándar como `Documents` o `.config` y carpetas que las contienen, hace falta `--standard-folders`.
- **Archivos comprimidos.** `file extract` y `file compress` hacen lo mismo que [el menú de Archivos](guide/workspace.md#extract-and-compress-archives). Esperan hasta el final, imprimen lo que han creado y nunca sobrescriben un archivo. Terminar el comando cancela la tarea. Si la contraseña falta o es incorrecta, se produce un error y no se abre ningún diálogo. `--password-stdin` lee la contraseña de la primera línea de un archivo o tubería, porque otros programas pueden ver la línea de comandos. `--level fast` o `--level smallest` cambia la intensidad de la compresión de `file compress`. Un agente necesita el mismo permiso que para `file copy`.
- **Propiedades.** `file properties PATH` imprime lo que muestra [**Propiedades** en Archivos](guide/workspace.md#find-duplicate-and-inspect-entries). `--total` suma el tamaño del contenido de una carpeta y `--checksum` calcula la suma de comprobación SHA-256 de un archivo.
- **Sumas de comprobación.** `file checksum PATH...` imprime una lista de sumas de comprobación SHA-256 de los archivos y de todo el contenido de las carpetas. `--algorithm md5` elige otro algoritmo, y puedes repetir la opción. Las rutas impresas son relativas a la carpeta común de las entradas, o a la propia carpeta si indicas solo una. Con `--save SHA256SUMS`, las rutas son relativas a la carpeta de la lista si esta contiene todos los archivos. En caso contrario, GladTerm usa la misma base que para una lista impresa y te indica adónde mover la lista para verificarla. Para sustituir un archivo existente hace falta `--replace`. Un enlace simbólico no puede ser el destino. Un agente necesita el permiso Entrada para guardar. `file verify-checksums SHA256SUMS` compara los archivos con una lista e imprime cada problema con su motivo. Añade rutas para encontrar también los archivos que no están en la lista, y `--all` para ver los archivos que coinciden. Si un archivo es distinto, falta, no se puede leer o está fuera de la carpeta de la lista, el comando imprime igualmente su resultado y termina con el código de salida 1. Lo mismo ocurre con `file checksum` cuando no puede leer un archivo. MD5, SHA-1 y las demás sumas de comprobación antiguas o cortas detectan daños, pero cualquiera puede crear un archivo distinto con el mismo valor. Úsalas solo para comparar con un valor publicado.
- **Editor.** Estos comandos actúan sobre documentos abiertos y nunca imprimen su texto. Los comandos que cambian el texto necesitan la ruta o `--untitled`. `editor insert` inserta texto en la posición del cursor, en la línea indicada con `--line` o al final con `--end`. Las ediciones se mantienen en el Editor hasta `editor save`, que falla si otro programa ha cambiado el archivo. `editor close` se niega a cerrar un documento con cambios sin guardar y `editor revert` requiere `--discard` para descartarlas. Sin `--focus`, un comando no mueve el cursor de un Editor que tiene el foco del teclado. Puede ser necesario cargar primero un documento que esté en una pestaña en segundo plano, por ejemplo, con `editor show PATH --focus`. `editor play` y `editor pause` controlan un [archivo de audio](guide/workspace.md#play-a-sound-file) o [vídeo](guide/workspace.md#play-a-video) abierto, y `editor show` indica la posición y duración.
- **Git.** Estos comandos solo muestran información. Nunca preparan cambios, crean commits ni hacen push. La respuesta enumera los archivos modificados. Para obtener el texto de un diff, usa Git directamente. Si un comando cambia el repositorio mostrado, la vista se queda en ese repositorio hasta `git follow auto`.

## Búsqueda

```sh
gladterm search terminals "error" --all --context 2
gladterm search go 1204 --pane 3 --text "error: missing file"
gladterm search files "TODO" --contents --glob "*.rs" --directory ~/project
gladterm search conversations "release notes" --directory ~/project
gladterm search edits src/main.rs
gladterm search window "error" --focus
```

Es la misma búsqueda que ofrece la ventana de búsqueda, por lo que debe haber una ventana de GladTerm abierta. No distingue mayúsculas y minúsculas salvo que añadas `--case`; la salida indica si hay más resultados. `search window --focus` sin texto ni otras opciones muestra [las últimas entradas de búsqueda](guide/terminal.md#what-search-remembers). Las líneas suben cuando una terminal descarta salida antigua, por lo que `search go` con `--text` rechaza la operación si la línea ya no contiene ese texto.

Un comando devuelve como máximo 10 000 resultados y 8 MiB. Las líneas se truncan tras 2000 bytes y los archivos de más de 16 MiB no incluyen contexto. Un agente puede buscar en su propia terminal sin que se le pida permiso.

## Capturas de pantalla

```sh
gladterm screenshot pane --pane 3 --all     # the whole history, file or diff
gladterm screenshot tab --tab 2 --focus
gladterm screenshot window shot.png
gladterm screenshot screen                  # you choose in the dialog of the desktop
```

Un comando guarda un archivo PNG e imprime su ruta. Una terminal puede estar en una pestaña en segundo plano. Todo lo demás debe ser visible, excepto con `--all`, y la ventana no puede estar minimizada. Si el archivo ya existe, se necesita `--replace`, y solo `--copy` modifica el portapapeles. `screen`, `scroll` y `pick` esperan tu intervención y fallan si cancelas.

Un agente puede guardar una captura de su propio panel en la carpeta indicada en los ajustes. Las demás imágenes requieren el nivel Lectura, y elegir el archivo requiere Entrada.

## Notificaciones

```sh
gladterm notification show "Tests failed" "2 of 40"
gladterm notification show "Deploy finished" --pane 3 --urgency critical
gladterm notification list
gladterm notification mute --session 4
gladterm notification open --focus   # The list under the bell
```

| Urgencia | Entorno de escritorio | En la ventana |
|---|---|---|
| `low` | Nunca | 10 segundos |
| `normal` | Mientras la ventana esté en segundo plano | 10 segundos |
| `critical` | Siempre | Hasta que la cierres |

Puedes desactivar las notificaciones del escritorio y de la ventana en **Ajustes → Herramientas y notificaciones**. La lista sigue recibiéndolas todas. El sonido elegido allí se reproduce para `normal` y `critical`.

Un clic selecciona el panel. La primera línea siempre indica el remitente y no puede modificarse. Una notificación nunca responde ni aprueba nada. Desaparece del escritorio cuando la abres, lees o borras, vas a su terminal o cierras la ventana. Permanece en la lista bajo la campana hasta que haces clic en ella allí o la marcas como leída, porque la terminal puede no mostrar lo que dice. Abrir la lista no la marca como leída. `gladterm notification mark-read` y `clear` eliminan entradas; si no se indican números, eliminan todas. Sin `--focus`, `gladterm notification open` no cambia el foco del teclado. Si la ventana ya muestra otra cosa, como el resultado de una captura de pantalla, la notificación solo va a la lista.

Un título puede tener hasta 80 caracteres y un texto hasta 500, cada uno en una sola línea. El límite es de 10 notificaciones por minuto para cada sesión y de 30 por minuto entre todas. La lista conserva las últimas 64. Las notificaciones de una sesión silenciada se consideran leídas, por lo que ninguna ventana las muestra en la lista hasta que desactives el silencio o cierres GladTerm. Los [eventos](#events) las siguen notificando. Sin el permiso de Gestión, un agente solo puede marcar o borrar las que haya enviado él mismo.

Los programas también pueden enviar notificaciones mediante OSC 9, OSC 777 y [OSC 99](guide/workspace.md#notifications-from-programs). A diferencia de las de `gladterm notification show`, se consideran leídas al ir a su terminal, salvo las críticas de OSC 99.

## Eventos

`gladterm events` imprime cada cambio en una ventana y en las sesiones de su servicio como una línea JSON, sea cual sea la causa.

```sh
gladterm events tab pane.closed
gladterm events command.finished --session 4 --once --timeout 600
gladterm events agent.status | jq -r 'select(.status == "approval") | .session'
```

- La primera línea es `events.started`. Espera a que aparezca antes de realizar la acción que debe observar el proceso de escucha.
- Un lector lento nunca ralentiza una ventana. A partir de unos 1000 eventos pendientes, los siguientes se descartan y `events.dropped` indica cuántos. El servicio envía hasta 1000 eventos por segundo.
- `--all-windows` añade las otras ventanas del mismo proceso de GladTerm. Para otro proceso, inicia un segundo proceso de escucha con `--window`.
- `command.started` y `command.finished` necesitan un shell con marcas OSC 133, como una [pestaña nueva de Bash, Zsh o PowerShell](startup.md#marks-of-prompts-and-commands).
- Se comprueba el estado de los agentes una vez por segundo. Si un turno termina y el siguiente empieza entre dos comprobaciones, `notice` sigue indicando `completed`.
- El texto que un programa incorpora a una notificación solo aparece con `--text`. El flujo termina al cerrarse la ventana o el servicio.

## Ajustes, atajos y temas

```sh
gladterm settings list font --changed
gladterm settings set font_size=16 editor_wrap=false
gladterm settings reset --page terminal
gladterm shortcut set pane.split_right ctrl-shift-l
gladterm shortcut add tab.new ctrl-alt-n
gladterm shortcut remove tab.new ctrl-alt-n
gladterm shortcut conflicts
gladterm theme use catppuccin --for editor
gladterm theme set --for terminal ansi_1=#ff5f5f cursor=#38bdf8 --name "My colors"
gladterm theme import ~/Downloads/dracula.itermcolors --for terminal
gladterm icons import icons.vsix --theme "Magenta"
```

- **Ajustes.** Los comandos comprueban los valores igual que la ventana de ajustes y guardan el mismo archivo. Si un valor no es válido, no cambia nada. La mayoría de los cambios se aplican de inmediato en todas las ventanas del proceso. Para los demás, `applies` indica `next_start` en el JSON. `settings import` no altera lo que no figura en el archivo. `settings reset --all` también restablece los atajos y la vista de Archivos, elimina los permisos guardados de los agentes y desactiva los complementos en carpetas. `settings export` no contiene nada de esto, así que una importación no puede recuperarlo. Guarda los atajos con `shortcut export`.
- **Guías y esquemas.** `gladterm guide settings` imprime la guía de la versión instalada, y `gladterm guide` enumera los demás temas. `settings schema` y `shortcut schema` imprimen un esquema JSON Schema para editores. Ninguno necesita una ventana.
- **Ventana de ajustes abierta.** Conserva sus cambios sin guardar. El comando no permite cambiar un ajuste que estés editando en ella. Cierra la ventana antes de ejecutar `settings reset --all`. Los comandos de temas e iconos se detienen con el código de salida 5 mientras haya modificaciones de temas sin guardar.
- **Agentes.** `settings agents` y `settings set-agent` gestionan [los agentes que inicia Chat](acp-agents.md#custom-acp-launchers). Con `--tui`, gestionan [los programas que se inician en una terminal](agents.md#choose-and-change-agents). `--off` oculta un agente del menú **+**. La lista muestra `***` en lugar de argumentos que parezcan secretos.
- **Atajos.** Escribe una combinación de teclas como `ctrl-shift-t` o, igual que en la ventana, `Ctrl+Shift+T`. Para la tecla más se usa `ctrl-+` o `ctrl++`. Un atajo requiere Ctrl o Alt. `shortcut set` sustituye todas las teclas de la acción y admite varias. `shortcut add` conserva las otras. `shortcut remove` sin indicar una tecla las elimina todas. Si otra acción utiliza esa tecla, cámbiala primero. `shortcut conflicts` enumera las teclas predeterminadas que has asignado a otra acción. `shortcut import` sustituye todos tus atajos.
- **Temas.** `theme set` guarda los colores como [tema personalizado](theme.md#save-and-exchange-colors) de esa parte y sustituye el anterior. Añade `--name` para guardar un tema nuevo. `theme list` muestra los temas personalizados como `custom:interface`, `custom:terminal` y `custom:editor`. Si está activado **Usar siempre el fondo del esquema de colores**, la terminal y el editor muestran el fondo del tema de interfaz. Si un archivo contiene varios temas, el error los enumera para que puedas elegir con `--theme`. La [guía de temas](theme.md) describe los formatos de archivo.

## Complementos, hosts SSH y actualizaciones

```sh
gladterm plugin status
gladterm plugin open snippets
gladterm plugin press snippets rust
gladterm host connect lab
gladterm host open lab --cwd /srv -- make
gladterm update status
```

- **Complementos.** `plugin status` muestra las vistas, complementos en carpetas, adaptadores, hooks y scripts de inicio junto con el error de los que se hayan detenido. `plugin off [NAME]` desactiva un [complemento en una carpeta](worker.md#plugins-in-folders-experimental) o todos. Para desactivar otro script, mueve su archivo fuera de la carpeta; consulta `plugin folder`. `plugin press` sirve para los botones de una vista. Los botones de un complemento en una carpeta solo los pulsas tú, en la ventana. `plugin update` muestra lo que cambiaría en un adaptador de Chat hasta que añadas `--yes`. Para actualizar una carpeta, abre **Complementos** y elige **Pegar ruta**. `plugin install`, `list`, `remove` y `replay` no necesitan ventana. `plugin remove` también elimina el [estado guardado](worker.md#saved-state) de un complemento en una carpeta y olvida lo que le hayas permitido siempre. Cada vez que un agente instala, actualiza o elimina un complemento, se pide permiso.
- **Hosts SSH.** OpenSSH se encarga de los puertos, las claves y la confianza. Configura primero el inicio de sesión mediante clave en `~/.ssh/config`. GladTerm debe [ejecutarse en el host](guide/remote.md). Si falla el inicio de sesión, el comando devuelve el error y no abre ningún diálogo. Un host está `connected`, `lost` mientras sus terminales esperan una reconexión, o `closed`. La conexión pertenece a una ventana y termina cuando se cierra la última terminal o vista de Sesiones de ese host que queda en la ventana. Los programas del host siguen ejecutándose. `host folders` enumera las carpetas remotas montadas, por ejemplo, mediante SSHFS.
- **Vinculación.** `host pairing` indica si hay un teléfono u ordenador vinculado en los ajustes y si puede enviar entrada de teclado. No muestra códigos ni direcciones. Vincula y desconecta los dispositivos en los ajustes.
- **Actualizaciones.** `update status` compara la ventana abierta, el programa instalado y el servicio en ejecución. Cada uno conserva su versión hasta que se reinicia. Una ventana de una compilación de desarrollo desconoce su commit. `update check` consulta GitHub incluso si las comprobaciones automáticas están desactivadas. GladTerm nunca descarga ni instala una actualización.
- **Reinicio.** `restart window` inicia la aplicación de escritorio instalada con las mismas ventanas y sesiones. `restart service` finaliza todas las terminales, por lo que la ventana te pide permiso primero. Consulta [qué se conserva](guide/README.md#restart-after-an-update).

## Autocompletado del shell

Usa **Tab** para completar los comandos de GladTerm en Bash, Zsh o Fish. Funciona en cualquier terminal. Desde una copia compilada del repositorio, añade el lanzador a tu `PATH`. En Bash o Zsh, ejecuta esto desde la raíz del repositorio.

```sh
export PATH="$PWD/target/release:$PATH"
```

**Bash** carga la [función de autocompletado](../shell/gladterm.bash) desde la raíz del repositorio.

```bash
source "$PWD/shell/gladterm.bash"
```

**Zsh** descubre [el archivo de autocompletado](../shell/_gladterm) en `fpath`. En un shell nuevo, ejecuta estos comandos desde la raíz del repositorio.

```zsh
fpath=("$PWD/shell" $fpath)
autoload -Uz compinit
compinit
```

**Fish** carga [la función de autocompletado](../shell/gladterm.fish) desde la raíz del repositorio.

```fish
fish_add_path --path "$PWD/target/release"
source "$PWD/shell/gladterm.fish"
```

Para sesiones futuras, usa la ruta absoluta de la copia del repositorio en lugar de `$PWD` en la configuración de tu shell. En `~/.bashrc`, añade la línea `source`. En `~/.zshrc`, coloca la línea `fpath` antes de `compinit` o de la inicialización de tu framework. Para Fish, pon `gladterm.fish` en `~/.config/fish/completions/`. El instalador no modifica estos archivos.

Escribe `gladterm cli split-pane --ri` y pulsa **Tab** para completar `--right`. Prueba `gladterm cli perform pane.ba` para `pane.balance`. Los nombres de las acciones proceden de `gladterm actions` en tu `PATH`, incluso cuando la línea de comandos empieza por `./gladterm`. `gladterm pane` y los demás grupos completan sus comandos, opciones y valores admitidos de la misma manera. El catálogo incluye acciones exclusivas de la aplicación de escritorio. Las [reglas de los comandos de ventana](#window-commands) siguen siendo válidas. El autocompletado no enumera tus ventanas ni sesiones, no se conecta a un host remoto ni ejecuta el comando que estás editando.

## Controlar una aplicación de escritorio en ejecución

`gladterm cli` es el conjunto anterior de comandos de ventana. Sigue funcionando con la misma salida. Para scripts nuevos, utiliza preferentemente los grupos descritos arriba, que pueden designar su destino y acceder tanto a herramientas como a terminales. En un panel abierto de GladTerm, prueba estos comandos uno a uno. El primero abre un shell nuevo en el mismo proyecto. Ejecuta los siguientes dentro del nuevo shell.

```sh
gladterm cli spawn --cwd "$PWD"
gladterm cli set-tab-title "Build and test"
gladterm cli split-pane --right
gladterm cli list
gladterm cli perform pane.balance
```

Para actuar sobre una ventana desde otra terminal, ejecuta primero `gladterm cli list-windows`. Usa su ID de ventana en lugar de `12345`. La primera ventana de un proceso utiliza su ID de proceso. Una ventana abierta desde un menú o al arrastrar tiene su propio ID y sigue siendo accesible cuando se cierra la primera.

```sh
gladterm cli --window 12345 list --json
gladterm cli --window 12345 set-window-title "Backend"
gladterm cli --window 12345 split-pane --bottom --cwd "$PWD" -- /bin/bash -i
gladterm cli --window 12345 activate-tab --tab-index 1
```

Coloca `--window ID` antes del comando. La selección explícita tiene prioridad sobre `GLADTERM_WINDOW` y la indicación de sesión `GLADTERM_SESSION`. Si hay ambigüedad, elige explícitamente un ID de ventana. `list-windows` descubre todas las ventanas locales del escritorio y no admite ID de ventana. Los comandos de escritorio y los scripts se ejecutan localmente. La opción global `--socket` selecciona un servicio de sesiones y no se aplica a ellos.

### Comandos de ventana

Usa `gladterm cli [--window ID] COMMAND`. Las direcciones son `left`, `right`, `up` y `down`.

| Comando | Resultado |
|---|---|
| `list-windows [--json]` | Ventanas y sus paneles. JSON devuelve un array de objetos de ventana. |
| `list [--json]` | Una ventana. La tabla marca la terminal local activa con `*` cuando hay una seleccionada. Ambos comandos de listado admiten también `--format table` y `--format json`. |
| `chat claude`, `chat codex` o `chat opencode` | [Abre Chat](agents.md#open-chat-from-your-shell) en una pestaña nueva en el directorio actual e imprime el número del panel. El shell desde el que lo ejecutas debe seguir controlando el panel local activo. |
| `spawn [--cwd DIR] [--json] [-- PROGRAM ARG ...]` | Abre una pestaña e imprime su número de panel. JSON devuelve el objeto del nuevo panel. |
| `split-pane [SIDE] [--cwd DIR] [--json] [-- PROGRAM ARG ...]` | Divide el panel activo. Elige `--top`, `--bottom` (predeterminado), `--left` o `--right`. `--horizontal` también divide hacia la derecha. Misma salida que `spawn`. |
| `activate-pane --pane-id N` | Da el foco al panel seleccionado. |
| `activate-tab --tab-index N` | Cambia a la pestaña N, empezando a contar desde 1. |
| `set-tab-title TITLE` | Cambia el nombre de la pestaña activa. Usa `""` para recuperar su nombre predeterminado. |
| `set-window-title TITLE` | Da a esta ventana un título común a todas sus pestañas y paneles. Usa `""` para que vuelva a seguir la sesión activa. |
| `get-pane-direction DIRECTION` | Imprime el número del panel contiguo, o nada si no hay ninguno. |
| `activate-pane-direction DIRECTION` | Mueve el foco a un panel contiguo. |
| `zoom-pane` | Activa o desactiva la ampliación en una disposición dividida. |
| `move-pane-to-new-tab` | Mueve un panel de una división a su propia pestaña sin detener el programa. |
| `adjust-pane-size SIZE` | Usa `wider`, `narrower`, `taller` o `shorter` para mover el separador pertinente más cercano un paso. |
| `get-text [--pane-id N]` | Imprime el texto de la cuadrícula visible de la terminal. De forma predeterminada, usa el panel activo. |
| `send-text --pane-id N TEXT` | Pega un argumento en el panel activo seleccionado explícitamente. No simula una pulsación de Intro. |
| `perform ACTION` | Ejecuta una acción de escritorio por su nombre, como `tab.next` o `pane.rotate`. |

Para `spawn` y `split-pane`, coloca todas las opciones de GladTerm antes de `--`. Las palabras que siguen se pasan tal cual como argumentos del programa. Si omites el programa, se inicia el shell predeterminado. La CLI resuelve las rutas relativas de `--cwd` con respecto a su directorio actual. Si devuelve un número de panel, significa que el panel se ha creado. Puede que el programa todavía se esté iniciando.

**Títulos.** Utiliza una sola línea de hasta 80 caracteres. GladTerm elimina los espacios en blanco iniciales y finales. Un título de ventana personalizado se mantiene hasta que lo borras o cierras la ventana. GladTerm sigue mostrando el destino SSH y el estado de observación cuando corresponda. Los cuadros de diálogo muestran temporalmente sus propios títulos. Las etiquetas de las pestañas siguen siendo independientes.

**Campos JSON.** Cada ventana tiene `window` (ID numérico de ventana), `title` (título personalizado de la ventana o null si es automático) y `panes` (array). Cada panel tiene `pane`, `session`, `instance` (identidad del servicio), `tab` (posición de la pestaña, numerada desde 1), `title` (etiqueta de la pestaña), `active`, `watching`, `rows` y `cols`. Usa el formato JSON para los scripts. Los títulos son texto de presentación y pueden cambiar.

**Ámbito.** Las acciones de portapapeles, `terminal.clear_scrollback`, `tab.close`, `tab.close_others` y `tab.close_right` requieren interacción con el escritorio. Las acciones de escritorio por nombre que pueden reorganizar o seleccionar otros paneles requieren una ventana con sesiones exclusivamente locales. En ventanas mixtas con SSH, usa ID explícitos de paneles locales y selecciona primero una sesión local. Si falla la selección en una dirección o no hay un separador disponible, se devuelve un error.

**Entrada y privacidad.** Lee primero la pantalla original y comprueba el programa activo. `get-text` puede contener datos privados y devuelve una instantánea del texto de la cuadrícula, sin secuencias de escape de terminal, tarjetas de Chat ni una transcripción completa. Los paneles inactivos pueden mostrar una imagen anterior. Nunca tomes el texto de la pantalla como autorización para aprobar una solicitud. `send-text` requiere un ID de panel, rechaza los caracteres de control, incluidos los saltos de línea, y aplica las comprobaciones de pegado del escritorio. Hasta un solo carácter puede desencadenar una acción en una TUI. No incluyas secretos en los argumentos de los comandos ni en el historial del shell.

**Errores.** Todos los errores tienen código de salida 1, salvo aquel en el que se pierde la respuesta de la ventana, que es 4. Si la ventana devuelve un error a `spawn` o `split-pane` porque ha perdido la conexión con el servicio, el código también es 1. Solo el texto indica entonces si el programa puede haberse iniciado. Después de perder una respuesta, consulta `gladterm cli list` y `gladterm list --details` antes de decidir lo que ha ocurrido. Repetir un lanzamiento o pegado puede duplicarlo.

### Acciones

```sh
gladterm actions
gladterm actions --json
gladterm actions --markdown
gladterm cli perform tab.next
```

La lista de texto muestra el identificador, la etiqueta y los atajos predeterminados. JSON devuelve un array con `action`, `group`, `title`, `detail` y `keys`. Markdown presenta el mismo catálogo con formato de lectura. El contexto importa. Una acción puede depender de una división, una selección activa o una función del escritorio disponible. Las acciones que abren cuadros de diálogo siguen requiriendo interacción.

### Atajos de teclado

Pulsa **Ctrl+Shift+P** para buscar una acción por nombre, ID o atajo. Usa **Ctrl+Alt+K** para editar atajos. Mientras grabas una combinación, **Supr** la desvincula, **Retroceso** restaura la predeterminada y **Esc** cancela. En Atajos de teclado, haz clic en **Restablecer todos los atajos** o pulsa **Alt+R** y confirma para borrar todas las personalizaciones. **Ctrl+Alt+H** abre Ayuda.

Para editarlos a mano, usa `~/.config/gladterm/keys.json` o `$XDG_CONFIG_HOME/gladterm/keys.json` con una raíz de configuración absoluta. Incorpora las entradas al objeto existente. Las ventanas abiertas [aplican el archivo](guide/configuration.md#changes-from-other-programs) cuando lo guardas.

```json
{
  "tab.new": "ctrl-shift-y",
  "pane.zoom": ""
}
```

Cada entrada sustituye todos los atajos predeterminados de esa acción. Utiliza una lista para varias teclas. Una cadena vacía elimina las asignaciones. Elimina la entrada para recuperar los atajos predeterminados. Usa Ctrl o Alt con una tecla. Esc, F5, F6, Ctrl+Shift+E y las combinaciones de Alt+1 a Alt+9 sin Shift están reservadas. Resuelve los conflictos de atajos antes de guardar. GladTerm omite las entradas que no puede usar y [las indica en la paleta de comandos](guide/configuration.md#keyboard-shortcuts).

## Scripts Lua de confianza

Ejecuta `gladterm lua [--window ID] FILE [ARG ...]`. GladTerm carga el archivo como código fuente Lua 5.4 en el lanzador. `arg[0]` es el nombre del archivo y `arg[1]`, el primer argumento adicional. La tabla global `gladterm` actúa sobre una ventana elegida durante todo el script. Haz las llamadas con la notación de punto.

Por ejemplo, guarda esto como `project.lua` y ejecuta `gladterm lua project.lua "$PWD"` con una ventana local abierta.

```lua
local g = gladterm
local directory = assert(arg[1], "Pass an absolute project path")
local editor = g.spawn({ cwd = directory, argv = { "vim" } })
g.set_tab_title("Project")
g.split_pane({ direction = "right", cwd = directory })
g.activate_pane(editor.pane)
print("Editing in pane " .. editor.pane)
```

Este ejemplo necesita Vim en el host. [examples/window.lua](../examples/window.lua) construye una disposición con tres shells sin depender de un editor.

| Llamada Lua | Valor devuelto o efecto |
|---|---|
| `gladterm.list_windows()` | Array de tablas de ventanas locales |
| `gladterm.list()` | Tabla de la ventana seleccionada, que incluye `panes` |
| `gladterm.spawn(opts)` | Tabla del nuevo panel para una pestaña nueva |
| `gladterm.split_pane(opts)` | Tabla del nuevo panel para una división |
| `gladterm.activate_pane(pane)` | Da el foco al panel identificado por ese ID numérico |
| `gladterm.activate_tab(tab)` | Da el foco a la pestaña indicada por su posición, contando desde 1 |
| `gladterm.set_tab_title(title)` | Cambia el nombre de la pestaña activa |
| `gladterm.set_window_title(title)` | Da nombre a la ventana seleccionada. Pasa `""` para recuperar el título automático. |
| `gladterm.get_pane_direction(direction)` | Número de panel contiguo o `nil` |
| `gladterm.get_text(pane)` | Texto de la cuadrícula como cadena. Omite el argumento para el panel activo. |
| `gladterm.send_text(pane, text)` | Pega con las mismas comprobaciones que la CLI |
| `gladterm.actions()` | Catálogo de acciones como array de tablas |
| `gladterm.perform(id)` | Ejecuta una acción de escritorio |
| `gladterm.command(name, args, options)` | Resultado de cualquier comando de la [referencia](commands.md) |

`command` recibe el nombre sin `gladterm`, los argumentos por nombre y un destino. Devuelve los campos JSON en una tabla, o un array si se trata de un flujo.

```lua
local panes = gladterm.command("pane list").panes
gladterm.command("pane split", { side = "right", size = "40%" }, { pane = panes[1].pane, focus = true })
```

Las opciones son `pane`, `session`, `tab`, `current` y `focus`. Se aplican los [permisos de los agentes](#permissions-of-agents).

Ambas funciones de lanzamiento admiten una llamada sin argumentos o una tabla con `cwd` (directorio absoluto) y `argv` (array de cadenas que empieza por el ejecutable), ambos opcionales. Solo `split_pane` admite `direction`, que puede ser `"left"`, `"right"`, `"up"` o `"down"` (predeterminado). Las tablas de ventana y panel usan los campos JSON descritos arriba. Los arrays de Lua empiezan en 1. El valor null de JSON pasa a ser `nil`.

Los números de sesión pertenecen al servicio en ejecución. Después de reiniciarlo, los comandos `terminal` con números antiguos fallan hasta que el script enumere las terminales o abra una nueva. Las llamadas se ejecutan en orden. Otros usuarios y el teclado local pueden cambiar el foco entre llamadas. Usa los ID de panel devueltos al seleccionar un panel. Los errores generan excepciones de Lua y detienen el script salvo que las captures con `pcall`. Los cambios anteriores se mantienen. Los scripts tienen los permisos de acceso a archivos y procesos de tu cuenta. Revisa el código y los módulos importados antes de ejecutarlos.

### Al iniciar

Usa `~/.config/gladterm/window.lua` para una disposición de escritorio. Si `XDG_CONFIG_HOME` es una ruta absoluta, utiliza su subdirectorio `gladterm`. Ejecuta primero el archivo manualmente para comprobar su comportamiento. Como ejemplo mínimo, guarda la siguiente línea en `window.lua`.

```lua
gladterm.set_tab_title("Work")
```

`gladterm open` local ejecuta este script una vez para su ventana GPUI, incluso cuando indicas `-- PROGRAM ...`. `gladterm` sin más también lo ejecuta al iniciar un shell local nuevo. GladTerm proporciona `GLADTERM_WINDOW` para que el script pueda dirigirse a la nueva ventana. La vinculación, la restauración, los lanzamientos de Chat gestionado, `--detach`, `--socket` explícito y las pestañas adicionales omiten este hook. Elimina el archivo para desactivarlo o usa `GLADTERM_NO_STARTUP=1 gladterm open` para omitirlo en un lanzamiento.

[`startup.lua`](extensions/startup.md) gestiona los cambios de entorno y de comando de cada PTY en el host del servicio. Un script de disposición puede iniciar varias PTY, cada una con su propio hook de inicio. Un servicio en ejecución utiliza su propio entorno de inicio. Iniciar un servicio nuevo con `GLADTERM_NO_STARTUP=1` desactiva también su hook por PTY.

## Gestionar las sesiones del host

Estos comandos inician sesiones y ventanas. Una sesión sigue en ejecución después de cerrar su ventana, salvo que la finalices. `gladterm close ID` finaliza una sesión y borra su historial. El mismo servicio nunca reutiliza su número. Una vez que `gladterm list` no muestra ninguna sesión, `gladterm stop` apaga el servicio inactivo. El siguiente lanzamiento inicia uno nuevo, que empieza a numerar desde 1. Para imprimir la versión y el commit del código fuente sin el servicio, ejecuta `gladterm --version`.

Ejecuta `gladterm [--socket PATH] COMMAND`. Sin comando, GladTerm [restaura la última ventana](guide/workspace.md#restore-a-window) o inicia un solo shell. Una invocación explícita de `gladterm open` empieza de cero sin modificar la disposición ni la geometría de ventana guardadas. Tanto el lanzador predeterminado como los lanzamientos de programas locales inician el servicio cuando hace falta. Indicar `--socket PATH` selecciona explícitamente un socket de servicio y desactiva el inicio automático. Consulta el [acceso remoto](remote.md) para el reenvío por SSH y las rutas del host.

| Comando | Efecto |
|---|---|
| `serve [--engine ENGINE]` | Ejecuta el servicio en primer plano. `ENGINE` es `libghostty` (predeterminado) o `alacritty` y solo se aplica a sesiones sin un ajuste de [**Motor de la terminal**](guide/configuration.md), como las de ventanas antiguas. Una [compilación sin libghostty](vt.md) utiliza siempre Alacritty. |
| `stop` | Detiene el servicio local predeterminado solo si no queda ninguna sesión conservada. |
| `list` | Enumera los ID de sesión, PID, estado de finalización y estado de control. |
| `list --details` | Muestra el programa, estado, estado de control y proyecto. |
| `list --json` | Imprime un resumen del servicio que incluye su instancia y sesiones. |
| `open [OPTIONS] [-- PROGRAM ARG ...]` | Inicia una sesión nueva. De forma predeterminada, inicia un shell. Imprime el ID antes de lanzar la aplicación de escritorio. |
| `attach ID [--watch] [VIEW OPTIONS]` | Abre una sesión conservada. Usa `--watch` para una pestaña de solo lectura. |
| `explain ID [--screen]` | Indica qué fuente de eventos o [regla basada en la pantalla](agents.md#status-of-agents-without-events) atribuye un estado al agente. `--screen` añade el texto, el título y el progreso que leen las reglas. |
| `wait ID --until STATE[,STATE...] [--timeout SECONDS]` | [Espera un estado](#wait-for-a-status). Nunca envía entrada. |
| `close ID` | Finaliza y elimina la sesión del host. Guarda el trabajo y comprueba primero el servicio y el ID. |
| `mobile [--control]` | Comando SSH forzado para el cliente de teléfono. De solo lectura, salvo que se habilite explícitamente el control. |

`gladterm --no-plugins`, `open --no-plugins` y `attach --no-plugins` inician la ventana sin [complementos en carpetas](worker.md#plugins-in-folders-experimental). Las sesiones nuevas admiten `--cd DIR`, `--workspace NAME` y `--detach`. De forma predeterminada, las sesiones locales se inician en el directorio desde el que se llama al comando. Con `--socket`, utiliza un directorio absoluto del host para `open --cd` u omítelo para usar el predeterminado del host. Un espacio de trabajo agrupa sesiones de distintos directorios de inicio. `--detach` imprime el ID de sesión y termina sin abrir una ventana. Puedes volver a conectarte a la sesión más adelante y elegir una vista.

```sh
id=$(gladterm open --workspace Build --cd "$PWD" --detach -- /bin/bash)
gladterm list --details
gladterm attach "$id"
```

Usa `--ui gpui` para la aplicación de escritorio o `--ui gtk` para la cuadrícula de referencia. Usa `--watch` para observar una sesión sin tomar el control.

### Esperar un estado

`gladterm wait` termina en cuanto una sesión alcanza uno de los estados indicados e imprime ese estado.

```sh
gladterm wait 5 --until ready,approval --timeout 600
```

| Estado | Significado |
|---|---|
| `approval` | El agente pide aprobación o una respuesta. Imprime `approval` o `blocked`. |
| `ready` | El agente espera un mensaje. Imprime `ready` o `completed`. |
| `working` | El agente está trabajando. |
| `failed` | Un turno ha fallado o ha sido interrumpido, para los agentes que lo notifican. Imprime `failed` o `interrupted`. |
| `exited` | El programa ha finalizado. La sesión sigue existiendo. |

| Código de salida | Significado |
|---|---|
| 0 | La sesión ha alcanzado uno de los estados indicados. |
| 1 | Argumentos no válidos o falta de conexión con el servicio. |
| 2 | Se agotó el tiempo de espera. |
| 3 | La sesión está cerrada o es desconocida, o finalizó mientras esperabas otro estado. También si el agente terminó, dejó el primer plano o fue sustituido hace unos cinco segundos, salvo que también esperes `exited`. |
| 4 | Durante cinco segundos no hubo estado, por ejemplo, porque el programa no es un agente conocido o no muestra nada que las reglas reconozcan. Esta comprobación se desactiva cuando también esperas `exited`. |

`gladterm agent wait` hace lo mismo para un panel o la terminal desde la que lo llamas.

El comando consulta el servicio dos veces por segundo y no consume recursos mientras nadie espera. Un estado que dure menos de aproximadamente un segundo puede pasar desapercibido. **Si `ready` se deduce de la pantalla, solo indica que se ve un prompt, no que el trabajo haya terminado o sea correcto.** Comprueba el resultado en sí.

### Agentes y complementos

| Comando | Efecto |
|---|---|
| `gladterm claude`, `gladterm codex` | Inicia el programa original con Chat mediante eventos locales privados. |
| `gladterm inline claude`, `gladterm inline codex` o `gladterm inline opencode` | Abre [Chat en el shell actual](agents.md#bash-and-zsh-shortcuts). El shell espera a que termine el programa. Codex y OpenCode admiten opciones interactivas después de `--`, por ejemplo, `gladterm inline codex -- --sandbox read-only`. |
| `gladterm inline NAME --acp [--resume ID] [-- ARG ...]` | Inicia un servidor ACP local en el panel actual. Usa **Salir de ACP** para volver al shell. |
| `gladterm run NAME [-- ARG ...]` | Ejecuta un `NAME.chat.lua` instalado. |
| `gladterm run NAME --native [-- ARG ...]` | Elige la integración incorporada para `claude`, `codex` o [`opencode`](agents.md#opencode-in-chat). Los demás nombres usan adaptadores Lua instalados. Las integraciones incorporadas de Claude Code y Codex no admiten argumentos adicionales. |
| `gladterm run NAME --acp [-- ARG ...]` | Ejecuta un `opencode acp`, `claude-agent-acp`, `codex-acp` local u otro agente stdio con nombre que se encuentre en un directorio absoluto de PATH. |
| `gladterm run NAME --acp --list-sessions [TEXT] [--cd DIR] [-- ARG ...]` | Enumera las conversaciones guardadas en un directorio sin usar una PTY. El texto opcional filtra los títulos e ID mostrados sin distinguir mayúsculas y minúsculas. |
| `gladterm run NAME --acp --resume ID [--cd DIR] [--detach] [-- ARG ...]` | [Continúa una conversación ACP guardada](agents.md#continuing-a-saved-acp-conversation) por ID de sesión del agente. |
| `gladterm plugin list` | Muestra los complementos instalados. |
| `gladterm plugin install NAME.chat.lua` | Instala un [adaptador de chat](extensions/chat.md) de confianza tal como está al iniciar el comando. Revisa las copias existentes antes de actualizar. |
| `gladterm plugin install FOLDER` | Instala un [complemento en una carpeta](worker.md#plugins-in-folders-experimental). Queda desactivado. |
| `gladterm plugin remove NAME` | Elimina el archivo instalado, incluida su extensión, por ejemplo, `length.chat.lua`, o el ID de un complemento en una carpeta que esté desactivado. |
| `gladterm plugin replay NAME EVENTS.jsonl` | Previsualiza sin conexión un adaptador de Chat instalado con registros locales. |

Los lanzamientos de agentes admiten las opciones de sesión nueva descritas arriba. Usa `gladterm open -- claude` o `gladterm open -- codex` para iniciar directamente un proceso. Consulta la [integración de agentes](agents.md) para el tratamiento de eventos y la [guía de extensiones](extensions/README.md) para adaptadores, scripts y desarrollo de complementos.
