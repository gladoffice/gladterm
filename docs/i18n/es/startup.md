# Inicio global de PTY

Usa Lua o un programa compilado para personalizar la forma en que el servicio inicia un PTY. Consulta [Adaptadores de Chat](chat-adapters.md) para iniciar un agente.

En un shell nuevo del escritorio local, GladTerm puede cargar los [atajos de Bash y Zsh](agents.md#bash-and-zsh-shortcuts) sin modificar tus archivos de inicio. Un programa o script de inicio global recibe el shell real como argumento y tiene prioridad sobre ese programa auxiliar. Los comandos explícitos y los lanzamientos desvinculados también omiten los atajos automáticos.

## Marcas de prompts y comandos

Las pestañas nuevas de Bash y Zsh del escritorio marcan los prompts y los comandos con OSC 133. Así, `gladterm terminal run` y `gladterm events` saben cuándo termina un comando y cuál es su código de salida, y **Ctrl+Shift+Up** permite saltar entre prompts. Los archivos de tu shell no cambian y se cargan como antes. Para desactivarlo en las pestañas nuevas, desmarca **Ajustes → Terminal → Marcar los prompts y comandos en las shells**. En Windows, las [pestañas de PowerShell](windows.md#shells) también incluyen estas marcas y usan el mismo ajuste.

- **Hooks.** Las marcas vienen al final, después de `PROMPT_COMMAND`, `precmd`, bash-preexec, Starship y Oh My Zsh. Estos ven el mismo código de salida y `PIPESTATUS` que sin las marcas.
- **Sin marcas duplicadas.** Si tu prompt o un hook ya envía OSC 133, GladTerm no añade nada.
- **Solo cuentan sus propias marcas.** Las marcas llevan una clave que no reciben los programas. En una pestaña de este tipo, las marcas de otros shells, por ejemplo Fish a través de SSH, solo sirven para saltar entre prompts. Usa `gladterm terminal send` en esos shells.
- **Pérdida de hooks.** En Bash 5.1 o posterior, las marcas sobreviven a `source ~/.bashrc`, salvo si se exporta `PROMPT_COMMAND`. Si un comando elimina el hook, dicho comando se considera en ejecución hasta que introduzcas el siguiente. A partir de entonces, la pestaña funciona como si no tuviera marcas.
- **Powerlevel10k** reconstruye su prompt en último lugar, por lo que falta la marca al final del prompt. Los códigos de salida funcionan. Para disponer de todas las marcas, define `POWERLEVEL9K_TERM_SHELL_INTEGRATION=true` en `.p10k.zsh`.
- **Fish 4** marca sus comandos por sí mismo. Zsh 5.10, aún en desarrollo, también lo hace pero sin el código de salida. GladTerm sustituye estas marcas por las suyas. Si desactivas el ajuste, las de Zsh se mantienen.
- **No aparecen marcas** en versiones de Bash anteriores a la 4.4 (como la 3.2 de macOS), con una variable `PS1` de solo lectura, en shells a través de SSH, en shells abiertos dentro de otro shell, después de comandos explícitos como `gladterm open -- bash` ni en ninguna pestaña mientras se use un `startup.lua` o `GLADTERM_STARTUP_EXEC`. Un script así también desactiva los [atajos del shell](agents.md#bash-and-zsh-shortcuts), y [**Cambiar directorio de la terminal**](guide/workspace.md#change-the-terminal-directory) te pide revisar un comando `cd`.

## Script de Lua

En el equipo **donde se ejecuta `gladtermd`**, guarda código de Lua 5.4 de confianza como `~/.config/gladterm/startup.lua`. Si el servicio tiene un valor absoluto de `XDG_CONFIG_HOME`, busca únicamente en `$XDG_CONFIG_HOME/gladterm/startup.lua`. En Windows, el archivo es `%APPDATA%\gladterm\startup.lua`. El servicio utiliza su propio entorno, ignora las rutas XDG relativas y no busca archivos de inicio en los directorios de los proyectos. El servicio incluye Lua, por lo que no hace falta un intérprete separado.

Este ejemplo define `EDITOR` para cada sesión nueva. Al iniciar Bash sin argumentos, también cambia a tu directorio personal e imprime un saludo. Elimina la línea de `cwd` para mantener el directorio actual.

```lua
env.EDITOR = "vim"

if argv[1]:match("[^/]+$") == "bash" and #argv == 1 then
    cwd = os.getenv("HOME")
    print("Welcome to GladTerm")
end
```

Guarda el archivo, ejecuta `./gladterm open -- /bin/bash` y escribe `printf '%s\n' "$EDITOR" "$PWD"` en la terminal nueva. Bash lee después sus propios archivos de inicio y puede sustituir estos ajustes. Mueve o elimina el archivo de Lua para desactivarlo en las sesiones nuevas sin reiniciar el servicio.

## Programa de inicio en Rust

El [ejemplo independiente](../examples/startup.rs) establece el prompt de Bash en `ready> `. Ejecuta los comandos siguientes desde la raíz del repositorio en el host del servicio para iniciar un servicio nuevo. Si tienes sesiones activas, deja en ejecución su servicio. Usa un socket separado como se indica más abajo en **Errores y recuperación**, sustituyendo `GLADTERM_NO_STARTUP=1` por la asignación de `GLADTERM_STARTUP_EXEC` que se muestra aquí. Pasa la misma opción `--socket` a `open`.

```sh
cargo build --release --locked --bins --example startup
GLADTERM_STARTUP_EXEC="$PWD/target/release/examples/startup" ./gladterm serve
```

En otra terminal, ejecuta `./gladterm open -- /bin/bash --noprofile --norc -i`. El prompt `ready>` confirma que el lanzador se ha ejecutado. Edita `Command` en el ejemplo para cambiar el entorno con `.env()`, el directorio de trabajo con `.current_dir()` o los argumentos con `.args()`. Añade `--features ghostty` al comando de compilación para incluir ambos motores.

Los shells nuevos ejecutan sus propios scripts de inicio. Define el directorio de trabajo en la configuración de inicio cuando un proyecto lo requiera.

El servicio ejecuta el programa de la ruta absoluta que le indiques. Su primer argumento es el nombre del programa de destino, seguido de los argumentos de dicho programa. El ejemplo utiliza `args_os()` para preservar los límites entre los argumentos y `exec` de Unix para sustituir el lanzador por el programa de destino. Así se conserva el PID que controla el servicio. Evita unir argumentos en una cadena para que un shell vuelva a interpretarla. Compila tú mismo el ejecutable. El servicio no carga bibliotecas compartidas de Rust ni compila entradas del usuario.

El servicio comprueba estos ajustes de inicio por orden.

1. `GLADTERM_NO_STARTUP=1` omite toda personalización global del inicio de PTY. En el escritorio, también desactiva los [complementos en carpetas](worker.md#plugins-in-folders-experimental).
2. `GLADTERM_STARTUP_EXEC` en el entorno del servicio selecciona un ejecutable de confianza mediante una ruta absoluta. El servicio omite `startup.lua` y notifica un error si falta el ejecutable.
3. Si no se ha establecido ninguno de esos dos valores, el servicio busca el archivo Lua descrito anteriormente.

Los cambios en estas variables de entorno solo afectan a los servicios iniciados con el nuevo entorno. Usa un programa y un directorio que controles para que un proyecto no fiable no pueda sustituir tu lanzador global.

## Cómo funciona el inicio

- El inicio se ejecuta una vez por cada PTY nuevo, incluidas las pestañas que crean sesiones y `open --detach`. Volver a conectarte, cambiar de pestaña o vista y recargar los adaptadores de Chat no modifica el programa en ejecución. Con el reenvío a través de SSH, la ruta del script, el entorno, los archivos y los programas pertenecen todos al host del servicio. No hace falta que el script esté en el cliente.
- Los [adaptadores de lanzamiento](extensions/chat.md#write-an-adapter) también pasan por el inicio global. En este caso, `argv[1]` designa el lanzador, que inicia después el programa real. El programa hereda los cambios de entorno. El adaptador cambia al directorio del proceso que lo invocó o al indicado con `--cd`.
- `argv` contiene el comando completo, comenzando por el ejecutable. Si omites el comando, el servicio usa su propia variable `SHELL`, o `/bin/sh` si no está definida o está vacía. Windows [elige el shell de otra forma](windows.md#shells). Usa `table.insert(argv, "--login")` para añadir un argumento cuando el destino lo admita, o sustituye el array por `argv = {"/bin/bash", "--noprofile", "--norc", "-i"}`. El array debe empezar en 1, contener al menos un elemento y no tener huecos. GladTerm pasa los argumentos directamente, manteniendo literalmente los espacios y signos de dólar.
- `env` empieza como una tabla vacía de valores de entorno que sustituyen a los del proceso hijo. Lee un valor heredado con `os.getenv("NAME")` y asigna un valor para el destino con `env.NAME = "value"`.
- `cwd` empieza como `nil`, lo que conserva el directorio inicial del PTY. `open` local usa por defecto el directorio del proceso que lo invoca y admite `--cd`. Una pestaña nueva usa el directorio actual de la terminal seleccionada. Un lanzamiento remoto sin directorio especificado usa el directorio de trabajo del servicio. Los cambios de `env` y `cwd` afectan solo a este lanzamiento.
- El [lanzador](../src/startup.rs) ejecuta el script en el PTY nuevo, destruye el estado de Lua y usa `exec` para iniciar el programa de destino con el mismo PID. En Windows, inicia el programa de destino como proceso hijo, espera a que termine y devuelve su código de salida. Un lanzamiento directo o un lanzador en Rust no crea ningún estado de Lua. La comprobación de la existencia del archivo de inicio sigue accediendo al directorio de configuración. Mantenlo en un sistema de archivos local que responda con rapidez.
- **Carga solo archivos de confianza.** El script se ejecuta con los permisos del usuario del servicio. Puede acceder a archivos, iniciar programas y leer la línea de comandos, el entorno del servicio y cualquier cosa que escribas durante el inicio. Nunca concatenes argumentos remotos en un comando `os.execute` ni imprimas datos sensibles en el historial de la terminal. El lanzador no ofrece un entorno aislado, un tiempo límite para el script ni reintentos automáticos. Un script que espere una entrada solo bloquea su propia sesión.

## Errores y recuperación

Si la ruta del lanzador Rust no es válida o el archivo no tiene permiso de ejecución, el servicio rechaza la solicitud de sesión. Una vez iniciado, el lanzador notifica los errores en el PTY. El servicio también rechaza la solicitud si no puede comprobar la ruta del archivo Lua o si esta apunta a algo que no es un archivo normal.

Si se produce un error de Lua, hay argumentos no válidos o falla el inicio del programa de destino, comprueba el error y la solución que se sugiere en el PTY. La sesión termina con un código de salida distinto de cero, lo que impide que el comando original se ejecute sin la configuración esperada.

Corrige el lanzador o mueve el script a otro lugar. También puedes iniciar un servicio con `GLADTERM_NO_STARTUP=1`. Los comandos siguientes inician un servicio temporal con un socket en su propio directorio privado. Deja en ejecución el servicio que aloja tus sesiones activas.

```sh
rescue=$(mktemp -d)
printf 'In another terminal, run ./gladterm --socket %s/control open\n' "$rescue"
GLADTERM_NO_STARTUP=1 ./gladterm --socket "$rescue/control" serve
rmdir "$rescue"
```

## Coste del inicio

En una [prueba](../bench/startup.md) con un i7-12700H, un lanzador Rust mínimo añadió aproximadamente entre 0,3 y 0,4 ms al inicio de Bash y un script de Lua mínimo entre 0,7 y 0,8 ms. Ambos se ejecutan una sola vez y, salvo en Windows, no dejan ningún proceso en ejecución. Tu propio código añade su propio tiempo.
