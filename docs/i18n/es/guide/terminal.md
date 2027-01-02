# Terminal y teclado

[Guía](README.md) · [Todas las acciones de escritorio](../actions.md) · [Pestañas y paneles](workspace.md)

Una shell se inicia en **Terminal**. Cuando GladTerm ofrece una segunda vista, en la barra de título aparecen **Chat** a la izquierda y **Terminal** a la derecha. Selecciona **Terminal** para trabajar directamente con el programa.

En la ventana nativa, los programas pueden solicitar un cursor de bloque, subrayado o barra vertical, fijo o intermitente, mediante DECSCUSR. También pueden activar o desactivar el parpadeo con el modo privado 12. **Parpadear siempre**, en los ajustes de Terminal, anula la solicitud del programa de un cursor fijo. Los paneles sin foco muestran un contorno.

La cuadrícula dibuja subrayados sencillos, dobles, ondulados, de puntos y de guiones. Una sílaba o un emoji puede ocupar más de una celda. Si sus celdas comparten el mismo estilo, se selecciona como un todo.

La propia cuadrícula dibuja las líneas, marcos, bloques, sombreados, patrones braille, segmentos del prompt y símbolos de ramas Git, de manera que se unen sin espacios con cualquier tamaño y escala de fuente. La línea de estado situada debajo del mensaje en el chat hace lo mismo.

El servicio mantiene el historial de desplazamiento en la memoria y descarta las filas más antiguas al alcanzar el límite. La shell mantiene por separado su propio historial de comandos.

## Buscar un comando

Haz clic en el logotipo de GladTerm en la parte superior izquierda para abrir **Ajustes**. Selecciona **Hosts** para conectarte a otro ordenador. Elige **Alternar pantalla completa** en la paleta de comandos para activar la pantalla completa.

Haz clic en **+** para iniciar una shell. Sitúa el puntero sobre **+** para los programas o sobre **Nuevo panel** para las herramientas y [elige una pestaña, división o ventana](workspace.md#launch-a-tab-or-split). Sitúa el puntero sobre la lupa y elige **Comandos** para abrir la paleta de comandos, una sección de la [ventana de búsqueda](#scroll-and-find). Los programas siguen ejecutándose detrás de un cuadro de diálogo abierto. En un cuadro de diálogo, **Tab**, **Shift+Tab** y las teclas de dirección permiten moverse entre los botones, un contorno marca el que se pulsa con **Intro** y **Esc** cancela. En una terminal, **Tab** y **Shift+Tab** siempre se envían al programa.

- **Ctrl+Shift+P** abre la paleta de comandos. Busca por título, ID de acción o atajo mostrado. Prueba `pane.balance` en una pestaña dividida, selecciona la fila y pulsa **Intro**. La ventana de búsqueda se cierra y el comando se ejecuta en la pestaña activa.
- **Ctrl+Alt+K** abre el [editor de atajos de teclado](configuration.md#keyboard-shortcuts).
- **Ctrl+Alt+H** abre la ayuda. Esta guía enumera los valores predeterminados de Linux. Un entorno de escritorio puede interceptar un atajo antes de que GladTerm lo reciba.

## Seleccionar, copiar y pegar

Arrastra de un borde a otro de un carácter para seleccionar solo ese carácter. La selección se ajusta al límite de celda más cercano y mantiene intactos los caracteres anchos. Haz doble clic en una palabra o triple clic en una línea lógica visible, incluidas las líneas ajustadas automáticamente. Para seleccionar texto a lo largo de varias pantallas, haz clic en el inicio, desplázate hasta el otro extremo y utiliza **Shift+click**. También puedes mantener pulsado el botón izquierdo y girar la rueda mientras arrastras. Suelta el botón para terminar. Un nuevo clic inicia una nueva selección. Redimensionar, modificar filas seleccionadas o perder historial almacenado puede invalidar la selección. Mantén pulsada la tecla **Shift** para seleccionar o hacer clic con el botón derecho cuando una aplicación de terminal haya capturado el ratón.

**Ajustes → Terminal** incluye dos opciones independientes, ambas desactivadas de forma predeterminada. **Pegar con Ctrl+V** realiza las mismas comprobaciones del portapapeles que **Ctrl+Shift+V**. Si el portapapeles solo contiene una imagen, el programa recibe Ctrl+V, de modo que Claude Code puede adjuntarla. **Copiar el texto seleccionado con Ctrl+C** copia la selección y, si no hay ninguna, envía Ctrl+C al programa. Quita la selección antes de interrumpir un comando en ejecución. Deja Ctrl+V desactivado si lo utilizas para insertar caracteres literalmente en una shell o para seleccionar bloques en Vim.

Los programas del panel con el foco pueden copiar texto mediante OSC 52, por ejemplo, al seleccionar texto en Claude Code. Vim, Neovim y tmux requieren su propia opción OSC 52. Esto también funciona a través de SSH, no requiere un auxiliar como `wl-copy` y admite hasta unos 768 KiB. GladTerm ignora las solicitudes de otros paneles, ventanas inactivas y sesiones que solo estás observando. Una ventana que vuelve a estar activa en menos de dos segundos todavía acepta la solicitud, porque una herramienta como `wl-copy` puede quedarse con el foco un momento. Los programas nunca pueden leer el portapapeles. Para desactivar esta función, desmarca **Ajustes → Terminal → Permitir que los programas copien al portapapeles**. Si el servicio de sesiones se inició antes de una actualización, primero debes [reiniciarlo](../linux-release.md#switch-the-daemon).

Los programas que capturan el ratón pueden recibir eventos de rueda verticales y horizontales. GladTerm admite las coordenadas de celda clásicas y los [formatos de coordenadas ampliadas de xterm](https://invisible-island.net/xterm/ctlseqs/ctlseqs.html#h3-Extended-coordinates): UTF-8 (1005), SGR (1006) y píxeles SGR (1016). Los píxeles se refieren a celdas de 9 por 19, el tamaño que reciben los programas cuando lo solicitan. Se mantienen iguales con cualquier tamaño y escala de fuente, en divisiones y a través de SSH. Un programa que utiliza SGR recibe un evento de liberación independiente por cada botón que pulses. Mantén pulsada **Shift** y desplázate para leer el historial local en su lugar.

| En la cuadrícula de la terminal | Acción |
|---|---|
| Ctrl+Shift+C o Ctrl+Insert | Copiar la selección. Por defecto, Ctrl+C sin otras teclas se envía al programa. |
| Ctrl+Shift+V | Pegar el portapapeles |
| Shift+Insert o clic con el botón central | Pegar la selección primaria de Linux. Si un programa utiliza el ratón, puede recibir el clic directamente. |
| Clic derecho | Abrir el menú de la terminal de forma predeterminada. Con **Ajustes → Terminal → Clic derecho para copiar o pegar** activado, copiar el texto seleccionado y quitar la selección, o pegar si no hay nada seleccionado. |
| Shift+right-click | Abrir el menú de la terminal incluso cuando el programa captura el ratón. |
| Ctrl+click en la posición de un archivo fuente | Abrir `src/main.rs:12:4` o `/path/file#L12` en el editor. Las rutas relativas utilizan el directorio de trabajo del proceso local en primer plano en el momento del clic. En Windows, una ruta de otro equipo, como `\\server\share\main.rs:12` o una de una unidad de red asignada, solo se abre si ese directorio está en el mismo recurso compartido o unidad. En una terminal SSH, el archivo [se abre en Archivos en el host](remote.md#look-at-files-on-the-host) y nunca en este equipo. Una dirección `file://` de este equipo funciona igual, también sin número de línea y como destino de un enlace OSC 8, como los de `ls --hyperlink`. Si indica una carpeta, se abre en Archivos. Los sockets explícitos y los programas que capturan el ratón mantienen su propio comportamiento. |
| Ctrl+= o Ctrl++ / Ctrl+- / Ctrl+0 | Ampliar, reducir o restablecer la fuente de la cuadrícula de este panel |

Al finalizar un arrastre también se escribe la selección en PRIMARY de Linux. Otras aplicaciones pueden leerla. Las dos formas de pegar rechazan los caracteres de control. Para pegar saltos de línea y tabuladores, el programa debe activar el modo de pegado entre delimitadores. Si se bloquea el pegado, elimina los saltos de línea finales o pega una línea cada vez. GladTerm no añade Intro. Un programa interactivo puede seguir respondiendo a un solo carácter.

## Utilizar un lector de pantalla

GladTerm describe su ventana a Orca en Linux, VoiceOver en macOS y NVDA o Narrador en Windows. No tienes que activar nada. La descripción solo existe mientras se ejecuta uno de estos programas.

- Una terminal ofrece las filas que ves, el cursor y la selección. El nuevo contenido se lee cuando deja de llegar. Durante un flujo largo, el texto se actualiza cada cinco segundos y solo cuenta la última pantalla.
- En Linux y macOS, mientras un programa lee una contraseña sin mostrarla, la terminal se convierte en un campo de contraseña sin ningún texto. Esto incluye el texto que hay encima del prompt. Se recupera después de pulsar **Intro**.
- Los programas a pantalla completa como Vim ofrecen su texto para revisarlo. En macOS y Windows sus cambios no se leen en voz alta.
- El chat ofrece cada mensaje bajo un encabezado con su autor. Las respuestas se leen cuando están completas, hasta 1.000 caracteres. Las solicitudes de permiso se leen de inmediato. Las llamadas a herramientas no se leen en voz alta.
- Al elegir una respuesta mediante el teclado a una solicitud de un agente dirigida a GladTerm, antes de pegar o en un [formulario del chat](../agents.md#answer-questions-and-permission-requests-in-chat), se lee la respuesta seleccionada. Una opción que concede permiso para más de esta única solicitud también anuncia «Advertencia».
- En una conversación de IA guardada, las teclas de dirección leen los mensajes uno tras otro.
- En Archivos, Git, las listas de búsqueda y configuración y los menús, las teclas de dirección leen la fila que seleccionan, incluso cuando un campo de texto situado encima mantiene el foco del teclado.
- Las listas, los menús y el árbol de Archivos dicen la posición de una fila y cuántas filas hay.
- El editor hexadecimal ofrece cada fila de bytes, y las teclas de dirección leen el byte seleccionado. La vista previa de un archivo Markdown ofrece sus títulos y su texto. Los enlaces de ese texto requieren el ratón.
- Las preguntas, los errores y los avisos se leen una vez cuando aparecen. Un cuadro de diálogo ofrece todo su texto. La pregunta de un agente dirigida a GladTerm indica el atajo que lleva el foco del teclado hasta ella.
- Las pestañas y paneles que no puedes ver no ofrecen contenido. Una ventana no anuncia nada mientras estás en otra. Una pregunta que espera en ella se lee cuando vuelves. Los avisos y errores que aparecieron mientras no estabas se leen también entonces.
- Cada pestaña indica si su agente está trabajando, te espera, ha fallado o ha terminado.

GladTerm no puede detectar un prompt de contraseña en Windows, dentro de SSH, tmux o un programa que lee teclas individuales, como `sudo` cuando muestra asteriscos. GladTerm no expone caracteres que el programa no muestra, pero el texto que rodea el prompt sigue siendo legible. Un lector de pantalla que pronuncia las teclas por su cuenta, como NVDA o VoiceOver, puede seguir pronunciando lo que escribas allí. Desactiva primero su lectura de teclas. Un servicio de sesiones anterior a una actualización no informa de la entrada oculta hasta que [lo reinicies](../linux-release.md#switch-the-daemon).

## Guardar una captura de pantalla

Sitúa el puntero sobre la llave inglesa a la derecha de las pestañas o haz clic en ella y señala **Captura de pantalla**. Pulsa **Ctrl+Shift+J** para abrir el mismo menú con el teclado. Las teclas de dirección permiten moverte por él, **→** o **Intro** abren un submenú, **←** retrocede y **Esc** cierra un nivel cada vez.

- **Seleccionar un área** (**Ctrl+Shift+S**) abre el cuadro de diálogo de captura de pantalla de tu escritorio, donde puedes elegir cualquier parte de cualquier monitor. GladTerm mueve el resultado a tu carpeta de capturas, de modo que desaparece la copia que escritorios como GNOME guardan en su propia carpeta. Si cancelas, no se guarda nada. En Linux, esto requiere `xdg-desktop-portal` con una implementación para tu escritorio. En Windows, pulsa **Win+Shift+S** en su lugar.
- **Todo el contenido** enumera todas las vistas abiertas que pueden guardar todo su contenido, primero la actual. Una terminal incluye desde la fila más antigua conservada hasta la pantalla en directo, con un máximo de 4.000 filas de historial más la pantalla. Las pestañas en segundo plano se guardan sin cambiar a ellas. Si la salida cambia durante la exportación, espera a que el comando termine e inténtalo de nuevo. Un programa a pantalla completa que usa la pantalla alternativa tiene su propia cuadrícula, sin el historial de la shell.
- **Captura con desplazamiento** es una función experimental que [une una página de cualquier aplicación](#join-a-long-page-with-scroll-select) mientras te desplazas.

Asigna **Capturar la vista completa** (`screenshot.all`) en los atajos de teclado para guardar directamente la vista actual.

Las imágenes se guardan en la carpeta local **Pictures/GladTerm**. Elige otra carpeta en **Ajustes → Herramientas y notificaciones → Carpeta de capturas de pantalla**. Un aviso en la parte superior derecha muestra durante diez segundos la ruta, junto con **Abrir**, **Copiar imagen**, **Copiar ruta** y **Abrir carpeta contenedora**. **Abrir** muestra la imagen en el editor, donde el lápiz situado debajo te permite [recortarla y anotarla](workspace.md#edit-a-picture). Las imágenes que superan los 8.192 píxeles de alto o de ancho, los 32 MiB de tamaño de archivo o los 128 MiB en memoria son demasiado grandes para el editor y se abren en la aplicación predeterminada. El aviso nunca toma el foco del teclado. Si falla el guardado, explica el motivo y permanece visible hasta que lo cierras. Las imágenes de terminales, archivos y diferencias tienen la misma nitidez que su ventana: con una escala de pantalla del 200 %, tienen el doble de píxeles en cada dirección. Por encima de 160 millones de píxeles, GladTerm usa una escala menor, hasta el 100 %. Una imagen de terminal solo contiene la cuadrícula, sin pestañas, selección ni cursor intermitente. Comprueba que la imagen no contenga datos privados antes de compartirla.

Exportar el historial requiere un servicio de sesiones compatible con las capturas de pantalla. Después de actualizar, [reinicia el servicio](README.md#restart-after-an-update). Hasta entonces, el aviso indica que el servicio de sesiones es demasiado antiguo. **Seleccionar un área** funciona con cualquier servicio.

### Guardar un archivo o una diferencia en su totalidad

**Todo el contenido** también enumera los archivos de texto abiertos y las diferencias de Git, y guarda cada uno como una imagen alta.

- **Editor** guarda el texto completo, incluidas las ediciones sin guardar y las líneas plegadas, con los números de línea, las marcas de Git y el tema y la fuente actuales. Las líneas se ajustan como en el panel. Con **Ajustar líneas** desactivado, la imagen crece hasta 2.400 píxeles de texto y solo ajusta las líneas más largas. Si seleccionas texto, solo se guardan las líneas seleccionadas, siempre completas.
- **Git** guarda la diferencia abierta, unificada o en paralelo. Una diferencia que la vista solo muestra parcialmente termina con una nota.

Una imagen de archivo o diferencia contiene hasta 10.000 filas y 160 millones de píxeles. Si necesitas más, selecciona menos líneas o abre la diferencia de un solo archivo. Las vistas hexadecimales, los archivos comprimidos, las imágenes, los archivos de más de 64 MiB, el árbol de archivos, el historial de commits y la lista de control de código fuente no se pueden guardar así.

### Unir una página larga con Captura con desplazamiento

**Captura con desplazamiento** crea una imagen alta de cualquier contenido desplazable en cualquier aplicación. Es experimental y requiere Linux.

1. Lleva la aplicación al punto donde debe comenzar la imagen. Elige **Herramientas → Captura de pantalla → Captura con desplazamiento** y selecciona la ventana o pantalla en el cuadro de diálogo del escritorio. Es preferible elegir la ventana. Así otras ventanas no pueden taparla en la imagen.
2. Arrastra para delimitar la parte que se desplaza, sin incluir las barras laterales ni las barras de herramientas. Si no marcas un área, **Intro** lo captura todo. **Esc** cancela. Si GladTerm tapa la aplicación en una pantalla compartida, elige **Repetir en 3 segundos** y lleva al frente la aplicación.
3. Desplázate lentamente hacia abajo en la aplicación. Después, vuelve y pulsa el botón rojo **Detener**, que sustituye a la llave inglesa.

GladTerm guarda la imagen en la [carpeta de capturas](#save-a-screenshot). Solo une dos fotogramas si su área superpuesta permite una única solución clara. Desplázate menos de la mitad de la altura marcada cada vez. Si das un salto mayor, vuelve hacia arriba hasta que se vean las filas anteriores y continúa desde allí. Si el final no cabe, el aviso indica que puede faltar contenido. Una secuencia larga de filas idénticas tampoco permite determinar una solución clara y se omite. Las barras que permanecen fijas aparecen una sola vez. La imagen termina en 30.000 píxeles.

El escritorio pide permiso cada vez y muestra que la pantalla se está compartiendo hasta que detienes la operación. GladTerm no recuerda permisos, oculta el puntero y no envía entradas a la aplicación. Los fotogramas permanecen en este ordenador.

El escritorio necesita el portal ScreenCast y PipeWire. En Debian y Ubuntu, instala `gstreamer1.0-tools`, `gstreamer1.0-pipewire`, `gstreamer1.0-plugins-base` y `gstreamer1.0-plugins-good`. GladTerm indica el nombre del paquete que falta. En una sesión X11 solo funciona si el escritorio ofrece el mismo portal. Muchos no lo ofrecen.

## Elegir un color

Elige **Elegir un color** en el menú Herramientas y haz clic en cualquier punto de tus pantallas. GladTerm copia el color como `#rrggbb` y lo muestra en un aviso. Esta función utiliza el mismo servicio de escritorio que **Seleccionar un área** y no está disponible en Windows.

## Desplazarse y buscar

Asigna `scroll.line_up` y `scroll.line_down` en los atajos de teclado para desplazar una fila cada vez. En la pantalla normal, usa la rueda, **Shift+PageUp** o **Shift+PageDown**. **Shift+Home** salta a la fila más antigua conservada y **Shift+End** vuelve a la salida en directo. Escribir también lleva a la salida en directo. **Ctrl+Shift+Up** y **Ctrl+Shift+Down** saltan al prompt anterior y al siguiente. Las pestañas nuevas de Bash y Zsh [marcan sus prompts](../startup.md#marks-of-prompts-and-commands). Estas dos teclas no aparecen en los atajos de teclado y no se pueden cambiar. Los programas a pantalla completa con pantalla alternativa reciben directamente las teclas de desplazamiento.

Haz clic en la lupa o pulsa **Ctrl+Shift+F** o **Ctrl+Alt+P** para buscar. La búsqueda se abre en una ventana propia, una por cada ventana principal. Muévela a un lado para mantener las terminales a la vista. Minimizar la ventana principal la deja abierta. Sitúa el puntero sobre la lupa para elegir directamente una sección. En la ventana de búsqueda, **Ctrl+Tab** alterna entre **Terminal**, [Archivo](workspace.md#search-a-project), [Conversaciones con IA](../agents.md#search-saved-conversations), **Comandos** y **Ayuda**. El texto introducido para buscar se conserva al alternar entre las tres primeras. La **×** de un campo lo borra y **Ctrl+Z** recupera el texto.

Introduce parte del texto de la salida de una terminal, un título de pestaña o un número de PTY. **Ctrl+Shift+F** empieza por la terminal actual. [Marca más sesiones](#choose-sessions) para buscar en ellas a la vez. Mientras **Terminal** está abierto, cada terminal resalta todas las coincidencias que hay en su pantalla y distingue la seleccionada.

1. Pulsa **Ctrl+Shift+F** en la terminal y escribe una consulta literal. Mientras la ventana de búsqueda está abierta, pulsa este atajo en otra terminal para buscar en ella con la misma consulta. Las sesiones ya marcadas permanecen marcadas.
2. Las mayúsculas y minúsculas coinciden entre sí. Activa o desactiva **Distinguir mayúsculas y minúsculas** con **Alt+C** y **Expresión regular** con **Alt+R**. Por ejemplo, prueba `error|warning` con la expresión regular activada.
3. Usa **↑** o **↓** para seleccionar una línea. Cada línea lógica aparece una sola vez, con todas las coincidencias visibles resaltadas. **F3** y **Shift+F3** recorren cada coincidencia por separado, incluso los textos repetidos en una misma línea. **Intro**, **F3**, **Shift+F3** y un clic llevan la terminal al frente y la desplazan a la fila física donde comienza la coincidencia, incluso en una línea con ajuste automático. La ventana de búsqueda permanece abierta.
4. **Copiar línea** o **Ctrl+C** copian la línea entera. Mientras haya texto seleccionado en el campo de búsqueda y no te hayas desplazado a una coincidencia, **Ctrl+C** copia ese texto. **Ctrl+Shift+C** siempre copia la línea. Quien observa una sesión puede buscar y copiar, pero no desplazarse. **Esc** cierra la ventana, elimina los resaltados y vuelve a la terminal.
5. Los resultados permanecen fijos a medida que llega más contenido. Si la pantalla ha cambiado o se rechaza un salto, usa **F5** para obtener una nueva instantánea con la misma consulta y opciones.

La búsqueda de terminal lee cada pantalla seleccionada y su historial conservado. El servicio guarda hasta 4.000 filas de historial y limita cada instantánea a 4 MiB. Las tramas de la TUI que se han sobrescrito y los archivos de registros externos no se incluyen en la búsqueda. En el chat, **Ctrl+Shift+F** busca en [la conversación actual](../agents.md#long-conversations-and-search), en tus mensajes y las respuestas. Para buscar en la cuadrícula subyacente desde el chat, pulsa **Ctrl+Alt+P**.

Para descartar filas anteriores, vuelve a **Terminal**, pulsa **Ctrl+Shift+P**, busca **Borrar historial de desplazamiento** y pulsa **Intro**. Esto elimina inmediatamente las filas conservadas de la sesión para todos los usuarios que la ven y devuelve el área visible a la pantalla en directo. La pantalla actual, el historial de comandos de la shell, los eventos del chat y las copias ya realizadas en la búsqueda o en el portapapeles se mantienen intactos. La acción no envía pulsaciones de teclas al programa en ejecución. Debes tener el control de la sesión y estar en la pantalla normal. Puedes asignar `terminal.clear_scrollback` en los atajos de teclado.

### Qué recuerda la búsqueda

Cada sección se abre con el texto, las opciones y la carpeta que utilizaste por última vez, incluso después de reiniciar. El texto anterior aparece seleccionado para que lo sustituyas al escribir. **Comandos** siempre comienza vacío. **Terminal** recuerda si buscaste en la terminal actual o en todas las sesiones (**Todos**), pero no otras selecciones. Si ha finalizado una sesión a la que seguían **Archivo** o **Conversaciones con IA**, estas se vinculan a la terminal activa.

Algunas búsquedas tienen su propio ámbito, como **Ctrl+Shift+F**, **Conversaciones relacionadas** y `gladterm search window` con una consulta. Dejan intacto el ámbito recordado hasta que cambias algo. Para olvidar todo, pulsa **Restablecer** (**Alt+R**) en **Ajustes → Buscar**.

Si **Archivo** o **Conversaciones con IA** no encuentra nada mientras se aplican filtros, indica cuáles son. Elige **Borrar filtros** o pulsa **Alt+F**.

La búsqueda guarda estos datos en el archivo sin cifrar `~/.local/state/gladterm/search.json`, que solo tu cuenta puede leer. No se conservan los textos de más de 4 KiB.

### Elegir sesiones

Haz clic en el botón situado debajo de la consulta o pulsa **Alt+Down** para enumerar todas las sesiones de esta ventana y las demás sesiones de los mismos servicios. La terminal activa lleva la indicación **(Actual)** y, al principio, es la única marcada, a menos que abras la búsqueda con **Ctrl+Alt+P** después de haber buscado por última vez en **Todos**. Las marcas se aplican de inmediato y el botón muestra el nombre, el número de sesiones o **Todos**.

- **Todos**, en la parte superior, está activado cuando todas las sesiones están marcadas. Haz clic en él o pulsa **Alt+A** para marcarlas o desmarcarlas todas.
- Con la lista abierta, muévete con **↑** y **↓**, marca o desmarca con **Espacio** y cierra con **Esc**.
- Las marcas se asocian a las sesiones. Cambiar de pestaña solo mueve la indicación **(Actual)**.
- Con **Todos**, los resultados también incluyen los títulos de los paneles de herramientas, y las sesiones que se inicien después se marcan igualmente.

Cuando hay varias sesiones marcadas, cada resultado indica su origen. Pulsa **Intro** sobre una pestaña o panel para darle el foco. Se puede buscar y copiar desde las sesiones de otras ventanas y las sesiones separadas, pero no desplazarse por ellas. La búsqueda nunca conecta una sesión ni toma el control. Si algunas sesiones no están disponibles, sitúa el puntero sobre el recuento para ver los detalles. Usa **F5** para reintentar o actualizar la salida que haya cambiado.

La búsqueda de terminal lee la cuadrícula original y la salida conservada. El texto oculto por un gancho de visualización del chat todavía puede aparecer en ella.

## Mostrar imágenes

Los programas pueden mostrar imágenes entre el texto de una terminal. No se requiere ningún ajuste.

- **SIXEL** funciona con programas como `img2sixel`, `chafa` y `gnuplot`. Una imagen está asociada a sus filas. Se desplaza con ellas, y el texto posterior sustituye lo que cubre. Una ventana más estrecha la recorta en el borde.
- **Kitty graphics** funciona con transferencias directas en RGB, RGBA y PNG. Las imágenes pueden tener varios fotogramas. Solo se animan las imágenes visibles, y ninguna lo hace si el sistema solicita reducir el movimiento.
- **Unicode placeholders** permiten que las imágenes de Kitty funcionen dentro de tmux. Permítelos con `set -g allow-passthrough on` en tmux.
- Las imágenes en línea de **iTerm2** funcionan como PNG, también las del `imgcat` actual.

### Imágenes en Claude Code

En el [renderizado a pantalla completa](https://code.claude.com/docs/en/fullscreen), Claude Code 2.1.346 y posteriores muestran miniaturas de las imágenes que pegas o que lee. Haz clic en una para ampliarla. Claude Code solo activa esto por sí mismo en las terminales que conoce por su nombre. Por eso GladTerm define dos [variables documentadas](https://code.claude.com/docs/en/env-vars) para Claude Code y para ningún otro programa, salvo que ya las hayas definido tú: `CLAUDE_CODE_IMAGE_THUMBNAILS=1` y `CLAUDE_CODE_FORCE_TERMINAL_IMAGES=1`. La segunda también muestra las imágenes de los mods de Claude Code.

- **Para desactivarlo**, pon `export CLAUDE_CODE_IMAGE_THUMBNAILS=0` en la configuración de tu shell, o `"env": {"CLAUDE_CODE_IMAGE_THUMBNAILS": "0"}` en los ajustes de Claude Code.
- **Dónde funciona.** Para Claude Code desde el menú **+**, `gladterm claude` y `claude` en una pestaña predeterminada de Bash o Zsh, en Linux y macOS. Con `command claude`, con un alias o función propio llamado `claude` o en otro shell, define tú las dos variables.
- **tmux y screen.** GladTerm no define nada ahí, porque Claude Code mostraría cuadros vacíos mientras tmux no deje pasar las imágenes. Con `allow-passthrough` activado, puedes definir las dos variables dentro de tmux. Si el propio Claude Code inicia tmux u otra terminal, esta las hereda. Si ves cuadros vacíos, elimina allí `CLAUDE_CODE_FORCE_TERMINAL_IMAGES`.
- **SSH.** Un `claude` que inicias en una sesión SSH no recibe las variables. Defínelas en ese equipo, pero solo para las sesiones desde una terminal que muestre imágenes. En las [pestañas de un host de GladTerm](../remote.md#full-desktop-tabs-over-ssh), inicia Claude Code con `gladterm claude`. Así se definen allí.

### Límites

Las imágenes permanecen al cerrar la ventana y abrir de nuevo la sesión. Desaparecen del historial junto con sus filas. Si cambias el ancho mientras se ejecuta un programa a pantalla completa como Vim, las imágenes y las marcas de indicador anteriores habrán desaparecido cuando termine. Al copiar texto junto a una imagen, se omite la imagen.

Haz clic derecho en una imagen para usarla fuera del programa. Estas entradas aparecen encima de las habituales del menú:

- **Abrir en el editor** la muestra en el visor de imágenes de GladTerm, y **Abrir con la aplicación predeterminada** en el de tu sistema.
- **Copiar imagen** copia la propia imagen. **Copiar ruta** copia la ruta completa de un archivo que la contiene, que puedes pegar en cualquier programa.
- **Guardar imagen como…** pregunta dónde guardarla y después muestra los mismos enlaces que tras una captura de pantalla.

Si un programa usa el ratón, como Claude Code, mantén **Shift** mientras haces clic derecho. Haz lo mismo si **Clic derecho para copiar o pegar** está activado en Ajustes. Siempre obtienes la imagen entera, en su tamaño original y con su transparencia, aunque la terminal la muestre más pequeña o la recorte. Una animación da el fotograma que mostraba cuando hiciste clic. Obtienes la imagen en la que hiciste clic aunque se desplace fuera de la vista o el programa la sustituya mientras el menú está abierto. Esto también funciona en una sesión de un host remoto. El archivo queda entonces en este equipo.

Un programa solo envía los píxeles, así que GladTerm no conoce el archivo original. **Abrir en el editor**, **Abrir con la aplicación predeterminada** y **Copiar ruta** escriben un archivo PNG como `terminal-picture-2027-01-01-124705-0123456789abcdef.png`, que solo tú puedes leer. La misma imagen vuelve a usar el mismo archivo. Los archivos están en `~/.cache/gladterm/terminal-pictures` en Linux, `~/Library/Caches/gladterm/terminal-pictures` en macOS y `%LOCALAPPDATA%\gladterm\terminal-pictures` en Windows. Permanecen después de cerrar la ventana, durante 30 días desde el último uso. Si juntos ocupan más de 256 MB, los más antiguos se eliminan antes, pero ninguno que hayas usado en la última semana. GladTerm hace la limpieza cuando usas la siguiente imagen. Una imagen que hayas cambiado, o guardado allí con otro nombre, se conserva. Usa **Guardar imagen como…** para las que quieras guardar.

Cada terminal conserva hasta 64 imágenes, con 8 millones de píxeles y 6 MiB en total. Cuentan todos los fotogramas de una animación. Las imágenes más antiguas se eliminan primero. Las imágenes demasiado grandes no se muestran. Todas las animaciones de una terminal juntas pueden dibujar unos 33 millones de píxeles. Los programas que necesitan más reciben un error y pueden enviar la imagen de nuevo. Los programas no pueden hacer que GladTerm lea una imagen de un archivo o de la memoria compartida.

## Métodos de entrada

Termina de elegir una sugerencia del método de entrada o cancela la composición antes de cambiar de panel, alternar entre vistas o enviar un borrador. Si aparece un aviso amarillo, lee el pie. Un cambio de vista pendiente puede pedirte que pulses **Esc** sin modificadores para confirmar o **F6** para cancelar. El método de entrada puede consumir la primera pulsación de Esc. En una terminal en directo, Esc se envía al programa en ejecución.

En X11, Fcitx5 puede informar de cuándo está inactivo el método de entrada. Si hay sugerencias ocultas o no está disponible el estado del método de entrada, puede ser necesaria una confirmación más. En Wayland, un método de entrada lento también puede retrasar un cambio de vista. Si al pegar se abre una revisión, comprueba el destino y el texto antes de hacer clic en **Pegar una vez**. Con el teclado, **Intro** cancela la operación hasta que selecciones **Pegar una vez** con **→** o **Tab**. Sigue escribiendo cuando lo indique el pie.

## Chat

Ejecuta `claude`, `codex` o `opencode` en una pestaña nueva predeterminada de Bash o Zsh y pulsa **F6** para pasar al chat. El interruptor de la barra de título siempre muestra dos vistas de la misma conversación. **Ctrl+Z** no suspende Codex ni OpenCode en una pestaña así, porque ningún shell podría reanudarlos.

Tus mensajes y las respuestas muestran el Markdown con formato. Solo un mensaje con Markdown tiene el botón Markdown junto a **Copiar** y **Citar**. Muestra el texto original, y un segundo clic vuelve al formato. **Copiar** copia siempre el texto original. Los botones aparecen cuando el puntero está sobre el mensaje. En una pantalla táctil, el primer toque en su sitio los muestra y el segundo los usa. La página [Modo de chat](../theme.md#chat-mode) de Ajustes permite mostrarlos siempre y cambiar las burbujas.

**Desactivar modo de chat**, en la misma página, deja a los agentes en su terminal. Un chat abierto vuelve a su terminal y conserva su borrador. Antes espera a que el agente comunique un mensaje que está en camino, durante 15 segundos como máximo, y a que termines de componer texto con un método de entrada. Mientras tanto no se puede enviar nada nuevo. Si no llega ningún aviso, o si pulsas **F6** antes, el texto enviado se queda como borrador. Mira la terminal antes de volver a enviarlo. **F6** y los comandos que abren el chat solo indican que el chat está desactivado, y ningún chat lee conversaciones. El adaptador de OpenCode sigue leyendo su sesión, porque el estado del agente procede de ella. Una conversación por ACP no tiene terminal y sigue en el chat. Vuelve a desactivar el ajuste y pulsa **F6** para continuar.

[OpenCode](../agents.md#opencode-in-chat) necesita la versión 2. En Linux, esto también funciona con Antigravity (`agy`). El chat muestra cada una de sus respuestas cuando está completa y muestra las ediciones sin diferencias. Consulta [Antigravity en su terminal](../agents.md#antigravity-in-its-terminal).

Otros programas ACP reconocidos no tienen tal interruptor, porque GladTerm no puede mostrar su conversación en el chat. Para iniciar otra conversación con el mismo agente, haz clic con el botón derecho en su pestaña y elige **Nueva conversación ACP** o encuentra la opción en la paleta de comandos. Se abre en una pestaña nueva en la misma carpeta. El programa sigue ejecutándose en su propia pestaña.

Una conversación por ACP tiene un **Registro de conexión** en el mismo menú y en la paleta de comandos. **F6** alterna entre el chat y el registro. **Volver al chat** en la barra de título también cierra el registro.

En un chat local de Claude Code, despliega un grupo de llamadas a herramientas y haz clic en **Edit**, **MultiEdit** o **Write** para ver los cambios registrados; vuelve a hacer clic para ocultarlos. Si el chat no encuentra la transcripción en la carpeta de proyecto esperada, usa otra carpeta de proyecto de Claude Code solo cuando exactamente un archivo coincide con el ID completo de la sesión.

Escribe `/` al principio del borrador del chat y sigue escribiendo para filtrar por nombre. Haz clic en una sugerencia o elígela con las teclas de flecha y **Tab** o **Intro**. El texto se inserta para que lo revises. **Esc** cierra la lista.

- Claude Code muestra los comandos habituales, las habilidades de `.claude/skills/NAME/SKILL.md` y los comandos Markdown de `.claude/commands`, tanto de tu carpeta personal como de las carpetas desde el proyecto hasta la raíz de su repositorio. Por ejemplo, `commands/tools/check.md` aparece como `/tools:check`. Un `CLAUDE_CONFIG_DIR` absoluto sustituye a `~/.claude`.
- Para Codex, escribe `$` para ver las habilidades de `.agents/skills` en el proyecto y en tu carpeta personal, y las de `$CODEX_HOME/skills` (normalmente `~/.codex/skills`).

El chat busca en el equipo donde se ejecuta la sesión cuando abres la lista, y reutiliza el resultado durante diez segundos. Lee el principio de cada archivo, usa solo la cabecera y omite las habilidades que no puedes invocar tú. Las habilidades de los complementos no están en la lista. **Sugerencias de la terminal** muestra la lista del propio programa.

Haz clic en **Tareas** encima del cuadro de mensaje para ver la lista de verificación completa de Claude Code o Codex mientras quede trabajo pendiente.

Cuando te desplazas hacia arriba o cambias de pestaña, **Mensajes nuevos** marca la primera llegada y **Más reciente** muestra el recuento. En el chat, pulsa **Alt+Shift+Page Up** o **Alt+Shift+Page Down** (Option en lugar de Alt en macOS) para ir a tu mensaje anterior o siguiente.

En el chat, **Intro** envía el mensaje si está habilitada la acción de envío y **Shift+Enter** añade una línea. También puedes escribir a Codex mientras trabaja. El chat muestra el mensaje como **En cola** mientras Codex lo tenga en su lista. Con Claude Code, Codex y Antigravity, pulsar dos veces **Esc** [detiene el turno y **Shift+Tab** cambia el modo](../agents.md#stop-a-turn-or-change-the-mode-in-chat). Consulta la [configuración de agentes](../agents.md) y las [extensiones](../extensions/README.md).
