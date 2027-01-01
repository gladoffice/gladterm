# Ejecutar sesiones en el host y controlarlas desde tu escritorio

| Objetivo | Usa | Requisitos |
|---|---|---|
| Observar rápidamente una terminal o escribir en ella desde la misma red | [Wi-Fi / LAN](#pair-without-ssh) | Dos dispositivos que puedan comunicarse y una invitación privada. No necesita SSH, VPN ni una cuenta en la nube. |
| Usar el mismo visor temporal a través de distintas redes | [Cloudflare Tunnel](#use-your-own-cloudflare-tunnel) | Tu propio túnel, nombre de host y conector. |
| Usar pestañas remotas completas, el chat estructurado o conectarse repetidamente desde el escritorio | [SSH](#full-desktop-tabs-over-ssh) | Un servidor SSH accesible y la misma versión de GladTerm en ambos ordenadores. |

El archivo comprimido de Linux incluye los dos extremos de escritorio. La [aplicación móvil](../mobile/README.md) es una versión preliminar independiente.

## Emparejar sin SSH

Usa esta opción para echar un vistazo rápido a una terminal en ejecución o para una cesión breve del control. Necesitas un GladTerm de escritorio local en Linux y una compilación de la misma versión para móvil o escritorio. El uso compartido está desactivado de forma predeterminada. En una LAN no necesitas una cuenta ni acceso a Internet.

1. Abre una shell en el host. Para ceder el control, selecciona primero la pestaña correspondiente, pulsa **Ctrl+Shift+O** y elige **Ceder control**. Puedes mantener otra ventana abierta para gestionar el uso compartido.
2. Pulsa **Ctrl+Shift+H** en una ventana local. Elige **Compartir este equipo**, selecciona **Wi-Fi / LAN** y elige la dirección Wi-Fi o Ethernet de la misma red que el otro dispositivo. Ignora las interfaces de contenedores y VPN, salvo que vayas a utilizarlas.
3. Mantén **Solo lectura** para observar. **Permitir el control** permite al dispositivo conectado tomar el control de una terminal disponible y ejecutar comandos con tu identidad. Ambas opciones exponen las pantallas de todas las sesiones, incluido cualquier contenido privado que muestren.
4. Elige **Crear código de emparejamiento**. En el teléfono, escanéalo desde GladTerm. En otro escritorio Linux, copia la invitación de manera privada, abre **Ctrl+Shift+H → Unirse con un código** y elige **Pegar invitación y conectar**. Trata el código como si fuera una contraseña. Cualquiera que lo obtenga primero puede conectarse de inmediato. Evita los historiales compartidos del portapapeles y las capturas de pantalla.
5. Elige una sesión que quieras observar. Para escribir, selecciona **Tomar el control**, comprueba la pantalla y envía una línea. **Intro** es una acción independiente. Mantén abierto el panel para compartir. Elegir **Dejar de compartir**, cerrar los ajustes, pasar a otra página de ajustes o buscar en los ajustes pone fin a la conexión sin finalizar la terminal.

Cada invitación dura dos minutos, también mientras el ordenador está suspendido, y admite un solo dispositivo una sola vez. Vuelve a abrir la función para compartir si quieres reconectarte. El servicio de escucha se vincula a la dirección IPv4 privada seleccionada en un puerto temporal. Si no puedes conectarte, comprueba que los dispositivos pueden comunicarse entre sí por esa Wi-Fi, que has elegido la red correcta y que el cortafuegos del host permite la conexión. Las redes de invitados suelen aislar los clientes.

Se trata de un visor de texto restringido. No crea sesiones, gestiona archivos, reproduce toda la cuadrícula de la terminal ni proporciona el chat estructurado. Usa SSH, como se explica a continuación, para las pestañas remotas completas o el acceso desatendido. Cerrar o abandonar el panel mientras se comparte detiene el proceso auxiliar. Si se desconecta, el resultado de la última entrada puede quedar sin confirmar. Comprueba la pantalla original antes de volver a escribir.

### Usar tu propio Cloudflare Tunnel

Para una prueba de desarrollo temporal, [Cloudflare Quick Tunnels](https://developers.cloudflare.com/tunnel/get-started/quick-tunnels/) puede emitir un nombre de host público aleatorio sin cuenta ni dominio. Ejecuta el siguiente comando en el host y déjalo abierto.

```bash
cloudflared tunnel --url http://127.0.0.1:7676
```

Utiliza el nombre de host `*.trycloudflare.com` que aparece en el paso 2, más abajo. Prueba primero con una sesión desechable de solo lectura. Cuando termines, deja de compartir y cierra el conector. Una dirección [workers.dev](https://developers.cloudflare.com/workers/configuration/routing/workers-dev/) dirige las solicitudes a un Worker desplegado. No puede proporcionar este túnel por sí sola.

Para usar un nombre de host estable necesitas una cuenta de Cloudflare existente, un dominio en Cloudflare y un conector en ejecución en el host. GladTerm no aprovisiona túneles ni solicita credenciales de Cloudflare. No dispone de un servicio de cuentas alojado y no cambia por sí solo de vía de conexión.

1. Sigue la [guía de configuración de Cloudflare](https://developers.cloudflare.com/tunnel/get-started/) para crear un túnel. Utiliza un nombre de host dedicado, como `term.example.com`. Configura el servicio HTTP en `127.0.0.1:7676` en el mismo ordenador que GladTerm de escritorio. El cliente necesita que se permita el cambio de protocolo a WebSocket y un certificado firmado por una entidad de confianza pública. No se admiten páginas de inicio de sesión en el navegador ni las comprobaciones interactivas de Cloudflare Access.
2. En **Compartir este equipo**, elige **Cloudflare Tunnel**. Introduce únicamente el nombre de host público, como `term.example.com`, sin esquema ni ruta. Mantén **Solo lectura** para la primera prueba. Crea un código y empareja los dispositivos como se explica arriba. El código QR por sí solo no verifica la ruta pública.
3. Deja de compartir para cerrar el servicio de escucha local. El túnel y su registro DNS público siguen bajo tu control. Desactiva la ruta cuando termines para evitar que se reenvíe tráfico a otro programa que utilice ese puerto más adelante.

A diferencia del modo LAN, el auxiliar solo escucha en la dirección de bucle local IPv4, en el puerto 7676. El tráfico por esta ruta atraviesa Cloudflare. Los clientes nativos usan WSS y, además, autentican ambos extremos mediante el secreto de la invitación con Noise NNpsk0. El intermediario puede observar los metadatos de conexión. El secreto nunca se incluye en la URL de red. El extremo público acepta intentos de negociación inicial de la conexión, por lo que una ruta no disponible o saturada aún puede impedir la conexión. No expongas el socket del servicio. El protocolo de emparejamiento no ha sido sometido a una revisión de seguridad independiente.

## Pestañas de escritorio completas a través de SSH

**Para SSH, usa dos equipos que controles y conéctalos a la misma cuenta de confianza.** Usa la misma versión en ambos ordenadores. La [guía](guide/remote.md) indica qué sistemas pueden ser el host y el escritorio, y qué se ha probado. El host A ejecuta `gladtermd`, los PTY, el motor de terminal, la shell y tus aplicaciones. No necesita un escritorio gráfico. El cliente B ejecuta la interfaz gráfica, el método de entrada, el portapapeles y los adaptadores del chat, y almacena tus borradores localmente. Cuando cierras la ventana en B, las sesiones siguen ejecutándose siempre que el servicio de A siga activo.

## Conectarse desde el escritorio

1. En A, ejecuta `gladterm list` para verificar que el servicio está en funcionamiento. Si todavía no has iniciado ninguno, ejecuta `gladterm open --detach`. Para imprimir la ruta predeterminada del socket, ejecuta este comando en A. Si iniciaste el servicio con `--socket`, utiliza la ruta absoluta que especificaste.

   ```bash
   printf '%s/gladterm-%s/control\n' "${XDG_RUNTIME_DIR:-/tmp}" "$(id -u)"
   ```

   Un [host macOS](macos.md#where-files-are) utiliza otro directorio.

   ```bash
   printf '%s/gladterm-%s/control\n' "${XDG_RUNTIME_DIR:-$(getconf DARWIN_USER_DIR)}" "$(id -u)"
   ```

2. En B, ejecuta `ssh user@host` para verificar la huella digital del host. Configura un inicio de sesión basado en claves que funcione sin solicitar datos de entrada en la terminal. Tu agente SSH o tu llave de seguridad aún pueden preguntarte. GladTerm espera tu respuesta hasta un minuto. Una pregunta para un host de salto tiene mucho menos tiempo, porque el tiempo de espera de la conexión la incluye. **Esc** cancela la espera. Si usas un puerto personalizado, un archivo de identidad, una dirección IPv6 o un host de salto, define un alias en `~/.ssh/config`. Si el alias tiene su propio `LocalForward` o `RemoteForward`, GladTerm también los establece y se conecta aunque fallen. Mientras GladTerm ocupa un puerto así, tu propio `ssh` para este alias muestra una advertencia sobre él. El servidor SSH de A debe permitir el [reenvío StreamLocal](https://man.openbsd.org/sshd_config.5#AllowStreamLocalForwarding).
3. En GladTerm, en B, pulsa **Ctrl+Shift+H** o haz clic en el logotipo y selecciona **Hosts** en Ajustes. Esto también funciona desde una ventana vacía. Cuando Sesiones ya muestra un destino SSH, también puedes hacer clic en **Hosts** a su lado. Introduce un alias SSH de confianza o `user@host`. Introduce la ruta del socket de A en el segundo campo. Comprueba con cuidado la ruta propuesta, porque utiliza el ID de usuario de B. Haz clic en **Guardar y conectar**.
4. **Sesiones** enumera las sesiones del host seleccionado. Selecciona una fila y pulsa **Intro** para conectarte o **W** para observar en modo de solo lectura. Si alguien ya controla la sesión, se abre de forma predeterminada en modo de solo lectura. **Nueva shell** inicia una sesión en ese host. Durante la primera conexión, GladTerm no instala software en el host ni reinicia el servicio.
5. Puedes mantener pestañas locales y SSH en la misma ventana. Las pestañas remotas y el título de la ventana muestran el destino SSH. Pulsa **Ctrl+Alt+P** para buscar por destino mientras **Todos** esté marcado, **Ctrl+Shift+T** para abrir una pestaña en el host actual o **Ctrl+Shift+O** para enumerar sus sesiones, en un panel fijo o en una pestaña. Si luego pasas a una pestaña de otro ordenador, la lista permanece y ofrece **Mostrar** con el nombre de ese ordenador. Para volver a la lista local, abre **Hosts** y haz clic en **Sesiones** junto a **Este equipo**. Si iniciaste GladTerm con `--socket`, esta fila apunta al socket original y lleva la etiqueta **Socket de inicio**.

**Reconexión.** Las pestañas con el mismo destino SSH comparten un túnel dentro de cada ventana. Un panel de Sesiones que explora ese host también mantiene abierto el túnel. Cierra las pestañas del host y cierra su panel de Sesiones para desconectarte. Las sesiones siguen ejecutándose en A. Tras una desconexión, pulsa **F5** o haz clic en **Volver a conectar**. GladTerm espera a que el proceso SSH antiguo termine, lo que puede tardar después de una interrupción de red. Luego reconstruye el túnel, lo que puedes cancelar con **Esc**, e intenta conectar únicamente a la instancia original del servicio y a la sesión original de la pestaña. Tu pestaña recupera su propio control aunque el host siga contando la conexión perdida, como tras un cambio de red. Si en cambio cerraste la pestaña, abre la sesión desde Sesiones con **Observar** y haz clic en **Tomar el control**. Esto funciona hasta que cierres GladTerm. Comprueba la pantalla y sigue las instrucciones del pie para reanudar la escritura. GladTerm nunca repite las pulsaciones de teclas. Si la conexión se interrumpió durante un envío del chat o un pegado sometido a revisión, el pie muestra **Entrega sin confirmar. Comprueba la terminal antes de continuar.**

Al cerrar la ventana, GladTerm guarda la disposición de pestañas únicamente del servicio al que se conectó al inicio. Vuelve a conectarte a los hosts SSH la próxima vez que abras la ventana.

**Hosts guardados.** `$XDG_CONFIG_HOME/gladterm/hosts.json` (por defecto `~/.config/gladterm/hosts.json`) solo almacena los destinos SSH y las rutas de los sockets. La configuración local de OpenSSH gestiona los puertos, las claves privadas y la confianza en los hosts. **Olvidar** quita un host guardado y deja conectadas las pestañas abiertas. Usa **Editar** para cambiar el host seleccionado. GladTerm guarda las entradas por destino SSH. Desconecta las pestañas existentes de ese destino antes de cambiar su socket. Los nombres de host deben empezar con una letra o un dígito ASCII y pueden contener letras ASCII, dígitos, puntos, guiones bajos y guiones. Las rutas también admiten barras.

**Herramientas locales y remotas.** La shell se ejecuta en el host. **Archivos** y **Git** muestran los proyectos de B, tanto en un panel dividido como fijo. [**Archivos en el host**](guide/remote.md#look-at-files-on-the-host) muestra un proyecto de A y su historial de Git, busca en él y guarda los archivos de texto editados. Allí Git solo lee. Haz **Ctrl+clic** en una ruta con número de línea en una terminal SSH para abrirla allí. Los iniciadores de chat que dependen de eventos locales solo están disponibles en pestañas locales.

## Retomar una sesión de Claude Code o Codex en ejecución

Para utilizar el chat estructurado, usa el iniciador integrado **en A**. Elige uno de estos comandos en el directorio de tu proyecto. Asegúrate de que el servicio del host encuentre la CLI original.

```bash
gladterm claude --cd "$PWD" --detach
gladterm codex --cd "$PWD" --detach
```

1. En B, usa **Ctrl+Shift+H** para conectarte a A y selecciona el número de sesión que se ha impreso en A. La insignia **SSH** identifica la conversación remota. El chat se abre cuando el controlador ve un prompt que reconoce. Usa **F6** para alternar manualmente las vistas, completar el inicio de sesión o revisar un cuadro de diálogo de permiso en la terminal original. Si llega una solicitud de permiso mientras controlas la sesión desde el chat, se suspende la entrada de texto y se muestra esa terminal. Después de aprobarla, puedes volver a abrir el chat y leer mientras se ejecuta la herramienta.
2. Si A todavía controla el programa, selecciona **Observar** y usa **F6** para leer y copiar los mensajes. Para escribir en B, cede el control en A y selecciona **Tomar el control** en B. Revisa el prompt actual. Los borradores sin enviar permanecen en la ventana en que los escribiste.
3. Si falla la conexión, inspecciona la pantalla original después de volver a conectar con **F5**. Si aparece **Entrega sin confirmar…**, comprueba si la CLI ha aceptado el último mensaje antes de enviarlo de nuevo. El borrador permanece en el chat. GladTerm nunca reintenta un envío.

El escritorio lee los registros estructurados del host a través de su túnel SSH existente. La primera lectura restaura los turnos conservados. Después, un chat activo solicita nuevos registros completos a intervalos de 350 ms más la latencia de la red. El escritorio utiliza su propio adaptador integrado y los [ganchos del chat](agents.md). Estos pueden ver el contenido de los mensajes. Conecta solo equipos de confianza y activa solo ganchos en los que confíes. El servicio comprueba la instancia de sesión, el controlador, la revisión de los eventos, la trama de la terminal y el proceso en primer plano antes de escribir. Estas comprobaciones reducen las condiciones de carrera, pero no garantizan que la CLI acepte una instrucción concreta.

Los iniciadores administrados de Claude Code y Codex exponen este flujo. El host [libera el espacio de los turnos antiguos](agents.md#long-conversations-and-search). Al volver a conectar se restaura la parte de la conversación que se ha conservado. **F6** vuelve a la pantalla original si falla un adaptador. Las CLI iniciadas directamente con `command claude` o `command codex`, un `--socket` reenviado manualmente, los adaptadores personalizados y ACP no habilitan esta vía de chat remoto. Aun así puedes controlar la TUI original. GladTerm no puede conectarse mediante el PID a un proceso de una terminal ajena.

[Android y iPhone](../mobile/README.md) también pueden utilizar un comando SSH restringido e independiente. La [línea de autorización](../mobile/README.md#connect-over-ssh) del teléfono encuentra GladTerm instalado desde un paquete, el instalador, Homebrew, Nix o Snap. Empieza en modo de solo lectura. La lista de sesiones incluye información del programa y la actividad cuando está disponible. Con el control, envía texto de una sola línea y usa los botones específicos de dirección, Tab, Intro, Esc y Ctrl+C. Si la vista del host está desplazada hacia arriba, vuelve primero al final, lo que también funciona mientras un programa sigue dibujando. El teléfono muestra la instantánea del texto de la terminal. El chat estructurado es una función de escritorio.

## Reenviar el socket de forma manual

En A, inicia el servicio en el directorio que quieras utilizar como directorio de trabajo. Usa un servicio de usuario que sobreviva al cierre de sesión o una terminal local, para que el sistema no detenga el servicio cuando finalice la sesión SSH. Estos comandos crean un directorio temporal privado. Guarda la ruta absoluta que imprimen.

```bash
host_dir=$(mktemp -d)
printf '%s\n' "$host_dir/control"
./gladterm --socket "$host_dir/control" serve
```

En B, inicia el [reenvío local de sockets Unix con OpenSSH](https://man.openbsd.org/ssh.1#L). Sustituye `user@host` por un destino en el que ya confíes y `/tmp/host-dir/control` por la ruta que apareció en A. Deja este comando en ejecución. Necesitarás la ruta que imprime en B en una segunda terminal.

```bash
local_dir=$(mktemp -d)
printf '%s\n' "$local_dir/host"
ssh -NTC -oClearAllForwardings=no -L "$local_dir/host:/tmp/host-dir/control" user@host
```

Abre otra terminal en B y establece `sock` con la ruta que apareció en B. Ejecuta primero `list` para comprobar que el túnel llega al servicio. Un socket local puede existir aunque el extremo remoto no sea accesible. El servidor debe permitir el [reenvío StreamLocal](https://man.openbsd.org/sshd_config.5#AllowStreamLocalForwarding). Si el servidor lo bloquea, contacta con el administrador del host.

```bash
sock=/tmp/client-dir/host
./gladterm --socket "$sock" list
./gladterm --socket "$sock" open --ui gpui -- bash --noprofile --norc -i
# After closing the window, find the original session ID and use it in place of 1.
./gladterm --socket "$sock" list
./gladterm --socket "$sock" attach --ui gpui 1
```

**Restaurar la pestaña original.** Comprueba primero que el servicio y el programa siguen ejecutándose en A. Detén el túnel anterior y vuelve a configurar el reenvío en la misma ruta local de B. Si SSH terminó de forma inesperada y dejó un socket, elimínalo únicamente después de confirmar que el túnel anterior se ha detenido y que la ruta pertenece al reenvío temporal que creaste en B. **Nunca elimines el socket del servicio en A.**

Vuelve a la pestaña desconectada y pulsa **F5** o haz clic en **Volver a conectar**. La entrada permanece pausada en la pestaña de control. Comprueba la pantalla y sigue las instrucciones del pie para reanudar la escritura. Las pulsaciones y pegados que ya enviaste pueden haber surtido efecto. El cliente no los volverá a enviar.

Si otra persona ha tomado el control, espera a que lo ceda e inténtalo de nuevo. Si el servicio se ha reiniciado, GladTerm rechaza la reconexión aunque coincida el ID de sesión. Si elegiste otro directorio privado en B, ejecuta `list` y `attach` con la nueva ruta. Una vez detenido el túnel, elimina únicamente los directorios temporales que creaste.

## Escribir con conexiones lentas

Después de una pausa, GladTerm envía el primer evento de entrada por separado. Puede agrupar las teclas ordinarias que ya estén en espera cuando el servicio acepte dicho evento. Una pulsación de Intro independiente solo viaja una vez que se ha aceptado el texto que la precede. Esto puede añadir un viaje de ida y vuelta en una conexión lenta. Una operación de pegado o una confirmación de IME puede contener varios caracteres en un único evento. GladTerm siempre comprime el túnel, incluso con `Compression no` en tu configuración de SSH, para que un pegado largo llegue dentro del límite de cuatro segundos. Para 128 KiB, se necesita una subida de unos 0,1 Mbit/s para texto normal y de 0,3 Mbit/s para datos codificados. En una línea más lenta, pega por partes.

Separar una pestaña cierra de inmediato su cola de entrada. Si coinciden un tiempo de espera agotado y una respuesta tardía, prevalece el tiempo agotado. Ninguna de las dos acciones puede recuperar los bytes ya enviados. Tras reconectar, inspecciona el prompt y borra cualquier comando parcial antes de continuar.

Si el servicio deja de responder y se desborda la cola de entrada, GladTerm pausa la entrada y espera a que la reanudes. El movimiento del ratón nunca llena la cola: GladTerm lo descarta mientras haya mucha entrada en espera. Es posible que el comienzo del comando ya haya llegado al servicio. Comprueba la pantalla y borra los comandos incompletos.

## Ceder el control entre equipos

Controla una sesión en GPUI en A y ejecuta el siguiente comando en B. También puedes hacer clic en **Observar** en la lista de sesiones de B o seleccionar una sesión que no hayas abierto y pulsar **W**. Pulsa **F5** para actualizar la lista. Un `attach ID` manual requiere control exclusivo y falla si no puede adquirirlo.

```bash
./gladterm --socket "$sock" attach 1 --watch
```

1. La ventana de solo lectura de B muestra **Observando**. Puedes seleccionar y copiar texto. La cuadrícula sigue la posición de desplazamiento y las dimensiones del controlador. Si la pantalla no cabe, reduce el tamaño de fuente local o amplía la ventana. El pegado está deshabilitado. La ventana no envía al PTY pulsaciones de teclas, eventos del ratón, de foco ni de cambio de tamaño.
2. En A, pulsa **Ctrl+Shift+O** y elige **Ceder control** para la sesión 1. A sigue observando. Solo esta pestaña cede el control. La entrada ya enviada puede llegar a surtir efecto.
3. En B, revisa la pantalla y haz clic en **Tomar el control**. Si alguien conserva el control, pulsa **Esc** para seguir observando. GladTerm no pone solicitudes en cola ni fuerza la toma de control. Cuando el nuevo controlador entra en la cuadrícula, puede cambiar el tamaño del PTY y provocar un redibujado de la TUI. Para devolver el control a A, repite los pasos invirtiendo los papeles.

`--watch` se aplica únicamente a esta pestaña. Abrir una nueva shell crea una sesión independiente con permiso de escritura. No sirve para conceder a un usuario no fiable acceso restringido a tu cuenta.

## Qué comparten los clientes

- **Control.** Solo una conexión a la vez tiene el control y puede enviar `input`, cambiar el tamaño de una sesión o modificar su posición de desplazamiento. Ambas interfaces gráficas envían `claim` antes de aceptar pulsaciones de teclas. Repetir `claim` en la misma conexión no tiene efectos adicionales. Un script independiente también puede adquirir el control con su primer `input`, `scroll` o `resize` exitoso. Haz primero `claim` con `instance` si el número procede de una lista anterior, porque un servicio nuevo vuelve a usar los mismos números. En `list`, `controlled` significa que la sesión está en uso y `detached`, que está disponible. Los comandos `gladterm terminal send`, `key` y `run` no necesitan el control. Escriben junto a una ventana en el propio host, y junto a cualquier otro cliente solo con `--shared`. No hay toma de control forzada. Después de una desconexión, espera a que el servicio procese EOF antes de tomar el control. Si la dirección del escritorio ha cambiado o se ha quedado sin alimentación, el servidor SSH del host puede conservar la conexión muerta, y con ella el control, durante horas. **F5** en la misma pestaña la sustituye de inmediato: cada vista del escritorio envía un `secret` aleatorio con `claim`, y un `claim` posterior con el mismo `secret` toma el relevo de la conexión antigua. El secreto permanece en la memoria del escritorio y del servicio, y ninguna respuesta lo contiene. Otra pestaña, ventana, equipo o script no puede tomar el control de este modo. Tampoco puede la misma pestaña después de que la hayas cerrado, así que se abre en modo **Observar** hasta que el host descarte la conexión. Para limitar ese tiempo, define [`ClientAliveInterval 15`](https://man.openbsd.org/sshd_config.5#ClientAliveInterval) en la configuración del servidor SSH del host. Con el `ClientAliveCountMax` predeterminado, el servidor termina entonces las conexiones muertas tras unos 45 segundos. Los teléfonos y los escritorios emparejados no necesitan ninguna de las dos cosas: su programa auxiliar en el host cede el control tras 30 segundos sin ninguna petición. Un servicio o un escritorio sin esta función se comporta como antes.
- **Colores.** `spawn` y `claim` aceptan `colors`, 19 números correspondientes a los 16 colores ANSI, el texto, el fondo y el cursor. `colors` con un `id` envía nuevos valores. El servicio los ignora si no se tiene el control. Solo los utiliza para [responder a los programas](theme.md#programs-follow-your-theme).
- **Conexiones.** Cada pestaña nativa tiene una conexión de control dedicada y otra de visualización independiente. `watch` convierte toda la conexión de control en solo lectura para `input`, `scroll` y `resize` y libera todas las sesiones que controla. La búsqueda abre una conexión breve para leer la pantalla y el historial de la instancia, de modo que la búsqueda de un observador no altera el área visible compartida. Si `claim` falla, el cliente sigue en solo lectura. Los clientes obtienen las tramas de manera independiente, pero comparten una posición de desplazamiento en el historial del mismo PTY.
- **Identidad del servicio.** Al iniciarse, el servicio genera un ID de instancia aleatorio. Las respuestas de `list`, `spawn`, `claim` y `watch` incluyen `instance`. Al crear una sesión o tomar el control, el cliente nativo compara la instancia con la que ya está asociada a la ventana. La primera trama de la conexión de visualización también debe coincidir. El servicio rechaza las solicitudes `spawn`, `claim` y `poll` con una `instance` obsoleta. El ID permite detectar los reinicios del servicio. No proporciona autenticación.
- **Permisos.** Cualquier persona con acceso al socket puede iniciar comandos arbitrarios, cerrar sesiones y leer la pantalla. El comando administrativo `close` funciona incluso cuando otra conexión controla la entrada. Mantén los directorios de los sockets en ambos ordenadores accesibles solo a tu usuario. El reenvío SSH no proporciona autorización por usuario. Evita los puertos de escucha públicos, las rutas compartidas, el reenvío de agente y el acceso de complementos no fiables.
- **Aplicaciones.** Las tramas contienen el texto visible. Las aplicaciones se ejecutan en el entorno de A. De forma predeterminada, `open` usa el directorio de trabajo del servicio en A. Usa `open --cd /absolute/path/on/host` para elegir otro directorio en A. El directorio de trabajo de B no tiene efecto. El escritorio puede leer los registros gestionados de Claude Code y Codex a través del selector de host. Los archivos de complementos, los borradores y los adjuntos locales de B permanecen en B.
- **Recuperación.** Cuando un programa termina, su pantalla final permanece disponible hasta `close`. No se garantiza la recuperación si el servicio falla, el sistema lo detiene al cerrar sesión, se reinicia el servicio u otro servicio lo sustituye en la misma dirección. Antes del lanzamiento general, todavía hay que probar las versiones del protocolo, la contrapresión de red y la respuesta al usuario con distintas latencias. Ejecuta `list` y toma explícitamente el control de la sesión que quieres. Evita volver a conectarte de manera automática a partir de un ID recordado.

## Cobertura de las pruebas

### Emparejamiento

Usa un directorio personal de pruebas privado, con sesiones desechables y una red local de confianza. Compila primero el escritorio de Linux y los [bindings de Python para móvil](../mobile/README.md). La prueba de escritorio necesita una interfaz IPv4 privada y `zbarimg`, del paquete `zbar-tools` de Ubuntu. Solo la prueba usa este decodificador QR.

```bash
native-ui/tests/run.sh native-ui/tests/pair.py
PYTHONPATH="$PWD:$PWD/mobile/core/target/debug" python3 mobile/tests/pair.py
# Simulate a host, a phone and a laptop on a private LAN (Linux, Python 3.12+, util-linux and iproute2).
PYTHONPATH="$PWD:$PWD/mobile/core/target/debug" unshare -Urn /usr/bin/python3 mobile/tests/pair.py --lan
cargo test --locked --manifest-path pair/Cargo.toml
```

La prueba de escritorio decodifica en memoria el código QR dibujado, lo compara con **Copiar invitación**, conecta un segundo escritorio y comprueba que abrir otra página de ajustes en el host pone fin a la visualización. La prueba móvil usa la interfaz de bucle local para comprobar invitaciones canceladas y usadas, el acceso de solo lectura, el control, la entrada Unicode, el rechazo de un Enter obsoleto y la desconexión. Las pruebas de transporte incluyen un proxy TLS local.

### Comprobar el emparejamiento en dos dispositivos

Usa compilaciones iguales y una cuenta de prueba que solo tenga sesiones desechables. Mantén la terminal del host visible en una ventana aparte mientras el panel para compartir esté abierto. No grabes el código QR ni la invitación.

1. **Ver por Wi-Fi.** Ejecuta `echo first` en el host. Crea una invitación de **Solo lectura** y escanéala en la aplicación del teléfono, o únete en privado desde otro escritorio Linux. Abre la sesión y busca `first`. Ejecuta `echo second` en el host. El espectador debe ver la salida nueva sin que se le permita tomar el control.
2. **Revocar el acceso.** Elige **Dejar de compartir** en el host. El espectador debe desconectarse. Ejecuta `echo third` en el host y comprueba que la vista del espectador no se actualiza. El código original ya no debe permitir la conexión.
3. **Comprobar el control y la recuperación.** En un dispositivo de confianza, usa una invitación nueva de **Permitir el control** después de ceder la terminal del host con **Ctrl+Shift+O → Ceder control**. Elige **Tomar el control** en el espectador. Envía `echo 你好`, verifica la línea escrita y pulsa **Enter**. Comprueba que la salida aparece una sola vez en ambos dispositivos. Desconecta al espectador. Recupera la terminal original en el host y verifica que el shell sigue aceptando entradas.
4. **Comprobar aparte un túnel público.** Con un [túnel de prueba](#use-your-own-cloudflare-tunnel) en marcha, desactiva el Wi-Fi del teléfono y repite las comprobaciones de solo lectura y de revocación con datos móviles. Después deja de compartir y desactiva la ruta de prueba.

Las simulaciones locales no pueden verificar el escaneo con la cámara, el acceso por Wi-Fi ni la ruta pública de Cloudflare.

### SSH

La [prueba de extremo a extremo](../native-ui/tests/remote.py) usa un [entorno OpenSSH aislado](../tests/ssh_tunnel.py) sobre la interfaz de bucle local en una sola máquina Linux. Emplea claves temporales, una clave de host de prueba fijada, un `sshd` de una sola conexión y una pantalla y un `HOME` separados. Solo el socket del servicio de prueba se monta en el proceso SSH del lado del servidor. La máquina debe admitir bubblewrap. Las pruebas se ejecutaron en Ubuntu 26.04 con OpenSSH 10.2 y las [dependencias de la interfaz nativa](../native-ui/README.md).

```bash
mkdir -p target/ssh-test
(cd target/ssh-test && apt download openssh-server && dpkg-deb -x openssh-server_*.deb .)
native-ui/tests/run.sh native-ui/tests/remote.py
native-ui/tests/run.sh native-ui/tests/remote_slow.py
native-ui/tests/run.sh native-ui/tests/remote_handoff.py
native-ui/tests/run.sh native-ui/tests/sharing.py
native-ui/tests/run.sh native-ui/tests/remote_agents.py "$(command -v claude)" "$(command -v codex)"
native-ui/tests/run.sh native-ui/tests/hosts.py
native-ui/tests/run.sh native-ui/tests/hosts.py --unknown-host
native-ui/tests/run.sh native-ui/tests/mixed_hosts.py
native-ui/tests/run.sh native-ui/tests/mixed_hosts.py --protocols
native-ui/tests/run.sh native-ui/tests/workspace.py
```

Cubren los hosts, los reenvíos del usuario que fallan, la reconexión al mismo shell sin repetir pulsaciones, un pegado largo con una subida lenta y el traspaso entre dos ventanas. La [prueba con varios hosts](../native-ui/tests/mixed_hosts.py) usa dos hosts y este equipo a la vez desde dos ventanas y la línea de órdenes, interrumpe y restablece una conexión, y comprueba que cada escritura llega solo a su propia terminal. Con `--protocols` comprueba el ratón por píxeles en un panel dividido a tres escalas, además de OSC 99. La [prueba de traspaso de agentes](../native-ui/tests/remote_agents.py) se detiene antes de confirmar ninguna opción, así que no cubre conversaciones con sesión iniciada. Tampoco cubre la entrada desde el móvil. La [prueba del chat estructurado](../native-ui/tests/remote_chat.py) ejecuta la CLI original con un servidor de modelos local. Consulta los [comandos de prueba del escritorio](../native-ui/README.md) para ejecutarla con cada CLI.
