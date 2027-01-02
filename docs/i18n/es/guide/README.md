# Guía de usuario de GladTerm

GladTerm ejecuta tu shell o programa en una sesión de terminal en un host Linux, macOS o Windows. La ventana de escritorio se conecta a esa sesión. Puedes cerrar la ventana, volver a abrirla más tarde o [cambiar de equipo](remote.md) mientras el programa sigue ejecutándose.

| Quiero… | Empieza aquí |
|---|---|
| Abrir una shell, probar una compilación, actualizar | [Primer inicio](#first-launch) · [Instalar](#build-and-install) · [Actualizar](#update-or-uninstall) · [Aislar una compilación de desarrollo](#isolate-a-development-build) |
| Copiar, pegar, buscar, hacer una captura de pantalla, utilizar un método de entrada o un lector de pantalla, mostrar imágenes | [Terminal y teclado](terminal.md) · [Imágenes](terminal.md#show-pictures) · [Capturas de pantalla](terminal.md#save-a-screenshot) · [Lectores de pantalla](terminal.md#use-a-screen-reader) |
| Leer Markdown o trabajar con un agente | [Chat](terminal.md#chat) |
| Organizar ventanas, dividir paneles o editar archivos | [Cambiar el color, duplicar o volver a abrir una pestaña](workspace.md#arrange-tabs-and-panes) · [Mover una pestaña o un panel a otra ventana](workspace.md#move-work-to-another-window) · [Dividir un panel fijo anclado](workspace.md#split-a-pinned-dock) · [Editor](workspace.md#edit-a-local-file) · [Abrir archivos desde el gestor de archivos](workspace.md#open-files-with-gladterm) · [Archivos grandes](large-files.md) · [Plegado de código](editing.md#fold-code-in-the-file-editor) · [Índices de búsqueda](index.md) · [Git](workspace.md#inspect-git-changes) |
| Editar una imagen, reproducir un sonido o vídeo, abrir un archivo comprimido | [Editor de imágenes](workspace.md#edit-a-picture) · [Sonidos](workspace.md#play-a-sound-file) · [Vídeos](workspace.md#play-a-video) · [Archivos comprimidos](workspace.md#extract-and-compress-archives) · [Documentos de Office](workspace.md#preview-an-office-document) · [Vistas previas de otros formatos](workspace.md#preview-other-formats) |
| Seguir a los agentes o encontrar una shell en ejecución | [Sesiones y notificaciones](workspace.md#sessions-and-notifications) · [Reconectar y restaurar](workspace.md#reattach-and-restore) · [Estado de los agentes](../agents.md#status-of-agents-without-events) · [Continuar las conversaciones de los agentes tras un reinicio](../agents.md#continuing-after-a-restart) |
| Cambiar los colores, las fuentes, los atajos o el inicio | [Personalizar GladTerm](../customize.md) · [Preferencias](configuration.md) · [Referencia de acciones](../actions.md) |
| Añadir un adaptador o modificar las sesiones nuevas | [Guía de extensiones](../extensions/README.md) |
| Controlar ventanas, terminales y agentes desde una shell, un script o un agente | [Línea de comandos y Lua](../cli.md) · [Todos los comandos](../commands.md) · [Permisos de los agentes](../cli.md#permissions-of-agents) · [MCP](../mcp.md) · [Migrar desde WezTerm](../wezterm.md) · [Compatibilidad](../compatibility.md) |
| Conectarme mediante SSH o consultar el estado de una tarea desde el teléfono | [Acceso desde el escritorio y el móvil](remote.md) |
| Resolver un error | [Resolución de problemas](troubleshooting.md) |

## Primer inicio

Después de la [instalación](#build-and-install), elige **GladTerm** en el iniciador del escritorio o ejecuta `gladterm`. El primer inicio abre una única terminal. Haz clic en **Nuevo panel** para abrir **Archivos**, **Git** o **Sesiones**. Para empezar con Archivos y Sesiones a la izquierda, activa el panel fijo en [Inicio](configuration.md#startup). Los inicios posteriores [restauran la ventana principal](workspace.md#restore-a-window) cuando es posible. Para empezar de cero, haz clic con el botón derecho en el iniciador y elige **New terminal window** (Nueva ventana de terminal) o ejecuta `gladterm open`.

Para un recorrido rápido, utiliza un proyecto con una shell normal y sin scripts de inicio personalizados.

1. Ejecuta `gladterm` en el directorio de un proyecto. Escribe `pwd` en la shell. Usa la ventana principal para este recorrido porque `gladterm open` deja intacta la disposición guardada.
2. Sitúa el puntero sobre **+**, selecciona **Dividir a la derecha** y haz clic en **Terminal** para abrir una segunda shell a su lado. **Ctrl+Shift+Space** alterna entre los paneles. Pulsa **Ctrl+Shift+P** para buscar un comando por nombre.
3. Haz clic en la **×** de la parte superior derecha y elige **Mantener en ejecución**. En la terminal original ejecuta `gladterm list --details`. Las dos sesiones deberían seguir ahí.
4. Ejecuta `gladterm`. Las dos shells deberían volver a abrirse una al lado de la otra. Para terminar una shell, escribe `exit` en ella. GladTerm conserva la última pantalla hasta que eliminas la sesión.

El servicio se inicia bajo demanda y hereda el entorno desde el que se inicia, incluidos `SHELL` y `PATH`. Las variables de otra terminal, como `TMUX` y `TERM_PROGRAM`, no llegan a las sesiones. Para definir a propósito una de esas variables, usa [`startup.lua`](../startup.md) o el archivo de inicio de tu shell. Utiliza `/bin/sh` si `SHELL` no está definido. Windows [elige primero PowerShell](../windows.md#shells). Las sesiones dependen de que ese servicio siga activo. Cerrar la sesión del usuario puede detener sus procesos, y reiniciar el equipo los finaliza. Después, los agentes compatibles pueden [continuar sus conversaciones](../agents.md#continuing-after-a-restart).

Para ejecutar un programa concreto, escribe su comando después de `--`, por ejemplo, `gladterm open -- top`. Para iniciar una shell sin abrir una ventana de escritorio, usa `gladterm open --detach` y conéctate más tarde desde Sesiones.

## Compilar e instalar

Para usar una compilación de Linux publicada, elige el [instalador del sitio web](../linux-release.md#install-with-the-website-script), [Nix](../linux-release.md#run-or-install-with-nix) o un [paquete de distribución](../linux-release.md#install-a-system-package). En un Mac, sigue [GladTerm en macOS](../macos.md) para instalar la versión preliminar temprana. Para Windows 11 hay una nueva versión preliminar con un instalador sin firmar. Consulta [GladTerm en Windows](../windows.md).

Para compilar GladTerm, utiliza un escritorio Linux con X11 o Wayland, un controlador Vulkan u OpenGL que funcione, [rustup](https://rustup.rs), un compilador de C, pkg-config y Python 3. Para [la versión reducida de FFmpeg](../../native-ui/README.md#build-and-run), que reproduce vídeos y algunos sonidos y muestra fotos HEIC, instala también make, pip y, en x64, nasm. La compilación de escritorio usa Python para actualizar las traducciones. Instala OpenCC original con `pipx install OpenCC==1.4.1` y asegúrate de que `opencc` esté en PATH cuando regeneres el chino tradicional. En Ubuntu, entre los paquetes habituales de compilación y fuentes se incluyen los siguientes.

```bash
sudo apt install build-essential nasm pkg-config python3 python3-pip pipx libxkbcommon-dev libxkbcommon-x11-dev \
  libwayland-dev libfontconfig1-dev libfreetype-dev fonts-dejavu-core \
  fonts-noto-core fonts-noto-cjk fonts-noto-color-emoji
```

Elige un controlador gráfico para tu sistema, por ejemplo `mesa-vulkan-drivers` en hardware compatible con Mesa. Compila ambos proyectos desde la raíz del repositorio. `rust-toolchain.toml` selecciona Rust 1.100.1 para todo el repositorio y el primer comando lo instala si es necesario.

```bash
rustup toolchain install
cargo build --release --locked
./native-ui/build.sh
./gladterm
```

Para conservar una copia separada del directorio de compilación, ejecuta el instalador con tu usuario habitual.

```bash
./scripts/install.sh
~/.local/bin/gladterm --help
```

El instalador coloca una copia en `~/.local/lib/gladterm`, un iniciador en `~/.local/bin` y una entrada de escritorio y un icono en `$XDG_DATA_HOME` (normalmente `~/.local/share`). Añade `~/.local/bin` al `PATH` de tu shell si es necesario. También puedes usar `./gladterm` desde el repositorio dondequiera que esta guía use `gladterm`.

## Actualizar o desinstalar

Actualiza GladTerm del mismo modo que lo instalaste. La [guía de instalación](../linux-release.md) explica cada paquete en detalle.

| Instalación | Actualización |
| --- | --- |
| Script del sitio web | Vuelve a ejecutar `curl -fsSL https://gladterm.com/install.sh \| sh` |
| Archivo tar.gz | Extrae el nuevo archivo y ejecuta su `scripts/install.sh` |
| Paquete deb, rpm o Arch | Descarga el nuevo paquete e [instálalo](../linux-release.md#install-a-system-package) con `apt`, `dnf`, `zypper` o `pacman` |
| AppImage | [Sustituye el archivo](../linux-release.md#run-an-appimage) por el nuevo y dale permiso de ejecución |
| Perfil de Nix | Ejecuta `nix profile upgrade gladterm` |
| Aplicación macOS | Sal de GladTerm y sustitúyelo en Aplicaciones |
| Homebrew | Ejecuta `brew update && brew upgrade --cask gladterm` |
| Instalador de Windows | [Ejecuta el nuevo instalador](../windows.md#update) |
| ZIP de Windows | Finaliza tus sesiones y cierra todas las ventanas. Abre PowerShell en la carpeta de GladTerm, ejecuta `.\gladterm.exe stop` y cierra PowerShell. Después [sustituye la carpeta](../windows.md#update) |
| Copia del código fuente | Obtén la nueva versión y sigue los pasos de abajo |

Las ventanas abiertas y el servicio en ejecución conservan la versión que cargaron. [Reinícialos](#restart-after-an-update) para usar la nueva.

### Reiniciar después de una actualización

**Reiniciar ventana** en **Ajustes → Acerca de y actualizaciones** o `gladterm restart window` inicia el escritorio instalado con las mismas ventanas. Las sesiones siguen ejecutándose. Todas las ventanas del mismo proceso se reinician juntas. GladTerm rechaza la operación sin cambiar nada mientras alguna tenga ediciones sin guardar, un borrador, un trabajo inacabado como una operación con archivos, una pestaña de otro host o una vista de un complemento. Si el programa nuevo no se inicia en 20 segundos, las ventanas antiguas permanecen abiertas. `startup.lua` y `window.lua` no se ejecutan de nuevo.

**Reiniciar servicio** o `gladterm restart service` sustituye el servicio local. **Esto finaliza todas las terminales.** GladTerm enumera primero las sesiones, incluso las que no tienen pestaña, y los programas que se ejecutan en ellas. Nada finaliza hasta que confirmas. Después vuelve la disposición, y las shells arrancan de nuevo en sus carpetas sin su historial. Con **Restaurar la disposición anterior** y **Continuar las conversaciones de los agentes** activadas, las conversaciones guardadas de los agentes [continúan](../agents.md#continuing-after-a-restart) cuando abres sus pestañas. Si se inicia una sesión u otro programa después de que hayas visto la lista, GladTerm no finaliza nada y muestra la nueva lista. Un programa con el mismo nombre que el de la lista finaliza sin una nueva pregunta. Guarda antes tu trabajo y no inicies nada en estas terminales hasta que termine el reinicio.

- Otros procesos de GladTerm, como una ventana con su propio `--socket`, deben cerrarse antes de reiniciar un servicio. Nunca se reinicia un servicio de otro socket ni el de un host remoto.
- Si se trata de un comando, incluso procedente de un agente, la ventana muestra una pregunta similar a una [solicitud de permiso](configuration.md#cli-permissions). Nunca toma el foco del teclado. Haz clic en una respuesta o pulsa primero **Ctrl+Alt+G**. Permitir siempre no cubre esta operación.
- Sin una ventana abierta, `gladterm restart service` imprime la lista. También imprime un valor. Añade `--yes VALUE` para finalizar exactamente esas sesiones. Ejecútalo fuera de GladTerm.
- Si un reinicio se detiene a mitad de camino, la ventana nueva explica el motivo e indica un archivo de disposición. Ejecuta `gladterm layout restore --file FILE` para abrir lo que falte.
- Nix y las AppImages mantienen cada versión en su propia carpeta, por lo que una copia no puede reiniciarse como una versión más reciente. GladTerm lo rechaza y lo indica. Cierra sus ventanas y abre la versión nueva. Si Acerca de indica que el servicio es más antiguo, reinicia el servicio desde esa ventana. Las sesiones siguen ejecutándose hasta entonces.
- Si el servicio ya es de la versión instalada, la pregunta indica que reiniciarlo no lo cambia.
- En Windows, el instalador debe colocar primero los programas nuevos en su lugar. Una copia ZIP no se puede sustituir mientras se ejecuta; consulta [Actualizar](../windows.md#update).

Si el servicio en ejecución no es el instalado, Acerca de lo indica. El servicio de una versión anterior se puede reiniciar de la misma manera.

### Avisos de actualización

Unos cinco segundos después de iniciarse, y luego una vez al día, GladTerm consulta en GitHub la última versión publicada. Cuando hay una más reciente, aparece un icono a la derecha de la barra de título. Haz clic en él para leer las notas de la versión, ver cómo actualizar tu instalación y abrir la página de la versión en el navegador. **Ignorar esta versión** oculta el icono hasta que aparece una versión posterior. GladTerm nunca descarga ni instala una actualización.

Desactiva **Buscar actualizaciones** en **Ajustes → Acerca de y actualizaciones** para detener las comprobaciones automáticas. **Buscar ahora**, en la misma página, y el comando **Buscar actualizaciones** también funcionan cuando las comprobaciones automáticas están desactivadas. Una comprobación automática fallida no muestra avisos y espera hasta el día siguiente.

Cada comprobación consiste en una única solicitud HTTPS a `api.github.com` para conocer la [última versión](https://api.github.com/repos/gladoffice/gladterm/releases/latest) pública. Sus únicas cabeceras son `Host`, `Accept: */*` y `User-Agent: GladTerm`. No contiene ningún identificador, cuenta ni versión instalada. Como en cualquier solicitud, GitHub ve tu dirección IP. GladTerm respeta `HTTPS_PROXY`, `ALL_PROXY` y `NO_PROXY`. Guarda la hora de la última comprobación, la última versión publicada y la versión que hayas descartado en `update.json` dentro de su carpeta de estado, normalmente `~/.local/state/gladterm`, para que las demás ventanas y el siguiente inicio no vuelvan a preguntar.

### Actualizar una copia del código fuente

1. Compila ambos proyectos. Cuando cambies de versión preliminar, sigue la [guía de actualización](../linux-release.md#upgrade-without-interrupting-work). Para reinstalar la misma compilación, vuelve a ejecutar `./scripts/install.sh`. Las ventanas existentes y el servicio en ejecución siguen utilizando las versiones que cargaron.
2. Para cambiar a la nueva compilación, [reinicia la ventana y el servicio](#restart-after-an-update). Para detener el servicio manualmente, consulta primero `gladterm list --details`. Termina el trabajo de todas las sesiones que quieras eliminar y guarda los borradores locales. **`gladterm close ID` elimina la sesión y puede terminar el programa que se está ejecutando.** Sustituye `ID` por un número del servicio actual. Elimina también las sesiones de los programas que ya han terminado.
3. Cuando la lista esté vacía, ejecuta `gladterm stop`. El siguiente `gladterm open` inicia el servicio local actualizado. Puedes aplazar este paso mientras todavía necesites alguna sesión.

### Desinstalar

Ejecuta `./scripts/install.sh --uninstall` desde la copia del repositorio. Los procesos en ejecución, los ajustes, los complementos y el estado guardado de las ventanas permanecen intactos.

## Aislar una compilación de desarrollo

El iniciador instalado y la copia del repositorio utilizan normalmente el mismo servicio local. Para probar otro servicio sin tocar las sesiones de uso diario, utiliza un socket privado. En una terminal, desde la copia del repositorio, ejecuta lo siguiente y déjalo en ejecución.

```bash
dev=$(mktemp -d)
printf '%s\n' "$dev"
./gladterm --socket "$dev/control" serve
```

En una segunda terminal, desde la misma copia del repositorio, sustituye el directorio por el que se mostró. Mantén el prefijo `--socket` en **todos** los comandos de esta prueba.

```bash
dev=/tmp/REPLACE_WITH_PRINTED_DIRECTORY
./gladterm --socket "$dev/control" open --cd "$PWD" --workspace Dev
./gladterm --socket "$dev/control" list --details
```

Un socket explícito requiere un servicio en funcionamiento. Los atajos de escritorio para los iniciadores de agentes exclusivamente locales no están disponibles en este modo. Para mantener también separados las preferencias, los scripts de inicio y las disposiciones guardadas, establece `XDG_CONFIG_HOME` y `XDG_STATE_HOME` en directorios absolutos nuevos en **ambas** terminales antes de iniciar el servicio y la ventana. La shell sigue usando tu cuenta y archivos personales. Cuando termines, finaliza las sesiones de prueba y detén el servicio de prueba que se ejecuta en primer plano con **Ctrl+C** en la primera terminal.
