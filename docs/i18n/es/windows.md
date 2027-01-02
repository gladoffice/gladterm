# GladTerm en Windows

GladTerm para Windows es una nueva versión preliminar sin firmar. Las [versiones](https://github.com/gladoffice/gladterm/releases) posteriores a 1.0.0-alpha.0.dev.8 incluyen un instalador y un ZIP portátil para x64 y ARM64. Apenas se ha probado en equipos reales, así que ten otra terminal a mano.

GladTerm está hecho para Windows 11. El instalador también admite Windows 10 versión 1809 o posterior, que no se ha probado. Las pruebas automatizadas del servicio, la ventana y los paquetes se ejecutan en Windows Server de GitHub para x64 y en Windows 11 para ARM64, ambos sin tarjeta gráfica. Las pruebas del servicio usan PowerShell, cmd y Git Bash reales y sustitutos de Codex, Claude Code y los agentes ACP.

## Elegir un paquete

| Archivo | Uso |
| --- | --- |
| `gladterm-VERSION-windows-CPU-setup.exe` | Instalador |
| `gladterm-VERSION-windows-CPU.zip` | Carpeta portátil sin instalación |

Elige `x86_64` para procesadores x64 de Intel y AMD, o `aarch64` para ARM64, como los Snapdragon. En **Configuración → Sistema → Acerca de**, Windows indica el tuyo en **Tipo de sistema**. Ninguno de los paquetes necesita privilegios de administrador ni el entorno de ejecución de Visual C++.

Compara el hash de la descarga con el del archivo `.sha256` que la acompaña.

```powershell
Get-FileHash .\gladterm-*-setup.exe
```

Con la [CLI de GitHub](https://cli.github.com/) también puedes comprobar que el flujo de publicación de GladTerm creó el archivo. Indica el nombre de archivo exacto.

```powershell
gh attestation verify gladterm-VERSION-windows-x86_64-setup.exe --repo gladoffice/gladterm --signer-workflow gladoffice/gladterm/.github/workflows/preview.yml --source-ref refs/tags/vVERSION
```

## Abrir un instalador sin firmar

GladTerm todavía no tiene un certificado de firma de código. Por tanto, Microsoft Defender SmartScreen detiene el instalador tras una descarga desde el navegador y muestra **Windows protected your PC**, con un editor desconocido.

1. Compara primero el hash.
2. Elige **More info** y luego **Run anyway**.

SmartScreen cuenta por separado las descargas de cada archivo sin firmar; el aviso vuelve a aparecer en cada versión. Tu organización puede eliminar la opción **Run anyway**. **Smart App Control** de Windows 11 puede bloquear los programas sin firmar sin ofrecer una alternativa. Desactivarlo afecta a todo el equipo, así que no lo hagas solo por GladTerm.

Para el ZIP, abre las **Propiedades** del archivo descargado, selecciona **Desbloquear** y extráelo después. De lo contrario, Windows puede advertirte de cada programa que contiene. En PowerShell, `Unblock-File` hace lo mismo.

## Instalar

El instalador está en inglés o chino y copia GladTerm a `%LOCALAPPDATA%\Programs\GladTerm` para tu cuenta. Añade **GladTerm** al menú Inicio y ofrece dos opciones.

- **Add the gladterm command to PATH** está seleccionada. Abre otra terminal después. Las terminales nuevas de un GladTerm en ejecución también ven las variables modificadas, sin reiniciar su servicio.
- **Add "Open in GladTerm" to the menu of folders** no está seleccionada. En Windows 11, la entrada se encuentra en **Mostrar más opciones**.

La opción **Abrir con** del Explorador puede usar una instalación de GladTerm para cualquier archivo. No es la aplicación predeterminada de ningún tipo, salvo que [la elijas](guide/workspace.md#open-files-with-gladterm). El desinstalador elimina la entrada.

Para usar el ZIP, extrae su carpeta a un lugar en el que tengas permiso de escritura y abre `gladterm-start.exe`. `gladterm.exe` es la línea de comandos. La copia portátil utiliza los mismos ajustes y sesiones que una instalada. No se registra en **Abrir con**. Allí puedes elegir tú mismo `gladterm-start.exe`.

## Actualizar

Ejecuta el nuevo instalador sobre la versión anterior. Si el servicio de sesiones está en ejecución, el instalador pregunta qué hacer.

- **Keep all sessions running** es la opción por defecto. El instalador aparta los programas en uso con el sufijo `.exe.old-1` y pone los nuevos en su lugar. Las sesiones en ejecución y las ventanas abiertas siguen en la versión anterior. Para cambiar, [reinicia la ventana y el servicio](guide/README.md#restart-after-an-update). La siguiente actualización elimina los archivos que apartó, y ningún otro. Los archivos que apartó la 1.0.0-alpha.1 se quedan, porque no guardaba ningún registro. Bórralos cuando no quede ninguna ventana ni sesión antigua en ejecución. Tu propio `gladterm-ffmpeg.exe`, `7z.exe` o `7z.dll` también se queda, y el registro de instalación lo indica.
- **End all sessions** también finaliza los programas de las sesiones. Si alguna sesión no termina, no cambia ningún archivo. El instalador solo finaliza el servicio de la carpeta que actualiza. Si una copia portátil proporciona tus sesiones, estas continúan.
- **Cancel** no cambia nada.

El instalador pregunta antes de sustituir una versión más reciente. Una instalación silenciosa la reemplaza sin preguntar.

Ejecuta el instalador fuera de GladTerm si quieres finalizar las sesiones. De lo contrario, se finalizaría el propio instalador. Un agente que ejecuta el instalador no puede finalizarlas.

En el caso del ZIP, finaliza tus sesiones y cierra todas las ventanas. Abre PowerShell en la carpeta de GladTerm y ejecuta `.\gladterm.exe stop`. El ZIP no añade `gladterm` al PATH. Cierra PowerShell y sustituye la carpeta. Windows no reemplaza los programas en ejecución, de modo que no se puede actualizar esta copia solo con un reinicio.

## Desinstalar

Usa **Configuración → Aplicaciones → Aplicaciones instaladas**. Si hay sesiones en ejecución, el desinstalador pregunta antes de finalizarlas. Espera a que cierres las ventanas abiertas. Después pregunta si quieres eliminar también tus ajustes e historial. **No** es la opción por defecto y los conserva en `%APPDATA%\gladterm` y `%LOCALAPPDATA%\gladterm`. Los archivos que hayas añadido a la carpeta del programa siempre se conservan.

Una copia portátil no tiene desinstalador. Detén el servicio y borra su carpeta.

## Privilegios de administrador

GladTerm no se ejecuta como administrador. Sus ajustes, complementos y entorno pertenecen a tu cuenta, y todos tus programas pueden cambiarlos. Si inicias mediante **Ejecutar como administrador** o desde una terminal elevada, la ventana, el servicio y todos los comandos de `gladterm` excepto `--version` muestran un mensaje y terminan. Abre GladTerm desde el menú Inicio o haz doble clic en `gladterm-start.exe` del ZIP.

Para un comando que necesite privilegios de administrador, usa `sudo` en una pestaña. Windows 11 versión 24H2 y posteriores lo incluyen. Activa **Enable sudo** en **Settings → System → Advanced** y elige **In a new window**, que es el valor por defecto, o **Input closed**, que muestra la salida en la pestaña. Evita **Inline**, porque cualquier programa de tu cuenta que pueda escribir en esa pestaña podría entonces escribir también en el comando elevado.

```powershell
sudo netstat -ab
```

Si no tienes `sudo`, abre un PowerShell elevado en su propia ventana.

```powershell
Start-Process powershell -Verb RunAs
```

Un administrador que inicia sesión a través de la red, por ejemplo, mediante SSH, puede obtener estos privilegios de inmediato, sin ninguna pregunta. GladTerm se niega a funcionar también en ese caso. Inicia sesión con una cuenta sin privilegios de administrador.

GladTerm funciona normalmente si el Control de cuentas de usuario está desactivado (`EnableLUA` es 0), o si usas la cuenta integrada de administrador sin modo de aprobación de administrador (`FilterAdministratorToken`). En ese caso, todos los programas de la cuenta tienen los mismos privilegios, así que no hay nada que aislar entre ellos. GladTerm obtiene esta información de Windows y de los ajustes del equipo, que solo un administrador puede cambiar. Ninguna opción ni variable de entorno modifica este comportamiento.

Si inicias el instalador como administrador, no ofrece abrir GladTerm al terminar. Tampoco puede finalizar sesiones, como ocurre con el desinstalador. Ninguno de los dos modifica nada en ese caso, y ambos te piden que los inicies de forma normal.

## Instalar sin ventana

El instalador procede de [Inno Setup](https://jrsoftware.org/ishelp/topic_setupcmdline.htm) y admite sus opciones. Son útiles para los scripts.

| Opción | Efecto |
| --- | --- |
| `/VERYSILENT /SUPPRESSMSGBOXES` | No pregunta nada. Las sesiones siguen en ejecución |
| `/SESSIONS=end` | Finaliza todas las sesiones. [Como administrador](#administrator-rights), no cambia nada mientras se ejecuta el servicio y sale con código 7 |
| `/SESSIONS=cancel` | No cambia nada mientras se ejecuta el servicio y sale con código 7 |
| `/MERGETASKS=folder` | Añade la entrada del menú de carpetas. `!folder` la quita. `!path` quita la carpeta de PATH si la añadió el instalador. Una entrada tuya se queda, y también la de la 1.0.0-alpha.1, que no guardaba ninguna nota de ella |
| `/DIR="D:\GladTerm"` | Instala en otra carpeta |
| `/LOG="setup.log"` | Escribe un registro |

El desinstalador `unins000.exe` admite `/VERYSILENT /SUPPRESSMSGBOXES`. Cuando funciona sin ventana, nunca finaliza sesiones por su cuenta. Mientras GladTerm siga en ejecución, no cambia nada y sale con un error. Añade `/SESSIONS=end` para finalizar las sesiones. Las ventanas abiertas siguen impidiendo la desinstalación. `/DELETEDATA` también elimina los ajustes y el historial.

Una actualización conserva la carpeta y las opciones anteriores.

## Escritorio

Windows mueve, redimensiona y organiza la ventana. Pasa el puntero sobre el botón Maximizar de Windows 11 para elegir una disposición. Los atajos son los mismos que en Linux. AltGr escribe caracteres y Ctrl+Alt con otras teclas sigue siendo un atajo.

El Editor y Archivos respetan estas reglas de Windows:

- Archivos elimina enviando a la Papelera de reciclaje. En una unidad que no tiene papelera, como la mayoría de los dispositivos USB y las carpetas de red, rechaza la operación y no cambia nada.
- Se rechazan los nombres que Windows reserva o modifica, como `CON` o un nombre que termine en punto. Los archivos existentes con esos nombres o con rutas muy largas funcionan.
- Al guardar se conservan los permisos, atributos y otros flujos de un archivo. Si otro programa mantiene el archivo abierto, el guardado falla y se conserva el borrador.
- Las carpetas de red y los archivos que una unidad en la nube aún no ha descargado no reciben automáticamente miniaturas ni detalles.
- Archivos oculta el modo, el propietario y el grupo, que Windows no tiene.
- Windows no permite que ningún programa normal, incluido GladTerm, suelte archivos sobre un programa que se ejecuta como administrador.
- Cuando arrastras archivos sobre un programa que no responde, GladTerm también puede detenerse hasta que ese programa responda o termine. Windows espera su respuesta.

Faltan estos comandos. Los menús y la paleta de comandos los omiten:

- Capturas de una zona y captura con desplazamiento. Pulsa Win+Shift+S y pega la imagen. `gladterm screenshot pane` y `window` funcionan.
- El selector de color del escritorio y la selección primaria.
- `--env` para un panel nuevo. Define la variable en el shell.

Archivos y Git ejecutan Git en la carpeta que abres. Abre solo carpetas en las que confíes.

GladTerm usa el cliente OpenSSH de Windows para los hosts remotos. No puede redirigir a un socket privado, por lo que el túnel usa una dirección y un puerto aleatorios a los que solo puede acceder este equipo. Los programas de otros usuarios que hayan iniciado sesión en el mismo equipo podrían conectarse al túnel mientras la ventana esté abierta. No uses hosts remotos en un equipo que compartas simultáneamente con otros usuarios.

## Shells

Una nueva terminal inicia el primero que exista de estos programas: PowerShell 7, Windows PowerShell, cmd. Una ruta absoluta de un programa en la variable de usuario `SHELL` tiene prioridad. GladTerm también detecta Bash de Git para Windows y las distribuciones de WSL.

GladTerm añade marcas al prompt del shell de ambas versiones de PowerShell. Indican el comienzo y el final de un comando, su código de salida y la carpeta actual. Tu perfil se ejecuta primero y el prompt del shell sigue igual. Las marcas necesitan PSReadLine, que ambos cargan por defecto. En los demás shells, los comandos funcionan sin códigos de salida. Para desactivar las marcas en pestañas nuevas, desmarca **Ajustes → Terminal → Marcar los prompts y comandos en las shells**. PowerShell sigue indicando la carpeta actual.

Windows no tiene grupo de procesos en primer plano. GladTerm considera que el último programa que inició un shell es el que está en primer plano. No se cuentan los programas que tienen sus propias ventanas.

## Final de una terminal

Una terminal agrupa todos los programas que se ejecutan en ella. Cuando la cierras, GladTerm los finaliza, incluso un servidor sin consola. Los programas que muestran una ventana y los que ellos hayan iniciado permanecen abiertos, porque pueden contener trabajo sin guardar. Lo mismo se aplica a lo que haya abierto Codex o un agente ACP al salir del agente. Si su programa auxiliar falla o es terminado, el programa que inició ese auxiliar termina de inmediato. Otros programas del agente pueden seguir en ejecución hasta que cierres la terminal. Si el shell termina por sí solo, los programas que no usan su consola siguen en ejecución.

`gladterm terminal signal` reconoce `interrupt`, `terminate` y `kill`. Windows no tiene equivalente para las otras señales.

## Detener el servicio

El servicio mantiene tus terminales después de cerrar la última ventana. El instalador puede [actualizar GladTerm](#update) mientras sigue en ejecución. Finaliza tus sesiones y detén el servicio solo antes de sustituir archivos a mano, como en el caso del ZIP.

```powershell
gladterm list
gladterm stop
```

En el caso del ZIP, abre PowerShell en la carpeta de GladTerm y escribe `.\gladterm.exe` en lugar de `gladterm`.

`stop` se niega a actuar mientras existan sesiones. Reiniciar o cerrar la sesión de usuario termina el servicio y sus terminales. Si un archivo, un borrador o los ajustes tienen cambios sin guardar, Windows muestra primero que GladTerm todavía los tiene. Una operación de archivos en curso hace lo mismo hasta que termina. Vuelve atrás para responder a las preguntas y cierra sesión de nuevo. Si cierras sesión de todos modos, los cambios se pierden. Un reinicio forzado, por ejemplo para una actualización nocturna, no pregunta a ningún programa, así que se pueden perder el texto sin guardar y la última disposición.

## Dónde están los archivos

| Archivos | Ubicación |
| --- | --- |
| Ajustes, atajos, complementos, `startup.lua` | `%APPDATA%\gladterm\` |
| Sockets de control y eventos del chat | `%LOCALAPPDATA%\gladterm\run\` |
| Fallos del servicio | `%LOCALAPPDATA%\gladterm\crash.log` |
| Fallos, errores y avisos del escritorio | `desktop.log` en el directorio de los sockets de control |

Si el servicio falla, `crash.log` recibe una línea con la versión, la hora, la ubicación en el código fuente y un mensaje fijo. Nunca contiene texto de una terminal, una sesión ni una línea de comandos, y vuelve a empezar al superar los 64 KB. Windows registra los fallos ajenos al código de GladTerm en el Visor de eventos, bajo **Registros de Windows → Aplicación**.

Los errores y avisos de la aplicación de escritorio van a `desktop.log`, en el directorio de los sockets de control. El archivo permanece en tu equipo. Puede contener rutas de tus archivos, así que léelo antes de enviárselo a alguien.

La primera notificación añade el nombre GladTerm bajo `HKEY_CURRENT_USER\Software\Classes\AppUserModelId`. Windows lo necesita para mostrar notificaciones.

Una ruta absoluta en `XDG_CONFIG_HOME` o `XDG_RUNTIME_DIR` sustituye al primer o segundo directorio, respectivamente. `crash.log` se encuentra entonces en `$XDG_RUNTIME_DIR\gladterm\`. Windows limita las rutas de los sockets a 107 bytes.

Los sockets de control son sockets Unix, como en los demás sistemas. El directorio solo da acceso a tu cuenta y los sockets heredan ese permiso. GladTerm [no se ejecuta como administrador](#administrator-rights).

## Programas de npm

npm instala programas como Claude Code y Codex con un lanzador `.cmd`. GladTerm lee el lanzador e inicia Node con su script directamente. Cualquier otro archivo por lotes se ejecuta mediante cmd, que no puede recibir todos los argumentos de forma literal. GladTerm se niega a pasarle comillas, signos de porcentaje o caracteres de control.

## Limitaciones

- El chat dentro de una terminal de un shell en ejecución funciona solo con agentes ACP. Para una nueva pestaña con chat, usa `gladterm claude` o `gladterm codex`, o haz clic en **OpenCode** en el menú **+**.
- Los programas abiertos por una terminal con otro usuario o con más privilegios no terminan junto con ella.
- El Símbolo del sistema y Git Bash no indican a GladTerm si se está ejecutando un comando integrado, como `copy`. Por tanto, GladTerm pregunta antes de cerrarlos si has escrito algo. Lo mismo ocurre con PowerShell sin PSReadLine. Con PowerShell y PSReadLine, GladTerm solo pregunta mientras se ejecuta un comando.
- GladTerm no puede detectar que un programa está leyendo una contraseña sin mostrarla. En ese caso, un [lector de pantalla](guide/terminal.md#use-a-screen-reader) sigue recibiendo el texto de la terminal, aunque no los caracteres ocultos.
- Las sesiones nuevas usan el motor libghostty. Nadie lo ha usado aún en Windows, y sus desarrolladores no prueban esta compilación para ARM64. **Ajustes → Terminal → Motor de la terminal** también ofrece Alacritty.
