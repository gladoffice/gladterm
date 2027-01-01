# Pestañas, paneles y espacios de trabajo

[Guía](README.md) · [Referencia de acciones](../actions.md) · [Acceso remoto](remote.md)

Una **sesión** es un programa con su terminal en un host. Una **pestaña** contiene uno o más **paneles**. Cada panel puede mostrar una sesión de terminal, una herramienta o varias vistas apiladas que comparten el mismo espacio. También puedes tener una pestaña solo con herramientas. Un **espacio de trabajo** con nombre agrupa sesiones de un mismo host, aunque estén en ventanas distintas o se hayan iniciado en directorios distintos. La última disposición de ventanas guardada es independiente de esos grupos.

## Organizar pestañas y paneles

| Objetivo | Control predeterminado |
|---|---|
| Abrir un shell en el host actual | **Ctrl+Shift+T** o **+** |
| Abrir una ventana nueva con un shell | **Ctrl+Shift+N**, excepto en Archivos, donde crea una carpeta |
| Ir a la pestaña siguiente o anterior | **Ctrl+Tab** / **Ctrl+Shift+Tab** o **Ctrl+PageDown** / **Ctrl+PageUp** |
| Ir a una pestaña por su posición | De **Ctrl+Alt+1** a **Ctrl+Alt+9** |
| Reordenar las pestañas | **Ctrl+Shift+Page Up** o **Ctrl+Shift+Page Down** mueve la pestaña activa a la izquierda o a la derecha. También puedes arrastrar una pestaña y soltarla en la línea resaltada. Mantén el puntero cerca de cualquiera de los extremos de la barra para desplazarla. **Esc** cancela la operación. |
| Buscar pestañas y paneles por etiqueta, número de sesión o destino SSH, o buscar en su salida | **Ctrl+Alt+P** o la lupa situada junto a **Nuevo panel**; después, **Alt+A** para ver todas las sesiones, **↑** o **↓** para elegir e **Intro** para abrir |
| Cambiar el nombre de una pestaña y de su grupo de paneles divididos | Pulsa **Ctrl+Shift+R** o haz clic derecho en la pestaña y elige **Cambiar nombre de pestaña**. Borra el nombre para recuperar el predeterminado. |
| Marcar una pestaña con un color | Haz clic derecho en la pestaña y elige **Color de la pestaña** |
| Abrir una copia de una pestaña | Haz clic derecho en la pestaña y elige [**Duplicar pestaña**](#duplicate-a-tab) |
| Recuperar la última pestaña, panel o vista cerrados | [**Ctrl+Alt+Shift+T**](#reopen-a-closed-tab) |
| Dividir el panel que tiene el foco | Pasa el puntero por **+** o **Nuevo panel**, [elige la dirección](#launch-a-tab-or-split) y haz clic en un programa o herramienta |
| Dar a un panel su propia pestaña | Arrastra la cabecera del panel o el tirador de la terminal hasta **Nueva pestaña** en la barra de título |
| Mover una pestaña o un panel a otra ventana | Arrástralo hasta [**Nueva ventana**](#move-work-to-another-window) en la barra de título |
| Mover el foco | **Ctrl+Alt+arrow** con la flecha de la dirección deseada o **Ctrl+Shift+Space** para recorrer los paneles |
| [Pulsar botones con el teclado](#press-buttons-with-the-keyboard) | **Ctrl+Alt+J** |
| Ampliar un panel temporalmente | **Ctrl+Shift+Z**. Repite el atajo o cambia de panel o pestaña para recuperar las proporciones. |
| Cerrar la vista seleccionada | **Ctrl+Shift+W** cierra la vista de terminal o la herramienta que tiene el foco del teclado. Elige **Mantener en ejecución** para desvincularla. También puedes hacer clic en la **×** de la pestaña de un panel. |
| Cerrar toda una pestaña | Haz clic con el botón central en la pestaña o haz clic en su **×** |

Arrastra la parte vacía de la barra de título para mover la ventana. Si está maximizada, al arrastrarla recuperará su tamaño normal. Haz doble clic en un espacio vacío para alternar entre ambos tamaños.

Al arrastrar una pestaña, se mueven a la vez su nombre y todos sus paneles. Puedes mover una pestaña en segundo plano sin quitar el foco al panel actual. En una ventana estrecha, a medida que se reduce el espacio, las pestañas ocultan primero el botón de cierre y después el título. Pasa el puntero por una pestaña para ver el nombre completo o pulsa **Ctrl+Alt+P** para buscarla.

El color de la pestaña se muestra como un fondo ligeramente teñido con una línea en el borde inferior. Funciona con los temas claros y oscuros, acompaña a la pestaña cuando la mueves a otra ventana y se recupera con la disposición guardada. Elige **Ninguno** para quitarlo. En un script, usa `gladterm tab color blue`.

### Pulsar botones con el teclado

**Ctrl+Alt+J** lleva el foco del teclado a la barra superior de la ventana: el logotipo, las pestañas, **+**, **Nuevo panel**, la búsqueda, las herramientas, Notificaciones y el selector entre Chat y Terminal. Un anillo identifica el botón que tiene el foco. Pulsa otra vez el atajo para pasar a los botones del panel del que venías, por ejemplo, Archivos, Git, Editor, Chat o Sesiones, y una vez más para volver a la barra superior. Los paneles sin botones se omiten.

- **Tab**, **Shift+Tab** y las flechas te permiten moverte entre los botones.
- **Intro** o **Espacio** activa el botón. Mantener pulsada la tecla solo lo activa una vez.
- Las listas de archivos, commits y sesiones siguen usando las flechas para su propia navegación. Los botones de sus filas quedan fuera del recorrido. Los mensajes de un chat son una sola parada. **Intro** lleva a [los botones que contienen](../agents.md#read-and-write-in-chat).
- **Esc** te devuelve al punto de partida. Los atajos de la ventana también funcionan.

Mientras un botón tenga el anillo, no se enviará a la terminal nada de lo que escribas. El atajo no tiene efecto si hay una composición en curso en un método de entrada. Si finaliza la terminal de la que venías, el foco permanece en la barra superior hasta que elijas una pestaña. Para usar otra tecla, cambia **Ir a los botones** en [Atajos de teclado](configuration.md#keyboard-shortcuts).

### Duplicar una pestaña

**Duplicar pestaña** abre otra pestaña junto a la original con la misma disposición de paneles divididos, el mismo nombre, el mismo color y el mismo tamaño de texto. Cada terminal de la copia es un shell nuevo en la carpeta actual de la terminal original. Si iniciaste un agente desde GladTerm, se abre el mismo lanzador con una conversación nueva. Si iniciaste un programa o un agente desde un shell, no se vuelve a iniciar: GladTerm nunca repite un comando. Archivos, Editor, Git y Sesiones muestran la misma carpeta o los mismos archivos. El texto sin guardar permanece en el original. Las vistas de Lua no se duplican. Desde la línea de comandos puedes usar `gladterm tab duplicate`.

### Abrir una pestaña o dividir un panel

Haz clic en **+** para abrir un shell en una pestaña nueva. Pasa el puntero por **+** para abrir el lanzador.

Haz clic en **Nuevo panel**, junto a **+**, para añadir **Archivos**, **Git** y **Sesiones** como pestañas del panel fijo izquierdo, con Archivos seleccionado. GladTerm solo añade las herramientas que faltan en esa ventana. Si las tres están abiertas, no cambia nada. Al abrir Archivos de esta forma, [sigue la terminal activa de la ventana](#follow-a-terminal).

Para elegir tú la posición, pasa el puntero por **+** si quieres abrir un programa o por **Nuevo panel** si quieres abrir una herramienta.

1. **Elige el destino.** En el menú **+**, el valor predeterminado es **Nueva pestaña**. En **Nuevo panel** es **Panel fijo a la izquierda**; también puedes elegir el panel fijo de la derecha o el inferior. Los paneles fijos siguen visibles al cambiar de pestaña. Ambos menús ofrecen **Dividir a la izquierda**, **Dividir a la derecha**, **Dividir abajo**, **Dividir arriba**, **Nueva pestaña** y **Nueva ventana**. Si no puedes dividir un panel, amplíalo o cierra otra vista.
2. **Haz clic en un programa o en una herramienta.** En el menú **+**, **Terminal** inicia un shell. En una ventana local, a continuación aparecen los agentes instalados. Al hacer clic en un agente, se inicia su programa original en una terminal o, [en algunos casos](../agents.md#launch-from-the-desktop), se abre el chat mediante ACP. La ayuda que aparece al pasar el puntero indica cuál de las dos opciones se usará y con qué comando. Haz clic derecho en un agente para elegir, por ejemplo, **OpenCode TUI** u **OpenCode ACP**. Ambos respetan el destino elegido. En el menú **Nuevo panel**, elige **Sesiones**, **Archivos**, **Editor** o **Git**.

Elegir un destino no inicia nada por sí solo. Pulsa **Esc** para cancelar.

Con el teclado, abre el menú **+** con **Ctrl+Alt+Shift+N** y el menú **Nuevo panel** con **Ctrl+Alt+Shift+P**. **↑** y **↓** cambian de fila; **←**, **→** y **Tab** cambian de icono. Debajo de los iconos aparece el nombre del seleccionado. **Intro** selecciona un destino o inicia el programa o herramienta. **Esc** te devuelve al punto de partida. Para iniciar un agente por su nombre en una pestaña nueva, pulsa **Ctrl+Shift+P** y escribe su nombre junto con `terminal` o `acp`.

Para dar al **Editor** su propia pestaña sin iniciar un shell, selecciona **Nueva pestaña** en **Nuevo panel** y haz clic en **Editor**. Cada selección explícita crea una instancia nueva, incluso si el panel fijo ya contiene esa herramienta. Por ejemplo, puedes abrir dos paneles de Archivos para seguir sesiones diferentes o filtrar por separado dos listas de Sesiones. El atajo de la herramienta te lleva a la instancia que usaste por última vez en esa ventana. Para mover un editor con texto sin guardar, [arrastra su cabecera](#move-work-to-another-window).

Las pestañas nuevas, los paneles divididos y las ventanas de programas heredan el espacio de trabajo y el directorio de trabajo actual de la terminal seleccionada. Por ejemplo, ejecuta `cd src` y pulsa **Ctrl+Shift+T** para iniciar un segundo shell en `src`. Si el foco está en la pestaña de una herramienta, GladTerm puede usar la última terminal abierta en el host original de la ventana.

El servicio lee el directorio de trabajo del shell o del programa que inició la sesión. Un proceso hijo, como el de una compilación, puede cambiar de directorio por su cuenta. Si el programa ha terminado o su directorio no está disponible, GladTerm usa el directorio de inicio de la sesión si todavía existe. En su defecto, usa el directorio predeterminado del servicio. Si indicas expresamente un directorio de inicio, este tiene prioridad.

Un shell nuevo se abre en Terminal. Las pestañas ocultas conservan sus sesiones y borradores. Los adaptadores de chat pueden reiniciarse al volver.

### Reorganizar las vistas abiertas

Para seguir viendo una compilación mientras alternas entre el árbol de archivos y los cambios de Git, empieza en la terminal que ejecuta la compilación.

1. Pasa el puntero por **Nuevo panel**, elige **Dividir a la derecha** y haz clic en **Archivos**. Se abrirá un nuevo árbol de archivos junto a la terminal. Si ya había otro árbol, no se moverá.
2. Con el foco en **Archivos**, pasa el puntero por **Nuevo panel**, elige **Dividir abajo** y haz clic en **Git**. Las dos herramientas compartirán ahora el lado derecho.
3. Arrastra la cabecera de **Git** hasta el **centro** de **Archivos**. Las dos herramientas compartirán un solo panel. Haz clic en sus cabeceras para alternar entre ellas. La compilación seguirá visible a la izquierda.
4. Para volver a ver las dos herramientas a la vez, arrastra la cabecera de **Git** hasta el borde inferior de ese panel y suéltala.

Si una terminal está junto a una herramienta en un panel dividido y no tiene cabecera, arrastra el tirador de seis puntos situado a la izquierda del número de sesión, en el pie de la terminal. Las zonas de destino son las mismas para las cabeceras de los paneles y las herramientas que arrastres desde un panel fijo. Suelta en el centro para apilar vistas o en cualquiera de los cuatro bordes para dividir el panel de destino. Al arrastrar una terminal, su sesión sigue en ejecución. Al cambiar el tamaño se muestran durante un segundo las columnas y filas de la terminal. Al desplazarte hacia atrás se muestra tu posición en el historial hasta que vuelvas al final.

Haz clic en un panel para darle el foco, o utiliza el teclado si quieres evitar que una TUI reciba el clic. El panel con el foco tiene un contorno de color. En una terminal, consulta el número de sesión en el pie. Arrastra un separador para ajustar el tamaño de los paneles contiguos o haz doble clic en él para repartir el espacio a partes iguales. Encontrarás más comandos con **Ctrl+Shift+P**.

- **Dividir a la izquierda**, **Dividir a la derecha**, **Dividir abajo** y **Dividir arriba** inician un shell nuevo en la dirección elegida. **Enfocar el panel siguiente** y **Panel anterior** recorren los paneles de la disposición. Usa **Ctrl+Alt+K** para asignar atajos a estos comandos.
- **Igualar el tamaño de los paneles** sitúa cada separador en el punto medio. **Rotar paneles** mueve los paneles enteros sin separar las vistas apiladas. **Mover panel a una pestaña nueva** lleva solo la vista seleccionada a su propia pestaña.
- **Ensanchar panel**, **Estrechar panel**, **Aumentar la altura del panel** y **Reducir la altura del panel** mueven el separador más cercano que corresponda en pasos de cinco puntos porcentuales.
- **Última pestaña activa** vuelve a la pestaña anterior. **Mover pestaña a la izquierda** y **Mover pestaña a la derecha** cambian el orden de las pestañas en la barra.

### Mover el trabajo a otra ventana

Arrastra la cabecera de un panel, la pestaña de un panel fijo o el tirador de seis puntos junto al número de sesión. El resaltado indica dónde se colocará la vista.

- Mientras arrastras, **Nueva pestaña** y **Nueva ventana** sustituyen a los botones que hay después de las pestañas en la barra de título. **Nueva pestaña** da a la vista su propia pestaña en esa ventana. **Nueva ventana** la coloca en otra ventana que puedes mover a otro monitor. Si sueltas una pestaña de la barra de título sobre **Nueva pestaña**, la pestaña entera se traslada al final de la barra.
- Suelta en la barra de pestañas para insertar una pestaña, en el borde de un panel para dividirlo o en un espacio de trabajo vacío para ocuparlo. Al soltar una sola vista en el centro de un panel, se apila con las demás. Si sueltas allí un grupo de paneles divididos, el grupo se abre en una pestaña propia. También funciona entre ventanas del mismo proceso. Las ventanas iniciadas en procesos distintos no pueden intercambiar vistas.
- Los paneles fijos admiten herramientas individuales, incluso si proceden de otro panel fijo.

| Qué arrastras | Qué se mueve |
|---|---|
| Una pestaña de la barra de título | La pestaña entera, con sus divisiones, pilas y vista seleccionada. Los paneles fijos se quedan en la ventana original. |
| La cabecera de un panel o el tirador de la terminal | Solo esa vista. El shell sigue ejecutándose en la misma sesión. El Editor conserva el texto sin guardar. |
| La pestaña de una herramienta en un panel fijo | Solo esa herramienta. Sale del panel fijo y se abre en la zona principal. |

Termina cualquier composición de texto o revisión de pegado en curso antes de mover una vista. Después de enviar un mensaje en el chat, su panel puede pasar a otra ventana cuando el agente haya recibido el mensaje, o al cabo de 15 segundos. Si hay una operación de archivos en curso, espera a que termine y vuelve a intentarlo. Mover la última vista fuera de la ventana [cierra la ventana original](#close-panes-and-tabs). La nueva ventana puede tener sus propias pestañas, divisiones y paneles fijos. Cerrar una ventana no impide que las demás sigan funcionando.

De forma predeterminada, solo se recupera automáticamente la [disposición de la ventana principal](#restore-a-window). Guarda los cambios antes de cerrar una ventana secundaria. Para volver a un shell más adelante, elige **Mantener en ejecución** al cerrar su ventana y vuelve a conectarte desde **Sesiones**. Para automatizarlo, usa `gladterm cli list-windows` para encontrar el ID de cada ventana, incluso si varias comparten un proceso.

## Cerrar paneles y pestañas

Haz clic derecho en una pestaña para realizar acciones sobre ella, aunque la activa sea otra. **Cerrar pestaña**, **Cerrar las demás pestañas** y **Cerrar pestañas a la derecha** respetan los [ajustes de cierre](configuration.md#closing). Elige **Mantener en ejecución** para volver a conectarte más adelante desde [Sesiones](#reattach-and-restore), o **Finalizar sesiones** para detener los programas y borrar su historial de terminal. Pulsa **Esc** para cancelar. GladTerm te pedirá confirmación antes de descartar un borrador.

El cuadro de confirmación señala las sesiones que pueden seguir ocupadas y muestra el atajo actual del panel Sesiones. Comprueba el total que aparece en el botón rojo antes de hacer clic. No habrá una segunda confirmación.

El comando **Desvincular panel** (`pane.detach`) siempre deja la sesión en ejecución. Puedes asignar atajos a `tab.close`, `tab.close_others` o `tab.close_right` para que actúen sobre la pestaña actual.

**Cerrar pestaña y finalizar sesión** detiene los programas de la pestaña y borra su historial de terminal para todos los usuarios. Esto afecta a todas las terminales de la pestaña, incluso a las ocultas en una pila. Antes, vuelve a conectar los paneles sin conexión y toma el control de cada sesión. Guarda tu trabajo y copia los borradores. Revisa las sesiones de la lista y haz clic en **Finalizar sesión** o **Finalizar sesiones**, o pulsa **Y** para confirmar. **Esc** cancela la operación. Si falla una conexión, consulta **Sesiones** para ver qué programas siguen en ejecución.

Si cierras una pestaña local de chat gestionado con un mensaje sin enviar, elige **Conservar borrador y desvincular** o pulsa **K**. La ventana conserva solo el texto, en memoria. Vuelve a conectarte a la misma sesión en ejecución **con el control en esta ventana** para seguir editándolo. No podrás recuperarlo desde otra ventana ni desde una vista de solo lectura. Volver a conectarte no envía nada. Si el agente ha terminado, inicia uno en ese shell para recuperar el borrador. Si es otro agente, el pie indica para cuál escribiste el borrador. Esta opción solo está disponible si pueden conservarse todos los borradores afectados y no hay ningún envío pendiente. Cerrar la ventana o finalizar la sesión descarta el texto conservado.

Al cerrar la última pestaña, los paneles fijos se conservan. Una ventana se cierra sola cuando se cierran tanto su última pestaña como su último panel fijo, o se trasladan a otra ventana. Si contiene un borrador conservado o un archivo sin guardar, permanece abierta. La última ventana abierta nunca se cierra de esta forma. En ella, elige **Nueva terminal** para iniciar un shell o **Mostrar la barra lateral** para abrir **Archivos**, **Git** y **Sesiones** a la izquierda. Si hay paneles fijos abiertos y queda sitio en el centro vacío, también aparece allí **Nueva terminal**. Pulsa **Ctrl+Shift+O** para abrir **Sesiones**. Selecciona una sesión y pulsa **Intro** para volver a conectarte o usa **Ctrl+Shift+T** para iniciar un shell nuevo. Para [recuperar más adelante una disposición dividida](#restore-a-window), cierra la ventana entera mientras los paneles aún están abiertos.

### Cerrar sesión en Linux con trabajo sin guardar

En GNOME, el trabajo sin guardar retiene un cierre de sesión, un reinicio o un apagado que inicies desde el menú del sistema. Esto incluye documentos editados, mensajes de commit, borradores del chat, cambios en Ajustes y operaciones con archivos en curso. La pregunta de GNOME muestra GladTerm con el motivo, por ejemplo **Cambios sin guardar**. Elige **Cancelar**, guarda o descarta tu trabajo y vuelve a cerrar sesión. GNOME hace una cuenta atrás en su pregunta, normalmente desde 60 segundos, y después continúa. **El texto se pierde si no cancelas a tiempo.** Puede que el trabajo del último segundo aún no cuente. GladTerm nunca impide que el equipo se suspenda.

| Escritorio | Qué ocurre |
|---|---|
| GNOME | Pregunta como se ha descrito, si GladTerm tiene una entrada en el menú de aplicaciones. Una AppImage sin entrada no aparece. |
| KDE Plasma en Wayland | Primero cierra todas las ventanas, así que GladTerm hace sus preguntas habituales. KDE ofrece cancelar el cierre de sesión pasados 10 segundos. Las versiones recientes cierran la sesión dos minutos después. |
| Otros, y KDE Plasma en X11 | No cuentes con una pregunta. Guarda antes. |

Estas reglas proceden del código fuente de los escritorios. Nadie las ha probado todavía en una sesión real. Nada protege contra un fallo, un apagado forzado o un corte de energía. Cerrar sesión no guarda la disposición. Cerrar la ventana sí, y los [agentes en ejecución](../agents.md#continuing-after-a-restart) la guardan aproximadamente cada 15 segundos.

### Reabrir una pestaña cerrada

Pulsa **Ctrl+Alt+Shift+T** o haz clic derecho en cualquier pestaña y elige **Reabrir lo último cerrado**. Vuelve lo último que cerraste: una pestaña, un panel de una pestaña o una vista de un panel fijo. Repite la operación para recuperar lo anterior. Cada ventana recuerda los últimos 10 elementos, contando los tres tipos juntos, y solo los conserva en memoria.

Una pestaña vuelve a su posición con sus divisiones, nombre y color. Un panel o una vista vuelve a su pila o división, y un panel fijo recupera su tamaño. Si ese sitio ya no existe, una terminal recibe su propia pestaña y una vista, su panel fijo habitual.

| Situación al cerrarlo | Qué se recupera |
|---|---|
| Dejaste la sesión en ejecución | La misma sesión. Si ahora está bajo el control de otra ventana, la verás en modo de observación. |
| Finalizaste la sesión o terminó más adelante | Un shell nuevo en su última carpeta. No se repiten los comandos. |
| Contenía un agente con una conversación | La última conversación, o un shell nuevo si habías salido del agente. Solo funciona si está activada la opción [**Continuar las conversaciones de los agentes**](../agents.md). |
| Mostraba Archivos, Editor, Git o Sesiones | La misma carpeta y lo que Archivos seguía, y todos los archivos del Editor. El texto que descartaste no se recupera. |
| Mostraba un complemento | La vista de un complemento instalado. Una vista de un único archivo Lua no vuelve, porque eso ejecutaría de nuevo su script. |

Una pestaña SSH cerrada vuelve a conectarse a su host. Si no se puede abrir, por ejemplo porque el host no responde, pasa al final de la lista. Si te conectas a una sesión por otro medio, sale de la lista. También sale de ella una vista que vuelvas a abrir por tu cuenta. Mover una vista, `gladterm dock hide` y las vistas Sesiones de otro host no añaden nada a la lista. Para un solo archivo cerrado dentro del Editor, pulsa allí **Ctrl+Shift+F4**. Si al cerrar la última pestaña se cierra su ventana, otra ventana abierta en el mismo host puede recuperar la pestaña, pero no los paneles y vistas cerrados antes que ella. Al cerrar una ventana entera, se olvida su lista. Para encontrar sesiones que sigan ejecutándose, consulta [Sesiones](#reattach-and-restore). Desde la línea de comandos puedes usar `gladterm tab reopen`. Omite los paneles, las vistas y las pestañas con terminales en otro host y abre la última pestaña cerrada que estuviera íntegramente en este equipo. El atajo y el menú sí permiten recuperar lo omitido.

## Paneles fijos y herramientas del proyecto

Usa el [menú **Nuevo panel**](#launch-a-tab-or-split) para colocar una herramienta en una pestaña o división concreta. Usa un atajo o un comando para localizar una herramienta allí donde la dejaste. Si está cerrada, el comando la abre en un panel fijo. Una herramienta dentro de un panel pertenece a su pestaña. Un panel fijo sigue visible cuando cambias de pestaña.

| Vista | Atajo |
|---|---|
| [Sesiones](#sessions-and-notifications) | **Ctrl+Shift+O** |
| [Archivos](#browse-local-folders) | **Ctrl+Shift+B** |
| [Editor](#edit-a-local-file) | **Ctrl+Shift+K** |
| [Git](#inspect-git-changes) | **Ctrl+Shift+G** |

Estos atajos llevan el foco del teclado a la vista correspondiente. **Esc** en Archivos o Git te devuelve a la terminal. Notificaciones no es una vista: su [lista](#read-notifications) se abre debajo de la campana de la barra de título.

Los atajos de la ventana funcionan en todas las vistas. Cada vista conserva las teclas que utiliza para sus propias funciones, como **Ctrl+Shift+N** para crear una carpeta en Archivos. Si quieres usar esa combinación como atajo de la ventana, haz clic primero en la terminal.

### Dividir un panel fijo

Para mantener un proyecto a la vista mientras alternas entre shells, empieza con una sola terminal.

1. Haz clic en **Nuevo panel**. A la izquierda se abrirá Archivos, seguido de las pestañas de Git y Sesiones.
2. Haz clic en un archivo de texto. El **Editor** se abre entre Archivos y la terminal, en el mismo panel fijo. Archivos conserva su anchura si en la ventana caben los dos. Cuando cierras el último Editor del panel fijo, este recupera la anchura que tenía antes. El siguiente Editor que se abra allí tendrá la misma anchura que el último.
3. Lleva el foco a la terminal y pulsa **Ctrl+Shift+T**. El panel fijo no se mueve. Arrastra su separador interior para dejar más espacio al Editor.
4. Para colocar el Editor debajo de Archivos, arrastra la cabecera del Editor al borde inferior de Archivos. Para combinarlos como pestañas, suéltala en el centro. Haz clic derecho en la cabecera para moverlo al panel fijo de la derecha o al inferior. GladTerm recuerda el lugar junto con la disposición.

- Una herramienta sola tiene un título sencillo. Las herramientas apiladas comparten una barra de pestañas tanto en los paneles fijos como en las divisiones. Las pestañas de Archivos, Editor, Git y Sesiones muestran solo un icono. Pasa el puntero por una pestaña para ver el nombre. Si hay varias vistas abiertas de Archivos, Editor o Git, aparece un número junto al icono. Las terminales, los agentes y las vistas de los complementos conservan sus nombres. Una terminal sola junto a las herramientas conserva toda su altura.
- Puedes dividir un panel fijo soltando una herramienta sobre cualquiera de sus cuatro bordes. También puedes arrastrar hasta allí una pestaña de la barra superior que contenga una sola herramienta. Para sacar una herramienta del panel fijo, arrastra su pestaña hasta una división, hasta el espacio de trabajo vacío o hasta la parte vacía de la barra de pestañas. Las demás herramientas siguen ancladas.
- Los paneles fijos solo admiten herramientas. Para combinar una herramienta con Terminal o Chat, haz clic en la chincheta de su cabecera: el grupo de vistas apiladas se desancla y pasa a la pestaña actual. Las demás divisiones del panel fijo siguen ancladas. Haz clic de nuevo en la chincheta para compartir las herramientas apiladas entre pestañas.
- Para elegir en qué borde quieres colocar las herramientas apiladas, selecciona la herramienta, haz clic derecho en la pestaña de la barra superior y elige **Mover vista al panel izquierdo anclado**, **Mover vista al panel derecho anclado** o **Mover vista al panel inferior anclado**.
- Arrastra el borde interior para cambiar el tamaño de un panel fijo. Haz doble clic en el tirador para recuperar el tamaño predeterminado.
- Haz clic derecho en la cabecera de un panel fijo para mover la herramienta activa a otro borde.
- Haz clic en **Cerrar vista** para quitar solo la vista seleccionada. También puedes cerrarla directamente haciendo clic con el botón central en su pestaña. Al cerrar la última vista, desaparece el panel fijo.
- Para abrir una [vista personalizada de Lua](../extensions/README.md#dock-views), pulsa **Ctrl+Shift+P** y búscala por su nombre.

### Explorar carpetas locales

Abre **Archivos** con **Ctrl+Shift+B**. Puedes elegir un directorio de inicio con `gladterm open --cd "$PWD"`. Archivos, Editor y Git usan el sistema de archivos del equipo donde se ejecuta la aplicación de escritorio, incluso cuando tienes delante la terminal de otro host. Si abres una [carpeta remota montada](remote.md#open-a-mounted-remote-folder), el nombre del host aparece antes de la ruta, o encima de ella si el panel es estrecho. Pasa el puntero por la ruta para verla entera.

El pie del panel muestra los permisos Unix de la entrada seleccionada tanto en notación simbólica como en octal. En el caso de los archivos también indica el tamaño. Pasa el puntero por encima para ver el número exacto de bytes. Seleccionar una carpeta nunca hace que se sumen los tamaños de sus archivos. Un enlace simbólico tiene un icono de enlace. Haz clic en la entrada para abrir su destino.

En las carpetas grandes se muestra un primer grupo de entradas mientras Archivos termina de ordenar la lista completa en segundo plano. Mientras está visible, Archivos vigila los cambios en las carpetas expandidas. Si tu sistema de archivos no puede notificar los cambios, haz clic en **Actualizar** para volver a cargar el árbol.

#### Ir a una carpeta

- Haz clic en la ruta o pulsa **Ctrl+L** dentro de Archivos. Así también se abre el [menú de carpetas](#change-the-project-of-files-and-git), que se cierra cuando empiezas a escribir. Escribe una ruta absoluta, una ruta relativa a la carpeta que se muestra, `~` o `~/src`. Los espacios y saltos de línea alrededor de una ruta pegada se ignoran, también en el Editor. Pulsa **Intro** para abrirla. Si la ruta corresponde a un archivo, su carpeta se abre en Archivos y el archivo en el Editor. **Esc** recupera la dirección actual. Si la terminal tiene el foco, **Ctrl+L** lo recibe el programa que se está ejecutando.
- Usa las flechas de la izquierda, encima de la dirección, para ir **Atrás**, **Adelante** o a la **Carpeta superior**. El campo de dirección también admite **Alt+Left**, **Alt+Right** y **Alt+Up**. Cada panel de Archivos recuerda sus últimas 128 ubicaciones. Haz clic en la flecha circular situada junto a **Carpeta superior** para actualizar el árbol.
- Si no se puede abrir una carpeta, se mantiene el árbol actual. Corrige la dirección y vuelve a pulsar **Intro**, o haz clic en otro lugar para recuperar la dirección anterior.
- Cambiar la dirección no ejecuta ningún comando en el shell. El shell permanece en su directorio actual. Si quieres moverlo también, [cambia el directorio de la terminal](#change-the-terminal-directory).

#### Abrir y seleccionar

- Haz clic en un archivo para verlo en el Editor. El foco del teclado se queda en Archivos, por lo que **Supr**, **F2** o **Ctrl+C** actúan sobre el archivo seleccionado y el texto que escribas no llega al documento. Para pasar al Editor, haz doble clic en el archivo, pulsa **Intro** o elige **Abrir en el editor**. Si la pestaña del Editor está detrás de este panel de Archivos, o el Editor está en otra pestaña de la ventana, un clic prepara el documento allí sin quitar Archivos del primer plano.
- Haz clic en una carpeta para expandirla. Haz clic derecho en ella y elige **Establecer como carpeta raíz**, o pulsa **Intro**, para que pase a ser la raíz del árbol. Si Archivos estaba siguiendo una terminal, dejará de seguirla.
- Haz clic derecho en un archivo o carpeta para copiar su ruta, su ruta relativa o su nombre. La opción **Copiar árbol de archivos** del menú de una carpeta [copia su estructura como texto](#copy-a-file-tree).
- Elige **Abrir carpeta contenedora** para ver la carpeta superior en el gestor de archivos del escritorio, o **Abrir con la aplicación predeterminada** para abrir la propia entrada.

#### Usar el menú de la carpeta raíz

- Haz clic en **Acciones de carpeta**, el botón de tres líneas al final de la dirección, o haz clic derecho en ese botón o en un espacio en blanco. El menú contiene los mismos comandos que el de cualquier carpeta, salvo **Establecer como carpeta raíz** y **Copiar ruta relativa**.
- **Cortar**, **Copiar**, **Cambiar nombre…**, **Duplicar**, **Mover a…** y **Mover a la papelera…** no tienen atajo para la carpeta raíz. Estos comandos y **Copiar nombre** están desactivados para la raíz de un sistema de archivos, como `/`.
- Después de cambiar el nombre de una carpeta o moverla, Archivos la muestra en su nueva ubicación. Después de **Mover a la papelera…**, muestra la carpeta superior y deja de seguir la terminal. **Duplicar** coloca la copia junto a la carpeta raíz e indica dónde ha quedado.

#### Crear, cambiar nombres, copiar y pegar

- Elige **Nuevo archivo** o **Nueva carpeta** en el menú contextual. Si abres el menú sobre una carpeta, la entrada se crea dentro de ella. Si lo abres sobre un archivo, se crea junto a él. Elige estas opciones desde **Acciones de carpeta** para crear la entrada en la carpeta raíz, aunque el árbol esté vacío o esté seleccionada una subcarpeta. Escribe un solo nombre y pulsa **Intro** para crear la entrada o **Esc** para cancelar.
- Haz clic derecho en una entrada y elige **Cambiar nombre…**, o pulsa **F2** con la entrada seleccionada en Archivos. Escribe el nombre y pulsa **Intro**. En un archivo, solo está seleccionada la parte anterior a la extensión, por lo que esta se conserva. Pulsa **Ctrl+A** para sustituir el nombre entero o **Esc** para cancelar. Si el documento está abierto en el Editor, permanece abierto con la ruta nueva.
- Elige **Copiar** o **Cortar** y, después, haz clic derecho en una carpeta de destino y elige **Pegar**. Si eliges Pegar sobre un archivo, el destino es la carpeta que lo contiene. Sobre un espacio vacío, se pega en la carpeta raíz actual. Los paneles de Archivos de un mismo proceso de GladTerm comparten portapapeles, incluso entre ventanas. Cortar deja el original en su sitio hasta que se completa el pegado. Si vas a pegar carpetas cortadas, primero se pide confirmación.
- Nunca se sobrescribe una entrada existente.
- Las copias de carpetas incluyen los archivos ocultos y conservan como enlaces los enlaces simbólicos que contienen. Los archivos especiales, como los sockets, impiden la copia. Se conservan las fechas de modificación. Si GladTerm detecta cambios durante la copia, te avisa para que la compruebes. Copiar muchos archivos pequeños a una unidad de red lleva más tiempo porque GladTerm espera a que la unidad haya almacenado cada uno.
- Haz clic en **Cancelar** junto a **Actualizando archivos…** para detener la copia y eliminar los archivos parciales que haya generado. Cerrar la ventana también cancela una copia en curso.

#### Soltar archivos en GladTerm

Arrastra un archivo desde el gestor de archivos del escritorio hasta una ventana de GladTerm para abrirlo en el Editor. El resaltado indica dónde se abrirá, igual que al [mover una vista](#move-work-to-another-window):

- Al soltarlo en el borde de un panel, incluso en un panel fijo, este se divide y el archivo aparece en un Editor nuevo. Si no hay sitio para dividir el panel, sus bordes no se resaltan.
- Al soltarlo en el centro de un Editor, se abre allí. Si lo sueltas en el centro de cualquier otro panel, se añade un Editor nuevo como vista apilada.
- Entre dos pestañas de la barra de título, sobre **Nueva pestaña** o en un espacio de trabajo vacío, el archivo se abre en su propia pestaña. Sobre **Nueva ventana**, se abre en una ventana propia.

Puedes soltar varios archivos para abrirlos juntos, hasta un máximo de 20 a la vez. Si sueltas una carpeta, las zonas de destino son las mismas, pero se abre en Archivos en vez de en el Editor. Si arrastras varios archivos junto con una carpeta, los archivos ocupan el lugar indicado y la carpeta se abre en el panel habitual de Archivos. Puedes abrir el mismo archivo en varios editores: todos comparten los cambios sin guardar.

El archivo original se queda donde estaba y las terminales no reciben nada. La ruta siempre es de este equipo, aunque una pestaña muestre un host remoto. El Editor recibe el foco del teclado. En Wayland, algunos escritorios dejan el foco en el gestor de archivos hasta que haces clic en GladTerm.

También puedes arrastrar archivos y carpetas desde un panel de Archivos hasta esas mismas zonas. Si los sueltas sobre un panel de Archivos de la misma ventana, en cambio, [se mueven](#move-entries).

#### Arrastrar archivos a otro programa

- Arrastra una entrada o una selección fuera de la ventana para entregarla a otro programa, por ejemplo, al campo de subida de archivos de un navegador, a un chat, a un gestor de archivos o a otro editor. Primero, el puntero tiene que salir de la ventana de GladTerm; por eso, si está maximizada, no podrás alcanzar un programa situado detrás. **Esc** cancela la operación.
- El otro programa siempre recibe una copia, y el original permanece en su sitio. Un programa que solo admita mover archivos no recibe nada. Si el destino es otra ventana de GladTerm, los archivos se abren como si procedieran del gestor de archivos.
- Algunas entradas no se pueden arrastrar fuera de GladTerm: los archivos que ya no existen, los archivos especiales, como los sockets, y todo lo que haya en una carpeta de red o en una carpeta proporcionada por un programa mediante FUSE, como SSHFS. Esto incluye los enlaces que apunten a esas ubicaciones.
- Un programa que se ejecute en un entorno aislado, como el de Flatpak, solo puede abrir archivos de carpetas que tenga permiso para leer.

#### Mover entradas

- Arrastra una entrada o una selección hasta una carpeta resaltada para moverla. Puedes arrastrar entre paneles de Archivos de una misma ventana. Suelta sobre un archivo para mover la selección a la carpeta que lo contiene. Suelta sobre la barra de dirección o en un lugar vacío para moverla a la raíz del árbol de archivos actual. Si la lista no tiene espacio vacío, mientras arrastras aparece debajo una franja con el nombre de la carpeta raíz. Mantén el puntero cerca del borde superior o inferior para desplazar la lista. Un arrastre muy corto no hace nada. **Esc** cancela el arrastre.
- Primero aparece una pregunta con los nombres, la carpeta de origen y la de destino. Al principio está seleccionado **Cancelar**. Haz clic en **Mover** o pulsa **Tab** y después **Intro** para confirmar.
- Para elegir un destino fuera del árbol, selecciona **Mover a…**, escribe la ruta de una carpeta y pulsa **Intro**.
- Después de mover entradas mediante arrastre, **Pegar** o **Mover a…**, aparece un aviso encima del pie del panel que indica qué se ha movido y a dónde. **Deshacer** devuelve esas entradas a su ubicación anterior. Si otra entrada ocupa ahora alguno de los sitios anteriores, o si una entrada se ha sustituido o se ha vuelto a mover, no se mueve nada y Archivos explica por qué. Guardar un archivo en el Editor también lo sustituye. El aviso permanece hasta que hagas otro traslado o lo cierres.
- Solo puedes mover entradas dentro del mismo sistema de archivos. Para pasarlas a otro, cópialas primero y comprueba la copia. No se puede cancelar un traslado.
- Para mover, renombrar o copiar, el sistema de archivos de destino debe permitir cambios de nombre atómicos sin sobrescribir entradas existentes. Si no los admite, GladTerm deja el original en su sitio. En ese caso, usa el gestor de archivos.

#### Carpetas protegidas y papelera

- Tu carpeta personal, las carpetas de `~/.config/user-dirs.dirs`, como Escritorio y Documentos, y las carpetas `~/.config`, `~/.local` y `~/.ssh` tienen protección adicional. Si intentas mover, renombrar o enviar a la papelera una de estas carpetas o una carpeta que contenga alguna de ellas, Archivos siempre muestra una advertencia y pide confirmación.
- Elige **Mover a la papelera…** y comprueba la ruta. Al abrirse el cuadro de diálogo, está seleccionado **Cancelar**. Haz clic en **Mover a la papelera** o pulsa **Tab** y después **Intro** para confirmar. Antes de mover un archivo o su carpeta superior a otra carpeta o a la papelera, guarda o descarta los cambios que haya en cualquier Editor abierto. Si la papelera no está disponible, la operación falla sin eliminar el original. Usa el gestor de archivos del escritorio para restaurar una entrada.

#### Cambiar el directorio de la terminal

Con el shell local en el prompt, haz clic derecho en una carpeta, o abre **Acciones de carpeta** para la carpeta raíz, y elige **Cambiar directorio de la terminal**. Sin un [script de inicio](../startup.md#marks-of-prompts-and-commands), las pestañas nuevas que usan Bash o Zsh con la configuración predeterminada cambian de directorio inmediatamente mediante un atajo del shell. El texto que haya en el prompt no se envía. Ambos shells actualizan el prompt al instante. El directorio que se muestra depende de la configuración de tu prompt.

Si un shell antiguo o personalizado te pide revisar el pegado, empieza con el prompt vacío, comprueba el destino, confirma el pegado y pulsa **Intro**. Otra opción es abrir una pestaña nueva con la configuración predeterminada para cambiar de directorio con un solo clic.

#### Iconos, lista y detalles

Haz clic en el botón de vista situado encima de la dirección o pulsa **Alt+V** en el árbol de archivos para usar el menú con las flechas, **Intro** y **Esc**. El botón muestra el icono de la vista actual. En la paleta de comandos, encontrarás las vistas como **Archivos como iconos**, **Archivos como lista** y **Archivos como tabla**.

- La **Vista de lista** muestra el árbol. Solo lee los nombres, salvo que ordenes las entradas por otro criterio.
- La **Vista de detalles** añade columnas al árbol. Haz clic en un título para ordenar por esa columna y vuelve a hacer clic para invertir el orden. Un pequeño triángulo indica la columna por la que se ordena. Arrastra el borde derecho de un título para cambiar la anchura. Arrastra un título sobre otro para mover la columna. Mantén pulsada **Shift** y gira la rueda para desplazarte en horizontal. Haz clic derecho en los títulos para elegir columnas de propiedades generales, documentos, imágenes, audio o vídeo. **Columnas predeterminadas** recupera **Tamaño** y **Modificado**.
- La **Vista de iconos** muestra una carpeta cada vez, con iconos grandes. Las imágenes, los PDF, los vídeos y las fuentes muestran una vista previa pequeña, en algunos casos mediante las [herramientas para otros formatos](#preview-other-formats). Haz clic para seleccionar y doble clic para abrir. Las flechas permiten moverse en las cuatro direcciones. Mantén pulsada **Ctrl** y gira la rueda para cambiar el tamaño de los iconos.

El tamaño de una carpeta es el número de entradas que contiene directamente, por ejemplo, **12 elementos**. Los números de los nombres se ordenan por su valor, por lo que `file2` aparece antes que `file10`. **Ordenar por** se aplica a las tres vistas y mantiene **Carpetas primero** salvo que desactives la opción. **Ctrl+H** oculta o muestra los nombres que empiezan por un punto y **Alt+I**, los archivos que Git ignora. Cada panel conserva su propia vista. Los paneles nuevos usan la última vista elegida.

Con **Mostrar archivos ignorados** desactivado, Archivos omite lo que excluyen las reglas de Git, como `target/` o `node_modules/`. Cuentan los archivos `.gitignore`, `.git/info/exclude` y tu archivo global de exclusiones. Un archivo con seguimiento sigue visible aunque coincida con una regla. La lista refleja los cambios de las reglas del proyecto. Después de cambiar tu archivo global, actualiza el árbol. Si abres como raíz una carpeta ignorada, aparecen sus archivos. Una carpeta cuyo propio `.gitignore` excluye todo su contenido, como `.venv/` o `.ruff_cache/`, también se oculta, salvo que contenga un archivo con seguimiento o sea un repositorio en sí misma. Si Git no puede leer un repositorio, sus archivos siguen visibles. Fuera de un repositorio, la opción no cambia nada.

#### Buscar, duplicar e inspeccionar entradas

- Escribe el principio de un nombre para saltar a él. Repite una letra para ir al siguiente nombre que empiece por ella. Los métodos de entrada también funcionan aquí.
- Pulsa **Ctrl+F** para **Filtrar nombres**. Solo quedan los nombres que contienen el texto y las carpetas que llevan hasta ellos. El filtro abarca las carpetas que estén abiertas. **Intro** o **Abajo** devuelve el foco al árbol; **Esc** quita el filtro. Abrir otra carpeta raíz también lo quita. Una entrada seleccionada que el filtro oculte no estará seleccionada hasta que su nombre vuelva a aparecer.
- **Duplicar** o **Ctrl+D** copia las entradas seleccionadas junto a las originales con el nombre `name copy.ext`, después `name copy 2.ext`. Nunca sobrescribe archivos.
- **Propiedades** o **Alt+Enter** muestra el tipo, la ruta completa, el destino del enlace, el tamaño, las fechas, el propietario, el grupo, los permisos, los enlaces físicos adicionales, el inodo, las etiquetas, la dirección de descarga y el estado en Git de una entrada. A continuación aparecen los datos obtenidos del contenido. Se omiten los valores que el archivo no tenga. Desplázate con la rueda, las flechas o las teclas **Re Pág**, **Av Pág**, **Inicio** y **Fin**. Haz clic en un valor para copiarlo, o llega a él con **Tab** y pulsa **Intro**. En una carpeta, haz clic en **Calcular** para sumar los tamaños de todo lo que contiene. Puedes detener el cálculo con **Cancelar** o cerrando el cuadro de diálogo. En una terminal, `gladterm file properties` imprime los mismos valores; usa `--total` para una carpeta y `--checksum` para un archivo.
  - Imágenes, incluidas las fotos HEIC: dimensiones, orientación, colores y perfil de color. En los datos Exif de las fotos: fecha, cámara, objetivo, exposición, flash, software, artista, derechos de autor, descripción y posición GPS. GladTerm nunca consulta la ubicación en un servicio externo.
  - Audio y vídeo: etiquetas, duración, dimensiones de la imagen, contenedor, códecs, frecuencia de muestreo, canales e idiomas de los subtítulos. La mayoría de los datos requieren FFmpeg.
  - Documentos PDF: título, autor, asunto, palabras clave, programas, fechas, páginas y versión. Requiere Poppler.
  - Documentos de Office (`.docx`, `.xlsx`, `.pptx`, `.odt`, `.ods`, `.odp` y sus plantillas): título, autor, último editor, asunto, palabras clave, descripción, programa, fechas y número de páginas, palabras, hojas o diapositivas, en la medida en que el programa haya guardado esos datos. Los documentos de más de 128 MB y los antiguos archivos `.doc`, `.xls` y `.ppt` no tienen esta sección.
  - Textos: codificación, finales de línea, líneas, palabras y caracteres. Por encima de 4 MB, solo la codificación.
  - Archivos comprimidos: formato, número de archivos y carpetas, tamaño descomprimido, compresión y si están cifrados. La lectura de la lista se detiene a los 5 segundos, por lo que un tar comprimido grande podría mostrar solo el formato.
  - Fuentes: familia, estilo, versión, diseñador, derechos de autor, licencia, peso, ejes de una fuente variable, número de fuentes del archivo, sistemas de escritura, número de caracteres y glifos, y si es monoespaciada o de color. Los archivos WOFF y WOFF2 comprimidos pueden ocupar hasta 32 MB.
  - Programas y bibliotecas de Linux, macOS y Windows: formato, sistema, procesadores y si son de 32 o 64 bits.
  - En una unidad de red solo se muestran las propiedades generales, porque la lectura del contenido podría tardar.
- Haz clic en un espacio vacío para desmarcar la selección. El pie del panel mostrará entonces el espacio libre del sistema de archivos. En la vista de iconos, arrastra desde un lugar vacío para seleccionar mediante un rectángulo. Mantén pulsada **Ctrl** para añadir elementos a la selección.

#### Sumas de comprobación de archivos

Una suma de comprobación indica si una descarga está completa y sin cambios. Elige **Sumas de comprobación…** en el menú de un archivo o en el menú del Editor.

- **Un archivo.** La ventana calcula las sumas de inmediato. Selecciona otras y haz clic en **Calcular**. GladTerm recuerda la selección por separado para un archivo y para varios. **Restablecer** recupera la selección predeterminada y vuelve a calcular. Haz clic en el botón de copiar junto a un valor para copiarlo.
- **Comparar.** Pega la suma de comprobación del sitio web, o un enlace `ed2k://`, en el campo superior. Al pegar una lista, mantén una entrada por línea para que GladTerm pueda encontrar el nombre de archivo completo, incluidos los espacios. GladTerm reconoce el algoritmo por la longitud y lo calcula aunque no esté seleccionado.
- **Varios archivos o una carpeta.** **Crear** elabora una lista de todos los archivos, también los de las carpetas. **Copiar lista** o **Guardar lista…** te dan el formato que leen `sha256sum` y programas similares. CRC32 genera un archivo `.sfv` y ED2K, enlaces de eMule. Varios algoritmos comparten una sola lista.
- **Verificar.** Elige **Verificar sumas de comprobación…** en el menú de una lista como `SHA256SUMS`, `app.iso.sha256` o `files.sfv`. La ventana muestra los archivos que son distintos, faltan o no se pueden leer. Marca **Mostrar todos los archivos** para ver también los demás. Los nombres que apuntan fuera de la carpeta de la lista nunca se leen.

Usa SHA-256 si puedes elegir. Un escudo tachado señala los algoritmos que no son seguros. MD5 y SHA-1 aún sirven para comparar un archivo con una lista antigua, pero alguien puede crear un archivo distinto con el mismo valor. CRC32, CRC32C, CRC64, Adler-32 y XXH64 solo detectan daños accidentales.

#### Extraer y comprimir archivos

Haz clic derecho en un archivo comprimido y elige **Extraer**. El Editor ofrece los mismos tres botones encima de la lista de contenido del archivo comprimido abierto.

- **Extraer en la carpeta «NOMBRE»** crea una carpeta junto al archivo comprimido y le da su nombre. Si todo el contenido ya está dentro de una carpeta de ese nombre, obtendrás esa carpeta, sin otra carpeta adicional que la envuelva.
- **Extraer aquí** coloca las entradas junto al archivo comprimido.
- **Extraer en…** te pide que elijas una carpeta en el cuadro de diálogo de tu escritorio.

Si el archivo está cifrado, se te pide la contraseña. Si te equivocas, se te vuelve a pedir.

Un archivo ZIP de un programa antiguo, o de un Windows chino o japonés, a menudo no indica cómo están escritos sus nombres. En Linux y macOS, GladTerm deduce entonces la codificación a partir de todos esos nombres en conjunto, como GBK o Shift_JIS, y muestra y extrae nombres legibles. Unos pocos nombres cortos pueden llevar a una deducción errónea. También entonces los archivos están completos, solo que sus nombres no se pueden leer. Un nombre que no tiene sentido en la codificación se queda como está. En Windows, 7-Zip utiliza la codificación del sistema.

Para crear un archivo comprimido, selecciona archivos y carpetas, haz clic derecho en ellos y elige **Comprimir…**. Escribe un nombre y elige **ZIP**, **7z**, **tar.gz**, **tar.xz** o **tar.zst**. El nuevo archivo se crea junto a las entradas o en la carpeta que las contiene a todas. Puedes proteger un archivo ZIP o 7z con contraseña. Ambos usan AES-256; el Explorador de Windows no puede abrir un ZIP con este cifrado. Los archivos ZIP siempre dejan a la vista los nombres de los elementos que contienen. Para 7z, **Ocultar nombres de archivo** también los cifra. Las contraseñas de ZIP admiten hasta 99 letras, dígitos y símbolos de un teclado estadounidense. **tar.zst** aparece si está instalado `zstd`.

Con **Rápida**, **Normal** y **Mínima** puedes dar prioridad a la rapidez o al menor tamaño del archivo, en cualquier formato. La opción Mínima puede tardar varias veces más que la Normal. Con 7z y tar.xz, Mínima necesita hasta unos 700 MB de memoria. Normal puede usar hasta el 60 % de la memoria en un equipo con muchos procesadores.

Nunca se sobrescribe nada. Si el nombre está ocupado, se añade un número a la nueva entrada, como en `name 2.ext`. Si dos archivos dentro de un archivo comprimido ZIP, 7z o RAR tienen el mismo nombre, llegan los dos, el segundo como `name_1.ext`. En macOS y Windows esto incluye los nombres que solo difieren en mayúsculas y minúsculas, como `README` y `readme`. En un archivo tar, un archivo posterior sustituye a uno anterior con el mismo nombre, en macOS y Windows también si solo cambian las mayúsculas, porque así es como tar guarda las actualizaciones. La franja que hay encima del árbol muestra el progreso e incluye el botón **Cancelar**. El resultado solo aparece una vez que está completo. Tras pulsar **Cancelar** o si hay un error al descomprimir, no queda nada. Si **Extraer aquí** o **Extraer en…** falla más tarde, mientras coloca varias entradas terminadas en su sitio, las que ya están allí se quedan y el mensaje nombra hasta tres. Elimínalas antes de volver a intentarlo o llegarán dos veces. Si se fuerza el cierre del propio GladTerm, puede quedar una carpeta oculta cuyo nombre empieza por `.gladterm-archive-` seguido de algunos caracteres más. Puedes eliminarla.

GladTerm trata todos los archivos comprimidos como contenido no fiable:

- Ninguna entrada puede salir de la carpeta de extracción.
- Se omiten los enlaces simbólicos con destino fuera de esa carpeta. También se omiten los enlaces a otros enlaces cuyo destino no exista, los enlaces a un nombre que la carpeta ya tiene, los enlaces con un nombre que reciben dos entradas de un archivo ZIP cuando GladTerm hace legibles los nombres antiguos y, en Windows, los nombres que el sistema no permita. Un mensaje indica cuáles son.
- Los programas pierden sus bits setuid y setgid.
- Si un archivo tar contiene dispositivos, nombres con `..` o enlaces físicos a archivos externos, se rechaza por completo, sin extraer nada. En Windows, los nombres con `..` quedan dentro de la carpeta, los enlaces físicos a archivos externos se omiten con un aviso y un dispositivo se convierte en un archivo vacío.
- También se rechaza por completo el archivo si alguno de los enlaces rechazados por 7-Zip contiene un salto de línea o ` : ` en el nombre o el destino, o si 7-Zip rechaza una cantidad muy grande de enlaces.
- Los datos descomprimidos pueden ocupar mucho más espacio que el archivo que los contiene. Comprueba el espacio libre antes de extraer un archivo de procedencia desconocida. Un tar comprimido necesita espacio tanto para el tar descomprimido como para sus archivos.
- En Windows, para extraer enlaces de un archivo se necesita el derecho a crear enlaces simbólicos, que se obtiene, por ejemplo, con el modo de desarrollador.

En Windows y macOS, los archivos extraídos de un archivo descargado conservan su marca de descarga. De este modo, el sistema sigue comprobando los programas antes de ejecutarlos.

GladTerm pasa las contraseñas a 7-Zip por una tubería, nunca en una línea de comandos donde otros programas pudieran leerlas. En los scripts puedes usar [`gladterm file extract` y `gladterm file compress`](../cli.md#files-editor-and-git).

Los paquetes de GladTerm incluyen la versión oficial de 7-Zip y GladTerm no usa ninguna otra. En Windows también la usa para leer los formatos basados en tar. Para esos formatos, Linux y macOS usan el `tar` del sistema. En Linux se necesita `gzip`, `bzip2`, `xz` o `zstd`, según el formato.

#### Copiar un árbol de archivos

Haz clic en **Acciones de carpeta**, al final de la dirección, y elige **Copiar árbol de archivos** para copiar el árbol de la carpeta raíz. Para copiar el de otra carpeta, haz clic derecho en ella y elige el mismo comando. El último botón encima de la dirección, **Contraer todas las carpetas**, cierra todas las subcarpetas abiertas.

El texto se parece a la salida de `tree`, con las carpetas primero, igual que en Archivos. Abarca las carpetas del disco, incluidas las contraídas. Incluye las entradas ocultas, aunque Archivos no las esté mostrando, pero omite `.git` y todo lo excluido por las reglas de exclusión de Git, como `target/` o `node_modules/`. Fuera de un repositorio siguen aplicándose los archivos `.gitignore`. Si eliges directamente una carpeta para copiar su árbol, la propia carpeta aparece aunque una regla la excluya. Los enlaces simbólicos aparecen como `name -> target` y no se siguen. Si no se puede leer una carpeta, se muestra el error.

La lista se detiene al llegar a 20 000 entradas o 64 niveles de carpetas y lo indica en la última línea. Un mensaje encima del árbol confirma la copia con el número de entradas. Cerrar el panel cancela una copia en curso.

#### Indicadores de Git y selecciones

**Estado de Git.** En un árbol de trabajo, una **A** verde marca los archivos añadidos o sin seguimiento, una **M** ámbar marca los archivos modificados o renombrados, y una **U** roja marca los conflictos. Las carpetas resumen los cambios de su contenido. Una **D** roja seguida de un número indica cuántos archivos se han eliminado. Los indicadores del pie abarcan todo el árbol mostrado. Por ejemplo, **D2** significa que Git informa de dos eliminaciones.

El estado se carga en segundo plano. Los indicadores pueden no aparecer si Git no está disponible, si el repositorio usa filtros clean o process o define hooks en su configuración de Git, si se agota el tiempo de consulta del estado o si la consulta devuelve más de 256 KiB. Para ver la lista completa, ejecuta `git status` en la terminal.

**Seleccionar varias entradas.** Mantén pulsada Ctrl y haz clic en un archivo o carpeta para seleccionarlo o desmarcarlo. Para seleccionar un intervalo, mantén pulsada Shift mientras haces clic o te desplazas con **Arriba**, **Abajo**, **Inicio** o **Fin**. **Ctrl+A** selecciona todas las filas de la lista, incluidas las entradas de las carpetas expandidas. **Esc** vuelve a la selección de una sola entrada. El pie muestra el número de entradas seleccionadas, los permisos comunes o **Mixto** y la suma de los tamaños de los archivos seleccionados individualmente.

Haz clic derecho en cualquiera de las filas seleccionadas para actuar sobre el grupo. Si copias nombres o rutas, aparece uno por línea en el orden del árbol. Al copiar, cortar, arrastrar o usar **Mover a…** o **Mover a la papelera…**, cada carpeta seleccionada y su contenido se procesan una sola vez. Si se detecta un conflicto de nombres antes de la transferencia, se detiene todo el lote. Si un error o una cancelación posterior interrumpe el lote, las entradas ya transferidas permanecen en el destino. Comprueba las dos carpetas antes de volver a intentarlo.

#### Atajos de Archivos

Usa **Arriba** y **Abajo** para seleccionar una entrada sin abrirla. **Derecha** abre una carpeta en el árbol. **Izquierda** la cierra o selecciona la carpeta superior. **Inicio** y **Fin** saltan a la primera y a la última entrada, respectivamente. **Re Pág** retrocede una pantalla y **Av Pág** avanza una. Los atajos siguientes funcionan en el árbol de archivos y en su menú contextual. Al editar un nombre o una ruta, los atajos del portapapeles actúan sobre el texto.

| Acción | Atajo |
|---|---|
| Abrir un archivo en el Editor o establecer una carpeta como raíz | **Intro** |
| Cambiar el directorio de la terminal a la carpeta seleccionada | **Alt+T** |
| Abrir con la aplicación predeterminada | **Ctrl+Enter** |
| Mostrar la carpeta contenedora | **Alt+R** |
| Retroceder, avanzar o ir a la carpeta superior | **Alt+Left**, **Alt+Right** o **Alt+Up** |
| Mostrar u ocultar los archivos ocultos | **Ctrl+H** |
| Mostrar u ocultar los archivos que Git ignora | **Alt+I** |
| Filtrar nombres | **Ctrl+F** |
| Elegir la vista o el orden | **Alt+V** |
| Abrir el menú de la entrada seleccionada o, si no hay ninguna, el de la carpeta raíz | **Menú** o **Shift+F10** |
| Duplicar | **Ctrl+D** |
| Mostrar propiedades | **Alt+Enter** |
| Buscar conversaciones con IA relacionadas con un archivo | **Alt+H** |
| Copiar la ruta completa, la ruta relativa o el nombre | **Ctrl+Shift+C**, **Ctrl+Alt+C** o **Alt+C** |
| Crear un archivo o carpeta | **Ctrl+N** o **Ctrl+Shift+N** |
| Cortar, copiar o pegar una entrada | **Ctrl+X**, **Ctrl+C** o **Ctrl+V** |
| Cambiar el nombre o mover a otra carpeta | **F2** o **Ctrl+M** |
| Revisar antes de mover la entrada a la papelera | **Supr** |

#### Buscar conversaciones relacionadas

Haz clic derecho en un solo archivo en **Archivos** o en el texto en el **Editor** y elige **Conversaciones relacionadas**. También puedes pulsar **Alt+H** en cualquiera de las dos vistas. En la lista **Cambios en los archivos** de Git, haz clic en el robot que aparece junto a una ruta.

GladTerm busca en los historiales locales de Claude Code, Codex, OpenCode y Antigravity solicitudes de edición que tuvieran esa ruta como destino. Selecciona un resultado para leer la instrucción original. Una llamada a una herramienta puede fallar o denegarse, así que una coincidencia por sí sola no indica quién cambió un archivo o creó un commit. Esta búsqueda no inicia ningún agente.

#### Elegir un editor para un árbol de archivos

En **Archivos**, haz clic en el icono del editor encima de la dirección. **Último editor usado** abre los archivos en el último editor que utilizaste y crea uno si hace falta. Para mantener dos árboles de archivos independientes, elige un editor concreto para cada uno. Si tienes varios editores abiertos, identifica cada uno por el número que también aparece en la cabecera de su panel o pestaña. La lista muestra además el nombre del archivo actual de cada editor.

Puedes elegir un editor de otra ventana del mismo proceso. Si mueves ese editor, el vínculo se conserva. Si lo cierras, el árbol vuelve a **Último editor usado**. Cada proceso de la aplicación tiene su propia lista de editores.

#### Seguir una terminal

Cuando abres Archivos junto a una terminal local con **Nuevo panel** o **Ctrl+Shift+B**, el árbol sigue la terminal activa de esa ventana. Al cambiar a otra pestaña de terminal o a otro panel dividido con una terminal, el árbol cambia con ella. En una pestaña sin terminal local, como la de una sesión SSH, sigue la última terminal local. Si Archivos ocupa una pestaña o ventana propia y no tiene una terminal al lado, sigue la sesión desde la que lo abriste. Si no hay ninguna terminal seleccionada, **Nuevo panel** y **Mostrar la barra lateral** abren Archivos en `/` (la unidad del sistema en Windows). Si abres Archivos para ver un archivo o carpeta concretos, por ejemplo, con **Mostrar en el panel Archivos**, permanece en esa carpeta. Si mueves un panel de Archivos que ya estaba abierto, seguirá la misma terminal. Si lo trasladas a una ventana sin terminal, sigue la última. **Ctrl+Shift+B** también recupera la opción que elegiste en un panel que cerraste. Al restaurar una ventana, Archivos se abre en su última carpeta.

El icono que precede a la ruta indica el modo actual. Haz clic en él para abrir el [menú de carpetas](#change-the-project-of-files-and-git) y cambiarlo.

| Icono | Comportamiento |
|---|---|
| Chincheta | La carpeta queda fija. Cambiar de pestaña o ejecutar `cd` no la cambia. Si vas a otra carpeta en Archivos, esta también queda fija. |
| Terminal | **Terminal activa de esta ventana.** La carpeta cambia cuando pasas el foco a otra terminal local en una pestaña o panel dividido de esta ventana. |
| Terminal con un número | Una de las terminales de **Sesión (PTY)**, identificada por su número. Puede estar en otra ventana o desvinculada. Archivos la sigue hasta que termine la sesión o cambies la selección. Entonces conserva la última carpeta. |

Vuelve a abrir el menú para ver las sesiones iniciadas desde que lo abriste por última vez. Seguir una sesión solo consulta su directorio de trabajo. El shell permanece desvinculado o bajo el control de quien ya lo controlaba. **Cambiar directorio de la terminal** sigue actuando sobre la terminal seleccionada en la ventana de Archivos.

Mientras Archivos está visible, comprueba una vez por segundo el directorio de trabajo del programa en primer plano. Sigue a Claude Code o Codex si el propio agente cambia de directorio, pero no sigue a un comando que el agente ejecute en otro directorio. La salida de la terminal nunca establece una ruta local. Ni SSH ni los sockets personalizados pueden proporcionar un directorio local. Para una terminal SSH, usa [Archivos en el host](remote.md#look-at-files-on-the-host). Sigue solo proyectos de confianza, sobre todo si tienes abiertas vistas de Git. Cuando Archivos cambia de carpeta, los documentos abiertos en el editor conservan sus rutas.

### Buscar en un proyecto

Pulsa **Ctrl+Alt+F** para abrir **Archivo**. Escribe un nombre o un texto. GladTerm muestra primero los archivos y carpetas coincidentes y después las líneas coincidentes dentro de los archivos. Pulsa **Alt+1** para activar o desactivar **Buscar solo por nombre de archivo**. Prueba con `src/main` para una ruta relativa o `*.rs` para un patrón de nombre de archivo.

Haz clic en la ruta o pulsa **Ctrl+L** para abrir el [mismo menú de carpetas que en Archivos](#change-the-project-of-files-and-git), o bien escribe una ruta absoluta o que empiece por `~/`. Aquí solo cambia la carpeta de la búsqueda. La primera búsqueda toma la carpeta o la terminal que se va a seguir del último panel de Archivos que utilizaste. Después, **Archivo** y **Conversaciones con IA** [recuerdan su elección por separado](terminal.md#what-search-remembers). Para buscar en [todas las carpetas indexadas](index.md), pulsa **Alt+A**. Pulsa el mismo atajo para volver a una sola carpeta.

- Usa **Alt+C** para distinguir mayúsculas y minúsculas, **Alt+W** para buscar palabras completas y **Alt+R** para usar expresiones regulares. Limita los resultados con **Patrón de nombre de archivo**, por ejemplo, `*.md` o `src/**/*.{js,ts}`.
- **Alt+H** incluye los archivos ocultos y **Alt+I** los excluidos por las reglas de exclusión. Puedes necesitar ambas opciones para encontrar un archivo oculto que además esté excluido.
- Cada línea coincidente aparece una sola vez. La búsqueda incluye el texto sin guardar de los editores abiertos en este proceso de la aplicación. En los archivos abiertos por segmentos, usa la copia guardada.
- Para [reemplazar las coincidencias](replace.md) en una carpeta, desactiva **Buscar solo por nombre de archivo** y **Todas las carpetas indexadas**, y elige **Reemplazar**. La vista previa incluye solo coincidencias dentro de los archivos. El texto de sustitución se recuerda, pero la búsqueda siguiente siempre empieza con **Reemplazar** desactivado.

Usa **Arriba** y **Abajo** para elegir un resultado. Pulsa **Intro** para abrir una carpeta en Archivos o ir a una coincidencia en el Editor. Ambos se abren en la ventana principal y [la ventana de búsqueda](terminal.md#scroll-and-find) permanece abierta. **Ctrl+Shift+C** copia la ruta completa de un archivo o carpeta. Pulsa **F5** para actualizar y **Esc** para volver. Si llegas a 2000 resultados, elige una carpeta más concreta o afina la consulta.

Para buscar [mensajes guardados de Claude Code, Codex, OpenCode y Antigravity](../agents.md#search-saved-conversations), pulsa **Ctrl+Alt+A** para abrir **Conversaciones con IA**. En esa sección, **Alt+A** incluye todos los proyectos locales.

La búsqueda de archivos no sale del sistema de archivos seleccionado. Para buscar en una carpeta montada, elígela directamente. GladTerm omite los enlaces simbólicos y las entradas `.git`. Al buscar en el contenido, lee archivos en UTF-8 y también en UTF-16 si tienen marca BOM, omite los datos binarios e indica que la búsqueda quedó incompleta si no se pudo leer un archivo o una sola línea superó los 32 MiB.

### Editar un archivo local

Elige un archivo en **Archivos** o abre el **Editor** con **Ctrl+Shift+K**. Un Editor nuevo se abre en el panel fijo de la izquierda, a la derecha de Archivos. [Arrástralo](#split-a-pinned-dock) a cualquier otro lugar. En el Editor, pulsa **Ctrl+L** para introducir una ruta como `~/src/main.rs`. Las rutas relativas parten de la carpeta de trabajo del editor. Al principio es la que determina Archivos o el espacio de trabajo. **Intro** abre el archivo y establece su carpeta contenedora como carpeta de trabajo del editor. Archivos mantiene su propia ubicación.

Haz clic en la dirección del Editor o pulsa **Ctrl+L** para ver los últimos 100 archivos abiertos en todas las ventanas, del más reciente al más antiguo. La lista omite el archivo actual. Desplázate para ver archivos más antiguos o escribe parte del nombre de un archivo o una carpeta para filtrar la lista. La búsqueda no distingue mayúsculas y minúsculas. Haz clic en un archivo o selecciónalo con **Arriba** o **Abajo** y pulsa **Intro**. Sin selección, **Intro** abre la ruta que hayas escrito. **Esc** cierra la lista y un segundo **Esc** recupera la dirección anterior. Elige **Borrar historial** abajo para vaciar la lista de todas las ventanas. La lista se guarda en `~/.local/state/gladterm/recent-files.json`, que solo tu cuenta puede leer.

Los archivos con [marcador](#bookmark-folders-and-files) aparecen primero en esta lista. **Borrar historial** los conserva.

Sin un archivo abierto, el Editor muestra un documento vacío en el que puedes escribir de inmediato. **Guardar** te pide una ruta y nunca reemplaza un archivo existente. Si el documento ya contiene texto, al cerrarlo se te pregunta si quieres guardarlo, como con cualquier archivo editado.

El Editor muestra el texto como tal, los datos binarios en hexadecimal y las imágenes compatibles como imágenes. Si un archivo tiene dos vistas, puedes elegir una con el selector situado junto a la ruta: **Texto** o **Imagen** para SVG, **Hexadecimal** o **Imagen** para las demás imágenes, **Hexadecimal** o **Reproductor** para los [archivos de audio](#play-a-sound-file) y los [vídeos](#play-a-video), y **Hexadecimal** o **Vista previa** para los [formatos que se indican más adelante](#preview-other-formats). Haz clic una vez en un archivo para ver una vista previa. Si seleccionas otro archivo, sustituye al anterior en esa vista. Haz doble clic en un archivo en Archivos o empieza a editarlo para mantener abierto el documento. Cuando abres un segundo archivo, aparece una barra de pestañas de documentos. El título en cursiva indica una vista previa; un punto señala cambios sin guardar. Cada documento conserva su selección, posición de desplazamiento e historial de deshacer.

Haz clic en la pestaña de un documento para volver a él. Haz clic con el botón central en una pestaña o pulsa **Ctrl+F4** en el Editor para cerrar un documento. **Ctrl+Shift+F4** vuelve a abrir desde el disco el último archivo cerrado. Pulsa **Ctrl+S** o haz clic en **Guardar** para escribir en el disco el documento actual. **Descartar** pide confirmación antes de volver a cargar el archivo desde el disco. No se guarda nada automáticamente.

Abre otro **Editor** desde **Nuevo panel** e introduce la misma ruta para trabajar en dos secciones una junto a la otra. Los editores de un mismo proceso de GladTerm comparten, para un mismo archivo, el texto, las ediciones hexadecimales, el historial de deshacer, la codificación y el estado de guardado. Cada vista conserva su propio cursor, selección y posición de desplazamiento. Guardar o descartar los cambios afecta a ambas vistas.

Al cerrar la última vista de un documento sin guardar, GladTerm te pregunta si quieres guardarlo. Si cierras varios editores o la ventana, te lo pregunta una vez por cada documento sin guardar. Comprueba el nombre del archivo y la ruta completa antes de decidir. Para ver el archivo que queda detrás, arrastra el cuadro de diálogo por su cabecera. **Intro** guarda y continúa; **No guardar** continúa sin escribir en el disco y **Esc** vuelve al editor. Si algo cambia detrás de una pregunta abierta, GladTerm también pregunta por ello antes de cerrar nada. Si no se puede guardar, el cuadro de diálogo muestra el error y conserva tus cambios. Si también hay sesiones de terminal en ejecución, GladTerm se ocupa primero del archivo y después aplica tus [preferencias de cierre](configuration.md#closing).

Para editar un nombre que se repite, pulsa **Ctrl+D** para seleccionar la palabra y pulsa otra vez el atajo para añadir la siguiente aparición. **Alt+click** añade un cursor de inserción. Consulta [Selecciones múltiples](editing.md#multiple-selections-in-the-file-editor) para saber cómo usar expresiones regulares y deshacer los cambios. El editor resalta los delimitadores emparejados cerca del cursor y dibuja guías de sangría en el tramo que está analizando para el resaltado de sintaxis.

En los archivos UTF-8 que están bajo seguimiento, las marcas junto a los números de línea comparan el texto actual, incluidos los cambios sin guardar, con el área de preparación de Git. Las adiciones aparecen en verde, las sustituciones en amarillo y las líneas eliminadas se indican con una barra roja corta. Las marcas aparecen tras una breve pausa. La comparación omite los archivos que superen 1 MiB o 32 768 líneas y oculta las marcas si tarda demasiado en calcular las diferencias. Los archivos más grandes siguen siendo editables.

#### Abrir archivos con GladTerm

Tu gestor de archivos puede abrir archivos en GladTerm. Haz clic derecho en uno o más archivos y busca **GladTerm** en **Abrir con**. Desde un shell, usa `gladterm edit FILE...`.

- Los archivos se abren en el Editor y las carpetas en Archivos, en la última ventana de GladTerm que hayas usado. Si hay un Editor visible, los archivos se abren allí; de lo contrario, en una pestaña nueva. Si un archivo ya está abierto allí, pasa al primer plano con sus cambios.
- Si no hay ninguna ventana abierta, GladTerm se inicia solo con estos archivos. Esa ventana nunca sustituye a la [disposición guardada](#restore-a-window).
- Puedes abrir a la vez hasta 20 archivos y una carpeta.
- GladTerm muestra el archivo pero nunca lo ejecuta, aunque sea un script. No escribe nada en ninguna terminal.

GladTerm no se establece a sí mismo como programa predeterminado. Solo si no se ha elegido ningún editor de texto puede el escritorio seleccionarlo por su cuenta para el texto. Si quieres usar siempre GladTerm con un tipo de archivo, elígelo tú:

| Sistema | Pasos |
|---|---|
| GNOME | Haz clic derecho en un archivo, elige **Open With…**, selecciona **GladTerm** y activa **Always use for this file type**. |
| KDE Plasma | Haz clic derecho en un archivo, elige **Open With → Other Application…**, selecciona **GladTerm** y activa la opción que recuerda la aplicación para ese tipo de archivo. |
| macOS | Selecciona un archivo, pulsa **Command+I**, elige **GladTerm** en **Abrir con** y haz clic en **Cambiar todo…**. |
| Windows 11 | Haz clic derecho en un archivo, elige **Abrir con → Elegir otra aplicación**, selecciona **GladTerm** y haz clic en **Siempre**. |

En Linux y macOS solo se sugiere GladTerm para texto sin formato y tipos de archivo basados en texto, como el código fuente. Para cualquier otro tipo, como las imágenes, selecciónalo en la lista de todas las aplicaciones. El instalador de Windows lo añade para todos los tipos de archivo. El ZIP portátil no registra nada, y la AppImage solo aparece cuando tiene una entrada en el menú.

Si un archivo no se puede abrir, los demás se abren de todos modos. La ventana o una notificación del escritorio indica el motivo.

#### Trabajar con texto

Haz doble clic en un identificador para seleccionarlo, incluidos los dígitos y los guiones bajos. En `src/main.rs`, un doble clic en `main` selecciona solo ese nombre. Los espacios, las barras y los signos de puntuación separan las palabras.

Sin una selección, **Ctrl+C** copia la línea lógica actual y **Ctrl+X** la corta. Ambas acciones se aplican a toda la línea, aunque en pantalla ocupe varios renglones por el ajuste de línea. Usa **Ctrl+Z** para deshacer un corte. Si hay una selección, los comandos solo afectan a los caracteres seleccionados.

Pulsa **Ctrl+/** para comentar o descomentar la línea actual o todas las líneas que toque una selección o un cursor adicional. El editor usa el lenguaje que se muestra en la barra de estado. Por ejemplo, inserta `//` en Rust, `#` en Python y delimitadores de apertura y cierre en CSS y HTML. Pulsa de nuevo el atajo para descomentar o **Ctrl+Z** para deshacer toda la edición. El texto sin formato, el JSON estricto y los lenguajes desconocidos no cambian.

Haz clic en un número de línea para seleccionar toda la línea del archivo, incluido su final de línea. Aunque el texto se ajuste al ancho disponible, la línea conserva un solo número. Elige **Copiar ruta y número de línea** en el menú del texto para copiar la ruta completa junto con la línea en la que hiciste clic derecho, por ejemplo, `/project/main.rs#L2`. Si la selección abarca varias líneas del archivo, el comando copia el intervalo seleccionado, por ejemplo, `/project/main.rs#L2-L18`. Se omite la última línea si no contiene caracteres seleccionados. El menú no altera tu selección. En el editor de texto, pulsa **Ctrl+Shift+C** para copiar el mismo tipo de referencia a partir de la posición del cursor o de las líneas seleccionadas.

La línea actual se resalta incluso si está vacía o se ajusta al ancho en varios renglones. Haz clic derecho en el texto del editor para deshacer, rehacer, cortar, copiar, pegar, seleccionar todo, buscar, ir a una línea o guardar.

**Re Pág** y **Av Pág** desplazan el texto y el cursor una pantalla. Mantén **Shift** para seleccionar hasta allí. **Arriba** y **Abajo** conservan la columna al pasar por líneas más cortas.

**Tab** añade sangría e **Intro** aplica la sangría actual a la línea siguiente. En la barra de estado situada debajo del texto encontrarás estos controles.

| Control | Cómo usarlo |
|---|---|
| Línea y columna | Haz clic en la posición o pulsa **Ctrl+G**. Escribe un número de línea, empezando por 1, y pulsa **Intro** para ir al principio de esa línea. |
| Buscar | Haz clic en la lupa o pulsa **Ctrl+F**. Si has seleccionado texto de una sola línea, aparecerá en el campo de búsqueda. Mientras escribes, se resaltan todas las coincidencias y se destaca la actual. Por defecto, la búsqueda es exacta y distingue mayúsculas y minúsculas. Cambia **Distinguir mayúsculas y minúsculas** con **Alt+C**, **Palabra completa** con **Alt+W** o **Expresión regular** con **Alt+R**. Para buscar solo en una selección, selecciona el texto antes de abrir Buscar y pulsa **Alt+L**. **Intro** o **F3** selecciona la coincidencia siguiente; **Shift+Enter** o **Shift+F3**, la anterior. Al llegar al final, la búsqueda vuelve al principio. **Esc** vuelve al editor y deja seleccionada la coincidencia. |
| Reemplazar | Pulsa **Ctrl+H**. Introduce el patrón de búsqueda y pulsa **Tab** para pasar al campo de sustitución. Si pulsas **Intro** en él, se sustituye la coincidencia actual o la siguiente. **Ctrl+Alt+Enter** sustituye todas las coincidencias en una sola operación que puedes deshacer. Las búsquedas con expresiones regulares se ejecutan línea a línea y admiten referencias a grupos de captura, como `$1`. Pulsa **Esc** para volver al editor y **Ctrl+S** para guardar. |
| Ajustar líneas | Pulsa **Alt+Z**, haz clic en el icono de ajuste junto a Buscar o haz clic derecho en el texto y elige **Ajustar líneas**. El icono resaltado indica que el ajuste está activado (opción predeterminada). Desactívalo para desplazarte en horizontal con números de línea fijos. Los tres controles guardan inmediatamente la misma preferencia, **Ajustar líneas en el editor de texto**, que también se encuentra en **Fuentes y disposición**. El ajuste nunca añade saltos de línea al archivo. |
| Lenguaje | Haz clic en el lenguaje o pulsa **Ctrl+Shift+Y**. Busca por nombre o extensión, selecciona con las flechas y pulsa **Intro**. **Automático** usa el nombre del archivo o el intérprete de un script. **Texto** desactiva el resaltado. La elección solo afecta al editor actual. |
| Codificación | Si el texto no se ve bien, antes de editarlo haz clic en la codificación, elige **Volver a abrir** y selecciona la codificación correcta. **Actualizar** recupera la detección automática. Para cambiar la codificación del archivo en disco, elige **Convertir**, selecciona una codificación y guarda. Si se perderían caracteres al guardar, elige UTF-8. Con algunas codificaciones antiguas, al guardar podrían cambiar bytes que no hayas editado. En ese caso, GladTerm no guarda el archivo. Elige **Convertir** y UTF-8, o selecciona allí la misma codificación para guardar de todos modos. Si deshaces todos los cambios, se anula la elección. |

El menú de codificación ofrece UTF-8, UTF-16LE y UTF-16BE, con o sin marca de orden de bytes, además de GBK, GB18030, Big5, Shift_JIS, EUC-JP, EUC-KR, windows-1252 y windows-1251.

Pasa el puntero por el botón de menú situado en el extremo derecho de la barra de dirección, haz clic en él o pulsa **Alt+M** en el Editor. Elige un comando con las flechas e **Intro**, o pulsa **Esc** para cerrar el menú. Los comandos funcionan con todos los archivos del Editor, incluidas las imágenes, los PDF y los archivos sin vista previa.

- **Abrir con la aplicación predeterminada** abre el archivo fuera de GladTerm. La otra aplicación lee la copia del disco, así que guarda antes los cambios.
- **Mostrar en el panel Archivos** selecciona el archivo en el último panel de Archivos que hayas usado en esa ventana, dando preferencia a los paneles visibles. Si no hay ningún panel de Archivos, abre uno en el panel fijo de la izquierda. Si el archivo se encuentra dentro de la carpeta actual, el panel conserva esa carpeta y sigue lo mismo que antes. De lo contrario, deja de seguir la terminal y muestra la raíz del repositorio Git del archivo, o la carpeta superior si no pertenece a un repositorio. Los archivos ocultos y los excluidos aparecen como los demás, salvo que los hayas desactivado en el menú de vista. Archivos no enumera el contenido de `.git` dentro de un proyecto: el panel lo indica y no cambia de carpeta. Para un archivo abierto a través de un enlace simbólico, selecciona el destino del enlace.
- **Abrir carpeta contenedora** muestra el archivo en el gestor de archivos del sistema. Los escritorios que disponen del portal del gestor de archivos seleccionan el archivo. Los demás abren su carpeta.
- **Propiedades** muestra el mismo cuadro de diálogo que [en Archivos](#find-duplicate-and-inspect-entries). Describe la copia del disco, así que guarda antes los cambios.

Una línea al pie de cada visor resume los datos del archivo; por ejemplo, `4032 × 3024 · HEIC · 2.1 MiB` para una foto o `ZIP · 128 files · 35.0 MiB unpacked` para un archivo comprimido. El botón **…** situado a su lado también abre **Propiedades**. En un texto, el botón está junto a la línea y la columna. En la vista previa de Markdown no aparecen ni la línea de resumen ni el botón.

#### Leer Markdown

Abre un archivo `.md`, `.markdown`, `.mdown` o `.mkd` y haz clic en **Vista previa** en la barra de dirección para leerlo como un documento. Haz clic en **Código** para editar el código fuente. Cada documento se abre en Código y recuerda su propia elección hasta que lo cierras. La vista previa se actualiza tanto con los cambios sin guardar como con los cambios en el disco. Una imagen nueva junto al documento aparece sola. Cualquier otra imagen nueva o modificada aparece mientras su carpeta está abierta en Archivos.

La vista previa admite GitHub Flavored Markdown: tablas, listas de tareas, alertas, notas al pie, nombres de emojis, código resaltado con un botón para copiar y el HTML habitual de los archivos README, como las imágenes centradas y `<details>`. Representa `$…$`, `$$…$$` y los bloques `math` como fórmulas, y los bloques `mermaid` como diagramas. Si alguno tiene un error, se muestra su código fuente junto con el motivo.

- Desplázate con las flechas, **Re Pág**, **Av Pág**, **Espacio**, **Inicio** y **Fin**.
- Arrastra para seleccionar texto de varios párrafos y pulsa **Ctrl+C**. Un doble clic selecciona una palabra y un triple clic selecciona el bloque. **Ctrl+A** y **Ctrl+C** copian el código Markdown del archivo completo.
- **Ctrl+F** cambia a Código y abre allí la búsqueda.
- Haz clic en la casilla de una tarea para marcarla o desmarcarla. Esto edita el archivo como un cambio en Código: aparecen **Guardar** y **Descartar**, **Ctrl+S** guarda y **Ctrl+Z** deshace la última edición. Las casillas dentro de una tabla no reaccionan.
- Los enlaces web se abren en el navegador del sistema. Los enlaces a archivos locales se abren en el Editor y los enlaces a títulos te llevan al título correspondiente. Un enlace a una carpeta abre su `README.md`. Si no lo tiene, la carpeta queda seleccionada en Archivos.

La vista previa nunca usa la red. Una imagen alojada en la web aparece como un enlace con su descripción. GladTerm dibuja por sí mismo los diagramas compatibles: diagramas de flujo, secuencia, clases, estados, entidad-relación, Gantt, sectores, grafos de Git, mapas mentales, cronogramas, recorridos de usuario y gráficos de cuadrantes y XY. Los archivos de más de 16 MiB solo se abren en Código.

#### Inspeccionar bytes e imágenes

- **Hexadecimal** conserva la longitud del archivo. Haz clic en un byte o desplázate con las flechas, **Re Pág** y **Av Pág**. Escribe dos dígitos hexadecimales para sobrescribirlo y avanzar al siguiente. Por ejemplo, escribe `41` para el carácter ASCII `A`. Mantén **Shift** con estas teclas para ampliar la selección. **Ctrl+C** copia los datos en hexadecimal. **Ctrl+Z** deshace una edición y **Ctrl+Shift+Z** la rehace.
- **Imagen** muestra en el panel una imagen entera en formato PNG, JPEG, GIF, WebP, BMP, ICO, TIFF o SVG, o una [foto HEIC](#preview-other-formats). Usa **Ctrl+wheel** o los botones de zoom para cambiar la escala. Arrastra una imagen ampliada para moverla o usa la rueda y **Shift+wheel**. **1:1** muestra el tamaño original: un píxel de pantalla por cada píxel de la imagen. **Ajustar al ancho** ocupa todo el ancho. En este modo, la imagen completa se muestra empezando por arriba, para que puedas desplazarte si es muy alta. **Ajustar al panel** recupera el ajuste predeterminado. Los GIF y WebP animados se reproducen en la ventana activa si está desactivada la reducción de movimiento. Elige **Texto** para ver el código fuente de un SVG o **Hexadecimal** para ver los bytes de una imagen de mapa de bits. Guarda o descarta las ediciones antes de volver a la vista previa. El lápiz abre el [editor de imágenes](#edit-a-picture).
- La vista previa de mapas de bits admite hasta 32 MiB en disco, 8192 píxeles por lado, 2048 fotogramas y un total de 128 MiB de fotogramas decodificados. La vista previa de SVG admite hasta 4 MiB y omite las imágenes incrustadas y enlazadas.

#### Editar una imagen

Haz clic en el lápiz situado debajo de una imagen fija PNG, JPEG, WebP o BMP para mostrar las herramientas de edición. Así se añaden anotaciones a una captura de pantalla nueva: haz clic en **Abrir** en su aviso y después en el lápiz. El lápiz no está disponible para animaciones (incluidos PNG y WebP animados), archivos JPEG estereoscópicos o panorámicos con varias imágenes, SVG, ICO, TIFF, HEIC, AVIF ni páginas de documentos.

| Herramienta | Cómo usarla |
|---|---|
| Mover imagen | Arrastra una imagen ampliada para moverla. |
| Seleccionar | Haz clic en un objeto para seleccionarlo, arrástralo para moverlo o arrastra un tirador para cambiar su tamaño. **Supr** lo elimina. Haz doble clic en un texto para editarlo. |
| Pincel, Rectángulo, Elipse | Arrastra sobre la imagen. Al empezar, está seleccionado **Pincel**. Un rectángulo o una elipse recién dibujados quedan seleccionados. |
| Texto | Haz clic donde quieras empezar el texto y escribe sobre la imagen. Puedes usar tu método de entrada habitual. Haz clic en un texto existente para seguir escribiendo en él. Como en otros campos de texto, puedes usar el ratón, las flechas y los atajos habituales para seleccionar, copiar y pegar. **Intro** empieza una línea nueva. **Esc** o un clic fuera del texto termina la edición. |
| Recortar | Arrastra para delimitar un área, ajústala con los tiradores y pulsa **Intro**. |
| Cambiar tamaño | Introduce una anchura o una altura en píxeles y pulsa **Intro**. El botón de enlace conserva las proporciones. |
| Rotar | Gira la imagen y todo su contenido 90 grados a la izquierda o a la derecha. |

Los colores y los botones **−** y **+** se aplican al objeto seleccionado y al próximo que dibujes. El último botón de color abre un selector de color. En el caso del texto, el botón con el nombre de la fuente abre una lista de todas las fuentes instaladas, con las de GladTerm en primer lugar. Escribe parte de un nombre para buscar una fuente y pulsa **Intro** o haz clic en ella. El zoom y el desplazamiento funcionan como en la vista previa. **Esc** te saca primero de la edición de texto, el recorte o la selección actual, y después vuelve a **Mover imagen**.

**Ctrl+Z** deshace y **Ctrl+Shift+Z** rehace. Los objetos que dibujes siguen siendo editables hasta que guardes. Al pulsar **Ctrl+S** o **Guardar**, pasan a formar parte de la imagen y se cierran las herramientas. Si queda un recorte o cambio de tamaño en curso, aplícalo o cancélalo antes de guardar. Un área de recorte o un tamaño distintos de los de la imagen cuentan como un cambio sin guardar incluso antes de aplicarlos. **Descartar**, los cambios sin guardar al cerrar y los cambios realizados por otros programas funcionan como en los [archivos de texto](#edit-a-local-file). **Guardar como…**, en el menú del Editor, escribe una copia, nunca sobrescribe un archivo y deja el original sin cambios. La extensión que escribas determina el formato.

- El texto empieza con la fuente de la interfaz. Si la fuente elegida no tiene el glifo de un carácter, por ejemplo, un carácter chino en una fuente latina, ese carácter usa la fuente de la interfaz y las fuentes alternativas configuradas en **Fuentes y disposición**. Cada objeto de texto admite hasta 100 líneas y 2000 caracteres; cualquier texto que escribas o pegues de más se omite.
- Mientras el método de entrada prepara una composición, el texto aparece subrayado y no forma parte de la imagen. **Ctrl+S** guarda una vez que confirmes o canceles la composición.
- Una imagen puede tener hasta 8192 píxeles por lado y unos 33 millones de píxeles en total, también después de cambiar su tamaño.
- Los JPEG se guardan con calidad 92, por lo que cada guardado pierde un poco de detalle. Los WebP siempre se guardan sin pérdida, lo que puede aumentar mucho el tamaño de una foto. Las imágenes se guardan con 8 bits por color. PNG, WebP y BMP conservan la transparencia; JPEG recibe un fondo blanco.
- Una foto se guarda tal como se muestra. Se conserva el perfil de color, excepto en BMP. Se elimina el resto de la información del archivo, como la cámara, la ubicación, la orientación original, la miniatura y el mapa de ganancia HDR.
- Si la misma imagen está abierta en dos editores, los dos muestran los dibujos sin guardar. Si el archivo supera los 256 KiB, el otro editor solo se actualiza después de guardar.

#### Ver otros formatos

GladTerm examina el contenido del archivo con Rust sin necesitar el comando `file` del sistema. Selecciona un archivo para ejecutar la herramienta de vista previa correspondiente. GladTerm incluye 7-Zip y una versión reducida de FFmpeg, pero no instala los demás programas. Si falta una herramienta, consulta el mensaje debajo de la vista hexadecimal. Solo LibreOffice es opcional sin que aparezca ningún mensaje. Los archivos desconocidos se pueden abrir como una secuencia de bytes.

| Formato | Herramienta local | Qué puedes hacer |
|---|---|---|
| PDF | Poppler (`pdfinfo` y `pdftoppm`) | El desplazamiento se detiene en el límite de cada página. Usa las flechas encima de la página o haz clic en el número de página, escribe un número y pulsa **Intro**. Pulsa **Esc** para cancelar. El zoom funciona igual que en Imagen. Solo se renderiza la página solicitada. |
| Archivos de Word, Excel, PowerPoint y OpenDocument (docx, xlsx, pptx, doc, xls, ppt, odt, ods, odp), RTF | LibreOffice y Poppler | [Lee las páginas](#preview-an-office-document) como en un PDF. |
| Fotos HEIC, HEIF y AVIF | FFmpeg, incluido. AVIF necesita el `ffmpeg` del sistema. | Ábrelas en **Imagen**. Los colores de una foto con perfil de color, como Display P3 en un iPhone, se convierten a sRGB. Una foto se muestra reducida si alguno de sus lados supera los 8192 píxeles o si su tamaño total supera aproximadamente los 33 millones de píxeles. No se muestran los mapas de profundidad, los mapas de ganancia ni la transparencia. De una secuencia solo se muestra la primera imagen. Las fotos HDR de algunas cámaras se ven desvaídas. |
| Vídeo | FFmpeg, incluido | [Reprodúcelo](#play-a-video). |
| Audio Opus, M4A y AAC | FFmpeg, incluido | [Reprodúcelo](#play-a-sound-file). Los demás formatos de audio no necesitan ninguna herramienta. |
| Fuentes TTF, OTF, TTC, WOFF y WOFF2 | Integrada | Puedes ver letras y dígitos, frases a distintos tamaños y una línea por cada sistema de escritura que admita la fuente, en los colores del tema. Las fuentes de símbolos o iconos muestran sus primeros 200 glifos. Las flechas sobre la página permiten cambiar de fuente en una colección. |
| ZIP, 7z, RAR | 7-Zip, incluido | Consulta una tabla de nombres y tamaños con los iconos de tu tema de iconos de archivos. Las carpetas no muestran tamaño. Si una ruta es larga, se omite el principio para que el nombre del archivo siga visible. Pasa el puntero por una fila para leer toda la ruta y haz clic en ella para copiarla. [Extrae el contenido](#extract-and-compress-archives) con los botones situados encima de la lista. |
| Un solo archivo comprimido con gzip, bzip2, xz o zstd | 7-Zip, incluido | Extráelo con los mismos botones. |
| TAR, incluidos los tar comprimidos con gzip, bzip2, xz y zstd | Linux: GNU tar y el descompresor correspondiente. macOS: incluido. Windows: 7-Zip, incluido. | Consulta las entradas sin extraer los archivos o extráelos con los mismos botones. |

Estas vistas previas son de solo lectura. Elige **Hexadecimal** para examinar los datos subyacentes. Las herramientas de vista previa se ejecutan con tu cuenta de usuario y tienen límites de tiempo y de salida. Trata con cuidado los archivos de origen desconocido y mantén actualizadas las herramientas del sistema.

#### Ver un documento de ofimática

Si LibreOffice está instalado, convierte el documento a PDF en segundo plano y **Vista previa** muestra sus páginas. Un archivo RTF se abre primero como texto. Sin LibreOffice, los documentos se abren como antes. Reinicia GladTerm después de instalarlo.

- En Linux, GladTerm usa el `soffice` o el `libreoffice` que encuentre en `PATH`. No usa las versiones Snap o Flatpak porque no pueden leer la carpeta temporal privada de la conversión. En macOS, LibreOffice debe estar en **Aplicaciones** y, en Windows, en su carpeta habitual dentro de `Program Files`.
- LibreOffice trabaja sobre una copia y usa un perfil nuevo y vacío, sin alterar tu perfil ni ninguna ventana de LibreOffice que tengas abierta. Las macros no se ejecutan y no se cargan las imágenes u objetos que el documento enlace desde la web o desde tu disco.
- La vista previa muestra lo que LibreOffice imprimiría. La disposición puede diferir de la que ves en Microsoft Office, y una hoja ancha ocupa varias páginas.
- Un documento pequeño tarda alrededor de un segundo. Una hoja con un millón de celdas tardó aproximadamente un minuto y consumió 1,4 GiB de memoria. La conversión se detiene al cabo de dos minutos, si necesita demasiada memoria (4 GiB de espacio de direcciones en Linux o 2 GiB en uso en macOS y Windows) o si abres otro archivo. El documento puede ocupar hasta 256 MiB y el PDF hasta 512 MiB. La conversión necesita espacio para archivos temporales. Si hay documentos en varios paneles, se convierten uno tras otro. El PDF se elimina cuando cierras el documento o, tras un cierre inesperado, en la conversión siguiente.
- GladTerm no pide la contraseña de un documento protegido. En ese caso, ábrelo en LibreOffice.
- Archivos no muestra miniaturas de documentos.

#### Reproducir un archivo de audio

El **Reproductor** reproduce archivos WAV, MP3, OGG Vorbis, FLAC, AIFF, Opus, M4A, M4B y AAC. La línea inferior muestra el título y el artista que figuren en el archivo, así como su formato. **Propiedades** también indica la frecuencia de muestreo y los canales. Haz clic en el botón para reproducir o pausar, y haz clic en el control deslizante o arrástralo para ir a otra posición. **Espacio** reproduce o pausa, **Izquierda** y **Derecha** retroceden o avanzan cinco segundos, y **Inicio** vuelve al principio.

No se reproduce nada hasta que tú lo pidas. Solo se reproduce un sonido a la vez. Sigue sonando mientras usas otra pestaña, y se detiene cuando el Editor muestra otro archivo o se cierra. En los MP3 con tasa de bits variable, la posición indicada tras un salto puede desviarse unos segundos. Los archivos con más de dos canales se reproducen en mono, o en estéreo si los decodifica FFmpeg. Algunos archivos, como un OGG truncado o un FLAC escrito en una tubería, no indican su duración. En esos casos solo aparece el tiempo transcurrido y no puedes mover el control deslizante.

El FFmpeg incluido en GladTerm decodifica los archivos Opus, M4A, M4B y AAC, así como los vídeos sin imagen, por ejemplo, un MP4 que solo contenga sonido. No se muestran las carátulas. Para reproducir Apple Lossless (ALAC) en un archivo M4A, GladTerm prueba con el `ffmpeg` de tu sistema, [como hace con los vídeos](#play-a-video). Si no está disponible, se abre el **Reproductor**, pero indica que no puede reproducir ese sonido. Los archivos con protección anticopia no se reproducen. Tampoco se reproduce un archivo AAC con una etiqueta ID3 al principio.

`gladterm editor play --at 30` reproduce el archivo de audio del Editor desde el segundo 30, y `gladterm editor pause` lo pone en pausa. Ambos admiten la ruta de un archivo abierto; `gladterm editor show` muestra la posición y la duración.

En Linux, el sonido se reproduce con el primero que funcione de estos programas: `pw-play`, `paplay` o `aplay`. macOS y Windows no necesitan ningún otro programa.

#### Reproducir un vídeo

Al abrir un vídeo en el **Reproductor** se muestra su primer fotograma. El botón, el control deslizante y las teclas funcionan como con los [archivos de audio](#play-a-sound-file). También puedes reproducir o pausar el vídeo haciendo clic en la imagen. Los botones de la derecha controlan el zoom igual que en **Imagen**, y puedes arrastrar la imagen ampliada con el ratón.

La reproducción no se inicia sola. Al hacer clic en la vista previa de un vídeo [en el chat](../agents.md), el vídeo se abre aquí y se reproduce. Si no está listo en dos segundos, o si haces otra cosa mientras tanto, espera al botón de reproducción. Si pones otro archivo de audio o vídeo, el actual queda en pausa. Cuando un vídeo llega al final, vuelve al principio. Mientras usas otra pestaña, el sonido continúa, pero la imagen se detiene. Si el vídeo no tiene sonido o el sonido ya ha terminado, el vídeo queda en pausa. Cerrar el Editor o abrir otro archivo detiene el vídeo.

El FFmpeg incluido en GladTerm reproduce archivos MP4, MOV, MKV, WebM y AVI, y flujos de transporte MPEG, con vídeo H.264, H.265, VP8, VP9, MPEG-4 o Motion JPEG y audio AAC, MP3, Opus, Vorbis, AC-3, FLAC o sin comprimir. Para otros formatos, como AV1, MPEG-2, WMV o FLV, GladTerm prueba con el `ffmpeg` del sistema. Debe ser lo bastante reciente para leer archivos mediante `fd:`. Si no se puede decodificar el sonido o si tu equipo no tiene una salida de audio que funcione, el vídeo se reproduce sin sonido. En este último caso, un mensaje encima de la imagen explica el motivo.

Los fotogramas se decodifican con el tamaño al que los ves, hasta 1920 × 1080 y 30 fotogramas por segundo. En un equipo lento pueden omitirse algunos fotogramas para mantener la sincronización con el sonido. Los vídeos HDR se ven desvaídos porque no se convierten sus colores. FFmpeg puede usar 2 GiB de memoria; si el vídeo necesita más, la imagen se detiene. Un vídeo 8K consume hasta unos 1,5 GiB. Si el archivo no indica su duración, solo se muestra el tiempo transcurrido y no puedes mover el control deslizante.

`gladterm editor play`, `pause` y `show` también funcionan con vídeos.

**Live Photos.** Un iPhone exporta una Live Photo como dos archivos, por ejemplo `IMG_1234.HEIC` e `IMG_1234.MOV`. Mantenlos en la misma carpeta y abre la foto. **Live Photo**, debajo de la foto, o la tecla **Espacio** reproduce el vídeo con sonido en el lugar de la foto, que vuelve al terminar. En pausa, el botón de imagen situado junto a los tiempos la recupera. También funciona con una foto JPEG. El vídeo puede durar hasta 10 segundos y su nombre debe terminar en `.MOV` o `.mov`.

#### Guardar sin perder el trabajo

**Si el archivo cambia en otro programa.** Mientras el Editor está visible, sigue el archivo que muestra, esté Archivos abierto o no. Los demás documentos los comprueba cuando vuelves a ellos. Si a Linux no le quedan vigilancias de archivos, el Editor solo comprueba el archivo cuando vuelves a mostrar el panel. El Editor vuelve a cargar el archivo si no tiene cambios locales. Aunque el texto cambie, conserva la línea, la columna y la posición de desplazamiento, pero se borra el historial de deshacer. Si otro programa cambia un archivo para el que tienes ediciones sin guardar, cópialas en un lugar seguro antes de descartarlas. Compara la versión que se ha vuelto a cargar y aplica de nuevo los cambios que quieras conservar. Al guardar, se comprueban el archivo original y su contenido antes de sustituirlo, pero otro programa aún podría escribir en él entre la comprobación y la sustitución. Evita que dos programas escriban en el archivo a la vez. En una unidad de red sin bloqueos de archivos, dos ventanas de GladTerm en un mismo equipo siguen guardando una después de otra, pero nada coordina dos equipos.

**Si otro programa ha movido o eliminado el archivo,** el Editor sigue mostrando su texto, pero Guardar no puede volver a crear el archivo. Pulsa **Ctrl+A** y **Ctrl+C** para copiar el texto y pégalo en un archivo nuevo. En un archivo abierto en [páginas editables](large-files.md), esto solo copia la página actual. Recupera el resto de otra copia o de una copia de seguridad. Si Archivos muestra tanto la carpeta anterior como la nueva, el documento sigue al archivo. En cambio, **Mover a la papelera** en Archivos cierra el documento. Si otro programa aparta el archivo anterior como copia de seguridad al guardar, el documento conserva su nombre original.

**Archivos grandes.** **Texto** abre los archivos UTF-8 de más de 64 MiB en [páginas editables](large-files.md). Puedes moverte por intervalos de bytes o ir directamente al resultado de una búsqueda de archivos. Los comandos de búsqueda y edición del Editor se aplican a la página actual. Al guardar, se copia el resto desde el disco y se necesita espacio para un archivo de sustitución. Los archivos más pequeños se cargan enteros y admiten otras codificaciones. Una línea muy larga puede continuar en otro renglón de la pantalla incluso con el ajuste de línea desactivado. No cambian ni el número de línea ni el texto en el disco. Los comentarios o las cadenas cuyo inicio quede muy lejos de la zona visible pueden aparecer con un color incorrecto.

**Caracteres invisibles.** Algunos caracteres invisibles cambian la dirección del texto y pueden hacer que el código o un nombre de archivo parezcan decir algo distinto de lo que contienen. Archivos, Editor, las vistas previas, los resultados de búsqueda y Git los muestran como `⇄`, y la marca de letra árabe como `¤`. Las letras árabes y hebreas se muestran como de costumbre. Al copiar o guardar se conservan los caracteres originales. **Hexadecimal** muestra sus bytes.

**Hexadecimal** permite editar hasta 256 KiB. Los archivos binarios más grandes muestran una vista previa hexadecimal parcial. También se usa esta vista para los archivos de hasta 64 MiB que empiezan como texto, pero contienen caracteres de control o bytes no válidos más adelante. Los parches de Git muestran hasta 4096 líneas y 4096 bytes por línea. Archivos omite `.git` y los archivos especiales, como tuberías y dispositivos. Muestra los enlaces simbólicos como entradas independientes, incluso los que apuntan a carpetas. Al abrir un enlace se muestra la vista previa del archivo de destino o se va a la carpeta de destino, que puede estar fuera del proyecto actual.

**Cuándo se rechaza el guardado.** Guardar requiere un directorio de proyecto con permiso de escritura y un archivo que sea tuyo, con permiso de escritura, cuyo grupo propietario coincida, sin enlaces físicos ni bits de permiso especiales. Al sustituirlo, se conservan los permisos ordinarios. GladTerm no sustituye un archivo si con ello cambiarían sus atributos extendidos, incluidos los metadatos `user.*`, las capacidades y las listas de control de acceso personalizadas. No hay problema si la etiqueta SELinux coincide. Usa un editor que conserve esos metadatos.

### Cambiar el proyecto de Archivos y Git

El botón que precede a la ruta indica [si la carpeta sigue a una terminal o no](#follow-a-terminal). Haz clic en ese botón o en la ruta, o pulsa **Ctrl+L** dentro del panel para abrir el menú de carpetas. Desde cualquier otro lugar, ejecuta **Elegir proyecto…** en la paleta de comandos (**Ctrl+Shift+P**). Si la ventana no tiene ninguno de los dos paneles, se abre Archivos.

Si escribes, pasarás a editar la ruta. El menú se cerrará y **Intro** te llevará a la carpeta. Para elegir una opción del menú, pulsa **Abajo** y luego usa las flechas e **Intro**. **Esc** cierra el menú y, si vuelves a pulsar **Esc**, sales del campo.

- Los **Marcadores** aparecen primero, si tienes alguno. Consulta [Marcar carpetas y archivos](#bookmark-folders-and-files).
- **Terminal activa de esta ventana** sigue la terminal local seleccionada cuando cambias de pestaña o ejecutas `cd`.
- **Elegir carpeta…** abre el cuadro de selección de carpetas del escritorio.
- **Sesión (PTY)** enumera por número las sesiones en ejecución en este equipo y muestra sus carpetas. Elige una para seguirla. Pasa el puntero por una fila para ver el nombre de la sesión.
- **Carpetas remotas montadas** solo aparece en Archivos.
- **Carpetas recientes** muestra hasta diez carpetas en las que no haya ninguna sesión en ejecución, con la última primero. Se añade una carpeta cuando la abres en Archivos, Git o Buscar; también se añaden los repositorios que muestren Archivos o Git al seguir una terminal. Se omiten las carpetas que ya no existen. GladTerm conserva las últimas 32 junto con la disposición de la ventana, pero las excluye de las [disposiciones que guardes explícitamente](../cli.md).

Una marca indica la terminal que sigue la carpeta. Selecciónala de nuevo para quedarte en la carpeta actual. Si una ruta es demasiado larga para su fila, se oculta el principio. Pasa el puntero por ella para leerla entera.

Lo que elijas en el menú cambia a la vez la ubicación de Archivos y la de Git. El último panel de Archivos que hayas utilizado determina el proyecto, aunque esté en una pestaña detrás de Git. Si no hay panel de Archivos, la elección solo se aplica a Git.

Un panel de Git puede tener [su propia carpeta](#inspect-git-changes). En ese caso, el botón aparece en naranja. Abre el menú y elige **Volver al proyecto** para volver a vincular el panel, o elige allí una carpeta para mover Archivos y ese panel a la vez. Si hay varios paneles de Archivos, los botones de los que no determinan el proyecto aparecen en naranja. Haz clic en uno de esos paneles para que su carpeta pase a ser la del proyecto.

Cambiar de proyecto no afecta a los archivos sin guardar. Si un panel de Git contiene un mensaje de commit a medias, conserva su repositorio, el mensaje y los archivos preparados, y pasa a tener una carpeta propia. Termina o borra el mensaje y elige **Volver al proyecto**.

### Marcar carpetas y archivos

Haz clic en el marcador al final de la dirección en **Archivos** o en el **Editor** para tener a mano esa carpeta o ese archivo. Un marcador relleno está activo. Haz clic otra vez para quitarlo. Un panel demasiado estrecho muestra el marcador vacío solo mientras señalas la dirección. **Añadir marcador** y **Quitar marcador** también están en el menú contextual de un archivo o una carpeta, en el menú **Acciones de carpeta** de Archivos y en el menú del Editor. Desde cualquier otro sitio, ejecuta **Añadir o quitar marcador** en la paleta de comandos. Se aplica al panel de Archivos o del Editor que usaste en último lugar.

Los marcadores están arriba en la lista que se abre bajo una dirección. Archivos, Git y Buscar muestran tus carpetas, y el Editor muestra tus archivos. En el Editor, escribe para filtrar a la vez marcadores y archivos recientes.

Haz clic derecho en un marcador de la lista para cambiarle el nombre, subirlo, bajarlo o quitarlo. Con el teclado, selecciónalo y pulsa **Derecha** o la tecla **Menu**. Un nombre nuevo solo cambia la lista. Si lo dejas vacío, vuelve el nombre del archivo o la carpeta.

Un marcador sigue a un archivo o una carpeta que cambies de nombre o muevas en GladTerm. Si falta el destino, su marcador se pone gris y permanece hasta que lo quites. Todas las ventanas comparten hasta 100 carpetas y 100 archivos. Se guardan en `~/.local/state/gladterm/bookmarks.json`, que solo tu cuenta puede leer.

### Inspeccionar los cambios de Git

Pulsa **Ctrl+Shift+G** para abrir **Git**. Muestra la carpeta del último panel de Archivos que utilizaste en esa ventana. Si la ventana no tiene panel de Archivos, Git muestra el [proyecto elegido](#change-the-project-of-files-and-git) o sigue a la terminal local activa. La rama aparece al final de la fila situada encima de la ruta. Si el nombre es largo, pasa el puntero por él para leerlo.

- Para mantener este panel en [otro repositorio](#change-the-project-of-files-and-git), pulsa **Ctrl+L** en Git, escribe la ruta de una carpeta y pulsa **Intro**. Archivos mantiene su ubicación.
- Al cambiar de subcarpeta dentro del mismo árbol de trabajo, se conservan el commit seleccionado y la posición de desplazamiento.

Antes de [preparar cambios o hacer un commit](git.md), comprueba la ruta y la rama. La dirección siempre indica el repositorio sobre el que actuarán los botones. Si se trata de un repositorio anidado, un submódulo o un árbol de trabajo vinculado, será el repositorio interior. Si una carpeta pierde su propio repositorio, **Actualizar** cambia la dirección al repositorio exterior. Si tienes un borrador de commit, una lista de ramas abierta o una operación de escritura de Git en curso e intentas cambiar de repositorio, Git permanece anclado a la carpeta actual. Termina la operación o borra el borrador y elige **Volver al proyecto**.

1. En **Historial**, elige **Proyecto** para la carpeta que se muestra en Archivos o **Archivo** para el archivo seleccionado allí. Desplázate hacia abajo para cargar los commits anteriores en grupos de 200. Si mientras tanto llega un commit nuevo, la lista puede detenerse ahí e indicar que el repositorio ha cambiado. Elige **Actualizar** para continuar. El gráfico sigue las ramas locales, las ramas de seguimiento remoto, las etiquetas y HEAD. Las horas se muestran en tu zona horaria. Pasa el puntero por un commit para ver todas sus etiquetas. Los nodos huecos indican fusiones. Si se necesitan más de ocho carriles, la lista pasa a mostrar puntos sencillos.
2. Haz clic en un commit para leer su parche. Encima aparecen su ID completo, sus commits padre, las personas que intervinieron, las fechas con su zona horaria y el mensaje. Si esos datos son largos, puedes desplazarte para leerlos. Se muestran hasta 200 líneas. Haz clic en un campo o en una línea del mensaje para copiarlo. Alterna entre **Proyecto** y **Archivo** para conservar la misma revisión cambiando el alcance. Los commits de fusión se comparan con su primer padre. Haz clic en una línea del parche para copiarla, o en el ID abreviado del commit en la barra de herramientas para copiar el ID completo.
3. Elige **Cambios en los archivos** en el pie del panel para explorar los archivos del parche debajo de los mismos datos del commit. Haz clic en un nombre de archivo para saltar a su sección. Usa el botón de dos columnas del pie para comparar las líneas antiguas y nuevas una junto a la otra. El botón de dos filas vuelve al parche unificado. **Historial** vuelve a la posición anterior en la lista.
4. Elige **Árbol de trabajo** para comparar con HEAD los archivos bajo seguimiento, incluidos los cambios preparados y los que aún no lo están. Los archivos sin seguimiento quedan excluidos. En un submódulo, solo otro commit cuenta como cambio, tanto aquí como en los parches de los commits. En un archivo de texto almacenado con Git LFS, el parche lo indica en lugar de comparar líneas, porque GladTerm no ejecuta filtros. El editor no muestra marcas de cambios para un archivo así. El panel [sigue por sí solo la mayoría de los cambios](git.md#use-git-with-the-keyboard).

Elige **Control de versiones** para [preparar un archivo o un fragmento, gestionar ramas o crear un commit con los cambios preparados](git.md). Elige **Commit por línea** para ver quién modificó por última vez una línea de un archivo bajo seguimiento. También funciona con el primer commit.

Todas estas listas también se pueden usar [con el teclado](git.md#use-git-with-the-keyboard).

Si un repositorio pertenece a otra cuenta, Git te pide que añadas su carpeta a `safe.directory` en tus propios ajustes. Hazlo en una terminal si confías en él y luego elige **Actualizar**. GladTerm necesita Git 2.38 o posterior para esto. El resto de tus ajustes de Git, como tu nombre y las reglas de exclusión, solo se aplica a **Control de versiones**.

Usa proyectos de confianza. Historial y Árbol de trabajo requieren Git local y un commit inicial. GladTerm usa el primer Git que encuentra en las carpetas absolutas de su `PATH`. Las consultas de vista previa de Git caducan a los cinco segundos. Las comparaciones con el árbol de trabajo pueden rechazarse si el repositorio usa filtros clean o process, o si hay hooks definidos en la configuración de Git del repositorio.

## Sesiones y notificaciones

Pulsa **Ctrl+Shift+O** para abrir **Sesiones** o llevarle el foco, o pasa el puntero por **Nuevo panel** y haz clic en el icono de lista de **Sesiones** para colocarla en una pestaña o división. Abrir la lista no inicia ningún shell. Haz clic en el icono del monitor (**Hosts**) para ver las sesiones de otro equipo. Para el servicio local, la ayuda del icono dice **Este equipo**. Para otros hosts, aparece a su lado el destino SSH. Si la terminal que tienes delante está en un equipo distinto del de la lista, una línea te lo indica y **Mostrar** cambia a las sesiones de ese equipo. Cada sesión en ejecución usa un pseudoterminal (PTY). La lista también incluye las sesiones desvinculadas y puede conservar la salida de programas que ya han terminado. **Esc** en la lista cierra Sesiones. **Ctrl+Shift+M** abre las [notificaciones](#read-notifications).

### Filtrar y ordenar

Al principio, Sesiones muestra una lista sin grupos, ordenada por ID de sesión. Por ejemplo, para encontrar un agente desvinculado en un proyecto, elige **Agentes** en el filtro de tipo, **Disponible** en el de estado y la carpeta del proyecto en el de directorio. Pulsa **Intro** sobre una sesión que coincida para volver a conectarte a ella.

| Tecla en la lista | Función |
|---|---|
| **Ctrl+F** | Busca por nombre, número de sesión, programa, agente, nombre de espacio de trabajo, carpeta actual, proyecto y directorio de inicio. **Esc** vuelve a la lista sin borrar la búsqueda. |
| **T** | Filtra por tipo. **Terminales** incluye los shells distintos de Bash y las demás sesiones en las que no se ha reconocido ningún agente. |
| **S** | Filtra por estado. **Disponible** significa que la sesión está en ejecución y ningún cliente tiene el control. **Todas en ejecución** incluye todas las sesiones que siguen en ejecución, incluso las de agentes que esperan aprobación. |
| **D** | Filtra por carpeta actual. |
| **O** | Ordena por ID de sesión, nombre, categoría, categoría y agente, directorio, estado o espacio de trabajo. |
| **I** | Invierte el orden. |
| **G** | Elige cómo agrupar las sesiones o vuelve a la lista sin grupos. |

En los menús de filtros, muévete con **↑** y **↓**. Haz clic en una opción o pulsa **Espacio** para marcarla o desmarcarla. **Intro** selecciona la opción y cierra el menú. Elige **Todos los tipos** para incluir tanto agentes como terminales. Puedes seleccionar varios estados y directorios. Por ejemplo, elige **Requiere aprobación** y **Falló** para ver sesiones en cualquiera de esos estados; después, selecciona dos directorios para limitar los resultados a esos proyectos.

### Cómo funcionan los grupos

Pulsa **G** y elige un campo. Haz clic en el encabezado de un grupo para contraerlo o expandirlo. En la lista, **←** contrae el grupo de la fila seleccionada y **→** expande todos los grupos. La ordenación se aplica dentro de cada grupo. Elige **Sin agrupación** para volver a una sola lista. GladTerm recuerda la última agrupación, incluso después de reiniciarlo.

- **Proyecto** toma el repositorio Git de la carpeta actual o, si está fuera de Git, la propia carpeta. Cada repositorio anidado o árbol de trabajo cuenta como un proyecto independiente. Si cambias de proyecto con `cd`, la sesión pasa al grupo correspondiente al actualizar la lista. Mientras el puntero o el foco del teclado estén en la lista, las actualizaciones en segundo plano mantienen las filas en su sitio hasta que salgas. **F5** las recoloca de inmediato.
- **Directorio** usa la ruta completa de la carpeta actual. Una vez que el programa termina, la sesión conserva la última carpeta que figuraba en la lista, incluso si pulsas **F5**. Si no había ninguna, se toma la carpeta en la que se inició la sesión. **Directorio desconocido** indica que el servicio no dispone de ninguna de las dos.
- **Espacio de trabajo** usa el nombre asignado explícitamente al iniciar la sesión. Por ejemplo, `gladterm open --workspace Web --cd "$PWD"` coloca la nueva sesión en Web. Usa el mismo nombre en otro directorio para agrupar ambas sesiones. Las sesiones sin nombre de espacio aparecen en **Sin espacio de trabajo**.
- **Categoría** separa los agentes reconocidos de las demás sesiones de terminal.
- **Categoría & Agente** crea un grupo para las terminales y otro para cada agente. Primero aparecen las terminales y después los agentes en el orden del menú **+**: Claude Code, Codex, Antigravity, OpenCode y los demás. Un programa y su adaptador ACP comparten grupo.
- **Estado** agrupa las sesiones según la actividad que notifican, como **Trabajando** o **Requiere aprobación**. Cuando cambia su estado, una sesión puede pasar a otro grupo.

### Iniciar o encontrar un agente

Pulsa **T** en la lista y elige **Agentes**. GladTerm comprueba el programa en primer plano y el script que ejecuta Node.js, Bun, Python o un shell. En el caso de [22 agentes](../agents.md#status-of-agents-without-events) iniciados en un shell normal, lee el estado en la pantalla. De la mayoría de los demás agentes del menú Nuevo solo muestra el nombre y el logotipo. El estado es **Desconocido** si no reconoce nada en la pantalla. **Requiere respuesta** significa que el agente pide aprobación o una respuesta. Las fuentes de eventos gestionadas proporcionan el estado exacto del turno.

Sesiones y el Chat abierto comparten un indicador de actividad, en el que se basan los filtros y grupos de estado. **Listo** indica el estado del agente; no da permiso para enviar mensajes. Chat indica por separado por qué no puedes enviar un mensaje, por ejemplo, **Envío en pausa hasta que la entrada de la terminal esté vacía**. Si la pestaña está oculta, la sesión está desvinculada o has vuelto a Terminal con **F6**, Sesiones usa los informes periódicos de actividad del servicio.

**Requiere aprobación** incluye también las solicitudes de los subagentes de Claude Code, aun después de que termine la conversación principal. El indicador puede permanecer hasta que el agente que solicitó la aprobación termine todas las herramientas que inició a la vez, o hasta que finalice el turno o el subagente. Mientras tanto puedes abrir Chat y leer, pero el envío sigue en pausa.

Para iniciar un shell o un Chat en el mismo espacio de trabajo y directorio actual, abre primero la sesión que te interese y luego usa el [menú de inicio de la barra de título](#launch-a-tab-or-split). Para iniciar un agente, la pestaña debe ser local.

### Leer las notificaciones

La campana que aparece después de **Herramientas** en la barra de título indica cuántas notificaciones tienes sin leer, hasta **99+**. Pasa el puntero por encima para verlas debajo del botón. Si alejas el puntero, la lista se cierra. Si haces clic en la campana, pulsas **Ctrl+Shift+M** o usas la paleta de comandos, se abre la lista con el foco del teclado. En ese caso permanece abierta hasta que pulses **Esc** o de nuevo el atajo, hagas clic fuera o pases a otra ventana.

En la lista, **Arriba**, **Abajo**, **Inicio** y **Fin** seleccionan una fila, e **Intro** abre la notificación. **Tab** lleva a **Borrar todo** y, si vuelves a pulsarla, a la lista.

Cada notificación muestra el agente, el número de sesión, la hora, lo que ha ocurrido y la carpeta en la que ocurrió. Si el mensaje proviene de un programa o script, muestra el remitente y, debajo, el título y el texto. Las notificaciones más recientes aparecen primero.

En la lista solo queda lo que no has leído. Haz clic en una notificación para ir a su sesión y retirarla de la lista. Al ir a una sesión en la ventana activa, también desaparecen su notificación de estado y los mensajes enviados por sus programas, salvo los críticos. Estos y los mensajes de `gladterm notification show` permanecen hasta que hagas clic en ellos, los borres o los [marques](../cli.md#notifications), ya que la terminal no siempre muestra lo que dicen. Abrir la lista no marca nada como leído. **Borrar todo** la vacía. Lo que leas o borres en una ventana también desaparece de las listas de las demás ventanas de la aplicación. Un [mensaje](../cli.md#notifications) también desaparece del escritorio cuando lo lees, lo borras o vas a su terminal. Comprueba cada solicitud en la sesión que está en ejecución antes de actuar.

Aparece una notificación cuando un agente completa un turno, falla, sufre una interrupción o queda a la espera de aprobación o de una respuesta, así como cuando termina un programa. En agentes cuyo [estado se lee en la pantalla](../agents.md#status-of-agents-without-events) solo pueden aparecer **Requiere respuesta** y **Listo**. Si un agente termina dentro de un shell que sigue ejecutándose, no se genera ninguna notificación. Cada sesión tiene una notificación de estado: la nueva sustituye a la anterior y pasa al principio de la lista. **Requiere aprobación** y **Requiere respuesta** se mantienen mientras haya un subagente a la espera, aunque haya terminado el turno principal. Cuando respondes, aparece el resultado de ese turno. Un mensaje normal de un programa no sustituye un estado **Completado** o **Falló** que aún no hayas leído. Los mensajes enviados con `gladterm notification show` se conservan por separado.

Cada ventana recoge las notificaciones del host de su pestaña actual, aunque la lista esté cerrada. Pueden tardar hasta cinco segundos en aparecer. Al abrir una ventana, se muestran las sesiones que ya estaban esperando tu intervención, pero no los turnos completados anteriormente. Cada ventana conserva las notificaciones de hasta 64 sesiones por host, incluso mientras usas una pestaña de otro host. Un host remoto solo se supervisa mientras una de sus pestañas sea la actual. Al cerrar la aplicación dejan de recogerse notificaciones.

#### Notificaciones y sonido en el escritorio

Si tienes otro programa en primer plano, las notificaciones nuevas de una sesión también llegan al escritorio. El título indica el agente o programa y la sesión, por ejemplo **Claude Code · 12**. El texto explica qué ocurrió y en qué carpeta. De forma predeterminada no incluye el texto de la solicitud. Haz clic para ir a esa terminal. Si llega una notificación más reciente de la misma sesión, sustituye a la anterior en el escritorio. Desaparece del escritorio cuando la lees, vas a la terminal o cierras la ventana. Si llegan más de tres a la vez, se agrupan en una sola notificación con el total; al hacer clic, GladTerm pasa a primer plano y abre la lista. No se envían notificaciones al escritorio si la sesión está silenciada o si ya estaba esperando tu intervención cuando abriste la ventana. La finalización de un programa solo se notifica en el escritorio si ha fallado o si se ejecutó un agente en esa sesión.

**Ajustes → Herramientas y notificaciones** ofrece cuatro opciones:

- Desactiva **Notificaciones emergentes** para que no aparezcan ni en el escritorio ni en la ventana. La lista sigue recibiéndolas y el contador de la campana sigue actualizándose. Las solicitudes de permiso siguen apareciendo en la ventana porque hay un agente que espera tu respuesta.
- **Mostrar las solicitudes de los agentes en el escritorio** está desactivada de forma predeterminada. Actívala con `gladterm settings set notification_request=true` o en los ajustes. Mientras la pestaña muestre el chat y el chat muestre la propia solicitud, la notificación del escritorio incluye un comando como **Ejecutar: npm test**, un nombre de archivo o la primera línea de una pregunta. En caso contrario, recibes el estado habitual. GladTerm oculta los probables secretos, pero se le pueden escapar algunos. El texto puede aparecer en la pantalla de bloqueo y en el historial de notificaciones del sistema. La lista bajo la campana y `gladterm events` nunca contienen este texto.
- **Sonido** reproduce un sonido breve cuando llega una notificación.
  - El sonido inicial es **Marimba**. Elige **Desactivado**, otro de los cinco sonidos incorporados o un archivo propio: WAV, MP3, OGG, FLAC o AIFF, de hasta 20 MB. GladTerm reproduce como máximo los diez primeros segundos. Usa su propia copia, por lo que puedes mover el original. Si el archivo cambia, vuelve a leerlo. Al elegir un sonido, se reproduce; el botón de al lado permite volver a oírlo.
  - Suena como máximo una vez por segundo y una sola vez cuando llegan varias notificaciones juntas. A diferencia de las notificaciones de escritorio, también suena cuando GladTerm está en primer plano, a menos que estés viendo esa terminal. No depende de la primera opción.
  - Las sesiones silenciadas y los mensajes de prioridad baja no emiten sonido.
  - En Linux, el sonido requiere `pw-play`, `paplay` o `aplay`. Si no están disponibles, no suena; Ajustes te lo indica cuando intentas reproducir un sonido allí.
- **Número en el icono de la aplicación** solo está disponible en Linux. En barras como la de Ubuntu, el número del icono cuenta las notificaciones de la lista del escritorio. Sin esta opción, GladTerm pide al escritorio que no las incluya en esa lista. Una vez cerrado el aviso emergente, solo podrás encontrarlas en la lista de la campana. Mientras el aviso esté visible, la barra del escritorio sí puede contabilizarlo.

#### Notificaciones de programas

Un programa puede enviar una notificación mediante el [protocolo de Kitty](https://sw.kovidgoyal.net/kitty/desktop-notifications/), OSC 99:

```sh
printf '\e]99;i=build:d=0;Build finished\e\\\e]99;i=build:p=body;2 warnings\e\\'
```

- **Dónde aparece.** Al igual que las de [`gladterm notification show`](../cli.md#notifications), aparece en la ventana, en la lista y, si la ventana está en segundo plano, en el [escritorio](#desktop-notifications-and-sound). La primera línea siempre indica de qué terminal procede para que ningún programa pueda hacerse pasar por GladTerm. Si llega mientras estás viendo su terminal, solo aparece en la ventana o, si la ventana no puede mostrarla, en la lista.
- **Cuándo desaparece.** Al ir a la terminal, la notificación se marca como leída y desaparece de la lista. Si aún es visible en la ventana, seguirá ahí hasta que se cumplan sus 10 segundos. Una notificación crítica (`u=2`) siempre llega a la lista y permanece hasta que hagas clic en ella, la borres o el programa la retire.
- **Límites.** Cada sesión puede enviar 10 notificaciones por minuto. Todas las sesiones que se conectan por SSH comparten el límite de una sola. `gladterm notification mute` funciona con las terminales de este equipo.
- **Qué información recibe el programa.** Al hacer clic solo se selecciona el panel. Si el programa lo ha solicitado, recibe un aviso cuando abres la notificación o esta desaparece de la lista, pero solo si sigue en primer plano. Un comando que escribas en el prompt del shell, como el `printf` del ejemplo, no recibe respuesta.

Esto funciona si hay una ventana que controla la terminal, también por SSH. En caso contrario, se genera para la sesión una notificación sin texto, como con OSC 9 y OSC 777. Si el servicio de sesiones se inició antes de una actualización, debes [reiniciarlo](../linux-release.md#switch-the-daemon) primero.

## Volver a vincular sesiones y restaurar ventanas

Abre [Sesiones](#sessions-and-notifications) con **Ctrl+Shift+O**. Elige una fila con **↑** o **↓** y pulsa **Intro**.

- **Número y nombre.** El número coincide con el que muestra `gladterm list` en ese host. Si cambias el nombre de la sesión, este aparece antes del número. En otros lugares, por ejemplo, la sesión 42 aparece como **Sesión (PTY) 42**.
- **Carpeta y estado.** La carpeta actual aparece junto al número. Si la ruta es larga, se recorta por el principio. Debajo figuran el estado y el ID del proceso, o **Finalizado** si el programa ya ha terminado. Pasa el puntero por la fila para ver la ruta completa, el espacio de trabajo y la carpeta en la que se inició la sesión.
- **Icono.** Los agentes muestran solo su logotipo; los demás programas, un icono de terminal. Pasa el puntero por encima para ver el nombre. Los agentes gestionados conservan su nombre después de cerrar una pestaña. Los programas intermediarios pueden ocultar el nombre del programa real.
- **F5** actualiza la lista. Las carpetas y los programas en primer plano de los shells normales solo se consultan al abrir o actualizar la lista, así que pulsa **F5** después de `cd`. Si el host usa una versión anterior del servicio, se muestra la carpeta en la que se inició la sesión.

Si una pestaña se queda sin conexión, restablécela y pulsa **F5** o haz clic en **Volver a conectar**. GladTerm no repite ninguna pulsación: espera a que vuelvas a escribir. **Entrega sin confirmar. Comprueba la terminal antes de continuar.** significa que la conexión se perdió durante un envío o al pegar texto. Es posible que el programa lo haya recibido; comprueba la pantalla antes de repetir la operación.

Si un agente que iniciaste en un shell termina mientras tienes abierto su Chat, verás **El agente terminó. El borrador sigue en esta pestaña.** en el pie del panel. Sigue las indicaciones del pie para volver a escribir en el shell. Inicia de nuevo un agente en ese shell para volver al borrador.

Tanto los botones de encima del campo de búsqueda como los de las filas son iconos. Sitúa el puntero sobre uno para leer su nombre. En los paneles anchos, el icono que hay antes del lápiz indica qué ocurrirá al elegir la fila. Una marca de verificación identifica la sesión actual:

| Fila | Qué ocurre |
|---|---|
| Ir | Lleva el foco a un panel que ya está abierto |
| Vincular | Conecta con la sesión en ejecución |
| Observar | Muestra una sesión bajo el control de otro cliente. Pulsa **W** en una fila que no esté abierta para elegir expresamente el acceso de solo lectura. |
| Ver | Muestra la última pantalla de un programa que ha terminado |

Solo un cliente tiene el control de cada sesión. Los demás pueden observarla. Para [ceder el control](../remote.md#hand-off-control-between-machines), elige **Ceder control** en Sesiones en el cliente que la controla; este seguirá observándola. Después elige **Tomar el control** en el otro cliente. El atajo **A** actúa sobre el panel activo. Su ayuda emergente indica el nombre de la sesión. Desde un shell, `gladterm attach ID --watch` te conecta en modo de solo lectura. Sustituye `ID` por un número que aparezca en `gladterm list` en ese mismo servicio.

### Buscar y organizar sesiones

- Usa los [filtros y las opciones de ordenación](#filter-and-sort) para encontrar las sesiones que te interesen. Con el foco en la lista, **Tab** alterna entre **Todos los estados**, **Disponible**, **Todas en ejecución** y **Sesiones finalizadas**. **Shift+Tab** retrocede.
- **F2** cambia el nombre de la sesión resaltada. Escribe una sola línea de hasta 128 bytes en UTF-8 o deja el nombre en blanco para restablecerlo. Pulsa **Intro** para guardar. El nombre pertenece a la sesión y se conserva al desvincularla. El título de una pestaña pertenece a su ventana. Antes de cambiar el nombre a una sesión controlada por otro cliente, toma el control.
- **Espacio** marca o desmarca una fila. **Ctrl+A** en la lista marca o desmarca todas las filas visibles. Si hay filas marcadas, las acciones por lotes solo se aplican a las marcadas que sigan coincidiendo con el filtro. Cuando desmarcas la última fila, las acciones por lotes vuelven a aplicarse a todas las coincidencias. Si otro cliente elimina la última sesión marcada, selecciona de nuevo las filas para habilitar las acciones por lotes. Las filas de los grupos contraídos quedan fuera de la selección y de esas acciones. Comprueba las cantidades antes de confirmar. **F5** actualiza la lista sin borrar las búsquedas, los filtros, el orden ni las marcas. Al cambiar el nombre de una sesión, los grupos contraídos permanecen cerrados.

### Vincular las sesiones disponibles

Elige **Vincular disponibles** o pulsa **Alt+A** para abrir en su propia pestaña cada sesión que coincida con el filtro, esté desvinculada y siga en ejecución. En el recuento no entran las sesiones finalizadas, las que ya están en esta ventana ni las controladas por otro cliente. GladTerm pide confirmación antes de abrir **cinco o más** pestañas. Comprueba el número de pestañas nuevas y el total; después haz clic en **Abrir pestañas** o pulsa **Y**. Pulsa **Esc** para cancelar. GladTerm lleva el foco a la primera pestaña nueva y conserva las pestañas y los borradores existentes.

### Finalizar una sesión

En Sesiones, haz clic en la papelera que hay al final de la fila. Si el programa está en ejecución, el botón se llama **Finalizar sesión**; si ya ha terminado, **Eliminar sesión**. También puedes resaltar una fila con las flechas y pulsar **Supr**. Estas acciones están disponibles para las sesiones que controlas y las desvinculadas. Si solo estás observando, toma primero el control.

**Ambas acciones eliminan el historial de la terminal para todos y descartan cualquier borrador local de ese panel.** Comprueba el host y el número de sesión; luego pulsa **Y** para confirmar o **Esc** para volver a la lista.

**Finalizar todas** o **Alt+Delete** abre la confirmación para las sesiones del host que se muestra y a las que se puede aplicar la acción. Comprueba el host y la cantidad. La acción detiene los programas en ejecución y elimina las sesiones finalizadas con su historial. Se omiten las sesiones con borradores en esta ventana, las pestañas de solo lectura y las sesiones controladas por otro cliente. Para incluir una sesión que tenga un borrador, copia o borra primero el borrador. Para detener únicamente esa sesión, usa **Finalizar sesión** en su fila. Confirma con **Finalizar todas** o con **Y**. **Intro** no confirma la acción. Si esto cierra todas las pestañas de la ventana y un Editor en un panel fijo tiene cambios sin guardar, GladTerm ofrece guardarlos primero. El Editor y sus archivos permanecen abiertos, incluso si eliges **No guardar**.

Si marcas filas, los botones de acciones por lotes pasan a ser **Vincular seleccionadas** y **Finalizar seleccionadas**. Si filtras la lista sin marcar filas, se aplica **Finalizar las que coinciden**. Ambas acciones por lotes toman como referencia la lista que ves. Las sesiones creadas después quedan excluidas. Si mientras tanto otra persona toma el control de una sesión, esta permanece bajo su control y las demás operaciones se llevan a cabo. Pulsa **F5** para actualizar la lista antes de elegir otra acción.

### Restaurar una ventana

Cierra la ventana principal con las pestañas abiertas y elige **Mantener en ejecución**. Haz clic en el icono de GladTerm o ejecuta `gladterm` para recuperar la disposición guardada, aunque solo tuviera un panel. De forma predeterminada, las ventanas creadas con **Nueva ventana** no alteran esta disposición ni el tamaño guardado. Por ejemplo, si cierras una ventana principal con tres pestañas y después una ventana aparte con una pestaña, la próxima vez que inicies GladTerm normalmente volverán a abrirse las tres primeras. Si la ventana principal se cierra porque está vacía, otra ventana abierta del mismo servicio pasa a ser la principal y guarda su propia disposición.

Para restaurar varias ventanas, activa **Ajustes → Terminal → Inicio → Restaurar otras ventanas** y mantén activada la opción **Restaurar la disposición anterior**. Cierra primero la ventana principal. En ese momento, GladTerm guarda una instantánea de las demás ventanas no vacías del mismo servicio local. Los cambios que hagas después en esas ventanas no se incluyen en la instantánea. Las ventanas que inicies por separado con `gladterm open` o **New terminal window** seguirán siendo independientes.

Con los [ajustes de inicio](configuration.md#startup) predeterminados se aplican las siguientes reglas:

- GladTerm restaura el tamaño de la ventana y su estado de maximización. En X11 también solicita la posición guardada. En Wayland, el sistema elige la posición.
- GladTerm restaura el orden y los nombres de las pestañas, las divisiones, las pilas y el panel que tenía el foco. Los paneles fijos incorporados conservan sus posiciones, tamaños, divisiones internas, orden de pestañas y selección. Archivos recuerda su carpeta. Si el Editor estaba abierto, solo vuelve a abrir desde el disco el documento activo. Vuelve a abrir las vistas de Lua personalizadas desde la paleta de comandos. Guarda los borradores antes de cerrar una ventana.
- Si cierras todas las pestañas antes de cerrar la ventana y el servicio sigue en ejecución, volverán a abrirse el espacio de trabajo vacío y sus paneles fijos, sin iniciar un shell. Pulsa **Ctrl+Shift+T** para iniciar uno.
- Si las sesiones guardadas ya no existen y no queda ninguna pestaña de herramienta incorporada, se abre un shell nuevo junto a los paneles fijos guardados.
- Si se te pregunta por los borradores locales, elige **Seguir editando** para copiarlos antes de cerrar. El archivo de disposición reúne rutas locales y referencias a las sesiones. Para un panel de agente, también contiene el ID de la conversación y su carpeta. Si un agente [indica cómo reanudar su conversación](../agents.md#programs-that-report-how-to-resume-them), el archivo contiene el comando indicado en lugar del ID. No se incluyen los borradores, la salida de la terminal, los argumentos de otros programas ni las rutas de los complementos. Al restaurar una sesión, nunca se vuelve a ejecutar su comando.
- Si se ha reiniciado el servicio o el equipo, los paneles con Claude Code, Codex, OpenCode con Chat y los agentes ACP compatibles [continúan sus conversaciones](../agents.md#continuing-after-a-restart). Cada agente se inicia la primera vez que muestras su pestaña. Las demás sesiones no se pueden restaurar.

La aplicación de escritorio escribe la última disposición en `$XDG_STATE_HOME/gladterm/last-window.json`; la ruta habitual es `~/.local/state/gladterm/last-window.json`. Un servicio que sustituya a otro puede reutilizar los números de sesión. GladTerm comprueba la instancia del servicio antes de volver a vincularse.
