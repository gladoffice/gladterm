# GladTerm Daily en Linux

Usa **GladTerm Daily** para tus sesiones de trabajo mientras vuelves a compilar y probar
`./gladterm` con la misma cuenta. Daily es una copia local de una compilación que tú eliges.
Solo se actualiza al reinstalarla.

## Instalar e iniciar

Con un [archivo de versión preliminar para Linux](linux-release.md#install-a-preview-archive) verificado, ejecuta `./scripts/install.sh --daily` desde el directorio extraído y después `~/.local/bin/gladterm-daily`. Así se instala la versión preliminar en el perfil Daily.

Para instalar desde el código fuente, compila ambas partes desde la misma copia del repositorio. Consulta la
[guía de escritorio](../native-ui/README.md) para conocer las herramientas de compilación y dependencias.

```bash
cargo build --release --locked
./native-ui/build.sh
./scripts/install.sh --daily
~/.local/bin/gladterm-daily
```

Abre **GladTerm Daily** para recuperar tu última ventana.
El primer inicio abre un terminal. Elige los [ajustes de inicio](guide/configuration.md#startup) por separado para cada instalación. Haz clic con el botón derecho en el
iniciador y elige **New terminal window** para abrir un shell nuevo sin modificar la disposición guardada. También puedes
usar estos comandos si `~/.local/bin` está en tu `PATH`.

| Lo que quieres hacer | Daily | Copia de desarrollo del repositorio |
|---|---|---|
| Recuperar la última ventana | `gladterm-daily` | `./gladterm` |
| Iniciar un shell | `gladterm-daily open` | `./gladterm open` |
| Comprobar las sesiones | `gladterm-daily list` | `./gladterm list` |
| Abrir archivos en Editor | `gladterm-daily edit FILE...` | `./gladterm edit FILE...` |
| Volver a conectarte a la sesión 1 | `gladterm-daily attach 1` | `./gladterm attach 1` |
| Encontrar ventanas de escritorio | `gladterm-daily cli list-windows` | `./gladterm cli list-windows` |

El gestor de archivos muestra **GladTerm Daily** como un programa independiente en **Abrir con**. Los archivos que abras con él se abren en una ventana de Daily.

Los números de sesión pertenecen a un único servicio. Comprueba el comando y la lista de sesiones
antes de cerrar una sesión. La instalación habitual de `gladterm` comparte el
perfil de desarrollo con `./gladterm`. En los ejemplos de ayuda, sustituye
`gladterm` por `gladterm-daily` cuando quieras dirigirte a Daily.

Para distinguir una ventana de Daily en el selector de ventanas del escritorio, ejecuta
`gladterm-daily cli set-window-title "Daily"` en su shell.

Para ver qué compilación usa cada uno, compara `gladterm-daily --version` con
`./gladterm --version`. Las compilaciones a partir de una copia de un repositorio Git incluyen el commit. Los cambios sin confirmar
no se indican. Es posible que un servicio en ejecución sea anterior a los archivos instalados.

En un shell local Bash o Zsh nuevo de Daily con los valores predeterminados, escribe `claude` o `codex` sin argumentos. Primero aparece la interfaz original. Pulsa **F6** para cambiar a Chat en el mismo panel. Vuelve a pulsar **F6** para regresar a Terminal y sal del agente de forma normal para volver al mismo shell. Si el agente sale mientras Chat está abierto, la entrada de texto se pausa y tu borrador permanece en la pestaña. Haz clic en el terminal para continuar.

Si **Nueva sesión de Codex** muestra respuestas con formato, pero al escribir `codex` aparece una copia del terminal en Chat, ejecuta `type codex` en un shell nuevo con los valores predeterminados. El [atajo del shell](agents.md#bash-and-zsh-shortcuts) debería ser una función. Después de una actualización, un servicio más antiguo puede seguir iniciando shells sin el atajo. [Actualiza el servicio](#update-or-remove) cuando puedas cerrar tus sesiones. Mientras tanto, **Nueva sesión de Codex** inicia una conversación gestionada independiente.

Al escribir `opencode` se abre [su TUI con Chat](agents.md#opencode-in-chat). Para otros programas ACP reconocidos, haz clic con el botón derecho en la pestaña y elige **Nueva conversación ACP** para abrir una conversación independiente en otra pestaña. Para iniciar ACP directamente en el shell actual, ejecuta `gladterm-daily inline opencode --acp`. Elige **Salir de ACP** con un borrador vacío cuando el agente esté inactivo.

Los alias y las funciones existentes tienen prioridad para Claude Code y Codex. Las opciones de Codex compatibles conservan Chat estructurado. Los subcomandos, otros argumentos, las tuberías, la redirección y los comandos de inicio explícitos omiten la integración automática. Daily deja intactos tus archivos de inicio personales. Los shells existentes conservan sus definiciones actuales. Para los alias, el uso directo de la CLI, la configuración manual y la desactivación, consulta [Atajos de Bash y Zsh](agents.md#bash-and-zsh-shortcuts).

## Qué se mantiene separado

| Archivos de Daily | Ubicación predeterminada |
|---|---|
| Binarios y programas auxiliares | `~/.local/lib/gladterm-daily/` |
| Entrada del menú | `~/.local/share/applications/gladterm-daily.desktop` |
| Ajustes, claves, hosts, complementos, `startup.lua`, `window.lua` | `~/.config/gladterm-daily/` |
| Última disposición de la ventana | `~/.local/state/gladterm-daily/last-window.json` |
| Últimos datos de búsqueda introducidos | `~/.local/state/gladterm-daily/search.json` |
| Sockets de control de sesiones y escritorio | `$XDG_RUNTIME_DIR/gladterm-daily-<uid>/` |

La entrada del menú y el icono respetan `XDG_DATA_HOME`. La configuración y el estado respetan
las rutas absolutas de `XDG_CONFIG_HOME` y `XDG_STATE_HOME`. El directorio base de ejecución utiliza
`/tmp` por defecto cuando `XDG_RUNTIME_DIR` no está definido.

GladTerm elige su perfil a partir del directorio del ejecutable real.
Conserva intacto el nombre del directorio instalado. Daily empieza con sus propios valores predeterminados.
Para reutilizar una personalización, copia solo los archivos de confianza en su directorio de configuración.
Usa `gladterm-daily` para los [complementos](worker.md) y la [automatización](automation.md),
incluidos Lua y MCP. Incluso dentro de un shell de Daily, `./gladterm` en la copia del repositorio
sigue dirigiéndose al perfil de desarrollo. Para automatizar entre perfiles, selecciona una
ventana explícitamente con `--window ID` a partir de la lista de ventanas del perfil de destino.

Los shells y programas conservan tu directorio personal y entorno XDG habituales. Ambos perfiles
se ejecutan con tu cuenta y pueden acceder a los mismos proyectos, la misma configuración del shell y los mismos inicios de sesión de CLI.
Las [personalizaciones explícitas de inicio](startup.md) siguen aplicándose al servicio que las hereda.
Un `--socket` explícito elige el servicio independientemente del perfil
del escritorio. Para el [acceso remoto](remote.md), usa el socket real del host.
Para encontrar la ruta del socket de Daily, ejecuta esto en ese host, en el entorno del servicio.

```bash
printf '%s/gladterm-daily-%s/control\n' "${XDG_RUNTIME_DIR:-/tmp}" "$(id -u)"
```

Para compartir temporalmente en la red local, pulsa **Ctrl+Shift+H** dentro de Daily y sigue [Emparejar sin SSH](remote.md#pair-without-ssh). Para acceder repetidamente por SSH, la [aplicación móvil complementaria](../mobile/README.md) genera un comando restringido
para el perfil estándar de forma predeterminada. Para emparejar un teléfono con Daily, cambia únicamente
el ejecutable de ese comando a `~/.local/bin/gladterm-daily` en el host.
Mantén las restricciones, el argumento `mobile` y el permiso elegido. Comprueba que el
inicio de sesión por SSH utiliza el mismo directorio de ejecución que Daily.

## Actualizar o eliminar

Para actualizar, repite la instalación de Daily con la compilación nueva. Conserva el directorio extraído anterior o la copia compilada del repositorio para poder volver a la versión anterior. Las ventanas y sesiones existentes
siguen ejecutando sus versiones actuales. Para cambiar también el servicio, termina tu trabajo,
cierra las sesiones de Daily que ya no necesites y sal de sus ventanas. Comprueba
`gladterm-daily list` y ejecuta `gladterm-daily stop`. Se niega a detenerse
mientras queden sesiones. El siguiente inicio de `gladterm-daily` arranca la compilación instalada.

Para eliminar la copia, detén primero el servicio inactivo y luego ejecuta
`./scripts/install.sh --daily --uninstall`. Esto elimina los archivos instalados,
el comando, la entrada del menú y el icono. Deja intactos los ajustes, complementos, disposiciones y procesos
en ejecución.

Para recuperar la versión anterior después de desinstalar, ejecuta `./scripts/install.sh --daily` desde el directorio anterior guardado. Usa las rutas de configuración y estado de Daily que figuran arriba para hacer o restaurar copias de seguridad.

Para probar ambas compilaciones juntas sin tocar tus propias sesiones, ejecuta
`native-ui/tests/run.sh native-ui/tests/daily_install.py` después de compilar.
Utiliza un directorio personal temporal y una pantalla X privada.
