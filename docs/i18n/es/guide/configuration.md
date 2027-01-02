# Preferencias

[Guía](README.md) · [Referencia de acciones](../actions.md) · [Guía de complementos](../extensions/README.md)

La configuración se guarda en `~/.config/gladterm/`. Si has definido una ruta absoluta en `XDG_CONFIG_HOME`, se guarda en `$XDG_CONFIG_HOME/gladterm/`. En Windows, la carpeta es `%APPDATA%\gladterm\`. La apariencia, los atajos de teclado, los perfiles de hosts y los adaptadores de chat pertenecen al equipo en el que usas la aplicación de escritorio. El script de inicio pertenece al equipo en el que se ejecuta el servicio de terminales.

| Página de Ajustes | Almacenamiento local |
| --- | --- |
| Apariencia, Fuentes y disposición, Terminal, Idioma, Herramientas y notificaciones, Permisos de la CLI, Acerca de y actualizaciones | `settings.json` |
| Paletas de colores personalizadas | `themes/*.gladtheme.json`, `themes/custom-*.json` |
| Temas de iconos de archivos importados | `icons/*.gladicons` |
| Atajos de teclado | `keys.json` |
| Hosts | `hosts.json` |
| Agentes, pestaña TUI | `tui.json` |
| Agentes, pestaña ACP | `acp.json` |
| Complementos | `plugins/` |

El botón de código abre el JSON de la página actual. En Atajos de teclado, Hosts y Agentes, **Ctrl+S** valida y guarda el archivo, y vuelve al formulario. **Esc** descarta los cambios del JSON. Guarda o cancela antes de cambiar de página o cerrar los ajustes. El botón de carpeta de Complementos abre la ubicación de los adaptadores instalados en el gestor de archivos. La página tiene además un interruptor para cada [complemento en una carpeta](../worker.md#plugins-in-folders-experimental). Uno nuevo está desactivado. `enabled_plugins` en `settings.json` enumera las carpetas activadas. `plugin_parts` guarda tu elección de complemento para una [parte de la ventana](../worker.md#replace-a-part-of-the-window).

La última disposición de la ventana se guarda por separado en `~/.local/state/gladterm/last-window.json` o en `XDG_STATE_HOME`. En Windows, búscala en `%LOCALAPPDATA%\gladterm\`. Consulta la [guía del espacio de trabajo](workspace.md) para saber qué se vuelve a abrir. Los [últimos datos introducidos en la ventana de búsqueda](terminal.md#what-search-remembers) se guardan en `search.json` en esa misma carpeta.

### Cambios desde otros programas

Cuando un editor, agente o script modifica `settings.json`, `keys.json`, `tui.json`, `acp.json` o un tema de color que usas, todas las ventanas abiertas aplican el cambio al instante. GladTerm lee `hosts.json` cada vez que necesita los hosts. Las opciones de [Inicio](#startup) se siguen aplicando a partir del próximo arranque. El servicio lee las [reglas de los agentes](#cli-permissions) del archivo con cada comando.

Si el archivo contiene un error, las ventanas conservan los valores en uso y una de ellas indica el archivo y la ubicación del error. Si falta un tema o está dañado, se conservan los colores actuales. GladTerm no sobrescribe un `settings.json` o un `keys.json` que no puede leer. Solo **Restablecer todo** y **Restablecer todos los atajos** lo reemplazan. Si una versión más reciente de GladTerm escribió `settings.json`, una versión anterior sigue abriéndose, a partir de 1.0.0-alpha.1. Usa los valores por defecto para las entradas que no reconoce, las identifica al arrancar y las conserva en el archivo al guardarlo. Si no puede leer el archivo en absoluto al arrancar, se abre con los valores por defecto e indica el motivo. Hasta que corrijas el archivo, no busca actualizaciones ni reanuda agentes. Eliminar un archivo no provoca ningún cambio hasta el próximo arranque.

Los archivos pueden ser enlaces. En Linux, los cambios en el archivo enlazado también se aplican al instante. En macOS y Windows, se aplican con el siguiente cambio en la carpeta de configuración.

Si hay una ventana de Ajustes abierta, incorpora el cambio y conserva los demás cambios que aún no hayas guardado. Si has modificado el mismo ajuste allí, se conserva tu edición, aparece un aviso de que ha cambiado el archivo y **Guardar** no lo sobrescribe. Copia lo que necesites y vuelve a abrir Ajustes. En las páginas Agentes y Hosts, guarda o descarta tus cambios antes de guardar otra página o de cerrar Ajustes. Si el agente cambió en el disco, copia tus cambios y vuelve a abrir el formulario antes de guardar.

## Deja que un agente cambie GladTerm

Pídeselo a Claude Code o Codex en una terminal de GladTerm, por ejemplo, «aumenta el tamaño de letra de la terminal» o «escríbeme un script de inicio». [Enseña al agente](../cli.md#teach-an-agent) los comandos una vez o dile que ejecute `gladterm guide`.

- `gladterm guide TOPIC` imprime la guía de la versión instalada, sin ventana ni conexión de red. Los temas incluyen `settings`, `shortcuts`, `themes`, `lua` y `plugins`.
- `gladterm settings set font_size=16` comprueba el valor y lo guarda. GladTerm [te pide permiso primero](#cli-permissions). Si un agente edita los archivos con sus propias herramientas, se aplican los permisos propios del agente.
- `gladterm settings export FILE` guarda los ajustes actuales, [con algunas excepciones](../cli.md#settings-shortcuts-and-themes). Puedes volver atrás con `gladterm settings import FILE` o `gladterm settings reset font_size`.
- `gladterm settings schema` y `gladterm shortcut schema` imprimen un JSON Schema para `settings.json` y `keys.json`. Si tu editor necesita una entrada `"$schema"` en estos archivos, GladTerm la conserva.

Cuando GladTerm crea la carpeta de configuración, añade un breve `AGENTS.md` y `CLAUDE.md` que orientan a los agentes hacia estos comandos. Puedes cambiarlos o eliminarlos. GladTerm no vuelve a escribirlos.

## Inicio

Abre **Ajustes → Terminal → Inicio** (**Ctrl+,** y después **Ctrl+3**). Guarda los cambios con **Ctrl+S**.

| Opción | Por defecto | Clave en `settings.json` |
| --- | --- | --- |
| Restaurar la disposición anterior | Activada | `restore_layout` |
| Continuar las conversaciones de los agentes | Activada | `resume_agents` |
| Restaurar otras ventanas | Desactivada | `restore_windows` |
| Recordar el tamaño y la posición de la ventana | Activada | `remember_window` |
| Mostrar Sesiones y Archivos por defecto | Desactivada | `default_sidebar` |

Por defecto, el primer arranque abre una terminal. Activa la barra lateral para añadir Archivos y Sesiones a la izquierda cuando empieces desde cero, con Archivos seleccionado. Si hay una [disposición que restaurar](workspace.md#restore-a-window), esta tiene prioridad. Entre los datos de posición y tamaño de la ventana también se guarda si está maximizada. En Wayland, el compositor decide la posición.

**Continuar las conversaciones de los agentes** funciona si está activada la opción **Restaurar la disposición anterior**. Tras reiniciar el servicio o el ordenador, los paneles de agentes guardados [reanudan las conversaciones](../agents.md#continuing-after-a-restart) cuando los muestras.

Desactiva la restauración de la disposición para empezar de cero cada vez. Aun así, puedes recordar el tamaño de la ventana. Si ambas opciones de restauración están desactivadas, cerrar la ventana principal elimina el estado guardado. Con **Restaurar la disposición anterior** y **Restaurar otras ventanas** activadas, la ventana principal también guarda las demás ventanas locales que estén abiertas en este proceso. Para excluir una ventana adicional, ciérrala primero. Un proceso independiente iniciado con `gladterm open` o **New terminal window** deja sus propias ventanas fuera de la disposición guardada.

**Restablecer la disposición** pide confirmación y devuelve inmediatamente la ventana actual a una sola terminal con la barra lateral opcional. Conserva la terminal activa cuando es posible. Las demás sesiones siguen en ejecución y puedes volver a abrirlas desde **Sesiones**. Antes, guarda los cambios del editor y los borradores de otras pestañas. Restablecer la disposición no modifica tus preferencias.

## Cierre

En **Ajustes → Terminal → Cierre**, elige por separado qué ocurre **Al cerrar una pestaña o un panel** y **Al cerrar una ventana**. Ambas opciones empiezan en **Preguntar siempre**. En el aviso, **Intro** mantiene las sesiones en ejecución y **Esc** cancela. **Recordar mi elección** guarda esa decisión solo para futuros cierres del mismo tipo.

| Ajuste | Clave JSON | Valores |
| --- | --- | --- |
| Al cerrar una pestaña o un panel | `close_tab` | `"ask"`, `"keep"`, `"end"` |
| Al cerrar una ventana | `close_window` | `"ask"`, `"keep"`, `"end"` |
| Confirmar antes de finalizar sesiones automáticamente | `confirm_running` | `true` (por defecto), `false` |

**Mantener las sesiones en ejecución** desvincula las vistas afectadas. Vuelve a conectar desde el [panel Sesiones](workspace.md#reattach-and-restore). **Finalizar sesiones** detiene los programas y elimina el historial de sus terminales para todos. Cerrar una pestaña o panel afecta solo a las sesiones activas que controla. Elige **Mostrar sesiones** o pulsa el atajo de Sesiones (normalmente **Ctrl+Shift+O**) para cancelar el cierre y consultar la lista.

Al cerrar el último espacio de trabajo local, el aviso también lista las sesiones locales en ejecución que no tienen pestaña, aunque la ventana esté vacía. Si aparecen ambos grupos, desmarca **Finalizar también las sesiones sin pestañas** para finalizar solo las de la ventana. El botón rojo actualiza la cifra. Si has guardado **Mantener las sesiones en ejecución**, se omite el aviso. Si has guardado **Finalizar sesiones**, aún se pide confirmación antes de finalizar sesiones sin pestaña. Esta elección nunca incluye sesiones terminadas, pestañas de solo lectura, sesiones controladas desde otro lugar ni sesiones desvinculadas en un socket redirigido.

Con **Preguntar siempre**, el aviso de cierre enumera las sesiones en las que podría haber programas en ejecución. El botón rojo finaliza inmediatamente todas las sesiones afectadas. Por ejemplo, **Finalizar 5 sesiones** finaliza las cinco aunque el aviso solo enumere dos. Guarda antes tu trabajo.

El servicio comprueba si hay un shell interactivo inactivo y busca procesos hijos, incluidas las tareas en segundo plano. La lista muestra el programa en primer plano, que puede ser el shell cuando una tarea se ejecuta en segundo plano. **Estado desconocido** significa que el servicio no ha podido identificar el programa.

Si has elegido **Finalizar sesiones** por defecto, GladTerm pregunta una vez con **Cancelar** seleccionado si alguna sesión afectada podría seguir ocupada. Los shells que se sabe que están inactivos se cierran sin aviso. Sin [marcas de sus comandos](../startup.md#marks-of-prompts-and-commands), un shell en Linux o macOS también cuenta como inactivo mientras él mismo espera una entrada, por ejemplo con `read`. Desactivar **Confirmar antes de finalizar sesiones automáticamente** elimina esta protección para los cierres automáticos.

## Notificaciones

| Ajuste | Clave JSON | Valores |
| --- | --- | --- |
| Notificaciones emergentes | `popup_notifications` | `true` (por defecto), `false` |
| Mostrar las solicitudes de los agentes en el escritorio | `notification_request` | `false` (por defecto), `true` |
| Sonido | `notification_sound` | `"marimba"` (por defecto), `"chime"`, `"drop"`, `"glass"`, `"pluck"`, `"off"` o la ruta absoluta de un archivo WAV, MP3, OGG, FLAC o AIFF |
| Número en el icono de la aplicación | `notification_badge` | `true` (por defecto), `false`. Solo tiene efecto en Linux. |

En [Notificaciones de escritorio y sonido](workspace.md#desktop-notifications-and-sound) se describen estas opciones. `python3 scripts/notification_sounds.py` genera los sonidos incluidos.

## Permisos de la CLI

**Ajustes → Permisos de la CLI** determina qué pueden hacer los agentes reconocidos con la [línea de comandos](../cli.md#permissions-of-agents). No afecta a tus propios comandos, salvo que nadie puede escribir en una terminal cuyo agente espere aprobación.

| Ajuste | Clave JSON | Valores |
| --- | --- | --- |
| Organizar pestañas y paneles | `agent_layout` | `"allow"` (por defecto), `"ask"`, `"deny"` |
| Leer otras terminales | `agent_read` | `"ask"` (por defecto), `"allow"`, `"deny"` |
| Escribir en terminales e iniciar programas | `agent_input` | `"ask"` (por defecto), `"allow"`, `"deny"` |
| Cambiar ajustes y finalizar sesiones | `agent_manage` | `"ask"` (por defecto), `"allow"`, `"deny"` |
| Siempre permitido | `agent_permissions` | Una lista de `{"agent": NAME, "level": LEVEL}` |

Si alguna de estas reglas tiene un valor desconocido en el archivo, el servicio deniega las operaciones de ese nivel y conserva las demás reglas. Si no puede leer el archivo, deniega las de todos los niveles. **Siempre permitido** enumera los agentes para los que elegiste **Permitir siempre** en una pregunta de permiso. **Eliminar** revoca el permiso cuando guardas, también para los agentes que se están ejecutando. Un agente ya puede leer su propia terminal sin necesidad de confirmación. Las respuestas que solo duran una sesión no están en esta lista. `gladterm permission list` las muestra con su sesión, y `gladterm permission revoke` las retira. Estas reglas evitan errores, pero un programa que se ejecute con tu cuenta de usuario puede eludirlas. La [guía de la línea de comandos](../cli.md#permissions-of-agents) explica la pregunta y los límites.

## Agentes

Abre **Ajustes → Agentes** para elegir los agentes que aparecen en el menú **+** y cómo se inician. La pestaña **TUI** contiene los programas que se abren en una terminal. La pestaña **ACP** contiene los comandos del [chat mediante ACP](../acp-agents.md#custom-acp-launchers). Consulta [Elegir y cambiar agentes](../agents.md#choose-and-change-agents).

`tui.json` y `acp.json` son listas con los mismos campos. Para una entrada de un agente integrado, basta con su `id` y los campos que cambian; así, el resto sigue los cambios de las versiones posteriores de GladTerm. Una entrada propia también necesita `name` y `program`.

```json
[
  { "id": "claude", "args": ["--model", "opus"] },
  { "id": "gemini", "off": true },
  { "id": "my-agent", "name": "My Agent", "program": "my-agent", "args": ["--fast"], "svg": "" }
]
```

## Idioma

En Ajustes, pulsa **Ctrl+6** para abrir **Idioma**. Elige un [idioma de interfaz](../languages.md) y usa **Forma de los caracteres CJK** para previsualizar o cambiar los glifos regionales por defecto. Activa **Usar comillas y puntos suspensivos chinos** para usar el espaciado de la puntuación china en los campos de entrada de cualquier región. Guarda con **Ctrl+S**. El idioma cambia en la ventana actual sin reiniciar el shell.

## Apariencia y desplazamiento

Haz clic en el logotipo o pulsa **Ctrl+,** para abrir Ajustes. Puedes mover esta ventana y cambiar su tamaño independientemente de la terminal. **Ctrl+Tab** y **Ctrl+Shift+Tab** recorren las páginas. **Ctrl+1** a **Ctrl+9** abren Apariencia, Fuentes y disposición, Terminal, Modo de chat, Agentes, Idioma, Hosts, Complementos y Atajos de teclado. **Ctrl+0** abre Buscar. Herramientas y notificaciones, Permisos de la CLI y Acerca de y actualizaciones no tienen número. Al cambiar de página, se conservan los cambios. En todas las páginas excepto Atajos de teclado, **Tab** y **Shift+Tab** recorren los controles, **←/→** cambian un valor e **Intro** o **Espacio** accionan un botón. En Agentes, **Alt+1** y **Alt+2** abren las pestañas TUI y ACP. La lista es una sola parada de tabulación; allí, **↑/↓** eligen un agente e **Intro** lo abre. La siguiente parada es el interruptor de ese agente. Consulta [Apariencia](../theme.md) para más detalles.

- En [Apariencia](../theme.md), elige por separado el **Modo de color** (Alt+4), el **Esquema de colores** (Alt+1), el **Tema de la terminal** (Alt+7) y el **Tema del editor** (Alt+6). **Usar siempre el fondo del esquema de colores** aplica a ambos paneles el fondo de la ventana. [Compara las parejas sin conexión](../color-study.html). **Editar colores** (Alt+8) permite [importar y exportar](../theme.md#save-and-exchange-colors) temas de VS Code, Zed, iTerm2, Ghostty y otras aplicaciones. **Tema de iconos de archivos** cambia los iconos en Archivos y Editor y permite [importar complementos de iconos de VS Code](../theme.md#file-icon-themes). **Opacidad del fondo** y **Desenfoque del fondo** (Alt+5) dejan que se vea el escritorio de fondo.
- **Buscar** (Ctrl+0) permite [gestionar los índices de archivos locales](index.md), excluir carpetas y activar actualizaciones automáticas. **Restablecer** (Alt+R) borra las [últimas entradas y filtros](terminal.md#what-search-remembers) de la ventana de búsqueda. Los cambios se aplican de inmediato.
- **Herramientas y notificaciones** incluye [avisos emergentes, un sonido y el contador en el icono de la aplicación](workspace.md#desktop-notifications-and-sound). Debajo de estas opciones se define la carpeta de las [capturas de pantalla](terminal.md#save-a-screenshot).
- **Acerca de y actualizaciones** muestra tu versión instalada y enlaza a la página de inicio, la documentación y el repositorio de GitHub. Selecciona el número de versión para abrir la página de versiones en tu navegador. **NOTICE.md** enumera el software de terceros incluido, y **FFmpeg** abre la licencia del FFmpeg incluido. **Buscar actualizaciones** controla la [comprobación diaria de nuevas versiones](README.md#update-notices) y **Buscar ahora** realiza la consulta en ese momento. La clave JSON es `check_updates` (un booleano, activado por defecto). **Reiniciar ventana** y **Reiniciar servicio** [inician la versión instalada](README.md#restart-after-an-update). Un aviso te indica si el servicio en ejecución es distinto del instalado.
- En **Terminal** (Ctrl+3), ajusta **Líneas por paso de rueda** y activa, si quieres, **Clic derecho para copiar o pegar**. **Shift+right-click** abre el menú.
- **Altura de la franja de complementos**, en Terminal, fija el espacio para los [complementos](../worker.md#plugins-in-folders-experimental) debajo de la terminal. La clave JSON es `plugin_strip_height` (de 24 a 96 píxeles, 48 de forma predeterminada).
- Elige **Forma del cursor** en Terminal. **Bloque relleno** usa el color de fondo de la terminal para el carácter bajo el cursor. **Bloque hueco** y **Barra vertical** dejan ese carácter sin cambios. Los programas pueden cambiar la forma u ocultar el cursor. **Parpadear siempre** está desactivado por defecto y solo afecta a la terminal con el foco. Las claves JSON son `cursor_shape` (`solid_block`, `hollow_block` o `vertical_bar`) y `always_blink` (un booleano).
- **Motor de la terminal** en Terminal elige qué interpreta la salida de los programas: libghostty o Alacritty. Las nuevas sesiones lo utilizan; las que ya están en ejecución conservan el suyo. Prueba el otro si un programa no se ve bien, y compara las [diferencias](../vt.md#protocol-and-platform-limits). `gladterm terminal get` muestra el motor de una sesión. El ajuste también se aplica a las sesiones iniciadas mediante `gladterm open`, `gladterm run` y `gladterm terminal new`, así como a las que se restauran tras reiniciar el servicio. La clave JSON es `terminal_engine` (`"libghostty"`, por defecto, o `"alacritty"`).
- En **Apariencia**, desactiva **Barras de desplazamiento** para ocultarlas en toda la ventana. La rueda sigue funcionando.
- **Contraste del texto de la terminal**, también en Apariencia, aclara u oscurece el [texto de difícil lectura en la terminal](../theme.md#terminal-text-contrast). La clave JSON es `minimum_contrast` (`"off"`, `"3"`, `"4.5"` o `"7"`, por defecto `"4.5"`).
- En [Fuentes y disposición](../theme.md#fonts--layout), selecciona una función con **Alt+1** a **Alt+8** y define su fuente, dos fuentes alternativas, el **Tamaño de fuente (px)** y las **Ligaduras**. Usa una familia monoespaciada para **Terminal**. El interruptor **Ajustar líneas en el editor de texto** controla el ajuste visual de líneas en archivos de texto y en el editor JSON de Ajustes. El chat utiliza **Ancho completo** por defecto. Elige **Ancho de lectura** para que la columna sea más estrecha. Tus mensajes están a la derecha y las respuestas a la izquierda. **Mensajes en un solo lado** coloca ambos a la izquierda. La clave JSON es `chat_one_side` (un booleano, desactivado de forma predeterminada).

**Restablecer** afecta solo a la página actual. En Idioma, restaura el idioma del sistema y la selección automática de glifos. **Guardar** o **Ctrl+S** aplica a todas las ventanas las preferencias compartidas de Apariencia, Fuentes y disposición, Terminal, Idioma, Herramientas y notificaciones, Permisos de la CLI y Acerca de y actualizaciones. **Cancelar** descarta tus cambios de inmediato. Si cierras Ajustes de cualquier otra forma, por ejemplo con **Esc**, GladTerm pregunta qué hacer con los cambios sin guardar. **Guardar** o **Intro** los guarda, **Descartar** los descarta y **Cancelar** o **Esc** vuelve al formulario. Cambiar la familia o el tamaño de letra de la terminal restablece el zoom de la cuadrícula en toda esta ventana.

Elige **Restablecer todo** al pie de la barra lateral de Ajustes o pulsa **Alt+Shift+R**. La confirmación restablece todas las preferencias y los atajos de teclado, descarta los cambios sin guardar y conserva los hosts, los agentes modificados y personalizados, los complementos instalados y las sesiones. Los [complementos en carpetas](../worker.md#plugins-in-folders-experimental) se desactivan y puedes volver a activarlos. El diálogo selecciona **Cancelar** primero. Pulsa **Esc** para cancelar o **Tab** y luego **Intro** para confirmar.

Pulsa **Ctrl+F** y escribe en la barra lateral para filtrar todas las páginas por etiqueta, descripción o palabra clave. Usa el inglés o el idioma actual de la interfaz. Pulsa **Intro** o haz clic en la lupa para ir a la mejor coincidencia. Borra la consulta para volver a la disposición agrupada. El botón de información (**Alt+I**) muestra las descripciones. El botón de al lado (**Alt+S**) abre el archivo JSON de la página, o la carpeta en **Complementos**. **Buscar** no tiene este botón.

### Editar settings.json

En Apariencia, Fuentes y disposición, Terminal, Idioma, Herramientas y notificaciones, Permisos de la CLI o Acerca de y actualizaciones, haz clic en el botón de código para editar el mismo borrador como JSON de texto plano. Haz clic de nuevo para previsualizar los cambios en el formulario. **Ctrl+S** valida el borrador y lo guarda. **Esc** en el editor de texto descarta los cambios del texto y vuelve al formulario.

Para usar un texto de borrador de mayor tamaño y un chat de ancho completo, define estos campos en `settings.json`.

```json
{
  "chat_size": 16,
  "composer_size": 18,
  "full_width": true
}
```

Los campos omitidos utilizan sus valores por defecto. Consulta el [archivo de ajustes de ejemplo](../theme.md#edit-the-file-by-hand) para ver las familias tipográficas, los tamaños y la paleta de colores.

## Atajos de teclado

Usa **Ctrl+Alt+K** y busca una acción, como `pane.balance`. Selecciónala con **↑** o **↓**, pulsa **Intro** y escribe una combinación que use **Ctrl** o **Alt**. Los cambios se guardan al instante. Una acción puede tener varios atajos. El cuadro de diálogo muestra cada uno, seguido de un signo más para añadir otro. Una combinación reemplaza el atajo resaltado. Elige otro o el signo más con **←**, **→** o haciendo clic. **Supr** borra el atajo resaltado, **Retroceso** restaura el valor por defecto y **Cancelar** o **Esc** detienen la grabación. Los menús y botones muestran el primer atajo. Arrastra el borde superior del cuadro de diálogo para ver la lista de atajos que hay debajo. Borra primero cualquier asignación conflictiva en la otra acción. Si tu atajo ha ocupado una combinación por defecto de otra acción, la fila de esa otra acción indica cuál la tiene ahora. Evita los atajos que ya usan tu shell, tu editor o tu escritorio. Están reservados Esc, F5, F6, Ctrl+Shift+E y los atajos con Alt y los dígitos del 1 al 9 sin Mayús.

**Ctrl+Alt+G** lleva a la [pregunta de permiso de un agente](../cli.md#permissions-of-agents) desde cualquier lugar de la ventana principal y nunca llega a un programa, sea cual sea la tecla que le asignes. En un chat mediante ACP, lleva a la solicitud de permiso del agente. El foco de teclado empieza en **Rechazar**. Las flechas y **Tab** permiten desplazarse, **PageUp** y **PageDown** recorren la solicitud, **Intro** o **Espacio** accionan el botón marcado y **Esc** vuelve al área de redacción.

En una terminal o un chat, al pulsar un atajo no disponible, aparece el motivo en el pie del panel. Los atajos por defecto, como **Ctrl+Shift+Z**, no llegan al programa en ejecución. Las teclas que también usan los programas sí se envían al programa. Son los atajos de desplazamiento, fuentes y plegado, las teclas de flecha y de página y la mayoría de los atajos personalizados sin **Shift**.

Para restaurar todos los atajos, haz clic en **Restablecer todos los atajos** abajo a la izquierda o pulsa **Alt+R**. El cuadro de diálogo selecciona **Cancelar** primero. Pulsa **Tab** y luego **Intro** para confirmar, o **Esc** para cancelar. La confirmación elimina todas las sustituciones de `keys.json`, incluidas las entradas excluidas por filtros o no válidas. Deja intactas la apariencia, las fuentes y demás preferencias.

En la ventana de búsqueda, **Ctrl+Tab** recorre **Terminal**, **Archivo**, **Conversaciones con IA**, **Comandos** y **Ayuda**. Usa **Ctrl+Shift+Tab** para volver atrás.

Para cambiar los atajos de estas búsquedas, localiza `terminal.search_window` para la ventana entera, `terminal.find` para la terminal o chat actual, `file.search` para archivos y `history.search` para conversaciones con IA guardadas. Pulsa **Ctrl+Shift+P** para abrir directamente Comandos. Selecciona una fila atenuada para ver en el pie del panel qué condición falta. Por ejemplo, divide un panel antes de ejecutar **Igualar el tamaño de los paneles**.

Para configurar los atajos a mano, usa los [identificadores de las acciones](../actions.md) en `keys.json`. Un atajo personalizado sustituye el conjunto completo de atajos por defecto de esa acción. Usa una lista para varias combinaciones. Una cadena o lista vacía elimina todas sus asignaciones. Si omites la entrada, se restauran los valores por defecto. Las ventanas abiertas aplican al instante las modificaciones manuales. Si una entrada no se puede usar, conservan los atajos actuales e identifican dicha entrada.

Tu atajo tiene prioridad cuando otra acción utiliza la misma combinación por defecto. Esa acción conserva los demás atajos por defecto. GladTerm omite las acciones desconocidas, las teclas no válidas y el segundo uso de una misma combinación, lo indica una vez al pie de la paleta de comandos y deja la acción con sus otros atajos o con los predeterminados. La entrada permanece en el archivo hasta que cambies esa acción. Si el archivo no es un JSON válido, todas las acciones usan sus valores por defecto; puedes corregir el archivo o usar **Restablecer todos los atajos** antes de guardar nuevos atajos.

```json
{
  "pane.balance": "ctrl-alt-b",
  "tab.new": ["ctrl-shift-t", "ctrl-alt-n"],
  "tab.move_left": "ctrl-alt-shift-left",
  "tab.move_right": "ctrl-alt-shift-right",
  "pane.zoom": ""
}
```

## Automatización de ventanas

Consulta [CLI y Lua](../cli.md#trusted-lua-scripts) para ver los scripts que funcionan con una aplicación de escritorio abierta. El [hook de inicio de la ventana](../cli.md#on-startup) se encarga de la disposición inicial. Usa el siguiente hook por sesión para los ajustes de entorno y arranque.

## Qué se ejecuta al iniciar una sesión

El host lee un [script de inicio Lua](../extensions/startup.md) de confianza desde `startup.lua` una vez por cada terminal nueva, incluidas las divisiones y las sesiones desvinculadas. Volver a vincular una sesión o cambiar de vista no altera el programa en ejecución. Por ejemplo, guarda esta línea en el archivo `startup.lua` del usuario del servicio.

```lua
env.EDITOR = "vim"
```

Abre un shell nuevo y ejecuta `printenv EDITOR`. Un archivo de inicio del shell puede sobrescribir el valor más adelante. Edita o mueve el archivo Lua para cambiar los siguientes arranques sin reiniciar el servicio. Este script se ejecuta con los permisos de tu cuenta.

Para usar un programa de inicio compilado, asigna su ruta absoluta a `GLADTERM_STARTUP_EXEC` en el entorno del **servicio**. Tiene prioridad sobre Lua. `GLADTERM_NO_STARTUP=1` desactiva ambos al iniciar un servicio. Si quieres experimentar mientras hay otras terminales en ejecución, utiliza un [servicio aislado](README.md#isolate-a-development-build).
