# Inicio del PTY

## Inicio global

El inicio global se ejecuta en el **equipo que aloja el PTY**, una vez por cada sesión nueva, incluidas las pestañas nuevas que crean un PTY y los programas que se inician sin conectarse a una ventana. Volver a conectar, recargar, cambiar de vista o de pestaña no altera el programa en ejecución. En el caso de la redirección SSH, se aplican el entorno, el sistema de archivos y el shell del servicio.

El [lanzador del servicio](../../src/startup.rs) selecciona la primera opción aplicable en este orden.

1. `GLADTERM_NO_STARTUP=1` omite la personalización global.
2. `GLADTERM_STARTUP_EXEC` selecciona un ejecutable de confianza por su ruta absoluta. Una ruta incorrecta hace que el inicio falle.
3. Si la [raíz de configuración](README.md#installation-and-recovery) del servicio contiene un archivo regular llamado `startup.lua`, este se ejecuta en el nuevo PTY. No se buscan archivos en los directorios de proyecto. Mantén el directorio de configuración en un sistema de archivos que responda con rapidez.
4. El servicio inicia directamente el programa solicitado. No se ejecuta ninguna máquina virtual Lua en este caso ni cuando se selecciona un ejecutable de inicio.

El servicio vuelve a leer el archivo Lua cada vez que inicia un programa. Elimínalo para desactivar las ejecuciones futuras. Para cambiar las variables de entorno del servicio, inícialo con el entorno deseado. El inicio global se ejecuta antes del lanzador de un adaptador, de modo que el primer argumento de una sesión de ese tipo puede ser el propio lanzador. Su entorno se transmite al programa de destino. El adaptador pasa al directorio que él mismo haya solicitado.

### Probar el inicio global de forma aislada

Para hacer pruebas sin afectar a otras sesiones, ejecuta lo siguiente desde la raíz del repositorio en un entorno en el que ninguna de las dos variables de inicio esté definida. Guarda la ruta del socket que aparece en pantalla para usarla en una segunda terminal.

```sh
lab=$(mktemp -d)
mkdir -p "$lab/config/gladterm"
cat > "$lab/config/gladterm/startup.lua" <<'LUA'
env.EDITOR = "vim"
if argv[1]:match("[^/]+$") == "bash" then
    cwd = os.getenv("HOME")
    print("Welcome to GladTerm")
end
LUA
printf 'Socket for the other terminal: %s/control\n' "$lab"
XDG_CONFIG_HOME="$lab/config" ./gladterm --socket "$lab/control" serve
```

Ejecuta `./gladterm --socket /path/from/above/control open -- /bin/bash --noprofile --norc -i` desde una segunda terminal, sustituyendo la ruta por la que se ha mostrado. En el PTY nuevo, utiliza `printf '%s\n' "$EDITOR" "$PWD"` para comprobar que aparecen `vim` y tu directorio personal. Un shell interactivo normal puede sustituir la configuración anterior mediante sus propios archivos de inicio. Sal del shell de prueba, detén solo este servicio de prueba y elimina después su configuración y directorio temporales. Para recuperarte de un error, inicia un servicio separado con `GLADTERM_NO_STARTUP=1` y su propio socket privado.

### Campos Lua

- `argv` es un array no vacío y sin huecos que empieza en 1. Su primer elemento es el ejecutable. Si omites el comando, el servicio usa el valor de su variable `SHELL`; si no está definida o está vacía, usa `/bin/sh`. Para sustituirlo, establece, por ejemplo, `argv = {"/bin/bash", "--noprofile", "--norc", "-i"}`. Cada argumento se transmite por separado. No se realizan expansiones de patrones, sustituciones del shell ni expansiones de variables.
- `env` es inicialmente una tabla vacía en la que puedes redefinir variables de entorno para el proceso hijo. Lee los valores heredados con `os.getenv("NAME")`. Utiliza claves de texto no vacías sin `=` y valores de texto.
- `cwd` empieza con el valor `nil`, lo que conserva el directorio de trabajo inicial de la sesión. Un `open` local utiliza de forma predeterminada el directorio del proceso que llama. Utiliza `--cd` para elegir otro. Un inicio remoto sin directorio especificado utiliza el directorio del servicio.

El código Lua global se ejecuta con los privilegios del usuario del servicio, incluido el acceso a archivos y procesos. El entorno Lua restringido y sus límites de ejecución no se aplican. Evita bloquear la ejecución esperando una entrada del usuario y no concatenes nunca argumentos no fiables con código de shell. Si falla el script o el inicio del programa de destino, ese PTY termina con un error. Si no se encuentra un archivo, el servicio puede rechazar directamente la solicitud de creación. Corrige el archivo antes de abrir otra sesión.

### Inicio con un ejecutable compilado

El [ejemplo en Rust](../../examples/startup.rs) establece el prompt de Bash en `ready> `. Ejecuta lo siguiente utilizando un directorio temporal nuevo solo para el socket y manteniendo el shell en la raíz del repositorio.

```sh
cargo build --release --locked --bins --example startup
lab=$(mktemp -d)
printf 'Socket for the other terminal: %s/control\n' "$lab"
GLADTERM_STARTUP_EXEC="$PWD/target/release/examples/startup" \
  ./gladterm --socket "$lab/control" serve
```

Utiliza el mismo comando Bash aislado anterior. El ejecutable recibe el programa de destino y sus argumentos después de su propio nombre de programa. Conserva cada elemento con `args_os()`, configura `Command` y utiliza luego `exec` de Unix para conservar el PID del proceso líder de la sesión y el PTY de control. Compila el binario tú mismo. Una biblioteca compartida de Rust o un archivo de código fuente no pueden utilizarse como comando de inicio. Las [pruebas de integración del inicio](../../tests/test_startup.py) cubren la ejecución, los fallos y la reconexión.
