# Chat y agentes

## Abrir el chat desde tu shell

En un shell local nuevo, ejecuta el programa de la forma habitual. Primero aparece la interfaz original. Completa allí el inicio de sesión y las solicitudes de confianza del proyecto.

- Escribe `claude`, `codex` u `opencode` en un shell Bash o Zsh con la configuración por defecto. Haz clic en **Chat** o pulsa **F6** para usar la misma conversación gestionada. Pulsa **F6** de nuevo para volver a la CLI. Al salir, el control vuelve al shell.
- En Linux, ejecuta `agy`. **Chat** muestra entonces la [conversación de esta terminal](#antigravity-in-its-terminal).
- Ejecuta `codebuddy`, `qodercli`, `dsh` u otro [programa ACP](acp-agents.md) reconocido. Haz clic con el botón derecho en su pestaña y elige **Nueva conversación ACP**, o busca esa acción en la paleta de comandos, para iniciar una conversación independiente en una pestaña nueva en el directorio de trabajo del programa en primer plano. El historial, la entrada y las aprobaciones permanecen en la TUI original, que sigue funcionando en su propia pestaña.
- Para iniciar directamente una sesión ACP en el shell actual, ejecuta `gladterm inline opencode --acp`. Usa `gladterm inline NAME --acp -- ARG ...` para especificar argumentos personalizados. Sal de ACP cuando esté inactivo para volver al shell.

La aplicación de escritorio inspecciona el proceso local en primer plano y los scripts de intérpretes conocidos. Es posible que no pueda averiguar el nombre de procesos remotos o programas envoltorios arbitrarios. Si reconoce un proceso nativo de Claude Code o Codex, cambiar de vista nunca inicia otro programa. **Chat** está a la izquierda y **Terminal** a la derecha. Los demás programas y conversaciones ACP no tienen ese selector.

El chat también se abre para un `claude` que ya se está ejecutando sin esta integración, por ejemplo después de `command claude`. Muestra los mensajes recientes, sigue `/clear` y `/resume` hasta la nueva conversación y conserva tu borrador. Si el chat se cierra, continúa en la terminal. Usa **F6** para tomar decisiones y comprobar la recepción.

- **Qué aparece.** Tus mensajes y los de Claude, tomados como máximo de los últimos 4 MiB de la transcripción. Mientras el chat está abierto, omite una entrada individual más grande que eso, como una con una imagen grande. Si llegan más de 32 MiB entre dos lecturas, omite todo lo anterior a los últimos 4 MiB. Un comando junto a una entrada omitida puede parecer terminado hasta que llega su resultado. El chat también muestra los comandos que Claude Code ejecuta por sí mismo y lo que imprimieron, como `/context`. `/skills`, `/cost` y otros paneles no dejan nada en la transcripción, así que solo aparecen en la pantalla original.
- **Imágenes y archivos.** En una conversación local, las imágenes que pegaste en Claude Code, las que leyó con su herramienta Read y las que te envía se muestran como pequeñas vistas previas. Haz clic en una para abrirla en el editor. Haz clic derecho en ella, o pulsa la tecla **Menú** cuando esté seleccionada, para abrirla en otro lugar, copiarla o guardarla con las mismas entradas que [en la terminal](guide/terminal.md#limits). **Abrir con la aplicación predeterminada** y **Copiar ruta** usan el archivo que envió Claude Code. Una imagen contenida en la conversación, como una pegada, recibe un archivo, como en la terminal. Sin vista previa, no tiene estas entradas. Una imagen leída se ve tal como la vio Claude Code si la conversación la contiene. Si no, el chat muestra y usa el archivo tal como está ahora. Con una imagen sin archivo propio, como una pegada, **Guardar** pregunta dónde conservarla. Los archivos que Claude Code envía aparecen como su mensaje, con el pie y el tamaño de cada archivo. Un vídeo que envía también tiene una pequeña vista previa, con una imagen del vídeo. Haz clic en ella para [reproducir el vídeo](guide/workspace.md#play-a-video) en el editor. En su menú, **Abrir en el editor** muestra el vídeo sin reproducirlo. Un archivo que falta solo muestra su nombre. Los hallazgos de una revisión aparecen como una lista. Las imágenes que están en la pantalla de la terminal y no en la conversación aparecen en una fila encima del chat. El chat nunca carga una imagen de la web, y un enlace a una imagen en una respuesta sigue siendo un enlace.
- **Mensajes de seguimiento.** El chat y la búsqueda en el historial local incluyen los mensajes de seguimiento que Claude acepta entre llamadas a herramientas. Omiten los elementos aún en cola, las notificaciones en segundo plano y los mensajes de otros agentes.
- **Sesiones en segundo plano.** Si `/resume` o la lista de agentes abre en esta terminal una sesión en segundo plano, Claude Code no dice cuál está mostrando. En ese caso el chat se cierra, en lugar de enviar tu mensaje a una conversación que no ves. GladTerm solo lo detecta en este equipo, no a través de SSH.
- **Sin eventos.** Un servidor Codex compartido puede contener conversaciones sin relación entre sí. Sin una fuente de eventos verificada, el chat muestra solo el área visible de la terminal y no puede reconstruir el historial que no se ve en pantalla ni mostrar eventos estructurados de herramientas.

**Cómo funciona.** Al abrir el chat se vuelve a comprobar la tarea local en primer plano. GladTerm coteja el PID y la hora de inicio del proceso con los metadatos de sesión de Claude Code y lee la transcripción JSONL de esa sesión. Si su shell definió otro `CLAUDE_CONFIG_DIR`, GladTerm lee esa carpeta en su lugar. El envío sigue requiriendo que coincida el programa en primer plano y que su prompt original esté vacío. El servicio de terminales comprueba el grupo de procesos en primer plano y la revisión de la pantalla antes de escribir.

### Antigravity en su terminal

En Linux, el chat y la terminal muestran la misma conversación de una CLI de Google Antigravity local, tanto si iniciaste `agy` desde el menú **+** como si lo escribiste en un shell. GladTerm no instala hooks ni modifica ninguno de sus archivos.

- **La conversación.** El programa bloquea un archivo de la conversación que muestra. GladTerm inspecciona los bloqueos de ese proceso concreto y lee la transcripción en la misma carpeta de datos. El chat sigue los cambios de `/new`, `/resume` y `/rewind`. Un programa recién iniciado todavía no tiene conversación; por eso el chat está vacío y admite el primer mensaje. GladTerm solo lo envía mientras la pantalla siga mostrando únicamente la bienvenida y el proceso no haya abierto ninguna conversación. Si transcurren 15 segundos sin que aparezca una conversación, GladTerm te pide comprobar Terminal. Conserva tu texto y nunca vuelve a enviarlo por su cuenta. En los demás casos no hay chat si no se encuentra exactamente un bloqueo. Terminal sigue funcionando normalmente. Si otra terminal tiene abierta la conversación, GladTerm lo indica.
- **Qué se muestra.** Tus mensajes, respuestas, llamadas a herramientas con su comando o archivo, errores y planes. El razonamiento permanece oculto. Los mensajes que esperan en Terminal a que termine el turno aparecen encima del cuadro de mensaje como **En cola**, si la pantalla los muestra con el diseño que GladTerm conoce. Antigravity guarda cada respuesta al completarse; por eso el chat muestra respuestas completas en lugar de transmitirlas progresivamente. Una edición muestra su archivo. Haz clic en ella para ver los [cambios](#follow-what-the-agent-is-doing). Al abrirse, el chat lee como máximo los últimos 4 MiB y omite cualquier entrada que por sí sola supere ese tamaño.
- **Envío.** GladTerm escribe tu mensaje en el prompt vacío de Antigravity cuando está inactivo y vuelve a comprobar la pantalla justo antes. Durante un turno, si hay un borrador en el prompt original, un cuadro de diálogo o una pantalla desconocida, el texto permanece en el chat. Los mensajes que empiezan por `/` o `!` se deben escribir en Terminal.
- **Cuadros de diálogo.** La aprobación de comandos o archivos nuevos y las preguntas con opciones se muestran como [formularios](#answer-questions-and-permission-requests-in-chat) si la transcripción contiene exactamente una solicitud que coincide. En una solicitud de permiso debe coincidir cada carácter; el formulario añade lo que el diálogo omite: la carpeta del comando y, para un archivo nuevo, que sustituirá a uno que ya exista por entonces. Los comandos que salen del sandbox o se quedan en segundo plano y las llamadas cuyos argumentos GladTerm desconoce se abren en el aviso original, igual que los demás cuadros de diálogo. Mientras un subagente espera una aprobación, Antigravity mantiene su propio aviso. El chat indica entonces que hace falta una aprobación y no envía mensajes hasta que respondas a la solicitud en el aviso original o en la terminal.

El estado procede del propio [informe OSC 7501](#status-of-agents-without-events) del programa. GladTerm se desarrolló con las pantallas de la versión 1.6.4. En macOS y Windows no hay una forma sencilla de saber qué conversación mantiene un proceso, por lo que allí `agy` no dispone de chat para su terminal. Una conversación [mediante ACP](acp-agents.md) es independiente en todos los sistemas.

### Atajos de Bash y Zsh

El [script auxiliar](../shell/gladterm-chat.sh) se carga después de los ajustes del shell y define funciones para Claude Code, Codex y OpenCode. Bash lee tu .bashrc. Zsh instala el script auxiliar en el primer prompt. GladTerm no modifica tus archivos de configuración ocultos ni PATH.

- Los alias sencillos como `alias cc=claude` y `alias cx=codex` usan los atajos. Un alias o función existente con el nombre `claude`, `codex` u `opencode` tiene prioridad. Un programa envoltorio que invoque el nombre sin ruta puede llamar a su vez al atajo.
- Codex también usa el mismo flujo de eventos privado que **Nueva sesión de Codex** cuando solo le pasas opciones interactivas de modelo, sandbox, aprobación o búsqueda. Las opciones admitidas son `-m`/`--model`, `-s`/`--sandbox`, `-a`/`--ask-for-approval`, `--search`, `--yolo` y `--dangerously-bypass-approvals-and-sandbox`. GladTerm pasa tus opciones a la TUI sin modificarlas. Las dos últimas desactivan las medidas de protección de Codex y nunca se añaden automáticamente. `codex resume` y `codex resume ID`, sin más argumentos, funcionan del mismo modo. Cuando Codex termina, la terminal normalmente muestra el comando para continuar la conversación.
- OpenCode dispone de [chat](#opencode-in-chat) sin argumentos o con `--continue`, `--session`, `--prompt` y `--auto`. Sus subcomandos y demás opciones funcionan normalmente.
- Los demás argumentos, las tuberías, las redirecciones y los scripts no interactivos conservan su comportamiento original. Usa `command claude`, `command codex` o `command opencode` para ejecutarlos directamente. Si falla el inicio, comprueba el error en Terminal antes de volver a intentarlo.
- Define `GLADTERM_CHAT_SHORTCUTS=0` antes de abrir la aplicación de escritorio para desactivar esta función. Los comandos explícitos, los lanzamientos remotos o desvinculados y los programas de inicio de PTY personalizados omiten la configuración automática. Después de conectar un shell local a otro host, usa `command` para omitir el atajo en ese shell existente.
- Usa un servicio y un shell de la misma versión. Un shell creado antes de actualizar el servicio carece de la variable de entorno del socket. Inicia un shell nuevo en el servicio actualizado. Deja abierto el trabajo existente hasta que estés listo para terminar esas sesiones.

### Iniciar desde el escritorio

Ejecuta `gladterm open`. Pasa el puntero sobre **+** para [elegir una pestaña o una división](guide/workspace.md#launch-a-tab-or-split). Elige **Nueva pestaña** (la opción por defecto), una dirección de división o **Nueva ventana** en la parte inferior. GladTerm oculta los programas que faltan. La primera fila comienza por **Terminal**, seguido de **Claude Code**, **Codex**, **Antigravity** (`agy`) y **OpenCode**. Pulsa **Esc** para cancelar antes de iniciar.

Cada agente tiene un solo icono, aunque su programa de terminal y su adaptador ACP sean programas distintos, como `amp` y `amp-acp`. Un pequeño distintivo **ACP** en el icono significa que un clic abre el chat mediante ACP.

| Instalado | Clic | Clic derecho |
|---|---|---|
| El programa de terminal de uno de los [22 agentes con reglas de pantalla](#status-of-agents-without-events) | El programa original en una terminal. Claude Code, Codex, OpenCode y, en Linux, Antigravity también disponen del chat de la misma sesión | Por ejemplo, **Codex TUI** |
| Además, un [comando ACP](acp-agents.md) de uno de ellos | Lo mismo | Por ejemplo, **OpenCode TUI** u **OpenCode ACP** |
| Solo un comando ACP o un agente sin reglas de pantalla | Una conversación nueva en el chat mediante ACP | Por ejemplo, **goose ACP** |

El programa de terminal se inicia con los argumentos que hayas definido en [Ajustes](#choose-and-change-agents), ninguno por defecto. GladTerm no modifica los archivos de configuración del agente. No se ejecuta ningún shell ni antes ni después. La pestaña muestra el nombre y el icono del agente. Al salir el programa, el panel conserva la última pantalla. La información emergente indica qué se ejecuta al hacer clic. La paleta de comandos enumera las mismas opciones, por ejemplo, **OpenCode TUI**. **Nueva sesión de OpenCode** sigue abriendo allí el chat mediante ACP.

Los comandos conservan su significado. `gladterm agent start NAME` y `--agent NAME` usan ACP con los agentes que lo admiten, ya que el chat puede recibir mensajes. Inician en una terminal Hermes, Letta, Maki y otros agentes sin comando ACP. Para iniciar otro programa de terminal, usa `gladterm tab new -- agy`.

#### Elegir y cambiar agentes

**Ajustes → Agentes** tiene dos pestañas. **TUI** enumera los programas que se inician en una terminal y **ACP** los comandos para el [chat mediante ACP](acp-agents.md#custom-acp-launchers). Los agentes instalados aparecen primero junto con su comando. Los otros están en **No instalados**. GladTerm solo busca los ejecutables y no ejecuta ninguno.

- **Mostrar u ocultar.** Todos los agentes instalados aparecen en el menú **+** y en la paleta de comandos hasta que desactives su interruptor. Con TUI y ACP activados, ambos comparten un icono. Un agente oculto sigue funcionando por su nombre, por ejemplo, con `gladterm agent start`. Sus sesiones en ejecución, pestañas guardadas y atajos se conservan, igual que el chat y el estado cuando escribes su comando en un shell.
- **Cambiar.** Selecciona un agente para editar su nombre, programa, argumentos o icono. **Editado** lo identifica en la lista. GladTerm solo guarda las diferencias; el resto se adapta a las versiones posteriores. **Restablecer** recupera la entrada integrada y deja intacto su interruptor.
- **Añadir uno propio.** **Crear** añade otra entrada, por ejemplo, **Claude Opus** con el programa `claude` y los argumentos `--model opus`. GladTerm reconoce un programa por su nombre de archivo. Si es uno de los [22 agentes con reglas de pantalla](#status-of-agents-without-events), la entrada tiene el mismo chat y estado. Los demás programas solo tienen una terminal. **Eliminar** borra tu entrada.
- **Argumentos.** Se aplican al iniciar el agente desde GladTerm. Las opciones de modelo, permisos y ajustes similares también se aplican cuando [continúa esa conversación después de reiniciar](#continuing-after-a-restart). GladTerm define por su cuenta `--settings` de Claude Code y `--remote` de Codex para el chat, por lo que el formulario los rechaza. Advierte sobre las opciones con las que el agente ejecuta comandos sin preguntar, como `--yolo` de Codex o `--always-approve` de Grok. Solo se tienen en cuenta las opciones verificadas para la interfaz de terminal del agente; un programa que GladTerm no conoce no genera ese aviso. Una entrada que hayas añadido tú mismo lo genera si su programa es conocido, como `claude`. OpenCode tiene chat únicamente con `--auto`, `--continue`, `--session`, `--prompt` y una carpeta.

**Ctrl+Shift+A** abre Claude Code en una pestaña nueva y **Ctrl+Shift+D** abre Codex. Pulsa **Ctrl+PageUp** para volver a la pestaña original. Estos lanzadores de agentes requieren una sesión local y no están disponibles con un `--socket` explícito.

Estos atajos del escritorio heredan el [directorio actual](guide/workspace.md#launch-a-tab-or-split) del programa de la sesión seleccionada si está disponible. Ejecuta `gladterm agent start claude` desde un shell para usar explícitamente el directorio de ese shell. Los procesos existentes, el historial del chat y los borradores permanecen en la pestaña original. Una ventana nueva puede volver a vincularse a una sesión gestionada existente. Actualizar los archivos del programa deja intactos el servicio en ejecución y sus sesiones.

Si añades [hooks para enviar y mostrar mensajes](worker.md#add-lua-hooks-to-built-in-chat), tendrás que confirmar por segunda vez las entradas que se hayan reescrito.

### Leer y escribir en el chat

Haz clic en el encabezado de un mensaje o herramienta para plegar o volver a desplegar su contenido. Elige **Origen** en un mensaje con Markdown para inspeccionarlo, en una respuesta después de aplicar los hooks de visualización, y luego **Vista previa** para volver al texto renderizado. Las acciones **Copiar** y **Citar** del mensaje utilizan todo el mensaje con su Markdown intacto. Para seleccionar texto, arrastra sobre él o haz clic al principio y **Shift+click** al final. Entonces aparece **Citar** debajo del cuadro de entrada, que coloca allí el texto seleccionado. La selección se mantiene mientras se amplía una respuesta debajo. Al copiarla se utiliza el texto visible de la vista actual. Si seleccionas varios mensajes, cada uno comienza por **Tú:** o el nombre del agente. Si solo seleccionas texto de un mensaje, se copia tal cual. **Copiar código** copia únicamente el contenido de un bloque de código delimitado.

En las líneas de estado situadas debajo del cuadro de entrada de mensajes, arrastra para seleccionar texto, haz doble clic en una palabra o triple clic para seleccionar una fila completa, incluido el texto oculto por puntos suspensivos.

Los botones de los mensajes también funcionan sin ratón. Pulsa **Ctrl+Alt+J** dos veces, ve a los mensajes con **Tab** y pulsa **Enter**. **Ctrl+Shift+E** también lleva el foco del teclado a los mensajes cuando pliega el cuadro de entrada. Una línea a la izquierda marca el mensaje actual y un anillo marca el botón actual.

- **↑** y **↓** van al mensaje anterior o siguiente.
- **Tab**, **Shift+Tab**, **←** y **→** recorren los botones y enlaces del mensaje, desde su encabezado hasta el final y vuelta a empezar. El chat se desplaza hasta cada uno. Mientras haya un botón actual, la salida nueva no mueve ni el teclado ni el texto.
- **Enter** o **Space** pulsa el botón. Si te habías desplazado lejos de él, la primera pulsación solo lo vuelve a mostrar. **Citar** te lleva al cuadro de entrada, desde donde sigues enviando el mensaje tú.
- **Menu** o **Shift+F10** abre el menú del enlace actual y del texto seleccionado.
- **Esc** vuelve de un botón a su mensaje y de ahí al cuadro de entrada, si está abierto. El chat vuelve al final si estaba allí antes del primer botón y no te has desplazado a otra parte. Después de un clic en el texto, o cuando un formulario, una solicitud o el aviso original se cierra mientras lo usas, **Esc** no hace nada hasta que una de estas teclas marque un mensaje.
- El texto que escribas mientras los mensajes tienen el foco del teclado va al cuadro de entrada, por ejemplo, después de hacer clic en una respuesta. No ocurre así después de cerrarse un formulario, una solicitud o el aviso original. Las teclas que llegan tarde no deben cambiar tu borrador, así que antes haz clic o pulsa una de las teclas anteriores.

Estas teclas nunca envían un mensaje ni responden a una solicitud de permiso o a una pregunta.

Claude Code registra también los resultados de tareas en segundo plano y el resumen de una conversación compactada como si los hubieras enviado tú. El chat pliega cada uno en una sola línea, como *El agente «Review» ha terminado*. Haz clic en ella para leer el comienzo. En una sesión de Claude Code iniciada por GladTerm solo se muestra esa línea y *Contexto compactado* en lugar del resumen. Si pegas allí una notificación completa de tarea como mensaje propio, también se pliega. Las líneas plegadas no se copian.

Codex puede recibir un mensaje mientras trabaja y también puede trabajar sin uno, por ejemplo, después de `/compact` o `/review`. El chat muestra **Tú** solo para los mensajes que alguien haya escrito.

Haz clic en el estado junto al nombre del agente para ver cómo recibe GladTerm los eventos y si el agente puede aceptar entradas. El distintivo **SSH** identifica las sesiones remotas. En un panel estrecho, el nombre del host permanece en la barra de estado inferior.

### Seguir lo que hace el agente

En Claude Code, Codex, OpenCode y Antigravity, el chat muestra una serie de llamadas a herramientas en una sola línea, de forma similar al programa original.

- Mientras el agente trabaja, la línea indica qué está haciendo, por ejemplo, *Leyendo los resultados de las pruebas…*. Puede ser una actualización de progreso del propio agente o la descripción, el comando o la ruta de su última llamada.
- Cuando pasa a otra tarea, la línea se convierte en un resumen numérico, por ejemplo, *Ejecutó 3 comandos, leyó 2 archivos, inició 1 agente*. Las ediciones añaden el número de líneas añadidas y eliminadas, si se conoce. Si solo hay una llamada, conserva su propia línea.
- Haz clic en la línea para enumerar las llamadas. Cada una tiene su nombre y su descripción, comando o ruta. Los textos largos se abrevian. La salida permanece en el programa original.
- En una sesión de este equipo, la lista de una serie de llamadas que incluye una edición aparece abierta desde el principio, y los cambios de hasta 40 líneas se muestran debajo de su edición. Haz clic en la edición para mostrar cambios más largos, hasta 120 líneas, u ocultar los cortos. El chat conserva tu elección. Lee los cambios de lo que el propio programa conserva. OpenCode y Antigravity no conservan lo que contenía un archivo antes de sobrescribirlo, así que el chat no puede mostrar ese cambio.
- Las llamadas fallidas se señalan con un aviso, se cuentan en el título y se muestran en rojo en la lista. En Claude Code también se muestra la primera línea del error. Una llamada que no permitiste indica **Rechazado** y se cuenta aparte.
- Tus respuestas a las preguntas de un agente aparecen debajo de la pregunta.

La lista incluye todas las llamadas que el chat [todavía conserva](#long-conversations-and-search). Las solicitudes de permiso de un subagente aparecen bajo **Agente** y no se incluyen en el recuento. Los planes de Codex se muestran como listas de comprobación. Los planes que Claude Code te pide aprobar aparecen debajo de su llamada. *Interrumpido*, *Fallido* o el error del agente indican dónde acabó un turno antes de tiempo.

Para una sesión gestionada de Claude Code en otro equipo, el chat muestra los nombres y los recuentos de llamadas, sin descripciones. Codex también muestra allí la mayoría de los detalles. Las sesiones ACP y los adaptadores Lua conservan una tarjeta por llamada. Para un agente ACP, la tarjeta muestra el comando, las rutas o el título que comunica el agente.

Después de desplazarte hacia arriba a respuestas anteriores, haz clic en **↓ Más reciente** en la parte superior del área de mensajes para regresar a la respuesta más reciente. En los paneles estrechos solo aparece **↓**. Pulsa **Shift+Enter** para insertar un salto de línea. El cuadro de entrada crece a medida que el texto ocupa más líneas y puedes desplazarte dentro de él para leer borradores largos. Editar un borrador no cambia el número de filas y columnas del PTY original. Si el envío se detiene, lee el motivo junto al cuadro de entrada y pulsa después **F6** para ver el programa original o los diagnósticos.

### Estado de agentes sin eventos

Sesiones, las [notificaciones](guide/workspace.md#read-notifications) y `gladterm list --details` indican si un agente está trabajando, te espera o está listo. Tiene prioridad la primera fuente que dé una respuesta.

1. Eventos de los hooks de Claude Code, Codex, OpenCode, ACP o un adaptador Lua. Las sesiones que tienen una de estas fuentes no usan nunca la pantalla, ni siquiera cuando su estado es desconocido.
2. Un estado que comunica el propio programa mediante OSC 7501.
3. Reglas que reconocen lo que muestra el agente en pantalla, en el título de la ventana o como progreso.
4. En cualquier otro caso, el estado es **Desconocido**.

Las reglas abarcan Amp, Antigravity, Claude Code, Cline, Codex, Cursor, Devin, Droid, Gemini, GitHub Copilot, Grok, Hermes, Kilo, Kimi, Kiro, Letta, Maki, Muse, OpenCode, Pi, Qoder y Qwen Code. Proceden de [herdr](https://github.com/herdrdev/herdr), con algunas [ampliaciones](../src/rules). GladTerm lee las filas del extremo actual de la terminal, incluso mientras retrocedes por el historial.

- El estado se utiliza solo para la visualización y las notificaciones. Nunca envía ni aprueba ni permite nada, y el chat lo ignora.
- El estado **Listo** obtenido de la pantalla significa que hay un prompt visible. No demuestra que el trabajo haya terminado.
- Las reglas pueden no reconocer una nueva versión de un agente. Algunos agentes, como OpenCode, Pi, Qoder, Droid, Kimi, Cursor y GitHub Copilot, no tienen una regla para el prompt inactivo. Cuando el programa no informa él mismo de su estado, vuelven a **Desconocido** después de un turno y no notifican su finalización.
- Claude Code y Codex se probaron con grabaciones de los prompts de las versiones 2.1.353 y 0.179.0.
- El 30 de diciembre de 2026 se [iniciaron con sus programas reales](../.github/workflows/agents-trial.yml) otros dieciséis agentes, cada uno en un directorio personal nuevo y sin cuenta: Amp 0.0.1798632045, Cline 3.0.77, GitHub Copilot 1.0.129, Cursor 2026.12.29, Devin 3000.18.13, Droid 1.42.0, Gemini CLI 0.74.1, Hermes 1.1.2, Kilo 7.11.3, Kimi 2.12.0, Kiro 3.14.0, Letta 0.34.130, Maki 0.8.3, Muse 1.5.5, Pi 1.12.0 y Qwen Code 0.35.0. GladTerm los reconoció todos. Cline, Copilot, Gemini CLI, Hermes, Kilo, Kimi, Letta, Maki, Muse, Pi y Qwen Code también completaron un turno con un modelo de prueba en el mismo equipo.
- Copilot, Hermes, Kimi, Maki, Muse, Pi y Qwen Code informan ellos mismos de su estado. Copilot dice que está listo incluso mientras pregunta si confías en la carpeta.
- Amp, Cursor, Devin, Droid y Kiro piden primero que inicies sesión. Su estado sigue siendo **Desconocido** en esa pantalla, y nadie lo ha probado después de iniciar sesión. Sus reglas, y las de Antigravity, Grok y Qoder, se probaron solo con pantallas escritas a partir de los textos de las reglas.

**Agentes que solo tienen nombre.** Los demás agentes del menú Nuevo se abren en el chat mediante ACP. En Sesiones aparecen con su nombre e icono cuando inicias tú mismo su programa de terminal. No tienen reglas de pantalla, por lo que su estado permanece en **Desconocido** a menos que el programa lo comunique mediante OSC 7501. Al iniciarlos mediante ACP, proporcionan su estado completo mediante eventos.

- Por nombre de programa: Auggie (`auggie`), Autohand Code (`autohand`), CodeBuddy Code (`codebuddy`), crow-cli (`crow-cli`, `crow-agent`), DeepAgents (`deepagents-code`), DimCode (`dimcode`), fast-agent (`fast-agent`), Freehand (`freehand`), GitLab Duo (`duo-linux-x64`), Junie (`junie`), Kimchi (`kimchi`), Minion Code (`minion-code`), Poolside (`pool-linux-amd64`), siGit Code (`sigit`), Stakpak (`stakpak`) y VT Code (`vtcode`).
- Solo cuando la ruta de instalación lo demuestra, porque otros programas comparten el nombre: Bob (`bob`), Dirac (`dirac`), DeepSeek Harness (`dsh`), GitLab Duo (`duo`), Nova (`nova`), MiniMax Code y Minion Code (`mcode`), Mistral Vibe (`vibe`), nombres cortos como `ah`, `cbc`, `dcode` y `dim`, Cortex Code (`cortex`) desde su propio instalador y goose (`goose`) desde Homebrew.
- No reconocidos: `pool`, `duo` y `goose` instalados desde sus scripts de instalación, que solo dejan un nombre compartido en `~/.local/bin`. Harn es un lenguaje de programación, y Corust Agent y GLM Agent solo ofrecen un adaptador ACP.

Los nombres proceden de los paquetes y la documentación de cada proyecto. Ninguno de estos programas se inició para una prueba.

El servicio lee las pantallas; por tanto, un servicio iniciado antes de una actualización necesita primero un [reinicio](guide/README.md#restart-after-an-update).

**Averigua el motivo.** Ejecuta `gladterm explain ID` para ver el agente, la fuente y la regla junto con su archivo. Añade `--screen` para imprimir el texto que leen las reglas. Puede incluir tu conversación, por lo que debes revisarlo antes de compartirlo.

**Usa tus propias reglas.** Crea `~/.config/gladterm/agent-rules/NAME.toml` en el host que ejecuta la sesión. `explain` imprime la ruta exacta como `user_file`. El formato es el mismo que el de los [archivos incluidos](../vendor/herdr). Una regla con el mismo identificador que una existente la sustituye. Un identificador nuevo añade una regla. Decide la regla coincidente con mayor prioridad.

```toml
id = "opencode"

[[rules]]
id = "my_idle_prompt"
state = "idle"
priority = 10
region = "bottom_non_empty_lines(5)"
contains = ["ask anything"]
```

Los estados son `working`, `blocked`, `idle` y `unknown`. Guardar el archivo surte efecto en el siguiente cambio de pantalla. Se ignora por completo un archivo no válido y `explain` muestra el error en `warning`. Un archivo admite un máximo de 128 reglas, contando las incluidas.

**Actualizar las reglas incluidas.** Un [flujo de trabajo semanal](../.github/workflows/agent-rules.yml) ejecuta [update_agent_rules.py](../scripts/update_agent_rules.py), prueba los archivos nuevos y los propone como una solicitud de cambios (pull request). Falla si necesitan una versión más reciente del motor.

### Leer y copiar tablas

El chat compone tablas Markdown de hasta ocho columnas. Las direcciones web sin formato, los enlaces en línea, las referencias a archivos y el código en línea pueden aparecer en la misma fila. Las columnas se reparten el ancho disponible según su contenido. Un enlace en línea muestra su destino al lado de su etiqueta para que puedas comprobar adónde lleva.

Arrastra por las celdas y copia la selección para pegar texto separado por tabulaciones en una hoja de cálculo. El botón **Copiar** del mensaje conserva el código fuente Markdown, incluido el separador del encabezado. Las filas que aún se están recibiendo y una tabla con formatos no admitidos, como imágenes, muestran su código fuente Markdown. Dentro de una celda, `<br>` comienza una línea nueva, que se copia como un espacio. Las demás etiquetas HTML se muestran como texto.

### Abrir enlaces y archivos

Haz clic en una dirección HTTP o HTTPS visible en el chat para abrirla en tu navegador por defecto. Si prefieres copiar la dirección, haz clic derecho en ella y elige **Copiar enlace**, o **Copiar ruta** si es un archivo. El icono de copia del encabezado del código copia el bloque sin sus delimitadores.

Al hacer clic en un nombre de archivo, este se abre en el Editor. Si se trata de un archivo comprimido como `backup.zip`, se selecciona en Archivos.

Para sesiones locales, haz clic en una ruta como `./src/main.rs:12:3` o `~/notes.md#L7` para localizarla en Archivos y abrirla en el Editor. Los directorios solo se abren en Archivos. Las rutas relativas parten de la carpeta del programa o de la conversación. Se detectan las rutas a partir del texto, por lo que es posible que no se reconozcan los nombres ambiguos. Una dirección `file://` de este equipo, como `file:///tmp/report.html`, funciona igual que su ruta. Si indica otro equipo, no es un enlace. GladTerm comprueba el destino solo cuando haces clic. Las rutas remotas nunca se abren como archivos locales.

### Responder a preguntas y solicitudes de permiso en el chat

Cuando Claude Code o Codex hace una pregunta, quiere que apruebes un plan o solicita permiso, el chat muestra su cuadro de diálogo como formulario encima de tu borrador. Esto funciona tanto en sesiones locales del lanzador como con un agente que hayas iniciado en un shell. Las preguntas de [Antigravity](#antigravity-in-its-terminal) y sus solicitudes de aprobación de un comando o archivo nuevo aparecen igual. Haz clic en una opción o pulsa **Tab** en el área de redacción para llegar al formulario. El borrador permanece intacto. Si hay una sugerencia de autocompletado visible, **Tab** la acepta primero.

| Tecla | En el formulario |
| --- | --- |
| Arriba, Abajo | Desplazarse entre las opciones |
| Espacio o un número | Elegir o marcar una casilla |
| Intro | Elegir la fila marcada, o confirmar si ya está elegida. Con casillas, confirmar. |
| Izquierda, Derecha | Ir a la pregunta anterior o siguiente |
| PageUp, PageDown | Desplazar el plan o la solicitud |
| Ctrl+Enter | Aprobar el plan con el texto que hayas escrito, si el programa ofrece esa opción |
| Esc | Salir del campo de texto o cancelar el diálogo |
| Tab | Volver al borrador |

Una pregunta, una solicitud de permiso o una página que abre el programa no acepta teclas durante su primer medio segundo, tampoco en el aviso original. Así, una tecla pensada para otra cosa no puede responderla, y una tecla mantenida solo cuenta después de soltarla. Los clics cuentan al instante. En el aviso original, el medio segundo empieza cuando el programa notifica su cuadro de diálogo, lo que puede ocurrir un momento después de que lo veas.

Las respuestas que elijas permanecen en el formulario hasta que las confirmes. GladTerm navega entonces por el cuadro de diálogo original tecla a tecla, comprobando después de cada pulsación si la pantalla presenta el cambio esperado. Si no es así, GladTerm se detiene, explica el motivo y muestra el aviso original. Nunca repite una pulsación. Tus respuestas se conservan también mientras consultas Terminal, otra pestaña o el aviso original, hasta que el cuadro de diálogo termina. Si hay varias preguntas, al hacer clic en una pestaña GladTerm lleva el cuadro de diálogo original a esa pregunta. La última página enumera tus respuestas antes de enviarlas. Si has cambiado alguna respuesta sin confirmarla, GladTerm indica la pregunta en vez de enviarla. Una vez que Claude continúa, una tarjeta de la conversación muestra cada pregunta con tu respuesta. Codex no tiene una página con todas las respuestas. **Enviar**, en su última pregunta, las envía.

Una solicitud de permiso muestra el comando, el cambio, la dirección o la llamada a la herramienta completos, con los motivos y observaciones del programa. Si GladTerm no puede hacerla coincidir exactamente con la pantalla, ves el aviso original en su lugar. No se elige nada de antemano, y una advertencia señala las opciones que permiten más que esta única acción. Las opciones mantienen el texto del programa, incluidos los atajos que solo funcionan en su propio diálogo.

- **No.** En Claude Code, el texto bajo **No** indica a Claude qué hacer en su lugar. Codex no ofrece ese campo. Después de **No**, espera tu siguiente mensaje.
- **Varias solicitudes.** Si Claude cuenta varias solicitudes en espera, el formulario muestra el puesto de esta, por ejemplo, **1/3**. Las solicitudes nuevas no afectan a tu respuesta.
- **Cambios.** En un cambio de archivo de Claude Code, `...` marca las líneas que Claude Code no muestra entre los cambios o en cualquiera de los extremos de un archivo sobrescrito.
- **Directorio de trabajo.** En Codex, el formulario también indica el directorio de trabajo, que su cuadro de diálogo omite.

GladTerm compara el cuadro de diálogo en pantalla con lo que registró el programa sobre la llamada pendiente, y debe coincidir cada carácter. El aviso original aparece también en estos casos:

- El diálogo omite una parte obligatoria del cambio.
- La llamada a una herramienta contiene campos que el diálogo no menciona.
- El texto contiene caracteres que una terminal oculta.
- Una ventana estrecha oculta el puesto de la solicitud de un subagente. El formulario vuelve con tu texto cuando la ventana vuelve a ser ancha.
- Hay dos llamadas pendientes iguales y Claude no muestra ningún puesto. Una llamada que Claude no llegó a terminar deja de contar en cuanto envías tu siguiente mensaje.

En un formulario de Antigravity, las opciones que permiten más que esa única llamada tienen el color de advertencia. Para escribir tu propia respuesta a su pregunta o cambiar un comando, usa el aviso original. Al cancelar una aprobación, se elige su última opción, **No**.

Una solicitud de aprobación de plan de Claude muestra el plan de `plans` en la carpeta de configuración de Claude, pero solo el archivo que indica el diálogo. Si el nombre del archivo termina con un ID de sesión, debe ser el de esta sesión. Si una ventana estrecha corta la ruta, solo se admite un nombre de archivo que contenga el ID de esta sesión. De lo contrario, el cuadro de diálogo permanece en el aviso original. No se elige nada de antemano, y la opción que desactiva todas las solicitudes de permiso posteriores lleva un aviso. El texto bajo la última opción se envía a Claude como comentario y rechaza el plan. Si has escrito texto, **Aprobar con estos comentarios** puede aprobar el plan en su lugar. No se ofrece mientras el diálogo incluye la opción de no volver a preguntar. Los planes con HTML, metadatos iniciales, notas al pie, definiciones de enlaces, anotaciones junto al lenguaje de un bloque de código o celdas sobrantes en las tablas aparecen como texto fuente, porque la vista previa omitiría partes del contenido. GladTerm vuelve a leer el archivo antes de enviar una respuesta y te pide revisar el plan si ha cambiado.

GladTerm obtiene el formulario de la pantalla en directo y solo admite las disposiciones que conoce, basadas en Claude Code 2.1.358, Codex 0.180.0 y Antigravity 1.6.4. Las siguientes situaciones se mantienen en el aviso original:

- Un cuadro de diálogo que no cabe en la terminal y texto que ya se había escrito antes de que el chat viera el diálogo
- Solicitudes de permiso y planes por SSH, y todos los formularios de Codex por SSH
- En Claude Code, una edición de varios lugares que no se ven todos a la vez, una herramienta MCP con una descripción abreviada, la misma solicitud de dos agentes en carpetas distintas o con un argumento que no muestra el diálogo, y un comando que sale del sandbox
- En Antigravity, un comando que sale del sandbox, un archivo que contiene tabulaciones, dos solicitudes iguales a la vez y argumentos que GladTerm no conoce
- En Codex, un comando con tabulaciones o con un shell inusual que su diálogo no identifica, el acceso a un solo host, cambios de más de 500 líneas, una herramienta MCP con más de tres argumentos, un formulario de un servidor MCP y la pregunta sobre enviar sin todas las respuestas. En Windows, los shells habituales son Windows PowerShell y un PowerShell situado en `C:\Program Files\PowerShell`, no uno de Microsoft Store.
- En Windows, una solicitud de Claude Code relativa a su herramienta PowerShell. Su herramienta Bash sí tiene formulario.

**Línea de entrada original** en el encabezado abre el propio cuadro de diálogo en cualquier momento.

### Usar la línea de entrada original dentro del chat

En Claude Code y Codex, **Línea de entrada original** aparece en el encabezado del chat cuando el área de entrada nativa está visible. Elígela para escribir directamente en la CLI en ejecución. GladTerm muestra la parte de su terminal alrededor del cursor. Arrastra el separador para ajustar la altura o haz doble clic en él para restablecerla. Elige **Mostrar el área de redacción** para volver al borrador local, o pulsa **F6** para acceder a la terminal completa. Ambas vistas conservan el mismo PTY y proceso.

Cuando un borrador, un prompt bloqueado o una solicitud de permiso impiden el envío, la línea de entrada original puede aparecer encima de tu borrador como vista previa. Haz clic dentro de la vista previa para dar el foco de teclado a la CLI. Abrir la vista previa nunca envía texto ni acepta solicitudes. Usa **F6** si la vista previa corta parte de una decisión.

### Cuando hay borradores tanto en la terminal como en el chat

El chat pausa el envío cuando el cuadro de entrada original de Claude Code o Codex contiene texto. Si GladTerm reconoce una sola línea de entrada con el cursor al final, la barra superior muestra **Borrador en la terminal** y aparece una vista previa encima del cuadro de entrada del chat.

1. Para combinar ambos borradores en el chat, haz clic en **Añadir al chat**. GladTerm añade el texto visible en una nueva línea sin sustituir la selección ni usar el portapapeles. Comprueba la entrada original y el programa en primer plano, y envía **Ctrl+U** una vez para borrar esa línea. Si la línea ya aparece en el chat, GladTerm omite la importación.
2. Elige **Editar en la terminal** para seguir editando el original. Si la terminal cambió o la CLI ignoró **Ctrl+U**, la copia permanece en el chat. Pulsa **F6** para comprobar y borrar el original antes de enviar.
3. Comprueba que el botón de envío esté activo, revisa el borrador y pulsa **Intro**. Cambiar de vista o importar texto nunca envía un mensaje. Guarda los borradores del chat que quieras conservar antes de cerrar la ventana.

Si el cursor está en otra posición, la entrada abarca varias líneas, el texto tiene estilos o se ha plegado un bloque pegado, es posible que GladTerm no pueda reconstruir la entrada completa. Pulsa F6 y ocúpate de ella en el programa original. La vista previa muestra solo el texto visible. No puede recuperar los adjuntos ni partes ocultas de contenido pegado. El tema, la versión y el modo de visualización del programa también pueden afectar al reconocimiento del prompt por parte de GladTerm.

### Desarrollar GladTerm dentro de GladTerm

Después de instalarlo con `scripts/install.sh`, `~/.local/bin/gladterm` apunta a una copia independiente en `~/.local/lib/gladterm/`. Ejecuta `./gladterm` en el repositorio para utilizar la compilación de desarrollo. Recompilar deja intactos los archivos instalados. Las dos compilaciones se conectan por defecto al mismo servicio; por eso debes utilizar el socket independiente que se describe más abajo para probar cambios del servicio. Usa `./gladterm` tanto para el programa que se prueba como para el lanzador.

Elige **Mantener en ejecución** al cerrar la ventana para dejar en ejecución el PTY original. Encuéntralo con `gladterm list` y vuelve a vincularte mediante `gladterm attach ID`. Para reanudar una conversación guardada después de que termine el proceso de Codex original, ejecuta `gladterm open -- codex resume` con el mismo usuario y en el mismo directorio del proyecto. Puedes añadir un ID de sesión específico. [Codex gestiona su propio historial de conversaciones](https://learn.chatgpt.com/docs/codex/cli). Este comando abre una terminal normal. Ocúpate por separado del entorno, los borradores sin enviar y el estado del proceso. Deja que la sesión original termine su trabajo para que no haya dos clientes modificando el mismo proyecto a la vez.

### Probar una versión nueva manteniendo en ejecución el servicio antiguo

Si `gladterm list` muestra sesiones que necesitas conservar, abre dos shells más en el mismo equipo. En el primero, inicia un servicio temporal independiente.

```bash
d=$(mktemp -d)
echo "$d/control"
gladterm --socket "$d/control" serve
```

En el segundo shell, sustituye la ruta de abajo por la ruta absoluta que se ha impreso arriba. Ejecuta el comando desde el directorio del proyecto y comprueba que puedes acceder al programa local y al archivo de eventos.

```bash
gladterm --socket /tmp/your-directory/control codex --cd "$PWD"
```

Puedes sustituir `codex` por `claude`. Una vez guardado todo el trabajo de la sesión temporal, pulsa Ctrl+C en el primer shell para detener el servicio temporal. Para pasar a la nueva versión para el uso diario, guarda tu trabajo y [reinicia el servicio](guide/README.md#restart-after-an-update). Esto termina todas las sesiones del servicio original. Los PTY existentes no se pueden trasladar entre servicios.

### Dejar que un agente use GladTerm

Un agente puede abrir pestañas, leer otras terminales e iniciar otros agentes con la [línea de comandos](cli.md#agents). Ejecuta `gladterm skill --install claude` o `gladterm skill --install codex` una vez para enseñarle los comandos. GladTerm [te pide permiso](cli.md#permissions-of-agents) antes de que un agente lea otras terminales, escriba en ellas, inicie programas o termine sesiones. Estas preguntas son distintas de las solicitudes de permiso del propio agente, que respondes en su terminal o chat.

## Continuar después de un reinicio

Una sesión de terminal termina cuando se detiene su servicio o se reinicia el equipo. GladTerm puede continuar la conversación del agente que se ejecutaba en ella. Vuelve a abrir la ventana principal. Cada panel de agente vuelve a su lugar en la [disposición guardada](guide/workspace.md#restore-a-window). La primera vez que se muestra su pestaña, GladTerm ejecuta el comando de reanudación del propio agente en la carpeta guardada. Las pestañas ocultas no inician nada. Sus títulos indican qué reanudarán, por ejemplo, **Reanudar Codex · project**.

| Agente | Continúa con | GladTerm obtiene el ID de |
|---|---|---|
| Claude Code | `claude --resume ID` | Los hooks de eventos del lanzador GladTerm o la lista de sesiones que conserva Claude Code para sus procesos en ejecución. Una sesión con un `CLAUDE_CONFIG_DIR` distinto del de la ventana no vuelve |
| Codex | `codex resume ID` | El servidor de aplicación que usa el lanzador GladTerm. Para Codex iniciado con `--no-daemon` en Linux o macOS, la transcripción que escribió en último lugar. En los demás casos, solo el ID de `codex resume ID`, también después de `/new` |
| OpenCode, si se inició con [chat](#opencode-in-chat) | `opencode --session ID` | La conexión del chat |
| Antigravity, en Linux | `agy --conversation ID` | El bloqueo de la conversación que muestra |
| [Agentes ACP](#continuing-a-saved-acp-conversation) | `gladterm run NAME --acp --resume ID` | La sesión ACP, si el agente puede cargar o reanudar sesiones |
| Pi y otros agentes conocidos que informan de ello | El comando comunicado | [OSC 7577](#programs-that-report-how-to-resume-them) |

Se puede continuar una conversación después de su primer mensaje. GladTerm guarda el agente, el ID de conversación, la carpeta y si se usó su lanzador. Nunca guarda instrucciones, respuestas ni las opciones que escribiste. Las opciones escritas por ti, como `--yolo`, un modelo o un perfil, no se repiten. GladTerm nunca envía un mensaje ni responde a una solicitud de permiso cuando continúa una conversación.

Una conversación que hayas iniciado desde el menú **+**, la paleta de comandos o `gladterm agent start` también recibe los argumentos actuales de su entrada en [Ajustes → Agentes](#choose-and-change-agents). Esto solo se aplica si todos ellos son opciones de la lista siguiente:

| Agente | Opciones que se repiten |
|---|---|
| Claude Code | `--model`, `--fallback-model`, `--effort`, `--system-prompt`, `--append-system-prompt`, `--disable-slash-commands`, `--permission-mode`, `--dangerously-skip-permissions`, `--allow-dangerously-skip-permissions`, `--add-dir`, `--allowedTools`, `--disallowedTools`, `--tools`, `--mcp-config`, `--strict-mcp-config`, `--setting-sources`, `--plugin-dir`, `--restricted`, `--safe-mode`, `--ax-screen-reader`, `--chrome`, `--no-chrome`, `--ide`, `--verbose` |
| Codex | `--model`, `--profile`, `--config`, `--strict-config`, `--enable`, `--disable`, `--sandbox`, `--ask-for-approval`, `--approve-for-me`, `--yolo`, `--dangerously-bypass-approvals-and-sandbox`, `--add-dir`, `--oss`, `--local-provider`, `--search`, `--no-alt-screen`, `--no-daemon` |
| OpenCode | `--auto` |
| Antigravity, en Linux | `--dangerously-skip-permissions` |

Con cualquier otro argumento, como una instrucción, `--continue` o `--worktree`, el agente continúa sin argumentos. De este modo, un reinicio nunca repite una instrucción ni abre otra conversación. Ocurre lo mismo si escribiste el comando en un shell, si se eliminó la entrada o si ahora ejecuta otro programa. Los agentes que hayas iniciado con `--detached` o que no habían recibido ningún mensaje antes de reiniciar también se reanudan sin sus argumentos. Si una conversación empezó con solicitudes de permiso y su entrada ahora las omite, continúa sin los argumentos, de modo que se siguen pidiendo los permisos.

Un agente ACP solo repite los argumentos de su entrada si se inició desde ella. De lo contrario, un agente integrado recibe sus argumentos originales. Para un agente que hayas añadido, GladTerm te pide primero que elijas **Continuar aquí**.

Mientras se ejecutan los agentes, la ventana principal guarda la disposición aproximadamente cada 15 segundos. Si se reinicia sin cerrar la ventana, se pierden como máximo los cambios más recientes. No vuelven las sesiones que hayas terminado tú mismo ni los agentes de los que ya hayas salido.

Si la sesión original sigue en ejecución, la ventana se vincula a ella. GladTerm no inicia un segundo proceso para una conversación que encuentra en otra pestaña, ventana o terminal local. Si no consigue determinarlo, no inicia nada por su cuenta. El panel lo indica y ofrece **Continuar aquí**. Cierra primero la conversación en cualquier otro lugar, porque dos programas pueden dañarla.

Un agente puede cambiar a otra conversación en su propia lista, por lo que su línea de comandos no basta. GladTerm busca estas señales:

- **Claude Code** enumera la conversación actual de cada proceso en ejecución. GladTerm solo pregunta si un Claude Code de la misma carpeta no aparece en esa lista, por ejemplo, si es de una versión anterior.
- **Codex** mantiene abiertos los archivos de las conversaciones que tiene abiertas. Las terminales de Codex normales pueden compartir un servidor en segundo plano, que mantiene abiertos esos archivos incluso después de que una terminal se cierre o cambie de conversación. GladTerm pregunta si este servidor tiene abierta la conversación mientras se ejecuta una terminal de Codex normal o si el panel guardado usaba el lanzador GladTerm, que inicia su propio servidor. También pregunta si un Codex en la misma carpeta no muestra indicios de su conversación.
- **Antigravity** bloquea en Linux la conversación que muestra. GladTerm solo pregunta si un Antigravity sin bloqueo tiene abiertos los archivos de esta conversación. No se reanudan las conversaciones de una carpeta de datos distinta de la habitual.
- **Agentes ACP**: se conocen si GladTerm los inició. GladTerm pregunta si el programa original del agente se está ejecutando en la misma carpeta, porque el programa no indica qué conversación está mostrando.
- Los **programas que comunican cómo reanudarlos** indican al servicio su conversación actual. GladTerm pregunta si el mismo programa se ejecuta en la misma carpeta sin informar de ello, por ejemplo, dentro de otra aplicación de terminal.

Si falta la carpeta o el programa, o si el agente comunica un error, el panel explica por qué. Soluciona la causa y elige **Reintentar** o pulsa **Intro**. **Abrir una shell** abre una pestaña independiente. El panel guardado permanece ahí hasta que lo cierres.

El agente reanudado se ejecuta directamente en el panel, incluso si al principio escribiste `claude`, `codex`, `opencode` o `agy` en un shell. El panel conserva la última pantalla cuando el agente termina. OpenCode se reanuda si se inició con [chat](#opencode-in-chat). En Linux, Antigravity se reanuda cuando su conversación ya tiene un mensaje, aunque hayas escrito `agy` a mano. No se reanudan los programas de terminal que no informan de cómo hacerlo, como Gemini CLI. Esto incluye los que se iniciaron desde el menú **+**. GladTerm no puede obtener su ID de conversación sin cambiar sus ajustes. Las sesiones de hosts SSH tampoco se restauran.

Para desactivar esta función, desmarca **Ajustes → Terminal → Inicio → Continuar las conversaciones de los agentes**.

### Programas que informan de cómo reanudarlos

Un programa puede indicar a su terminal cómo volver a iniciarlo mediante el [Program Resume Protocol](https://www.superlogical.com/rex/docs/build/program-resume), OSC 7577. Pi envía estos informes. GladTerm define `OSC7577_TOKEN` en una terminal que inicia directamente un agente de ese tipo, por ejemplo, desde el menú **+**, y solo acepta un informe si está firmado con ese token, tiene menos de un minuto e identifica un proceso en ejecución del mismo usuario en esa terminal. Un servicio que se ejecuta como root no define ningún token. La salida de un host remoto, un registro o una grabación reproducida no pueden crear un informe. El token nunca se guarda. Un agente cuyo comando escribas en un shell no recibe token ni se reanuda. Si Codex encuentra un token, oculta su programa y carpeta a GladTerm, y el chat no podría enviarle nada.

La disposición de ventanas almacena los argumentos y la carpeta comunicados. Se aplican las mismas reglas que a los demás agentes. GladTerm inicia directamente el programa con estos argumentos y nunca a través de un shell. Busca un nombre de programa sin ruta en el PATH de la aplicación de escritorio, por lo que no se ejecutan antes los archivos de inicio del shell. GladTerm solo utiliza los informes de los agentes conocidos por su lanzador, Claude Code, Codex y Pi. Ignora los informes de otros programas, como los editores. Un informe continúa sin necesidad de clic si nombra al agente por su nombre sin ruta o por la ruta con la que se inició su terminal, y solo tiene opciones que eligen la conversación, el modelo o cuánto razona, o argumentos con los que se inició la terminal. Con cualquier otra cosa, el panel muestra el comando y espera a que hagas clic en **Continuar aquí**.

## Iniciar Codex en un solo paso

[Instala GladTerm](guide/README.md#build-and-install). Los comandos siguientes usan una copia del repositorio. Con una copia instalada, escribe `gladterm` en lugar de `./gladterm`. Asegúrate de que el servicio encuentre el ejecutable original de `codex` en su PATH. Comprueba `codex app-server --help` y `codex --help` para ver si admiten sockets Unix con `--listen` y `--remote`, respectivamente. La versión probada fue 0.179.0. Ejecuta `./gladterm serve` en una terminal, salvo que ya haya un servicio de la misma versión en ejecución. En otra terminal, ejecuta uno de estos comandos.

```bash
./gladterm codex                  # Start in the caller's current working directory
./gladterm codex --cd ~/project   # Specify a project directory
```

1. Inicia sesión y confirma la confianza del proyecto en la CLI original de Codex. El chat se abre automáticamente cuando GladTerm detecta un prompt vacío. Pulsa **Intro** o haz clic en **Enviar** para enviar un mensaje normal. Usa **Shift+Enter** para un salto de línea y **Citar** para citar una respuesta. Usa los [comandos nativos](#native-commands-in-chat) para el selector de modelos y el modo shell. Responde a las solicitudes de aprobación y preguntas en el [formulario](#answer-questions-and-permission-requests-in-chat). Pulsa **F6** para los cuadros de diálogo sin formulario. Para cancelar, [detén el turno](#stop-a-turn-or-change-the-mode-in-chat) en el chat.
2. Al cerrar la ventana, elige **Mantener en ejecución**. Ejecuta `./gladterm attach ID` para volver a abrir esta sesión. También puedes añadir `--detach` al comando de inicio para imprimir únicamente el ID. Cuando vuelvas a vincularte con control, F6 seguirá mostrando las respuestas de esa sesión. El texto sin enviar del programa original permanece en él. Cerrar la ventana descarta el borrador local.
3. Para borrar el registro de eventos de la sesión, guarda tu trabajo en el programa, busca el ID con `./gladterm list` y ejecuta `./gladterm close ID`. Esto termina toda la sesión. Para salir únicamente de la vista de lectura, pulsa F6.

**Qué se guarda**

Cada PTY iniciado de esta forma tiene su propio servidor de aplicación local. Un directorio privado (0700) junto al socket de control contiene `app.sock` y `events.jsonl` en texto plano (0600). El registro contiene texto del asistente, estados, tipos e identificadores relacionados. Para cada llamada contiene también la línea que muestra el chat, recortada a 160 caracteres: el comando o los nombres de los archivos que lee, las rutas de archivos modificados con el número de líneas añadidas y eliminadas, una consulta de búsqueda, una ruta de imagen, el servidor y el nombre de la herramienta de una llamada MCP o la ruta de un agente nuevo. Si un comando falla, añade el código de salida. Conserva los pasos del plan actual con el mismo límite de longitud y hasta 320 caracteres de un error final o de una advertencia. Estas líneas pueden contener información sensible, como una contraseña incluida en un comando. El registro omite el texto de las instrucciones, la salida de comandos, el texto de los cambios, los argumentos y los errores de MCP, las tareas de los agentes y los detalles de aprobación, aunque las respuestas pueden repetir información sensible. En una sesión local, el chat lee el texto de tus mensajes del historial que conserva Codex, incluidos los escritos en la terminal o los enviados antes de volver a abrir la ventana, y lo guarda solo en memoria. Del mismo modo lee el motivo de una llamada MCP fallida, la tarea de un agente nuevo, tus respuestas a las preguntas y los cambios de las ediciones. Los mensajes anteriores a los últimos 4 MiB de ese historial y los de una sesión en otro equipo muestran **Enviado desde la terminal**, salvo que los haya enviado esta pestaña. Mientras Codex espera una respuesta, `requests.json` (0600) en el mismo directorio contiene la solicitud con su comando o cambios para el [formulario del chat](#answer-questions-and-permission-requests-in-chat). El observador elimina cada solicitud después de responderse y cada plan cuando comienza el siguiente turno. El registro continúa cuando cierras el chat o desvinculas la ventana. GladTerm conserva los [turnos recientes](#long-conversations-and-search) en un registro rotativo. Puedes seguir utilizando la pantalla original. Cerrar la sesión o detener el servicio normalmente elimina el directorio. Terminar el servicio por la fuerza puede dejar archivos. En Windows, cerrar sesión también puede dejarlos, y el siguiente inicio del servicio los elimina. Codex gestiona su propio historial y ajustes.

**Cuándo puedes enviar**

Para enviar se necesita un prompt vacío en la pantalla original y ninguna aprobación pendiente. GladTerm también comprueba qué programa está en primer plano y que no haya cambiado la pantalla entretanto. Después de enviar, espera el evento de turno del programa original. Si nunca llega, pulsa F6 para examinarlo primero. El cliente nunca vuelve a enviar automáticamente.

**Cuando se pausa la entrada**

Pulsa F6 para comprobar el cuadro de entrada original. Ocúpate primero de los borradores o aprobaciones que haya allí. Si el cuadro está vacío y GladTerm te pide comprobar `gladtermd`, es posible que siga ejecutándose un servicio anterior después de la actualización. [Reinícialo](guide/README.md#restart-after-an-update) cuando hayan terminado tus sesiones o [prueba la nueva versión en paralelo](#trying-a-new-version-while-keeping-the-old-daemon-running). F5 solo recarga la vista.

**Límites**

La aplicación de escritorio puede abrir eventos de sesiones gestionadas localmente o mediante el [selector de hosts SSH](remote.md#pick-up-a-running-claude-code-or-codex-session). Un `./gladterm open -- codex` normal se inicia sin observador y no puedes añadirle eventos en directo después. Las sesiones de solo lectura omiten el chat automático. En una pestaña SSH gestionada, usa F6 para leer la conversación. Cada sesión sigue una sola conversación a la vez y puede perder actualizaciones emitidas antes de la suscripción.

**Cambiar de conversación**

El chat sigue la conversación que muestra la terminal, también después de `/new`, `/clear`, `/fork`, `/resume` o de una elección en el Command Center de Codex. Un mensaje que espera en Codex permanece en su propia conversación. Los mensajes anteriores de una conversación reanudada o bifurcada están en la terminal y en la [búsqueda](#long-conversations-and-search). Una conversación que continúa en segundo plano no aparece en el chat. Cuando cambia el objetivo de una de esas conversaciones, a veces GladTerm no puede saber cuál muestra la terminal. El chat se detiene entonces con **La conversación cambió**. Continúa en la terminal. Después de `/new`, F6 vuelve a abrir el chat.

Si un subagente de Codex espera tu respuesta, el chat y la pestaña indican **Requiere aprobación**. El [formulario](#answer-questions-and-permission-requests-in-chat) nombra el hilo que pregunta, igual que la terminal.

El [lanzador de Rust](../src/bin/gladterm-codex) utiliza el [protocolo del servidor de aplicación de Codex](https://developers.openai.com/codex/app-server/) a través de una conexión local independiente. El observador solo verifica el hilo, se suscribe a los eventos y los filtra. Nunca crea turnos ni responde a solicitudes de aprobación. La conexión en sí tiene privilegios más amplios. Las pruebas solo utilizaron un [modelo local aislado](../research/codex-live/README.md). Aún falta probar las cuentas en la nube, las aprobaciones reales de herramientas y otras versiones.

## Iniciar Claude Code en un solo paso

[Instala GladTerm](guide/README.md#build-and-install) y asegúrate de que el servicio pueda encontrar `claude` en su PATH. En otra terminal, ejecuta `./gladterm claude`. Utiliza por defecto el directorio de trabajo actual de quien lo invoca. También puedes especificar un proyecto o iniciar una sesión desvinculada y vincularte más tarde.

```bash
./gladterm claude --cd ~/project
# Or start detached
sid=$(./gladterm claude --cd ~/project --detach)
./gladterm attach "$sid"
```

1. Elige un tema, inicia sesión y confirma la confianza del proyecto en la CLI original. La ventana local que tiene el control abre automáticamente el chat cuando detecta una línea de prompt vacía. **F6** alterna entre el chat y la pantalla original del mismo proceso. Ejecutar `command claude` directamente omite estos hooks.
2. Haz clic en **Enviar** o pulsa **Intro** para enviar un mensaje normal. Usa **Shift+Enter** para insertar un salto de línea, **Citar** para citar una respuesta o selección y **Copiar código** para copiar código. **Ctrl+Shift+E** pliega o despliega el cuadro de entrada. Mientras está plegado, el texto escrito no se envía a ningún lugar y la barra de estado indica cómo abrirlo. Usa los [comandos nativos](#native-commands-in-chat) para el selector de modelos y el modo shell. Responde a las solicitudes de aprobación y preguntas en el [formulario](#answer-questions-and-permission-requests-in-chat). Vuelve a la pantalla original para los diálogos sin formulario. Para cancelar, [detén el turno](#stop-a-turn-or-change-the-mode-in-chat) en el chat.
3. Elige **Mantener en ejecución** al cerrar la ventana y vuelve a vincularte desde la lista de sesiones o con `./gladterm attach ID`. La ventana local que tiene el control vuelve a abrir el chat cuando detecta una línea de prompt vacía. Para terminar la sesión y eliminar sus ajustes temporales y archivo de eventos, confirma el ID con `./gladterm list` y ejecuta `./gladterm close ID`. Un `./gladterm open -- claude` normal se inicia sin los hooks de GladTerm.

### Detener un turno o cambiar el modo en el chat

Mientras Claude Code, Codex, OpenCode o Antigravity trabaja en su terminal, haz clic en **Detener** encima de la conversación o pulsa **Esc** dos veces dentro de un segundo en el área de redacción. GladTerm envía una pulsación de Escape al programa, o pide al servicio de OpenCode que se detenga. Tu borrador permanece. Pulsar **Esc** una sola vez solo cierra una lista, como la de sugerencias de comandos.

Salvo con OpenCode, pulsa **Shift+Tab** en el área de redacción para pasar esa tecla al programa. Claude Code cambia así su modo de permisos. La línea del programa debajo del área de redacción muestra el modo actual.

Las teclas que envía GladTerm requieren que el prompt original esté en pantalla. Mientras haya un diálogo abierto, utiliza su formulario o el aviso original. Para otras teclas, como **Ctrl+O**, pulsa **F6**.

### Comandos nativos en el chat

En el chat de Claude Code, escribe `/` para ver los comandos habituales, los comandos personalizados y las habilidades justo encima de la entrada. Consulta las [sugerencias del chat](guide/terminal.md#chat) para conocer las carpetas y las habilidades de Codex. Acota la lista con `/mo` y haz clic en **/model** o pulsa **Tab** o **Intro** para completarlo localmente. Usa **↑** y **↓** para cambiar la selección y **Esc** para cerrar la lista. Elegir una sugerencia deja el comando en el chat para que lo revises.

En Claude Code y Codex, escribe una línea completa que empiece por `/` o `!` y pulsa **Intro** o haz clic en **Enviar**. Por ejemplo, `/model` abre el selector de modelos de la CLI original. Un comando como `!pwd` puede ejecutarse inmediatamente con tus permisos de shell. Compruébalo antes de enviar. GladTerm muestra la terminal original para que puedas seleccionar un modelo, cancelar un diálogo o inspeccionar la salida de un comando. GladTerm no guarda la salida de un comando `!` en Codex y OpenCode, así que permanece en la terminal. Pulsa **F6** para volver al chat.

Para consultar la lista completa de la CLI, incluidos los comandos del proyecto, escribe `/` o un prefijo como `/mo` y haz clic en **Sugerencias de la terminal**. También puedes pulsar **Tab** cuando no haya sugerencias locales visibles. Se pasa el prefijo a la CLI sin Intro. La CLI original controla las sugerencias, el teclado, los permisos y los comandos disponibles.

Enviar un comando o abrir el autocompletado nativo usa las mismas comprobaciones del prompt en directo y los mismos hooks que los mensajes. Si se reescribe un borrador, se requiere otra acción explícita. Los comandos se borran del área de redacción después de que la escritura protegida en la terminal se complete correctamente. Escribir no confirma que la CLI haya ejecutado un comando. Estas acciones funcionan con Claude Code y Codex. En el chat ACP, GladTerm conserva `/model` y los comandos de shell en el borrador. Usa la CLI interactiva original para ejecutarlos.

**Límites de visualización y envío**

Claude Code y Codex comparten la misma lista de mensajes, editor y área de estado de GPUI. Cada uno obtiene sus mensajes de los eventos de su propia sesión. El chat admite encabezados, negrita, listas, citas en bloque, código en línea, resaltado de sintaxis y tablas sencillas. Conserva el texto fuente no reconocido y nunca ejecuta HTML. El área de estado utiliza el patrón de prompt de cada programa para extraer hasta cinco líneas debajo del prompt. El contenido largo se recorta. Pulsa F6 para ver la pantalla original completa. La detección puede variar con la versión, el tema y el estilo del prompt.

Cuando Claude Code ofrece una sugerencia atenuada en su prompt vacío, el chat muestra el texto en el área de redacción vacía. Pulsa **Tab** o **Derecha**, o haz clic en **Sugerencias de la terminal**, para copiarlo a un borrador local. Revísalo o edítalo antes de pulsar **Intro**. Si escribes tu propio mensaje, se ignora la sugerencia. El chat nunca envía la sugerencia por su cuenta. Si la entrada original resulta ambigua, comprueba **Adaptador → Envío** o pulsa **F6** para inspeccionar el prompt.

Para enviar un mensaje de seguimiento mientras Claude trabaja, pulsa **Intro**. Claude decide cuándo lee el mensaje. El borrador se queda hasta que Claude notifica el mensaje. Si no llega ninguna notificación en 15 segundos, por ejemplo porque uno de sus hooks rechazó el mensaje, la espera termina. El borrador también se queda si pulsas **F6** antes de la notificación. Mira el aviso original antes de volver a enviar, o te arriesgas a enviar un duplicado.

- **Durante una solicitud de permiso.** Claude sustituye su prompt por el cuadro de diálogo; por eso el chat vuelve a aceptar mensajes poco después de que respondas, aunque la herramienta aprobada siga ejecutándose.
- **Texto en el prompt original.** El chat solo envía mientras ese prompt está vacío. Pulsa **F6** para revisar cualquier texto que haya allí. No pasa nada si hay una etiqueta de estado en el borde superior del prompt.
- **Texto limpio.** Antes del envío, el chat convierte tabulaciones y espacios indivisibles en espacios normales y elimina los saltos de línea finales, los códigos de color y otros caracteres invisibles. Los emojis y símbolos de fuentes de iconos permanecen. El borrador muestra el texto limpio.
- **Longitud.** Los borradores pueden contener hasta 64 KiB.

**Cómo funciona.** GladTerm requiere que Claude esté en primer plano, que el prompt en directo esté vacío y que se admita el pegado entre marcas.

- Justo antes de escribir, GladTerm lee una imagen actualizada de la pantalla y vuelve a comprobar el prompt, por lo que las animaciones y una línea de estado cambiante no importan. El servicio escribe solo si esa imagen de la pantalla y el programa en primer plano siguen siendo actuales. Envía un único pegado entre marcas seguido de Intro.
- Si el servicio se niega, no se ha enviado nada y el chat vuelve a comprobar todo durante un máximo de tres segundos. Una escritura con resultado desconocido nunca se repite.
- En una sesión gestionada, `UserPromptSubmit` confirma un mensaje normal. En una sesión local, una coincidencia exacta en la cola en directo de Claude también lo hace, incluidas las sesiones directas como `claude --resume`. El chat borra entonces un borrador que no haya cambiado. Ambas confirman que el programa recibió el mensaje. El procesamiento del modelo aún puede estar pendiente.

En una sesión local, el chat enumera las instrucciones que Claude aún no ha leído como **En cola**, incluidas las escritas en la terminal original. Las breves actualizaciones de progreso que Claude muestra mientras trabaja pasan a formar parte de [la línea de llamadas a herramientas](#follow-what-the-agent-is-doing). El chat lee ambas cosas de la transcripción de la sesión. Nunca muestra el razonamiento privado.

Codex también acepta un mensaje mientras trabaja. Añade el mensaje al turno en curso después de la siguiente llamada a una herramienta, o lo guarda para el turno siguiente si el actual no puede aceptarlo, por ejemplo durante una revisión. Hasta que Codex informa del mensaje, el chat lo muestra como **En cola** si la pantalla original lo hace. Si lo retiras o lo editas en la terminal, el chat también lo quita. Después de detener un turno, Codex puede devolver los mensajes en espera a su propio prompt.

Si el primer turno de una sesión nueva de Codex termina antes de que GladTerm pueda seguirla, el chat conserva tu borrador y te pide que compruebes la terminal.

Si retiras un mensaje de seguimiento en cola del prompt original de Claude Code y la editas, el chat marca el texto retirado como **No enviado**. El texto que lo sustituye es un envío aparte. Los mensajes que deshaces con `/rewind` desaparecen del chat cuando envías el siguiente. Si vuelves a antes del primer mensaje, Claude Code no registra nada, así que el chat conserva los anteriores. Si el estado de la cola no está claro, comprueba el original con **F6** antes de volver a enviar.

Una nueva solicitud de permiso pausa la entrada en la terminal. Respóndela en el [formulario](#answer-questions-and-permission-requests-in-chat) o haz clic en el aviso original para responder allí. Si GladTerm no puede identificar el programa en primer plano o un método de entrada está componiendo texto, pausa la entrada en la terminal completa. Claude Code no incluye el ID de llamada en una solicitud de permiso; por eso GladTerm espera [PostToolBatch](https://code.claude.com/docs/en/hooks#posttoolbatch) del agente solicitante. Terminar otra llamada a la misma herramienta no puede eliminar el distintivo. Si no hay un evento de lote, el distintivo puede permanecer hasta el final del turno o del subagente. Eliminar solo el distintivo nunca habilita el envío.

Claude Code también puede preguntar en un cuadro de diálogo que sus hooks no notifican, por ejemplo sobre el acceso a la red o para pedir datos que necesita un servidor MCP. En una sesión local, el chat muestra entonces **Comprobar la terminal** y el prompt original. Responde allí.

Después de `/resume`, `/clear` o `/branch` en el Claude Code original, el chat sigue la nueva conversación. Retira de la vista los mensajes de la anterior, mantiene tu borrador e indica **Sesión iniciada**. En una sesión local, los mensajes recientes de una conversación reanudada o ramificada aparecen encima de esa línea. El nombre que das a la conversación con `/rename` aparece en la pestaña, salvo que esta tenga un nombre propio. Un mensaje que aún no se haya escrito en la terminal cuando cambia la conversación no se envía. Los mensajes anteriores al cambio están en el [historial](#long-conversations-and-search). Las sesiones iniciadas con una versión anterior de GladTerm necesitan una pestaña nueva para esta función. Otro programa que informe al mismo registro nunca sustituye la conversación. El chat se detiene y muestra un mensaje en su lugar, y la conversación en la terminal continúa. El chat también continúa cuando `/tui` o `/restart` vuelven a iniciar Claude Code con la misma conversación. En este equipo, ignora la copia que `/fork` inicia en segundo plano. Si esa copia se detuvo y vuelve a iniciarse más tarde, o si GladTerm no encuentra ningún archivo de sesión de Claude Code, el chat se detiene. GladTerm solo reconoce una copia a partir de Claude Code 2.1.214. Una versión anterior la notifica como `/resume`, así que el chat sigue la copia mientras la terminal muestra el original. Usa la terminal después de `/fork` en una versión así. `/background` y `←` sacan la conversación de esta terminal, y el chat se cierra. A través de SSH, GladTerm no puede distinguirlos de `/fork`, así que el chat se detiene en los tres casos. Continúa allí en la terminal o inicia Claude Code en una pestaña nueva.

La falta de fragmentos de visualización puede dejar huecos en una respuesta. Una vez que Claude informa de que el turno se ha detenido, el resultado retrasado de una herramienta actualiza la transcripción sin volver a pausar la entrada. Si el evento de finalización nunca llega, pulsa **F6** para comprobar el programa original antes de continuar.

**Datos y permisos**

Para el chat, GladTerm guarda un archivo de eventos en el equipo que ejecuta la sesión, hasta que se elimina la sesión. Deja fuera tus instrucciones y lo que las herramientas reciben y devuelven.

Se guarda en el archivo de eventos:

- marcadores de los mensajes enviados con una breve suma de comprobación, sin su texto
- el tamaño de la transcripción en cada evento
- las respuestas del asistente y las actualizaciones de progreso mostradas en la pantalla original
- el resumen de una sola línea de una tarea en segundo plano terminada
- el error de una solicitud fallida
- nombres de herramientas, identificadores de llamada, fases, lotes e identificadores de sesión
- de un subagente, solo sus solicitudes de permiso con el nombre de la herramienta y el ID del subagente, y el evento de finalización de lote o detención que las resuelve

Nunca se guarda allí:

- los campos de instrucciones del usuario
- los argumentos de herramientas y los resultados de ejecución
- los detalles de aprobación
- los mensajes y el resto de la actividad de herramientas de los subagentes

El texto del asistente puede contener aún esa información.

El chat conserva algunas cosas más solo en memoria:

- En una sesión local, utiliza el ID de llamada para leer la descripción, el comando o la ruta de una llamada, el número de líneas cambiadas y la primera línea de un error a partir de la transcripción que conserva Claude Code. Abrevia estas líneas y nunca las escribe en el archivo de eventos.
- La pestaña actual conserva las últimas 32 instrucciones enviadas desde el chat para mostrarlas.
- En una sesión local, lee otros mensajes de la misma transcripción, como los escritos en la terminal o los enviados antes de volver a abrir la ventana. Esto incluye los mensajes en cola, tus propios comandos de barra, los comandos `!` y los integrados con su salida, las llamadas que Claude Code rechazó y los mensajes anteriores de una conversación reanudada. Una salida larga se recorta. Los mensajes que no encuentra allí, como los anteriores a los últimos 4 MiB de la transcripción o los de una sesión en otro equipo, muestran **Enviado desde la terminal**.

Solo la parte más reciente de las conversaciones largas aparece en el chat. Pulsa F6 para ver la pantalla original completa.

**Cómo funciona.** El [lanzador de Rust](../src/bin/gladterm-claude.rs) utiliza [`--settings`](https://code.claude.com/docs/en/cli-reference) para cargar hooks de comandos de esta sesión, sin modificar los ajustes personales ni los del proyecto. En Windows, Claude Code inicia el programa del hook [directamente, sin shell](https://code.claude.com/docs/en/hooks), así que su carpeta puede tener cualquier nombre y no se necesita Git for Windows. Cada invocación de un hook solo escribe JSONL filtrado y no devuelve contenido ni decisiones de aprobación a Claude Code. Tras una actualización, actualiza el servicio, el lanzador y la aplicación de escritorio juntos. Una aplicación de escritorio antigua muestra los registros de los subagentes como parte de la conversación principal.

**Qué se guarda**

Un directorio privado (0700) junto al socket de control contiene `settings.json` y `events.jsonl` en texto plano (0600). Un archivo `summaries` recuerda qué parte de la transcripción se ha leído para las actualizaciones de progreso. Un archivo vacío `agent-*` identifica a cada subagente que ha pedido aprobación. Los hooks del programa de origen siguen ejecutándose cuando cierras la ventana o la vista de lectura, o desactivas los complementos. GladTerm conserva los [turnos recientes](#long-conversations-and-search) y deja de seguir los eventos si algún registro tiene un formato incorrecto o supera el límite de tamaño. La pantalla original sigue funcionando. Detener el servicio normalmente también elimina estos archivos. Terminar el servicio por la fuerza puede dejar archivos. En Windows, cerrar sesión también puede dejarlos, y el siguiente inicio del servicio los elimina. Una pestaña SSH gestionada lee los registros completos mediante el servicio del host.

**Requisitos y pruebas**

El chat necesita el [hook MessageDisplay, introducido en la versión 2.1.152](https://github.com/anthropics/claude-code/blob/main/CHANGELOG.md#21152), y permiso para ejecutar los hooks de sesión. Las [pruebas](../research/claude-live/README.md) utilizaron el programa original con respuestas locales y fijas. Las conversaciones, preguntas y aprobaciones de planes con una cuenta autenticada se probaron a mano. Las solicitudes de permiso solo se probaron con respuestas locales.

## OpenCode en el chat

El chat y la TUI de OpenCode 2 muestran la misma conversación. Haz clic en **OpenCode** en el menú **+**, escribe `opencode` en un shell Bash o Zsh con la configuración por defecto o ejecuta `gladterm run opencode --native`. Pulsa **F6** para alternar.

- **Conversaciones.** El chat sigue los cambios de `/new`, `/sessions` y otros cambios de conversación en la TUI. Muestra los últimos 100 mensajes de una conversación previa, hasta 512 KiB. La conversación de un subagente es de solo lectura, así que también la detienes en la terminal. El chat no muestra el razonamiento.
- **Envío.** Los mensajes van a la conversación que muestra la TUI. Si has cambiado de conversación entretanto, GladTerm conserva el borrador y te avisa. Durante un turno, el mensaje espera en la cola de OpenCode. En la pantalla inicial, GladTerm escribe el primer mensaje en el prompt vacío, porque OpenCode crea la conversación desde ahí. Nada se envía dos veces. Si en la TUI hay seleccionado un agente o un modelo distinto del que usa la conversación, el chat no envía nada y conserva el borrador. Envía un mensaje desde la terminal o vuelve al anterior.
- **Detener.** Haz clic en **Detener** encima de la conversación o pulsa **Esc** dos veces dentro de un segundo en el área de redacción. Los mensajes en cola se conservan. OpenCode los procesa junto con tu próximo mensaje.
- **Comandos.** Usa Terminal para los comandos `/` y `!`.
- **Solicitudes.** Las solicitudes de permiso y las preguntas, incluidas las de los subagentes, aparecen en ambas vistas. Cuenta la primera respuesta y la otra vista cierra la solicitud. **Permitir** en el chat concede permiso una sola vez. Usa Terminal para establecer una regla permanente y para las preguntas que el chat no pueda mostrar completas.

**Cómo funciona.** OpenCode ejecuta un servicio en este equipo para todas sus ventanas. GladTerm lo localiza a través del archivo privado `service.json` de OpenCode, acepta únicamente direcciones de loopback y conserva la contraseña en memoria. Un pequeño [complemento](../src/bin/gladterm-acp/opencode/plugin.js) indica a GladTerm qué conversación muestra la TUI. GladTerm lo pasa únicamente a este proceso mediante `OPENCODE_CLI_CONFIG_CONTENT`, junto con los complementos de tu `cli.json`, y no escribe nada en tu configuración.

**Sin chat.** OpenCode se inicia entonces sin cambios:

- con `--standalone`, `--server`, un subcomando o una opción que GladTerm no conoce
- si escribes una carpeta como primer argumento en un shell, como en `opencode ~/project`. Una ruta absoluta en los argumentos de [Ajustes → Agentes](#choose-and-change-agents) conserva el chat.
- si GladTerm no puede leer o combinar los complementos de `cli.json` o de tu propio `OPENCODE_CLI_CONFIG_CONTENT`, por ejemplo, si hay una ruta con `~` o una sustitución
- si tienes ajustes de OpenCode 1 pero aún no tienes `cli.json`. La versión 2 lo crea al iniciarse.
- con `command opencode`, en Fish, PowerShell u otro shell, o si `opencode` es un alias o función que has definido
- en hosts SSH y, en Windows, si escribes `opencode` en un shell
- si se inició antes de que actualizaras GladTerm

OpenCode se inicia cuando su servicio responde. Si tarda más de 30 segundos, se inicia sin chat. Si no se puede leer una conversación, el chat vuelve a intentarlo durante unos tres minutos, con pausas cada vez mayores. Pulsa **F5** para empezar de nuevo. Si OpenCode no es la versión 2, el chat lo indica en una línea y Terminal sigue funcionando. OpenCode describe sus interfaces como experimentales, por lo que una versión nueva puede tener el mismo efecto.

**Qué se guarda.** El archivo privado `events.jsonl` (0600) de la sesión contiene en texto plano la carpeta de la conversación, tus mensajes, las respuestas, las preguntas del agente con tus respuestas y una línea por llamada, como su comando o ruta. Para una llamada fallida también contiene el principio del mensaje de error. Unas notas breves indican los errores, las tareas en segundo plano, el modelo y el consumo. Omite el razonamiento, todos los demás resultados de herramientas y el contenido de las solicitudes de permiso. Desaparece junto con la sesión. OpenCode gestiona su propio historial.

## Conversaciones largas y búsqueda

En el chat, pulsa **Ctrl+Shift+F** o haz clic en **Buscar en la conversación**. La ventana de búsqueda se abre en **Conversaciones con IA** con esta conversación seleccionada. Los resultados enumeran todas las líneas coincidentes de tus mensajes y de las respuestas, las más recientes primero y con la hora local hasta los segundos. Borra la consulta para explorar todas las líneas. **Alt+C** distingue mayúsculas y minúsculas, **Alt+W** busca palabras completas y **Alt+R** utiliza una expresión regular.

El propio chat muestra hasta las últimas 200 líneas, sin contar las vacías. Desplázate hacia arriba con la rueda, la barra de desplazamiento, **Page Up** o, después de hacer clic en los mensajes, **Home**. Se cargarán los mensajes anteriores encima mientras el texto que estás leyendo permanece donde está. Así puedes acceder hasta a 2.000 líneas de lo que el chat aún conserva en memoria. Al volver al final se eliminan las líneas adicionales, salvo que haya una selección que abarque alguno de esos mensajes. Por encima de la línea más antigua, **Buscar mensajes anteriores** abre la misma búsqueda para el resto. En una conversación ACP de un agente distinto de OpenCode o Antigravity, la búsqueda solo abarca los mensajes que el chat conserva en memoria. Los anteriores no se encuentran.

- Usa **↑**, **↓**, **F3** y **Shift+F3** para seleccionar una línea y **Ctrl+Shift+C** para copiarla.
- Pulsa **Intro** o haz clic para abrir la [página de sesión](#search-saved-conversations) en ese mensaje, con las coincidencias resaltadas. Allí, **Ctrl+C** o **Ctrl+Shift+C** copia todos los mensajes seleccionados.
- Pulsa **F5** para incluir los mensajes más recientes y **Esc** para volver al borrador.
- Para buscar en una carpeta o en todos los proyectos, abre la lista debajo de la consulta con **Alt+Down**.

Para una sesión en este equipo de Claude Code, Codex, OpenCode o Antigravity, los resultados proceden de la transcripción que guarda la CLI. GladTerm la localiza por el ID exacto de sesión y nunca intenta deducirlo de la carpeta o de la hora. Abarca toda la sesión, y un texto que haya ocultado o modificado un [hook de visualización del chat](worker.md#add-lua-hooks-to-built-in-chat) puede seguir apareciendo.

Los demás agentes ACP, Claude Code y Codex mediante ACP y las sesiones por SSH no tienen aquí transcripción. Ocurre lo mismo si falta el archivo. En ese caso, la búsqueda lee los mensajes que conserva el chat después de ejecutar los hooks de visualización. La página muestra todos ellos, sin indicar la hora de los mensajes recibidos antes de que se abriera este chat. Las instrucciones enviadas fuera de esta pestaña no tienen texto en el que buscar. El chat conserva hasta 198 mensajes y hasta 1.000 entradas contando las llamadas a herramientas, y recorta el texto más antiguo para ajustarse a un límite de 1 MiB cuando empiezan nuevos turnos. Una respuesta actual grande puede usar más espacio. Al volver a abrir el chat puede aparecer otro tramo del historial.

Para buscar en la salida original, haz clic en la lupa o pulsa [Ctrl+Alt+P](guide/terminal.md#choose-sessions). Esa vista también puede incluir texto oculto por los hooks de visualización del chat.

Los lanzadores integrados de Claude Code, Codex, OpenCode y ACP mantienen un registro temporal en texto plano. Cuando supera los 2 MiB, el siguiente envío puede eliminar los turnos anteriores. Se conservan hasta 768 KiB de los turnos recientes, por lo que un solo turno muy largo puede faltar en el chat. Si nunca llega una parte de una respuesta de Claude Code, por ejemplo, después de pulsar Esc, GladTerm conserva el texto que tiene. Reconstruir la vista nunca envía una instrucción ni responde a una solicitud de permiso.

Un evento puede ocupar como máximo 1 MiB, y el registro completo, 16 MiB. Si un turno supera un límite, comprueba Claude Code o Codex en Terminal. Para ACP, comprueba el resultado de la última solicitud antes de iniciar una sesión nueva. Usa el historial de la aplicación original para el trabajo anterior. Cerrar la sesión elimina el registro temporal durante la limpieza normal.

Los archivos vinculados con `--events` y los registros de eventos de los adaptadores Lua personalizados deben mantenerse en modo de solo adición y no superar 1 MiB.

### Buscar conversaciones guardadas

La búsqueda abarca los historiales de Claude Code, Codex, OpenCode y Antigravity (`agy`), incluidas las sesiones ACP de estos cuatro agentes que el agente guarda en el mismo lugar. Cada agente decide dónde reside su historial. Los demás agentes ACP tienen sus propios formatos y no se incluyen en la búsqueda.

Pulsa **Ctrl+Alt+A** para abrir **Conversaciones con IA**. Escribe parte de una instrucción o respuesta. Las búsquedas encuentran texto literal sin distinguir mayúsculas y minúsculas, incluido texto dentro de palabras, rutas y frases CJK. Activa o desactiva **Distinguir mayúsculas y minúsculas** con **Alt+C**, **Palabra completa** con **Alt+W** y **Expresión regular** con **Alt+R**.

- Haz clic en el botón situado debajo de la consulta o pulsa **Alt+Down** para elegir dónde buscar: **Todos** los proyectos locales, la **Conversación actual** mientras la pestaña activa muestra una en el chat o una carpeta desde el [mismo menú que en Archivos](guide/workspace.md#change-the-project-of-files-and-git). Los resultados incluyen conversaciones de subcarpetas. La carpeta puede ser un enlace o contener `..`. GladTerm pregunta durante un segundo a una carpeta de red adónde llevan sus enlaces. Si no hay respuesta, busca la ruta tal como se indicó.
- Con **Todos** o **Conversación actual**, el botón ocupa el lugar de la ruta. Elige otra vez la fila marcada para volver a la última carpeta, o pulsa **Ctrl+L** para introducir una ruta.
- **Alt+A** alterna entre **Todos** y la última carpeta. La siguiente búsqueda [recuerda](guide/terminal.md#what-search-remembers) tu elección y los filtros.
- Los mensajes más recientes aparecen primero, de todos los agentes y sesiones. Los resultados de archivos más antiguos aún pueden llegar debajo y entre ellos. La fila que has seleccionado permanece seleccionada. Si hay más de 2.000 resultados, la lista conserva los más recientes.
- Debajo de la carpeta, elige un agente, un remitente y un intervalo de tiempo para ver únicamente esos mensajes. Un filtro en uso está resaltado y muestra su opción. **Tab** y **Shift+Tab** permiten moverse por los campos y filtros; **Intro** o **Espacio** abre un filtro.
- Introduce un **ID de sesión** o su comienzo, como `2fe4e906`, para buscar únicamente en esa sesión. Sin una consulta, esto enumera todas las líneas de sus instrucciones y respuestas. Sigue aplicándose la carpeta elegida, por lo que debes pulsar **Alt+A** si la sesión pertenece a otro proyecto.
- La búsqueda de la **Conversación actual** tiene los filtros de remitente y tiempo.
- Cada resultado muestra el icono de su agente, su hora local hasta los segundos y la primera parte de su ID de sesión. Pasa el puntero por encima para consultar el nombre del agente y el ID completo. En una búsqueda de todos los proyectos también se indica el proyecto.
- Usa **↑** y **↓** para seleccionar un resultado y **Ctrl+C** para copiar su fragmento. Pulsa **Intro** o haz clic para abrir su sesión en ese mensaje.
- Una página de sesión muestra el título, la ruta del proyecto, el ID completo de sesión, la primera y última actividad, la rama Git y el modelo, cuando la CLI los haya registrado. Desplázate hacia arriba o abajo para cargar el resto. **Home** y **End** llevan al primer y último mensaje; **↑** y **↓** seleccionan un mensaje. **Ctrl+click** añade o elimina un mensaje de la selección y **Shift+click** o **Shift** con **↑** o **↓** selecciona un intervalo. **Copiar**, **Ctrl+C** o **Ctrl+Shift+C** copia todos los mensajes seleccionados por orden, cada uno con su autor y hora. Para copiar solo parte del texto, arrastra sobre él, en los mensajes o en la información de la parte superior. Al hacer doble clic se selecciona una palabra y al hacer triple clic, un mensaje completo. A continuación, las mismas teclas copian exactamente ese texto. **Esc** vuelve a los resultados.
- Pulsa **F5** para volver a buscar después de que la CLI escriba mensajes nuevos. Si un mensaje seleccionado ha cambiado, actualiza la búsqueda antes de abrirlo.

La aplicación de escritorio lee estos archivos bajo demanda.

| Agente | Archivos | Variable |
|---|---|---|
| Claude Code | `~/.claude/projects` | `CLAUDE_CONFIG_DIR` |
| Codex, también comprimido como `.jsonl.zst` | `~/.codex/sessions` y `~/.codex/archived_sessions` | `CODEX_HOME` |
| OpenCode 2 | `~/.local/share/opencode/opencode.db` | `XDG_DATA_HOME` |
| Antigravity | `~/.gemini/antigravity-cli/brain`, con títulos y carpetas de `conversation_summaries.db` | |

Las carpetas de esta tabla pueden ser enlaces, por ejemplo a un disco más grande. Los enlaces que contengan se omiten.

GladTerm abre las dos bases de datos en modo de solo lectura durante periodos breves y nunca crea archivos junto a ellas. No lee cuentas ni credenciales de la base de datos de OpenCode. Si otra versión ha cambiado el formato o la base de datos está ocupada, la búsqueda lo indica y sigue mostrando los resultados de los demás agentes.

Las búsquedas empiezan por los archivos modificados recientemente y leen primero los mensajes más recientes dentro de cada archivo. Un mensaje sin hora se considera tan antiguo como el siguiente resultado más reciente de su sesión. El filtro de tiempo omite los archivos que no hayan cambiado desde ese momento. GladTerm omite los registros ilegibles, los registros individuales de más de 8 MiB y los archivos comprimidos que contienen más de 512 MiB. Busca instrucciones y respuestas, excluyendo salidas de herramientas, razonamiento privado y las sesiones independientes de subagentes. Un mensaje visible aún puede contener información sensible.

**Conversaciones relacionadas** busca una ruta de archivo en las solicitudes de edición admitidas, incluidas las herramientas Edit y Write de Claude Code, apply_patch de Codex y las herramientas de edición y escritura de OpenCode y Antigravity, y después muestra la instrucción anterior del usuario. Una solicitud puede fallar o ser rechazada. Es posible que no aparezcan las ediciones realizadas mediante comandos de shell ordinarios.

Estas búsquedas no contactan con servicios remotos y nunca inician un agente, reanudan una sesión ni ejecutan un comando registrado.

#### Índice local de conversaciones

La primera búsqueda lee directamente las transcripciones. Después, un hilo en segundo plano de baja prioridad copia las instrucciones y las respuestas de cada transcripción leída a un índice privado, de forma que las búsquedas posteriores apenas tengan que leer otra cosa. Los resultados son los mismos con y sin el índice, porque cada resultado sigue procediendo de la transcripción. El índice también enumera las rutas de las ediciones solicitadas para **Conversaciones relacionadas**. Solo una búsqueda que contenga texto inicia este trabajo. Cerrar la ventana de búsqueda lo detiene después de terminar la transcripción actual. GladTerm vuelve a indexar las transcripciones nuevas o modificadas. Si una transcripción ha crecido, añade la parte nueva tras comprobar que la parte ya indexada coincide. Cada sesión de OpenCode cuenta como una transcripción.

- **Contiene el texto de las conversaciones.** La copia no está cifrada y nunca sale de este equipo. Solo tu cuenta puede abrir la carpeta. En Windows, la carpeta depende de la protección de tu perfil de usuario.
- **Ubicación.** `$XDG_STATE_HOME/gladterm/conversation-index/`, por defecto `~/.local/state/gladterm/conversation-index/` en Linux y macOS y `%LOCALAPPDATA%\gladterm\conversation-index\` en Windows. Un segundo perfil tiene su propia carpeta. Cada versión de GladTerm usa dentro una carpeta propia, de modo que las ventanas de una versión antigua y una nueva pueden permanecer abiertas a la vez. Tras una semana sin cambios, la carpeta de la otra versión desaparece.
- **Tamaño.** En una prueba con 321 MB de transcripciones generadas, el índice ocupó 6,7 MB, alrededor del 2 %. Las transcripciones con menos resultados de herramientas necesitan una proporción mayor. El límite es de unos 512 MB. Las transcripciones más recientes tienen prioridad y GladTerm busca directamente en las demás.
- **Borrarlo.** Elimina la carpeta `conversation-index` en cualquier momento. La siguiente búsqueda vuelve a crearla. Después de borrar una transcripción, su copia permanece hasta la siguiente búsqueda de todos los proyectos, de una carpeta o de un archivo relacionado. Elimina la carpeta para borrarla inmediatamente.
- **Si eliminas datos sensibles de una transcripción, elimina también la carpeta.** El índice puede conservar el texto anterior hasta las siguientes búsquedas. Si la edición dejó intacta la longitud de la parte antigua y le siguen menos de 256 KB de texto nuevo, es posible que las búsquedas tampoco detecten la edición hasta que la transcripción crezca más.

Si GladTerm no puede escribir el índice, busca directamente en las transcripciones. Durante la búsqueda sustituye los índices dañados o de otra versión.

## Tarjetas de llamadas a herramientas

Una sesión ACP o un adaptador Lua muestra una tarjeta con el nombre y el estado de cada llamada a herramienta. En ACP, la tarjeta también tiene una línea abreviada con el comando, las rutas o el título de la llamada proporcionado por el agente. Si el agente no comunica nada de eso, la tarjeta solo muestra el tipo y el estado. Claude Code, Codex, OpenCode y Antigravity [agrupan las series de llamadas](#follow-what-the-agent-is-doing). Vuelve a la CLI original para interactuar con sus avisos nativos. Una solicitud de permiso ACP requiere que elijas una opción en el chat en ejecución. Volver a abrir un registro de eventos no puede aprobar nada ni enviar entradas.

## ACP bidireccional

Consulta el [catálogo de agentes ACP](acp-agents.md) para conocer programas y argumentos adicionales.

Usa una ventana local para abrir una sesión [ACP v1](https://agentclientprotocol.com/protocol/v1/overview) nueva. Antes de iniciar, autentícate según lo requiera el agente que hayas elegido y comprueba a qué directorios y herramientas tiene acceso. El lanzador nunca descarga software ni recupera credenciales. Para una prueba rápida, ejecuta `gladterm run opencode --acp` en el directorio del proyecto.

| Programa | Comando de GladTerm | Ejecutable necesario |
|---|---|---|
| OpenCode | `gladterm run opencode --acp` | [opencode acp](https://opencode.ai/docs/cli/acp/) |
| Claude Agent | `gladterm run claude --acp` | [claude-agent-acp](https://github.com/agentclientprotocol/claude-agent-acp) mediante el SDK de Claude Agent |
| Codex | `gladterm run codex --acp` | [codex-acp](https://github.com/agentclientprotocol/codex-acp) mediante Codex App Server |
| Un servidor ACP de confianza de tu elección | `gladterm run my-agent --acp -- --stdio` | `my-agent` en PATH. Define los argumentos finales de acuerdo con las instrucciones del programa. |

El SDK de Claude Agent se ejecuta dentro del puente externo. GladTerm no lo incluye. Iniciar un puente ACP crea un proceso independiente. Para seguir trabajando en una terminal existente de Claude Code o Codex, usa **F6** en esa terminal.

El lanzador busca el programa en los directorios absolutos del PATH de quien lo invoca. Los procesos hijos heredan el entorno del servicio, incluida la ruta de búsqueda de intérpretes como Node. Instala los puentes que necesites, por ejemplo, con npm usando `@agentclientprotocol/claude-agent-acp` o `@agentclientprotocol/codex-acp`. El programa que elijas determina el inicio de sesión, los modelos disponibles, las suscripciones y los costes. Una TUI autenticada por sí sola no indica qué ajustes se aplican. Para acceder a la interfaz de terminal original, usa `gladterm run claude --native`, `gladterm run codex --native` o `gladterm run opencode --native`.

### Continuar una conversación ACP guardada

Desde el mismo directorio en que trabajó el agente, solicita sus conversaciones guardadas. Por ejemplo, si tienes Antigravity instalado y has iniciado sesión, ejecuta el siguiente comando.

```sh
gladterm run agy --acp --list-sessions
```

GladTerm solicita al agente local cada página de la [lista de sesiones](https://agentclientprotocol.com/protocol/v1/session-list) de este directorio. La salida muestra los identificadores de sesión, las horas de actualización y los títulos, cuando están disponibles. El comando inicia el agente para consultar los metadatos sin abrir un PTY ni cargar conversaciones. Usa `--cd DIR` para elegir otra carpeta. Para un comando personalizado, usa los mismos argumentos después de `--` tanto para enumerar como para continuar.

Para buscar una conversación, añade una palabra o frase después de `--list-sessions`. Por ejemplo, `gladterm run agy --acp --list-sessions "release notes"` busca en los títulos mostrados y los identificadores de sesión de todas las páginas sin distinguir mayúsculas y minúsculas. GladTerm filtra los resultados localmente. El agente recibe la misma solicitud de lista que antes. Esta búsqueda no carga el cuerpo de los mensajes ni reanuda ninguna sesión.

Sustituye `SESSION_ID` por el identificador de sesión que indica el agente en la primera columna. Elige cómo abrir la sesión.

```sh
gladterm run agy --acp --resume 'SESSION_ID'
gladterm inline agy --acp --resume 'SESSION_ID'
```

El primer comando abre una ventana nueva de GladTerm. El segundo se ejecuta en el shell actual de GladTerm. Si otra ventana ya tiene abierta la conversación, cambia a ella en su lugar. Para un PTY desvinculado de GladTerm, usa `gladterm attach` con su identificador numérico de `gladterm list`.

GladTerm comprueba las [funciones de sesión](https://agentclientprotocol.com/protocol/v1/session-setup) del agente. Da prioridad a `session/load` y muestra hasta 32 respuestas recientes del asistente, cada una recortada después de los 64 KiB. Las instrucciones anteriores del usuario, el razonamiento privado, los resultados de herramientas y las aprobaciones se excluyen de la reproducción. Si el agente solo admite `session/resume`, restaura el contexto sin reproducir los mensajes anteriores. Si no se puede restaurar la conversación solicitada, GladTerm se detiene. Nunca inicia silenciosamente una nueva conversación ni envía una instrucción. Enumerar y continuar conversaciones son funciones independientes. Algunos agentes solo admiten una de ellas.

### Leer el estado ACP en directo

Para añadir OpenCode a una ventana abierta, ejecuta `gladterm run opencode --acp --cd "$PWD" --detach` en un shell local del mismo host. Anota el número de sesión, pulsa **Ctrl+Shift+O** en la ventana, selecciona esa sesión y pulsa **Intro**. En una copia del repositorio, usa `./gladterm` tanto para la ventana como para la nueva sesión.

Haz clic en la barra de estado del chat para ver los valores completos, incluido el directorio de inicio. Esta es la carpeta que se pasa al agente al arrancar. No sigue los cambios de directorio dentro de las herramientas. Las ventanas estrechas pueden mostrar menos campos en la barra. **Copiar detalles** omite el directorio y las métricas en directo.

- La [configuración de sesión](https://agentclientprotocol.com/protocol/v1/session-config-options) puede indicar el modelo, el modo y la intensidad de razonamiento. Los agentes pueden omitir cualquiera de ellos.
- Las [actualizaciones de uso de OpenCode](https://opencode.ai/docs/cli/acp/#usage) pueden indicar los tokens de contexto utilizados, el tamaño de la ventana de contexto y el coste. El porcentaje es la proporción de contexto que se está utilizando. Los totales de tokens del último turno pueden abarcar varias llamadas al modelo. Ninguno de los valores mide el saldo de una suscripción.
- **Llamadas a herramientas** cuenta las llamadas en ejecución y pendientes que ha comunicado el servidor. **Sesiones secundarias detectadas** cuenta las sesiones secundarias distintas que se han observado durante el turno actual o el último turno, incluido el trabajo que continúa de turnos anteriores. **Sesiones secundarias en ejecución** requiere informes explícitos de su ciclo de vida, como la [extensión opcional de OpenCode](https://github.com/anomalyco/opencode/blob/v2.0.32/packages/cli/src/acp/child.ts). Una sesión secundaria en segundo plano puede durar más que el turno principal. En una barra estrecha, la actividad secundaria tiene prioridad sobre los recuentos de herramientas y planes. Haz clic en la barra de estado del chat para ver las cifras por separado.
- El texto de las respuestas secundarias no se incluye en la respuesta principal. Revisa las solicitudes de los subagentes mientras el turno esté activo. Una nueva solicitud de permiso después de que el agente principal se haya detenido se cancela. Ejecuta la tarea en primer plano para revisar esas solicitudes.
- El [plan del agente](https://agentclientprotocol.com/protocol/v1/agent-plan) muestra el progreso de los elementos de la lista de comprobación comunicados. Una lista de comprobación no permite determinar cuántos procesos o agentes independientes están en ejecución.

Al volverte a vincular, se restauran los últimos valores comunicados. Los datos que faltan siguen sin aparecer. Estos indicadores no afectan al envío, la detención ni la aprobación.

### Enviar, detener y aprobar

- Pulsa **Intro** para enviar y **Shift+Enter** para un salto de línea. Cada mensaje de texto puede contener hasta 64 KiB. Las respuestas aparecen progresivamente a medida que llegan y las tarjetas de herramientas se actualizan por ID. **Detener** solicita una interrupción. Espera a que el agente termine el turno antes de volver a enviar.
- Cuando llega una [solicitud de permiso](https://agentclientprotocol.com/protocol/v1/tool-calls), revisa el comando, el directorio y la solicitud completa antes de elegir **Rechazar** o **Permitir una vez**. La aprobación requiere una descripción clara de la acción y exactamente una opción para conceder permiso una sola vez. **Rechazar** usa una opción de rechazo único, si está disponible, y de lo contrario cancela la solicitud. Detener cancela todas las aprobaciones pendientes. Un agente puede actuar sin preguntar a GladTerm si ya tiene permiso. Algunos agentes siguen por su cuenta después de un turno, por ejemplo cuando termina un comando en segundo plano. El chat muestra estas respuestas y llamadas debajo del turno, y puedes enviar un mensaje en cualquier momento. Una solicitud de permiso sin un turno en curso se cancela, y el registro de conexión lo indica.
- Haz clic en la barra de estado del chat para ver la fuente de eventos, el programa en primer plano, el método de envío, los hooks y la razón de cualquier pausa actual. **Copiar detalles** omite los borradores y el texto del chat. Pulsa **F6** o elige **Registro de conexión** en el menú de pestaña para consultar diagnósticos de solo lectura. Pulsa **F6** otra vez o haz clic en **Volver al chat** para regresar. Los servidores ACP se comunican mediante los flujos estándar y no tienen ninguna TUI original. Si falla el inicio de sesión, soluciona el problema en una terminal normal y vuelve a abrir la sesión.
- Los [hooks del chat](worker.md#add-lua-hooks-to-built-in-chat) pueden procesar mensajes antes del envío y de la visualización. `event.harness` es el NAME del comando de inicio. Si un hook reescribe tu entrada, vuelve a enviarla para confirmar. **F5** reconstruye la vista de chat y los hooks sin iniciar un segundo agente ni volver a enviar mensajes.
- Usa `--cd DIR` para definir el directorio de trabajo y `--detach` para iniciar en segundo plano. Al cerrar la ventana, elige **Mantener en ejecución**; después, usa `gladterm attach ID` para volver a vincularte a la misma sesión en ejecución. Las aprobaciones resueltas nunca vuelven a aparecer como solicitudes a las que se pueda responder. Termina la sesión con `gladterm close ID`. Este método de inicio no admite el reenvío mediante `--socket`.

### Ciclo de vida y datos

El mismo servicio local gestiona cada [proceso auxiliar ACP](../src/bin/gladterm-acp/main.rs) y su terminal de diagnóstico. Cada proceso auxiliar inicia un agente, abre una sesión nueva o una sesión seleccionada explícitamente y gestiona un turno como máximo a la vez. Proporciona un socket de control en el directorio privado de la sesión. La interfaz verifica el proceso del otro extremo de la conexión. El proceso auxiliar comprueba el turno y el ID actual de aprobación. La interfaz recupera los detalles de aprobación bajo demanda del proceso auxiliar que se está ejecutando. Reproducir un registro no puede conceder permiso. Este diseño confía en los programas locales que se ejecutan como el mismo usuario del sistema y no puede aislar a un proceso malicioso que se ejecute con esa cuenta. Inicia solo programas de confianza.

El archivo de eventos almacena en texto plano las respuestas del asistente, los marcadores de envío, los identificadores, tipos y estados de herramientas, los números de secuencia de aprobaciones, los identificadores de configuración comunicados, los resúmenes de uso y planes y los errores. Para cada llamada a una herramienta guarda también la línea que muestra el chat, recortada a 160 caracteres: el comando, las rutas de archivos o el título proporcionado por el agente. Una actualización posterior de la llamada puede añadir otra línea. Estas líneas pueden contener información sensible, como una contraseña incluida en un comando. El archivo omite la salida de herramientas, el contenido de archivos, los cambios, todas las demás entradas de herramientas y el contenido de solicitudes de aprobación. El directorio de inicio se proporciona por separado al conectarse. Solo la pestaña desde la que se envían conserva las instrucciones originales, con las últimas 32 disponibles para volver a mostrarlas. Las respuestas y los errores también pueden contener información sensible. Si cierras la ventana y vuelves a conectar, aparecen marcadores de posición para las instrucciones ya enviadas. El proceso auxiliar [recupera espacio de los turnos anteriores](#long-conversations-and-search) a medida que trabajas. Si se queda sin espacio durante un turno, comprueba la última solicitud antes de iniciar otra sesión. Cerrar la sesión en el servicio elimina el directorio. El agente gestiona su propio historial y credenciales.

Cada mensaje de protocolo de una sola línea puede ocupar hasta 8 MiB. Puede haber hasta 16 solicitudes de aprobación pendientes a la vez. GladTerm desactiva la aprobación cuando la solicitud, tal como la muestra el chat, tiene más de 44 000 caracteres. El comando aparece dos veces en ella, así que caben unos 20 000 de sus caracteres. El inicio tiene un tiempo de espera máximo de 90 segundos. Si el agente no acusa recibo de una solicitud de detención dentro de los 12 segundos siguientes, se cierra la conexión. Comprueba el estado del proyecto antes de continuar.

Actualmente GladTerm admite ACP v1 mediante los flujos estándar, conversaciones de texto plano, estados de herramientas y aprobaciones de una sola vez. El inicio de sesión interactivo por ACP, las imágenes, el cambio de modelo y las solicitudes del cliente de archivos y terminales no están disponibles. El PTY es solo para diagnósticos y nunca envía mensajes. Si necesitas iniciar sesión o resolver una dependencia local que falta, usa el programa original.

## ACP y el programa original

Un [turno de instrucción ACP](https://agentclientprotocol.com/protocol/v1/prompt-turn) pertenece a una sesión explícita. Iniciar ACP desde el botón Chat crea una sesión nueva. No transfiere el historial ni las solicitudes pendientes de la TUI original. Vuelve a esa pestaña para las instrucciones que ya estén en curso.

Para un ejecutable que no está en la lista integrada, añade su directorio a PATH y pasa los argumentos del servidor después de `--`. Por ejemplo, `gladterm run my-agent --acp -- serve --stdio` ejecuta `my-agent serve --stdio`. El proceso debe comunicarse mediante ACP por la entrada y la salida estándar.
