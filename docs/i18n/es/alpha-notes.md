# GladTerm v1.0.0-beta.1 beta

Estos son los cambios desde la [v1.0.0-alpha.1](https://github.com/gladoffice/gladterm/blob/v1.0.0-alpha.1/docs/alpha-notes.md).

GladTerm es una terminal para quienes mantienen abiertos muchos shells y agentes de programación. Los programas siguen en ejecución al cerrar la ventana. Junto a ellos están Archivos, un editor, Git y Chat para agentes como Claude Code y Codex. Está pensada ante todo para Linux. macOS y Windows son versiones preliminares tempranas. Mantén instalada otra terminal.

- **Linux, x64 y ARM64:** ejecuta `curl -fsSL https://gladterm.com/install.sh | sh` o [elige un paquete](linux-release.md#choose-a-package). Necesita glibc 2.39 o posterior, como la de Ubuntu 24.04.
- **macOS 11 o posterior:** una versión preliminar temprana, apenas probada. [Abre la imagen de disco](macos.md#install) para tu procesador. La aplicación no ha pasado la notarización de Apple, por lo que macOS bloquea el primer lanzamiento hasta que lo [permitas](macos.md#open-an-application-that-is-not-notarized).
- **Windows 11, x64 y ARM64:** una versión preliminar temprana, apenas probada. [Ejecuta el instalador o extrae el ZIP](windows.md#choose-a-package). No está firmado, por lo que SmartScreen [muestra una advertencia](windows.md#open-an-unsigned-installer) y Smart App Control puede bloquearlo.

Novedades de esta versión:

- **Archivos de un host SSH, sin montarlo.** Ve, busca y edita el proyecto de una terminal SSH, y consulta sus cambios e historial en Git. Haz **Ctrl+click** en un lugar como `src/main.rs:12` en esa terminal para abrir el archivo del host.
- **Marcadores y archivos recientes.** Haz clic en el marcador de la dirección de Archivos o del Editor para tener a mano una carpeta o un archivo. El Editor también muestra los últimos 100 archivos que abriste.
- **Imágenes en Claude Code.** Sus pequeñas vistas previas ahora funcionan en la terminal, y Chat muestra las imágenes que Claude Code lee o te envía. Haz clic derecho en una imagen de la terminal para abrirla, copiarla o guardarla.
- **Chat con bocadillos a dos lados.** Tus mensajes están a la derecha y los del agente a la izquierda. También puedes ponerlos todos a la izquierda.
- **Chat muestra más del trabajo.** Ves la lista de tareas de Claude Code y Codex, los cambios de una edición de Claude Code y una línea sobre los mensajes nuevos.
- **Escribe a Codex mientras trabaja.** Chat envía tu mensaje durante el turno. Tus propios comandos y habilidades también están en Chat: escribe `/` para Claude Code o `$` para Codex.
- **Vuelve a abrir lo último que cerraste.** **Ctrl+Alt+Shift+T** ahora recupera también paneles y vistas como Archivos o Git, no solo pestañas.
- **Protecciones más estrictas.** Varias han cambiado, así que te recomendamos actualizar. Las nuevas reglas de permisos solo se aplican por completo después de reiniciar las ventanas abiertas y el servicio.

Lee primero [Antes de actualizar](#before-you-upgrade) si usas scripts o tienes borradores guardados en Chat.

## Antes de actualizar

Instalar archivos nuevos no cambia las ventanas abiertas ni el servicio en ejecución. Siguen en la versión anterior hasta que los reinicies. Reinicia ambos, las ventanas y el servicio: solo entonces se aplican por completo las nuevas reglas de permisos.

1. Guarda tu trabajo y todo lo que hayas editado en Ajustes, también los hosts nuevos. Envía tus borradores de Chat o cópialos en un archivo, también los que guardaste con **Ctrl+S**: se pierden cuando una ventana se reinicia o se cierra. Si elegiste **Finalizar sesiones** en **Ajustes → Terminal → Al cerrar una ventana**, cámbialo a **Preguntar siempre** y guarda. Si no, al cerrar una ventana terminan sus programas, quizá sin preguntar.
2. Haz una copia privada de `~/.config/gladterm` y `~/.local/state/gladterm`. En Windows, copia `%APPDATA%\gladterm` y `%LOCALAPPDATA%\gladterm`. Si has definido `XDG_CONFIG_HOME` o `XDG_STATE_HOME`, copia en su lugar la carpeta `gladterm` que hay allí.
3. Instala la nueva versión como se describe abajo para tu paquete. El script del sitio web y Nix la reciben unos minutos después de la publicación. Tus terminales siguen, salvo con Homebrew y el ZIP de Windows.
4. Cuando tus programas hayan terminado, elige **Reiniciar servicio** en **Ajustes → Acerca de y actualizaciones**. **Esto termina todas las terminales y borra su historial.** Hasta entonces, las nuevas reglas de permisos no se aplican por completo y algunos otros cambios no funcionan. Tras actualizar con Homebrew o el ZIP de Windows, no necesitas este paso.

Cómo hacer el paso 3:

- **deb, rpm, paquete de Arch, tar.gz o script del sitio web:** instálalo y elige **Reiniciar ventana** en **Ajustes → Acerca de y actualizaciones**.
- **AppImage:** descarga el archivo nuevo y hazlo ejecutable. Cierra todas las ventanas con **Mantener en ejecución** y abre el archivo nuevo.
- **Nix:** ejecuta `nix profile upgrade gladterm`, o `nix run --refresh github:gladoffice/gladterm` si lo inicias así. Cierra todas las ventanas con **Mantener en ejecución** y vuelve a abrir GladTerm.
- **Homebrew en macOS o Linux:** termina tus sesiones, sal de GladTerm y ejecuta `gladterm stop` en otra terminal. Después ejecuta allí `brew update && brew upgrade --cask gladterm`.
- **Imagen de disco de macOS:** cierra todas las ventanas con **Mantener en ejecución** y sal de GladTerm. Sustitúyelo en **Aplicaciones** y vuelve a abrirlo.
- **Instalador de Windows:** ejecútalo y mantén la opción **Keep all sessions running** (mantener todas las sesiones en ejecución). Después elige **Reiniciar ventana** en **Ajustes → Acerca de y actualizaciones**.
- **ZIP de Windows:** termina tus terminales y cierra todas las ventanas. Ejecuta `.\gladterm.exe stop` en la carpeta de GladTerm con otra terminal, sustituye la carpeta y abre GladTerm.

`gladterm stop` se niega mientras `gladterm list` muestre una sesión, aunque su programa haya terminado. Guarda la salida que necesites y después elimina cada una con `gladterm close ID`. **Esto finaliza su programa y borra su historial.**

En macOS tienes que volver a [permitir el primer lanzamiento](macos.md#open-an-application-that-is-not-notarized).

**Reiniciar ventana** se niega mientras una ventana tiene cambios sin guardar, un borrador, una pestaña de otro host o una vista de un complemento. Ciérralos primero.

**Hosts remotos:** actualiza también GladTerm en cada host SSH. Ambos lados necesitan la misma versión, y un reinicio aquí no reinicia el servicio allí. **Archivos en el host** solo funciona después de que el servicio del host haya arrancado con la nueva versión.

Para volver atrás, termina tus terminales, cierra todas las ventanas y ejecuta `gladterm stop` en otra terminal. Después instala de nuevo la versión anterior. La v1.0.0-alpha.1 sustituye FFmpeg y 7-Zip en su carpeta, aunque hayas puesto allí los tuyos. En Windows, también borra los archivos con nombres como `gladterm.exe.old-1`. Mueve antes tus propias copias. La v1.0.0-alpha.1 se abre con ajustes más nuevos y usa sus valores predeterminados para los que no conoce. Las versiones anteriores necesitan tu copia.

### Qué se comporta de otra forma

Los atajos que figuran aquí son los de Linux y Windows. macOS usa **Command** en la mayoría. **Ajustes → Atajos de teclado** muestra los tuyos.

- **Han cambiado los números de las páginas de Ajustes.** La nueva página Modo de chat tiene **Ctrl+4**. Agentes es ahora **Ctrl+5**, Idioma **Ctrl+6**, Hosts **Ctrl+7**, Complementos **Ctrl+8**, Atajos de teclado **Ctrl+9** y Buscar **Ctrl+0**. Herramientas y notificaciones ya no tiene número.
- **Sin historial de borradores en Chat.** **Ctrl+S** y **Ctrl+R** ya no guardan ni buscan borradores en el cuadro de mensaje, y el botón ha desaparecido. Para los mensajes que enviaste, usa la lupa de Chat o **Conversaciones con IA** (**Ctrl+Alt+A**).
- **El índice de conversaciones se vuelve a crear.** Por eso, la primera búsqueda en **Conversaciones con IA** puede tardar más. El índice de la versión anterior desaparece tras una semana sin uso.
- **La rueda avanza varias líneas en `less` y `man`.** Antes era una. **Líneas por paso de rueda** en **Ajustes → Terminal** fija el número, 3 de forma predeterminada.
- **Más teclas con Ctrl hacen lo que hacen en xterm.** **Ctrl+Shift+\\** no hacía nada antes. Ahora cierra muchos programas, como **Ctrl+\\**.
- **Git y el Editor detectan automáticamente los cambios de otros programas** mientras están visibles. El Editor recarga un archivo solo si no tienes cambios sin guardar. Git todavía necesita **Actualizar** en algunos casos, por ejemplo después de `git push`.
- **Page Up y Page Down** mueven el cursor una pantalla en los editores de texto y hexadecimal. Con **Shift**, seleccionan.
- **Ve el comando completo de un agente antes de permitirlo.** Las respuestas que permiten un comando largo solo funcionan después de que su final haya estado visible. **End** lleva allí. Si la ventana cambia de tamaño, vuelve a mirar el final.
- **Algunos agentes esperan un clic tras un reinicio.** Si un agente informó de su propio comando para reanudar, solo continúa por sí mismo si ese comando no añade nada a aquel con el que empezó su sesión. Otra conversación, otro modelo, proveedor o nivel de razonamiento no es problema. Con cualquier otra diferencia, el panel muestra el comando y **Continuar aquí**.
- **Permitir siempre dura hasta que lo quites en Ajustes.** Después de quitarlo y guardar, también se vuelve a preguntar por los agentes que ya están en ejecución.
- **En Linux y macOS, la carpeta predeterminada del servicio debe ser privada.** Los comandos `gladterm` solo se conectan si te pertenece y los demás usuarios no tienen acceso a ella, como con el modo 0700. El error indica la carpeta. Un socket de otra carpeta elegido con `--socket` no se ve afectado.
- **Las variables de otras terminales no llegan a tus programas.** Esto incluye `TERM_PROGRAM`, `TMUX`, `VTE_VERSION`, `WT_SESSION` y similares. Si defines una a propósito, hazlo en el archivo de inicio de tu shell. `startup.lua` también sirve, pero entonces las pestañas nuevas no tienen marcas de prompt ni atajos del shell.
- **Ajustes permanece abierto mientras un agente, un host o un archivo JSON tiene cambios sin guardar.** Guárdalos o descártalos primero. Esto también se aplica antes de guardar otra página.
- **El Editor conserva un documento cuyo archivo ya no está,** por ejemplo después de que otro programa lo borrara. **Guardar** no vuelve a crear el archivo.
- **Windows y GNOME preguntan por el trabajo sin guardar** antes de cerrar sesión, reiniciar o apagar. Si continúas de todos modos, el trabajo sin guardar se pierde. GNOME sigue adelante por sí solo al cabo de aproximadamente un minuto si no cancelas. Solo pregunta si GladTerm está en el menú de aplicaciones, cosa que una AppImage no hace por sí sola. Un apagado o reinicio forzado, por ejemplo por una actualización nocturna, no pregunta.
- **Dos archivos con el mismo nombre en un archivo ZIP, 7z o RAR se conservan ambos.** El segundo recibe un número, como en `name_1.txt`. En macOS y Windows, esto incluye `README` y `readme`.
- **Git ejecuta el primer `git` de tu `PATH`** en Linux y macOS, por ejemplo el de Homebrew o Nix. Necesita Git 2.26 o posterior.
- **Una pregunta nueva en Chat no acepta teclas durante medio segundo.** Esto vale para los formularios, las tarjetas de permisos y el aviso original. Así, las letras que estabas escribiendo no pueden responderla. Una tecla mantenida solo cuenta después de soltarla. Los clics cuentan al instante.
- **Intro se ignora durante un segundo después de un pegado rechazado**, en todos los programas, para que no pueda ejecutar lo que quede en el prompt. Puedes seguir escribiendo.
- **Los comandos de barra muy largos para Codex se rechazan en Chat**, porque Codex toma más de 1.000 caracteres como texto normal. Usa **F6**.
- **GladTerm define dos variables para Claude Code:** `CLAUDE_CODE_IMAGE_THUMBNAILS` y `CLAUDE_CODE_FORCE_TERMINAL_IMAGES`. Para desactivar las imágenes, pon la primera en `0`. Dentro de tmux y screen, y en un `claude` que inicies por SSH, GladTerm no define nada.
- **En Linux, las notificaciones llevan el nombre GladTerm.** Si creaste reglas para `gladterm-ui` en los ajustes de tu escritorio, créalas de nuevo.

### Para scripts y agentes

- **`gladterm wait` y `gladterm agent wait` terminan con el código de salida 3** unos cinco segundos después de que el agente se haya ido, salvo que también esperes `exited`. Antes podía tomar el estado del shell por el estado del agente.
- **`gladterm agent message --wait` termina con el código de salida 4** si GladTerm no puede saber qué respuesta corresponde a tu mensaje. Revisa la terminal y no lo vuelvas a enviar.
- **`gladterm agent message` ejecuta tus hooks de prompt** también cuando no hay ningún Chat abierto. Si un hook cambia o bloquea el texto, no se envía nada.
- **`gladterm agent draft` se rechaza** mientras el cuadro de mensaje tiene el foco del teclado, aunque esté vacío. `--replace` también se niega si Deshacer no pudiera recuperar el borrador anterior.
- **`gladterm terminal close` necesita `--force`** también mientras el propio shell espera una entrada, por ejemplo en `read`. Esto funciona en los shells que marcan sus comandos, como hacen las pestañas nuevas de Bash, Zsh y PowerShell salvo que uses `startup.lua`. `gladterm pane close --end` también lo necesita con trabajos en segundo plano.
- **`gladterm editor find` necesita el permiso Lectura.** De forma predeterminada, GladTerm te pregunta antes de que un agente lo use.
- **`gladterm cli send-text` y `gladterm.send_text` en Lua se rechazan** mientras el agente de esa terminal espera una aprobación.
- **Dos números distintos para un mismo destino son un error** con el código de salida 6. Repetir el mismo número sigue funcionando. `--tab` también es un error si la pestaña tiene varias terminales posibles. Usa entonces `--pane`.
- **`gladterm terminal wait --text` y `--regex`** devuelven una posición detrás de la línea que coincidió. La misma coincidencia no vuelve a contar. Para un programa que sigue en esa línea, usa la posición menos 1.
- **Los scripts de Lua** deben volver a listar las terminales o abrir una nueva después de que el servicio se reinicie. Los números de sesión antiguos se rechazan.
- **`gladterm file checksum --save`** no escribe en un enlace simbólico.
- **`gladterm layout save` rechaza una disposición que no se podría restaurar**, como una con más de 16 ventanas o 200 paneles.
- **`gladterm skill --install`** no reemplaza un archivo que hayas modificado.

## Qué cambia en beta.1

Los cambios de [Qué se comporta de otra forma](#what-behaves-differently) no se repiten aquí.

### Novedades

#### Chat

- **Mensajes a dos lados.** Tus mensajes están a la derecha y los del agente a la izquierda, en burbujas. **Copiar**, **Citar** y los demás botones de un mensaje aparecen cuando el puntero está sobre él.
- **Una página para el chat en Ajustes.** **Ajustes → Modo de chat** pone todos los mensajes a la izquierda, hace las burbujas tan anchas como el chat o muestra siempre los botones. **Desactivar modo de chat** deja a los agentes en su terminal.
- **Tus propios mensajes** conservan sus saltos de línea y muestran su Markdown con formato, como las respuestas. Un mensaje con Markdown, tuyo o una respuesta, tiene un botón que muestra su código fuente.
- **Los vídeos que envía Claude Code** tienen una pequeña vista previa. Haz clic en ella para reproducir el vídeo en el Editor.
- **Haz clic derecho en una imagen de Chat** para abrirla en el Editor o en otra aplicación, copiarla o guardarla.
- **Tareas.** Una línea sobre el cuadro de mensaje muestra cuántas tareas de Claude Code o Codex están hechas y cuál es la actual. Haz clic para ver la lista completa. Desaparece cuando todo está hecho.
- **Cambios de una edición.** En un chat local de Claude Code, haz clic en **Edit**, **MultiEdit** o **Write** para ver qué cambió. Vuelve a hacer clic para ocultarlo. También funciona con el teclado.
- **Mensajes nuevos.** Si llegan respuestas mientras lees más arriba o en otra pestaña, una línea marca la primera y **Más reciente** muestra cuántas son.
- **Salta entre tus propios mensajes** con **Alt+Shift+Page Up** y **Alt+Shift+Page Down** (Option en lugar de Alt en macOS).
- **Comandos y habilidades.** La lista tras `/` incluye tus propios comandos y habilidades de Claude Code, de tu carpeta personal y del proyecto. En Codex, `$` lista tus habilidades. Elegir una solo rellena el texto. Las habilidades que vienen con complementos de estos programas no se listan.
- **Mensajes a Codex durante un turno.** Codex añade el mensaje al turno en curso o lo guarda para el siguiente. Chat lo muestra como **En cola** mientras Codex lo guarda.
- **Más cambios de archivos como formulario.** Cuando Claude Code cambia varios lugares de un archivo, Chat muestra ahora la solicitud como formulario. En Linux, también lo hace cuando Antigravity quiere crear un archivo y ofrece permitir siempre el acceso. En caso de duda, se mantiene el prompt original.
- **Salida de comandos locales.** Si escribiste `claude` en un shell, Chat muestra los comandos que Claude Code ejecuta por sí mismo, como `/context`, y lo que imprimen.
- **Motivos de espera.** Chat nombra más pantallas que le impiden enviar, como una pregunta sobre si confiar en una carpeta o una cuota agotada en Antigravity.
- **Diálogos de servidores MCP.** En una sesión local de Claude Code, Chat muestra el prompt original cuando un servidor MCP te pregunta algo.
- **Solicitudes en las notificaciones del escritorio.** Mientras una pestaña muestra Chat, una notificación puede mostrar el comando, el nombre del archivo o la primera línea de una pregunta. Activa **Mostrar las solicitudes de los agentes en el escritorio** en Ajustes. Está desactivado de forma predeterminada, porque el texto puede aparecer en la pantalla de bloqueo. GladTerm oculta los posibles secretos, pero se le pueden escapar algunos.
- **Selecciona texto en las líneas de estado** bajo el cuadro de mensaje arrastrando, con doble clic o con triple clic.
- **Los avisos de Codex** aparecen como una línea en Chat, por ejemplo cuando su revisión automática rechaza algo.
- **Respuestas después de un turno.** Chat muestra lo que un agente ACP escribe por sí mismo, por ejemplo cuando termina un comando en segundo plano.
- **Las conversaciones de Codex comprimidas** (`.jsonl.zst`) se pueden leer y buscar.
- **Imágenes y archivos de Claude Code.** En una conversación local, Chat muestra pequeñas vistas previas de las imágenes que Claude Code lee. Los archivos que te envía aparecen como un mensaje suyo, con descripción, tamaño y vistas previas. Si escribiste `claude` en un shell, Chat también muestra las imágenes que pegas.
- **Los hallazgos de una revisión** hecha por Claude Code aparecen como una lista.

#### Terminal y pestañas

- **Imágenes en Claude Code.** Sus vistas previas necesitan Claude Code 2.1.346 o posterior con renderizado a pantalla completa, en Linux o macOS. Inícialo desde el menú **+**, con `gladterm claude` o en una pestaña de Bash o Zsh.
- **Usa en otro sitio una imagen de la terminal.** Haz clic derecho en ella para abrirla en el Editor o en tu aplicación predeterminada, copiarla o copiar su ruta, o guardarla. Mantén **Shift** mientras haces clic derecho en un programa que usa el ratón, como Claude Code, o si el clic derecho pega.
- **Reabre también paneles y vistas cerrados.** **Ctrl+Alt+Shift+T** recupera la pestaña, el panel o la vista que cerraste en último lugar, como Archivos o Git, pero no Archivos en el host. Púlsalo otra vez para el anterior, hasta diez. Los paneles y las vistas se olvidan cuando se cierra su ventana.
- **Un mensaje claro cuando no se pueden abrir más terminales.** Te pide que cierres algunas que no necesites.

#### Archivos y Editor

- **Archivos en el host.** Elígelo en el menú de la pestaña de una terminal SSH o en la paleta de comandos. Muestra textos de hasta 4 MiB e imágenes de hasta 8 MiB y busca por texto o por nombre. **Ctrl+S** guarda tus cambios. Los cambios y el historial de Git son solo de lectura. GladTerm comprueba justo antes de guardar si el archivo ha cambiado entretanto y, en ese caso, no guarda encima. Si la conexión se corta mientras se guarda, avisa cuando no puede saber el resultado.
- **Marcadores** para hasta 100 carpetas y 100 archivos, compartidos por todas las ventanas. Siguen a un archivo que renombres o muevas en GladTerm.
- **Archivos abiertos recientemente.** Haz clic en la dirección del Editor o pulsa **Ctrl+L**. Escribe parte de un nombre para filtrar la lista. **Borrar historial** la vacía para todas las ventanas y conserva tus marcadores.
- **Tareas en Markdown.** Haz clic en una casilla de la vista previa para marcarla o desmarcarla. **Guardar**, **Descartar** y **Ctrl+Z** funcionan como después de escribir. Las casillas dentro de una tabla no reaccionan.
- **Más cosas con el teclado.** El selector de color para dibujar sobre imágenes y la lista de codificaciones ahora funcionan con las teclas de flecha.

#### Ajustes

- **Complementos** muestra el nombre, la versión, las ubicaciones y los archivos de cada complemento de una carpeta antes de que lo actives. También muestra las diferencias antes de una actualización.
- **Altura de la franja de complementos** define el espacio para complementos bajo la terminal, de 24 a 96 píxeles.
- **Partes de la ventana.** Bajo un complemento activado, un interruptor por cada parte indica si la dibuja el complemento o GladTerm.
- **Alt+I** muestra la ayuda, y **Alt+S** abre el archivo JSON de una página.

#### Línea de comandos y complementos

- **Complementos en carpetas, como experimento.** Un complemento puede dibujar en pestañas, la barra de herramientas, la barra de estado, Chat y un panel. `gladterm plugin install FOLDER` instala uno y lo deja desactivado hasta que lo actives. Un botón de un complemento puede ejecutar un comando de GladTerm, pero solo cuando lo pulsas. Se le aplican los [permisos de los agentes](cli.md#permissions-of-agents). Instala solo complementos en los que confíes.
- **Los complementos pueden sustituir partes de la ventana:** la ventana vacía, la página de bienvenida de Chat, el título de una pestaña y la parte izquierda de la barra de estado. Si el complemento falla o está desactivado, GladTerm las dibuja por sí mismo.
- **Los complementos pueden guardar un pequeño estado y redactar borradores por ti.** Un botón puede poner texto en el cuadro de mensaje vacío de Chat. Pregunta primero si el cuadro no puede mostrarlo todo, y nunca envía.
- **Desactiva los complementos** con `gladterm plugin off`, con **Desactivar todos los complementos** en la paleta de comandos, o arranca con `gladterm --no-plugins`.
- **Autocompletado para Fish.** Carga [una vez](cli.md#shell-completion) el archivo del código fuente, y **Tab** completa los comandos de GladTerm.
- **`gladterm permission list`** también nombra las sesiones en las que un agente tiene un permiso hasta que terminen.
- **[Una página sobre compatibilidad](compatibility.md).** Dice qué sistemas se admiten, qué cambia una actualización y en qué pueden confiar los scripts.

#### macOS

- **Un motivo para los programas que parecen sin sesión iniciada.** Si un comando por SSH arrancó el servicio, los programas de sus terminales no pueden usar el llavero de inicio de sesión. GladTerm ahora lo dice y te indica qué hacer.
- **Los programas de una terminal pueden pedir acceso** a Bluetooth, contactos, calendarios, fotos y tu ubicación. macOS te pregunta. Esto aún no se ha probado en un Mac real.

### Cambios

#### Chat

- **La espera termina a los 15 segundos.** Si un programa no confirma un mensaje, Chat deja de esperar y conserva tu borrador. Revisa la terminal antes de volver a enviarlo.
- **Los errores breves de lectura** ya no cierran Chat. Lo reintenta durante tres segundos sin enviar nada.
- **Los planes** solo se pueden aprobar en Chat cuando el plan completo está visible. Si la vista previa ocultara una parte, Chat muestra el código fuente.
- **Tus prompts aparecen como los escribiste.** Caracteres como `**` y `#` ya no desaparecen.

#### Terminal y pestañas

- **Las preguntas de permiso son más estrictas.** **Permitir una vez** para una terminal vale solo mientras se ejecuta allí el mismo programa. Si algo cambió, GladTerm rechaza el comando. La pregunta muestra los caracteres invisibles y el número de la terminal.
- **Cerrar es más cuidadoso.** GladTerm vuelve a mirar justo antes de cerrar algo y pregunta por trabajo o programas nuevos desde tu respuesta.
- **Lo pegado se comprueba de nuevo** justo antes de que el texto llegue al programa.
- **Los comandos no escriben en una terminal** cuya pantalla muestra una pregunta de permiso que GladTerm conoce.
- **Las invitaciones para otro dispositivo** caducan a los dos minutos, aunque el equipo entre en reposo entretanto.
- **Un doble clic cuenta una sola vez** en una pregunta o en un botón como **Preparar archivo**, **Reemplazar todo** u **Olvidar**. Ya no pulsa además lo que aparece en el mismo sitio.
- **Mejor con un lector de pantalla.** Las listas dicen tu posición, y se leen los diálogos, las preguntas y los errores. También el estado del agente en una pestaña, las sumas de comprobación y las filas del menú Herramientas. Una ventana permanece en silencio mientras usas otra.
- **Los mensajes y avisos** se mueven con su terminal a otra ventana.
- **Se reconocen correctamente más agentes.** Se arrancaron dieciséis agentes con sus programas reales. Cursor conserva su nombre y su logotipo, Cline y Gemini CLI muestran que preguntan por una carpeta, y Kilo y Letta muestran cuándo están listos.

#### Archivos y Editor

- **Guardar como** ya no sustituye ni elimina un archivo que otro programa puso entretanto en el mismo lugar. Si un archivo nuevo no se pudo escribir por completo y queda una parte, GladTerm la nombra.
- **Sumas de comprobación.** **Restablecer** vuelve a calcular de inmediato. Una lista pegada se compara por nombres de archivo completos.
- **Actualizar en Archivos** está ahora en la fila superior, junto a **Carpeta superior**. La dirección tiene más sitio.
- **Un enlace a una carpeta en Markdown** sin `README.md` selecciona la carpeta en Archivos en lugar de abrir otro programa.

#### Ajustes

- **El texto atenuado y los enlaces se leen mejor** en todos los temas incluidos. En el tema claro, también las etiquetas, el código en línea, los colores de estado y las tarjetas de permisos.
- Se corrigieron **unos 500 textos traducidos**.

#### Línea de comandos y complementos

- **El autocompletado de Bash y Zsh** conoce más comandos y opciones, como `inline` y `--no-plugins`.

#### Windows

- **Las terminales nuevas ven las variables cambiadas.** Un programa que instales después se encuentra sin reiniciar el servicio.
- **El instalador toca menos cosas.** Solo termina el servicio de la carpeta que actualiza, y solo elimina los archivos y la entrada de PATH que anotó como propios. No toca las entradas de menú ni las carpetas de otros programas. La entrada de PATH de alpha.1 no tiene esa anotación, así que elimínala tú si desinstalas GladTerm.

### Correcciones

#### Chat

- **Enviar** ya no se queda bloqueado en una pestaña oculta, y un mensaje que llegó ya no vuelve como borrador. Su panel solo puede moverse a otra ventana después de que el agente lo haya recibido.
- Chat sigue `/clear` y `/resume` también cuando arrancaste `claude` sin el lanzador de GladTerm.
- Chat sigue `/branch` a la nueva conversación. Para ello se necesita Claude Code 2.1.214 o posterior.
- Chat envía a Codex también los mensajes que terminan con una habilidad o un nombre, como `$review` o `@name`. Antes, el texto se quedaba en la entrada de Codex.
- Chat continúa tras `/tui` y `/restart`, y en este equipo también tras `/fork`.
- Los mensajes anteriores a una imagen grande permanecen en Chat, y un carácter dañado ya no oculta un mensaje ni termina una sesión ACP.
- Después de aprobar un comando, Chat puede volver a enviar a un Claude Code gestionado por SSH antes de que termine el comando.
- **Copiar** y **Citar** toman el mensaje completo, también cuando Chat solo muestra su final.
- **Copiar código** copia todas las líneas de un diff.
- Los enlaces con nombres en chino, japonés o coreano dentro de una tabla conservan su dirección completa.
- Las respuestas de agentes ACP ya no se pierden por sus identificadores de mensaje.
- Una pregunta de OpenCode ya respondida se cierra aunque haya otra pendiente.
- Tras `/fork` o `/background`, un mensaje va solo a la conversación que muestra Chat. Si GladTerm no puede saberlo, Chat se detiene y conserva tu borrador.
- Una solicitud de OpenCode o de un agente ACP muestra todo lo que pide antes de que puedas permitirla.
- La búsqueda en **Conversaciones con IA** también encuentra conversaciones si el proyecto o la carpeta del historial es un enlace.
- Una respuesta a OpenCode que ha fallado se puede dar de nuevo.
- Al cerrar la ventana de **Conversaciones con IA** también se detiene su indexación.

#### Terminal y pestañas

- **Clics en notificaciones.** En Wayland, un clic en una notificación del escritorio ahora trae la ventana de GladTerm al frente. Antes se abría la pestaña correcta, pero la ventana quedaba detrás de otros programas. Un clic en una pregunta de GladTerm ahora muestra la ventana que pregunta.
- La ventana ya no se cierra inesperadamente en el primer arranque tras reiniciar el equipo.
- Una división con muy poco espacio ya no provoca el cierre inesperado de la ventana.
- **Backspace** borra un carácter entero en los programas que leen líneas, como `cat`. Antes, parte de un carácter chino se quedaba en la entrada.
- Cerrar una terminal también termina los programas que inició su programa, incluso si algo como `nohup` arrancó el servicio.
- Un clic en una vista o en una entrada de menú que se acaba de cerrar ya no cierra la ventana.
- Las imágenes que copias en GladTerm se pueden pegar en otros programas de Linux.
- Una tecla que sigues pulsando después de cerrarse un menú o diálogo ya no escribe en la terminal.
- Una copia tardía ya no sustituye algo que copiaste después.
- Un agente que terminó ya no deja en el shell su estado ni sus modos de teclado.
- **Ctrl+Z** ya no congela la pestaña de Codex u OpenCode.
- Una carpeta de ajustes lenta o inaccesible ya no detiene todas las terminales.
- GladTerm abre sus ventanas también cuando una carpeta de proyecto guardada en la red no responde.
- En Linux, las terminales y los archivos locales siguen funcionando mientras una carpeta de red no responde. Con más de 64 acciones esperándola, cada una de más todavía puede retener las terminales unos segundos.
- La ventana de búsqueda se abre sin esperar a sus entradas guardadas.
- Una terminal silenciada permanece en silencio en todas las ventanas.
- El texto junto a caracteres anchos e imágenes ya no pierde letras con el motor Alacritty.
- Una imagen guardada del historial de desplazamiento muestra los subrayados como la ventana y sigue el ajuste de reducir el movimiento.
- **Ctrl+C** y otras teclas vuelven a funcionar en el shell al terminar Vim.
- Emacs elige colores legibles en un tema oscuro y entiende **Alt+Backspace** y **Alt+Enter**.
- `tput init` y `tset` ya no borran la pantalla.
- `tmux` arranca también cuando el servicio de GladTerm se inició dentro de tmux.
- Los programas pueden copiar texto y mostrar imágenes de iTerm2 también cuando los datos tienen saltos de línea, como los escribe el comando `base64`.
- Las imágenes del `imgcat` actual aparecen. Tienen el tamaño que pide el programa y se reducen para caber en la línea.
- Las marcas de prompt y las imágenes permanecen junto a su texto cuando cambia el ancho, también si un prompt empieza en mitad de una fila. **Ctrl+Shift+Up** también encuentra prompts anteriores a **Ctrl+L**. Un cambio de ancho mientras se ejecuta un programa de pantalla completa sigue perdiéndolos.
- Una imagen demasiado grande para el chip gráfico ya no oculta el resto de la terminal.
- Las teclas numéricas como 1️⃣, y en Windows las banderas de Inglaterra, Escocia y Gales, aparecen como un solo emoji.
- En Windows y macOS, las ventanas nuevas, Ajustes y Buscar se abren en la pantalla que usas, y una ventana guardada vuelve a su pantalla.
- Una imagen diminuta se ve nítida al ampliarla, y sus bordes ya no toman colores de otras imágenes.
- Un pegado de más de 128 KiB se rechaza sin pausar la terminal.
- El movimiento del ratón ya no puede bloquear el teclado cuando un programa deja de leer.

#### Hosts remotos

- Tras un cambio de red, **F5** vuelve a conectar una pestaña y recupera el control. Si cerraste la pestaña, abre su sesión con **Observar** y elige **Tomar el control**. Esto funciona hasta que salgas de GladTerm. Ambos equipos necesitan la nueva versión para esto.
- Un reenvío de puertos fallido o `ClearAllForwardings yes` en tus ajustes de SSH ya no impide la conexión.
- Tienes un minuto para confirmar una clave SSH o tocar una llave de seguridad. **Esc** cancela.
- Un pegado largo llega por conexiones más lentas que antes. Consulta los [límites conocidos](#known-limits) para los muy largos.
- GladTerm puede volver a conectar después de que el sistema limpie su carpeta temporal.
- Si el host rechaza algo, GladTerm da el motivo en lugar de informar de una conexión fallida.

#### Archivos y Editor

- Moverse hacia la izquierda más allá de un emoji compuesto ya no provoca el cierre inesperado de la ventana.
- **Ctrl+S** mientras aún dibujas en una imagen guarda también el trazo.
- Al cerrar una imagen se pregunta por un recorte o un tamaño que aún no has aplicado.
- Con un archivo en dos Editores, una edición en uno ya no altera el texto que estás componiendo en el otro.
- Dos ventanas de un mismo equipo ya no pueden guardar el mismo archivo en NFS en el mismo instante y perder una versión.
- Se pueden guardar archivos en unidades de red sin bloqueos de archivos.
- Cambiar solo las mayúsculas y minúsculas de un nombre funciona en discos que no las distinguen.
- En Linux, las líneas largas en árabe, hebreo o persa muestran todo su texto al ajustarse.
- Un enlace de un archivo comprimido ya no puede sustituir a otro archivo extraído antes que él.
- Las carpetas copiadas conservan sus permisos. La copia de un registro que sigue creciendo llega a su fin.
- **Cortar** conserva el texto si el portapapeles no lo acepta.
- Control de versiones ya no pasa por alto archivos guardados mientras estaba ocupado.
- La búsqueda funciona en carpetas en kernels de Linux anteriores a 5.8.
- Archivos vuelve a mostrar una carpeta cuando reaparece, por ejemplo después de cambiar de rama.
- La vista previa de un archivo Markdown muestra por sí sola una imagen nueva junto al archivo. Las demás imágenes nuevas o cambiadas aparecen mientras su carpeta está abierta en Archivos.
- **Arriba** y **Abajo** mantienen la columna al pasar por líneas más cortas.
- Hacer zoom con **Ctrl** y un panel táctil ya no salta al tamaño más grande o más pequeño.
- Una Live Photo conserva su botón de vídeo cuando cambias de pestaña mientras carga.
- El Editor ya no pasa por alto un cambio guardado mientras todavía carga el archivo.
- Más dibujos SVG, como los de Illustrator, se abren como imágenes en el Editor.
- Puedes soltar en el Editor un archivo de una carpeta enlazada.
- Archivos puede cerrar una carpeta que no puede leer, e indica cuando una carpeta solo tiene elementos ocultos.
- Los archivos ZIP con nombres antiguos en chino, japonés o coreano muestran y extraen nombres legibles en Linux y macOS. Algunos nombres cortos aún pueden adivinarse mal.
- Se pueden leer listas de sumas de comprobación de Windows PowerShell. Los archivos que ocultan su tamaño, como `/proc/version`, ya no obtienen una suma incorrecta.
- Commits y Árbol de trabajo muestran cuando un submódulo apunta a otro commit.
- Git abre repositorios de otras cuentas que añadiste a `safe.directory`. Para ello se necesita Git 2.38 o posterior.
- En un clon parcial, cambiar de rama ya no elimina archivos si faltan contenidos. GladTerm se niega antes de cambiar nada.
- Los archivos de texto en Git LFS ya no parecen completamente modificados.
- Si falla la carga de más historial de Git, la lista se conserva. Las fusiones muestran su parche diga lo que diga `log.diffMerges`.
- Git detecta los cambios sin guardar también en archivos que abriste a través de un enlace.
- Si la extracción de un archivo comprimido falla al final, los archivos de otros programas permanecen.

#### Ajustes

- Restablecer las últimas búsquedas conserva la agrupación de Sesiones.
- Un color o una fuente que cambies como JSON desde **Acerca de y actualizaciones** ya no se pierde al guardar.
- Los temas de color que son enlaces simbólicos aparecen en la lista.
- Todas las ventanas abiertas adoptan de inmediato los colores y fuentes nuevos.
- Los temas de VS Code, JetBrains y Sublime Text conservan más de sus colores.
- **Complementos** y **Hosts** muestran los cambios hechos fuera de Ajustes.
- Si una carpeta no puede tener índice de búsqueda, el mensaje da el motivo real.
- Los textos largos se quedan dentro de sus diálogos, y los acortados se muestran completos en un globo de ayuda.

#### Línea de comandos y complementos

- `gladterm terminal get` y `terminal list` conservan el título que puso un programa.
- `gladterm terminal read --wrapped` ya no omite el resto de una línea larga.
- `gladterm terminal run` detecta texto sin terminar en el prompt también cuando el cursor está al principio.
- `gladterm search terminals` y `gladterm search files` con `--context` ya no devuelven un resultado vacío cuando hay muchas coincidencias.
- Un límite de tiempo incorrecto se rechaza antes de ejecutar un comando, no después.
- Un error de un complemento o script es una sola línea corta que nombra lo que falló.
- Si un complemento no se puede eliminar por completo, se queda la versión instalada o el mensaje nombra la carpeta que queda.

#### Windows

- El historial de una terminal permanece completo cuando la ventana cambia de tamaño.
- Las letras escritas con AltGr, como `@`, `ą` o `ś`, llegan a la terminal y a todos los campos de texto en lugar de ejecutar un atajo. Esto aún no se ha probado en un equipo real.
- Los agentes se reconocen tanto si el nombre de su programa está en mayúsculas como en minúsculas, como `PI.EXE`.
- Chat con Claude Code funciona sin Git for Windows también si la ruta tiene un espacio o letras como `陈`.
- Pi instalado con npm vuelve a su conversación tras un reinicio.
- Las rutas con `\` en los argumentos de un agente se quedan como las escribiste en Ajustes.
- **Ctrl+Shift+S** y otras teclas de acciones que Windows no tiene quedan libres para tus propios atajos.
- `gladterm terminal signal` informa si no pudo terminar el programa.
- Un comando `gladterm` en espera ya no se queda colgado después de cerrarse el servicio o la ventana.
- Un programa relativo como `.\tool.exe` arranca desde la carpeta de la terminal nueva.

#### macOS

- Los agentes que se ejecutan en el Python de python.org o de Homebrew tienen ahora nombre y estado.
- Cada muesca de la rueda del ratón desplaza la terminal, también cuando la giras despacio.

#### Linux

- La desinstalación con el script de instalación solo elimina los archivos que puso un instalador. Puede ejecutarse de nuevo tras una interrupción.

#### Aplicación para el teléfono

Los paquetes no incluyen una aplicación para el teléfono. Si la compilas tú, vuelve a compilarla junto con esta versión.

- Una línea sin respuesta se queda como **Entrega sin confirmar** y nunca se vuelve a enviar sola.
- Los borradores se conservan si se pierde la conexión mientras la aplicación está abierta.

## Límites conocidos

- **Las terminales viven solo mientras vive el servicio.** Reiniciar el equipo o el servicio las termina y su historial se pierde. Los documentos sin guardar y los borradores de Chat no se recuperan tras un fallo.
- **Los complementos en carpetas son un experimento.** La interfaz puede cambiar en cualquier versión. No se han probado en macOS ni en Windows.
- **No abras dos veces una conversación de agente.** Dos programas pueden dañarla. GladTerm lo comprueba y pregunta si no puede saberlo.
- **El estado de algunos agentes se deduce de la pantalla.** Amp, Cursor, Devin, Droid y Kiro no se probaron después de iniciar sesión.
- **Las preguntas de permiso para agentes evitan errores.** No detienen un programa hostil que se ejecute con tu usuario ni a un agente al que se le haya dicho que las eluda. Usa un entorno aislado para eso.
- **Todavía no hay una revisión de seguridad independiente.**
- **Abre solo carpetas en las que confíes.** Archivos y Git ejecutan Git en ellas.
- **Un host remoto necesita Linux o macOS.** No uses hosts remotos en un equipo Windows que otras personas usen al mismo tiempo.
- **Los lectores de pantalla** se comprobaron con pruebas automáticas, no por una persona que use uno.
- **Los comandos y las opciones** todavía pueden cambiar durante la beta.
- **macOS** es una versión preliminar temprana y sin notarizar. macOS bloquea el primer lanzamiento hasta que lo permitas. Apenas se ha probado en Macs reales.
- **Windows** es una versión preliminar temprana y sin firmar, por lo que SmartScreen muestra una advertencia. Apenas se ha probado en equipos reales.
- **Los emojis de varios caracteres,** como las familias, pueden dejar un hueco detrás.
- **Preguntas antes de cerrar la sesión.** Lo que hacen GNOME y KDE se ha deducido leyendo su código fuente. Nadie lo ha probado todavía a mano. En otros escritorios, y en KDE Plasma sobre X11, guarda antes tu trabajo.
- **Texto hebreo y árabe ajustado a varias líneas.** El orden de las filas, el cursor y la selección todavía no son correctos. El texto en sí, la copia y la búsqueda no se ven afectados.
- **Un pegado muy largo por una línea lenta** puede cortar la conexión.
- **Muchísimas conversaciones guardadas.** Con mucho más de 10 GB, buscar un texto poco frecuente puede tardar minutos, porque el índice contiene unos 512 MB.
- **Guardar una imagen de la terminal con un nombre que ya existe** se puede rechazar en macOS 15 y posteriores. Elige otro nombre.
- **Imágenes en Chat.** Chat no muestra ninguna en las conversaciones remotas. Si GladTerm inició Claude Code, omite las imágenes de tus propios mensajes.
- Instala los programas de agentes por separado. Los paquetes no incluyen una aplicación para el teléfono.
- **Programas incluidos.** Los paquetes contienen [FFmpeg 8.0.4](https://github.com/FFmpeg/FFmpeg/commit/254f19d922331abe208bd4f0b7df0fb0d493fd4a) y [7-Zip 26.06](https://github.com/ip7z/7zip/commit/d3296e39e1f1f92c7b41c0c3848e65640428d42d). Los enlaces llevan al código fuente de exactamente esas versiones. [NOTICE.md](../NOTICE.md) tiene las licencias y cómo se compiló FFmpeg.
