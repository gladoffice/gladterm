# Acceso desde el escritorio y el móvil

[Guía](README.md) · [Cesión de sesiones](workspace.md#reattach-and-restore) · [Solución de problemas](troubleshooting.md)

El **host** ejecuta el servicio, el motor de terminal, el shell y los programas. El **escritorio** dibuja la ventana y gestiona el portapapeles, los métodos de entrada, los adaptadores de Chat y los borradores locales. Ambos pueden ejecutarse en el mismo ordenador. Para usarlo desde un escritorio remoto, ejecuta versiones idénticas de GladTerm en dos ordenadores de confianza. El host puede funcionar sin interfaz gráfica.

El host necesita Linux o macOS. El escritorio puede funcionar en Linux, macOS o Windows. Nuestras pruebas automatizadas conectan un escritorio Linux a un host Linux. En macOS inician el servicio por SSH, pero la ventana se ejecuta en el mismo Mac. No cubren una conexión SSH desde un escritorio macOS o Windows, ni desde otro ordenador a un host macOS. Antes de conectarte desde Windows, lee lo relativo a los [ordenadores compartidos](../windows.md#desktop). En un host Mac, un servicio que inicies por SSH [no puede usar el llavero de inicio de sesión](../macos.md#limitations).

**Trata el socket de control como un acceso a tu shell.** Quien tenga acceso a él puede leer pantallas, iniciar programas y eliminar sesiones, aunque las controle otra persona. Mantén el socket y todos los puntos de acceso de reenvío en directorios privados. Usa tu propia cuenta de confianza a través de SSH.

## Conectarte desde el escritorio

1. En el host, ejecuta `gladterm list`. Si no hay servicio, `gladterm open --detach` inicia un shell sin abrir ninguna ventana. Comprueba que el host mantiene el servicio en ejecución después de que cierres sesión.
2. En el entorno del host desde el que se inició el servicio, imprime la ruta de socket predeterminada. Si has iniciado un servicio personalizado, usa su ruta absoluta real.

   ```bash
   printf '%s/gladterm-%s/control\n' "${XDG_RUNTIME_DIR:-/tmp}" "$(id -u)"
   ```

   Un [host macOS](../macos.md#where-files-are) usa otro directorio.

   ```bash
   printf '%s/gladterm-%s/control\n' "${XDG_RUNTIME_DIR:-$(getconf DARWIN_USER_DIR)}" "$(id -u)"
   ```

3. En el escritorio, verifica la identidad del host con una huella digital de confianza y configura el acceso no interactivo mediante clave con OpenSSH. Usa un alias de `~/.ssh/config` para puertos personalizados, identidades o hosts de salto. El servidor debe permitir el reenvío de sockets Unix (StreamLocal).
4. Pulsa **Ctrl+Shift+H** en GladTerm. Introduce el alias SSH o `user@host` y pega la ruta del socket del host. La propuesta predeterminada utiliza tu ID de usuario del escritorio, que puede ser distinto. Elige **Guardar y conectar**.
5. En Sesiones, selecciona una fila y pulsa **Intro** para conectarte o **W** para observar. **Nueva shell** inicia un programa en ese host. Las sesiones que ya tiene bajo control otro cliente se abren en modo de solo lectura.

Las pestañas locales y remotas pueden compartir una ventana. Comprueba el destino SSH en el título de la pestaña antes de escribir. **Ctrl+Shift+T** abre un shell en el host activo. **Ctrl+Shift+O** enumera las sesiones de ese host. Para volver, abre Hosts y elige **Sesiones** junto a **Este equipo** o **Socket de inicio**.

- En el modo de observación, el cliente que tiene el control establece el tamaño de la cuadrícula y la posición de desplazamiento. Puedes copiar texto. Pide a quien tiene el control que pulse **Ceder control** y elige **Tomar el control**. Al cambiar de cliente controlador, una interfaz de texto puede cambiar de tamaño y volver a dibujarse. Una pestaña de observación deja independientes las demás sesiones y los shells nuevos.
- Los shells usan las rutas del host. Archivos, Editor, Git y los borradores de Chat sin enviar permanecen en el escritorio. Para leer un archivo del host, [míralo allí](#look-at-files-on-the-host). Para trabajar con archivos remotos, [monta un proyecto en el escritorio](#open-a-mounted-remote-folder). Para usar el [chat estructurado](../remote.md#pick-up-a-running-claude-code-or-codex-session), inicia una sesión gestionada de Claude Code o Codex en el host y usa el selector de hosts del escritorio.
- Una ventana comparte su conexión SSH entre las pestañas de ese destino. Desvincular la última pestaña libera el túnel, salvo que **Sesiones** siga mostrando ese host. Cierra Sesiones o cámbialo a otro host. Después de una desconexión, usa **F5** o **Volver a conectar** en el panel desconectado. Comprueba la pantalla antes de continuar. Nunca se reenvían las entradas en cola.
- `hosts.json` en el [directorio de configuración del escritorio](configuration.md) almacena los destinos y las rutas de socket. OpenSSH gestiona las claves y la confianza. **Olvidar** elimina el perfil, sin interrumpir las conexiones activas. Desconecta ese host en todas las ventanas antes de cambiar su socket.

## Consultar archivos en el host

**Archivos en el host** muestra el proyecto de una terminal SSH sin montarlo. También permite editar sus archivos de texto. Elígelo en el menú de la pestaña de la terminal o en la paleta de comandos (**Ctrl+Shift+P**). Su título indica el host.

- Selecciona una carpeta para abrirla, o un archivo para leerlo. En la lista, **Ctrl+C** copia la ruta en el host.
- Un texto de hasta 4 MiB se muestra entero. Su comienzo aparece primero, y la barra inferior indica cuánto del resto ha llegado. De un texto más largo ves los primeros 256 KiB, marcados como vista previa parcial.
- Las imágenes de hasta 8 MiB se abren con los mismos controles de zoom que en el Editor. En un dibujo SVG, los botones **Texto** e **Imagen** cambian entre su código fuente y la imagen. Los archivos de este equipo que nombre un dibujo no se cargan. Los demás archivos no tienen vista previa.
- El texto tiene colores, números de línea y plegado como en el Editor. **Tab** mueve el teclado al texto y **Esc** vuelve atrás. **Ctrl+C** copia lo seleccionado. **Ctrl+F** busca texto y **F3** va a la siguiente coincidencia. Si los caracteres se ven mal, elige otra codificación encima del texto. **F5** vuelve a la detectada.
- Puedes editar un texto que se muestre entero. **Ctrl+S** o **Guardar** lo escribe de nuevo con sus finales de línea y su codificación, y **Descartar** vuelve a leer el archivo. La barra inferior indica **Solo lectura** para todo lo demás: una vista previa parcial, una imagen, un texto cuya codificación no puede reproducir los mismos bytes, y un archivo que no es tuyo, está protegido contra escritura o tiene enlaces duros.
- La lupa o la tecla de **Buscar archivos** (**Ctrl+Alt+F**, mientras esta vista tiene el teclado) busca un texto en los archivos de la carpeta abierta. El host hace la búsqueda y envía solo las líneas que coinciden. Las flechas eligen una línea, y **Enter** o un clic abre allí su archivo. Si ese archivo ya está abierto, la línea se busca en el texto en pantalla, con tus cambios. Los botones bajo el campo son los mismos que en la búsqueda local: solo nombres de archivos y carpetas, mayúsculas y minúsculas, palabras completas, expresiones regulares, archivos ocultos y archivos ignorados. Los enlaces y otros sistemas de archivos quedan fuera. Las reglas de `.gitignore`, `.ignore` y `.git/info/exclude` cuentan si están en la carpeta abierta. Los archivos de reglas de niveles superiores, los enlaces a archivos de reglas y las reglas globales de Git no cuentan. Si no se puede leer un archivo de reglas, la búsqueda continúa sin él y lo cuenta como omitido.
- Una búsqueda muestra como máximo 2000 coincidencias y termina a los 60 segundos. La vista avisa si pueden faltar coincidencias. **F5** y volver a la vista repiten la búsqueda. Escribir otra cosa, pulsar **Esc** u ocultar la vista la terminan también en el host. Lee los archivos tal como están en el disco, sin índice, y no puede reemplazar texto.
- Haz **Ctrl+clic** en una ubicación como `src/main.rs:12:4` o `/srv/shop/main.rs:12` en la terminal SSH para abrir ese archivo del host en esa línea. Una ruta relativa parte de la carpeta actual del shell, no de la de un programa que se ejecute en él. Si el archivo está fuera del proyecto, la vista pasa a la carpeta del archivo. Los enlaces no se siguen y las rutas con `~` no se reconocen. Tampoco se reconoce el final de una ruta que contenga corchetes, paréntesis o comillas, como `src/[id]/page.tsx:3`. GladTerm solo consulta al host cuando haces clic.
- **Esc** primero detiene lo que aún se está cargando; después cierra la barra de búsqueda, sale del texto y lo cierra.
- Un archivo que llega por una conexión lenta puede retrasar un poco los caracteres que escribes. **Esc** o cerrar la vista lo detienen.
- **Cambios** e **Historial**, encima de la lista, muestran el Git de la carpeta abierta en el host. Elige un archivo para ver qué ha cambiado en él desde el último commit, esté preparado o no, o un commit para ver su parche. Un archivo nuevo se abre como texto. Un parche de más de 256 KiB se marca como vista previa parcial. El historial muestra hasta 10 000 commits. Las horas corresponden a la zona horaria del host.
- Aquí Git solo lee, aunque los archivos de texto se pueden editar. Necesita la versión 2.26 o posterior y se ejecuta en el host sin los programas, hooks y filtros que un repositorio puede indicar, y sin red. Para preparar archivos, hacer commit o cambiar de rama, usa Git en la terminal. Un repositorio con filtros propios solo muestra su historial.
- **Carpeta superior** o **Backspace** salen del proyecto. Los enlaces se muestran pero nunca se siguen, para que nada lleve fuera de la carpeta abierta sin que te des cuenta.
- La lista no sigue los cambios. Pulsa **F5** para volver a leerla. Una vista oculta no carga nada y vuelve a leer cuando regresas a ella. Tras un corte, lo que has leído se conserva, y **F5** además vuelve a conectar.
- Si otra carpeta ocupa el lugar de la abierta, la vista indica que la carpeta ya no existe. **F5** abre la nueva.
- Una carpeta muestra como máximo 10 000 nombres, y la vista avisa si faltan algunos. Si el disco del host no responde en diez segundos, la vista lo dice. Las terminales siguen funcionando.
- El host necesita un GladTerm que tenga esta función, y su servicio debe haberse iniciado con él. De lo contrario, la vista te pide que actualices. Los hosts Windows aún no son compatibles.
- Una ventana tiene una sola vista de este tipo por host y no la restaura. Al cerrar la última terminal del host, la vista permanece y conserva la conexión SSH. Los teléfonos y los [dispositivos emparejados](../remote.md#pair-without-ssh) no pueden leer archivos.

**El texto sin guardar se conserva hasta que decidas.** Abrir otro archivo, ir a la **Carpeta superior**, cerrar la vista o la ventana y reiniciar piden confirmación antes. Ocultar la vista conserva el texto, y un corte también. Nada de lo que llega del host lo sustituye.

**Si el archivo cambió en el host,** al guardar no se escribe nada. Lo mismo ocurre si otro archivo o carpeta ha ocupado su lugar, incluso con el mismo texto. Tu texto se conserva. **Copiar** lo pone entero en el portapapeles, y **Recargar** muestra en su lugar el archivo del host. Igual que con el Editor, otro programa aún puede escribir o mover una carpeta en el instante entre la última comprobación y la sustitución.

**Si la conexión se corta mientras se guarda,** el archivo tiene el texto anterior o el nuevo completo. Si la vista no puede saber cuál, lo indica. Pulsa **F5** para volver a conectar y comprobarlo. Mientras el host aún pueda guardar el texto, la vista te pide que lo intentes de nuevo en un momento. GladTerm nunca guarda por segunda vez por sí solo.

## Abrir una carpeta remota montada

Archivos puede abrir un montaje **SSHFS** existente o una carpeta **GVfs SFTP** disponible como una ruta de Linux. El escritorio gestiona la autenticación y el acceso. El montaje es distinto de [Archivos en el host](#look-at-files-on-the-host), que no necesita ninguno. El ordenador remoto necesita un servidor SFTP y puede funcionar sin GladTerm.

1. En Archivos de GNOME, conéctate a `sftp://myhost/` y abre tu proyecto. Como alternativa, si tienes SSHFS instalado, monta un proyecto de confianza en una carpeta local vacía. Sustituye el alias y la ruta remota. Este ejemplo empieza en modo de solo lectura.

   ```bash
   mkdir "$HOME/work-project"
   sshfs -o ro myhost:/srv/project "$HOME/work-project"
   ```

2. En GladTerm, abre **Archivos** con **Ctrl+Shift+B**. Haz clic en la ruta y elige una ubicación en **Carpetas remotas montadas**. GladTerm enumera los montajes actuales al abrir el menú. Si falta la carpeta, escribe su ruta de montaje local directamente. La carpeta se mantiene fija cuando cambias de terminal.
3. Pulsa **Ctrl+Alt+F** para [buscar en el proyecto](workspace.md#search-a-project). Comprueba la carpeta, sobre todo si tienes varios paneles de Archivos. Pulsa **Alt+1** para buscar solo nombres. Pulsa **Intro** sobre un resultado para abrirlo. Empieza dentro del montaje, porque una búsqueda desde su carpeta superior omite otros sistemas de archivos.
4. Selecciona un archivo para abrirlo en el Editor. Para guardar cambios, monta la carpeta con acceso de escritura (omite `-o ro` al montar). La cuenta y el sistema de archivos deben permitir la sustitución segura, incluida la creación y el cambio de nombre de un archivo temporal. Si falla el guardado, mantén abierto el borrador y copia tus cambios antes de desconectarte.
5. Guarda tus cambios, cambia Archivos a una carpeta local y cierra los documentos del montaje. Expulsa la ubicación en Archivos de GNOME o desmonta el ejemplo de SSHFS en el escritorio.

   ```bash
   fusermount3 -u "$HOME/work-project"
   ```

Mientras el servidor no responde, todo lo que necesita la carpeta espera y continúa cuando el servidor vuelve a responder. Las terminales y los archivos locales siguen funcionando. En Linux, cada acción en espera puede ocupar un hilo en segundo plano, y GladTerm añade más según haga falta. Pasadas las 64 acciones en espera, cada una de las siguientes puede detener las terminales unos segundos. Una terminal que no recibe respuesta en cuatro segundos se desconecta. Su programa sigue ejecutándose, y **F5** vuelve a conectar. Los hilos que GladTerm añade durante una espera así o un trabajo largo quedan inactivos hasta que lo cierres.

La búsqueda de contenido lee los archivos a través del montaje. Limita la búsqueda a una carpeta más concreta y usa un patrón de nombres de archivo para reducir las transferencias. Leer muchos archivos pequeños puede ser especialmente lento en conexiones de latencia elevada. Un [índice de nombres de archivo](index.md) puede agilizar búsquedas repetidas por nombre, pero no guarda en caché el contenido de los archivos.

Si otro programa añade un archivo en el servidor, puede que el montaje siga mostrando la lista anterior. Espera a que se actualice la caché y pulsa **F5** en la búsqueda de proyectos.

## Usar una configuración SSH existente desde el shell

En el escritorio, sustituye los valores de ejemplo por el socket real del host y el alias SSH. Mantén este comando en ejecución.

```bash
local_dir=$(mktemp -d)
printf '%s\n' "$local_dir/host"
remote=/run/user/1000/gladterm-1000/control
ssh -NTC -oClearAllForwardings=no -L "$local_dir/host:$remote" myhost
```

En una segunda terminal del escritorio, asigna a `sock` la ruta **local** impresa. Verifica la conexión con `list`. El último comando reabre la última ventana de ese servicio o inicia un shell en el host. Usa `attach ID` para conectarte a una sesión específica. Si usas `open --cd`, indica un directorio absoluto del host.

```bash
sock=/tmp/REPLACE_WITH_PRINTED_DIRECTORY/host
gladterm --socket "$sock" list
gladterm --socket "$sock"
```

Si se indica `--socket` de forma explícita, nunca se inicia un servicio de sustitución. Al terminar, cierra el proceso de reenvío. Para más información, consulta la [guía de SSH](../remote.md).

## Consultar una sesión desde un teléfono

Las aplicaciones auxiliares de [Android](../../mobile/README.md) e [iOS](../../mobile/ios/README.md) usan el idioma del dispositivo. Los pasos siguientes se refieren a los controles en inglés. Usa un host al que puedas acceder mediante tu red local o VPN, con inicio de sesión OpenSSH con clave pública, una clave Ed25519 de host y GladTerm instalado. La línea de autorización [encuentra las instalaciones habituales](../../mobile/README.md#connect-over-ssh). Comprueba que `gladterm --help` incluye `mobile`.

1. En el teléfono, abre **Device public key** (clave pública del dispositivo). Elige **Read only** (solo lectura) o **Allow control** (permitir el control) y, después, **Copy authorization line** (copiar línea de autorización).
2. Añade esa **línea completa**, incluidas sus restricciones y el comando forzado, a `~/.ssh/authorized_keys` del usuario del host. Conserva las demás claves. Una clave sin restricciones puede conceder acceso SSH normal. Para cambiar el permiso, sustituye la línea anterior de esa clave. Mantén la clave privada en el teléfono.
3. Elige **Add host** (añadir host), introduce la dirección, el usuario y el puerto, y pulsa **Check fingerprint** (comprobar la huella). En una terminal de confianza del host, ejecuta `ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub`. Compara la huella SHA256 completa. Solo si coincide, pulsa **Confirm and connect** (confirmar y conectar).
4. Selecciona una sesión para observar su zona visible actual de texto sin formato. Arrastra para desplazarte y mantén pulsado para copiar. Si la clave permite el control, cédelo primero desde el escritorio y pulsa **Take control** (tomar el control). Usa las teclas de flecha o **Tab** para moverte por un menú. Envía texto, comprueba la pantalla y usa el botón independiente **Enter** (Intro) cuando lo necesites. Algunos programas reaccionan a cada pulsación. Pulsa **Release** (ceder control) para devolverlo.

El acceso de solo lectura abarca todas las sesiones GladTerm de esta cuenta, incluido el texto sensible que esté a la vista. Quien tenga el control puede ejecutar comandos mediante un shell existente. El teléfono no puede crear ni eliminar sesiones, cambiar el tamaño de la terminal, abrir Chat ni recibir notificaciones en segundo plano. Pasar la aplicación a segundo plano desconecta la sesión y elimina el texto no enviado. Si la conexión se corta mientras la aplicación está abierta, una línea enviada que no recibió respuesta se conserva como **Delivery unknown** (entrega sin confirmar), o como **Not sent** (no enviada) si la terminal no la aceptó. Al reconectarte, comprueba la pantalla antes de enviar nada otra vez. Si pierdes el teléfono, revoca su clave en cada host y termina sus conexiones SSH activas.
