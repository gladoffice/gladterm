# Plataformas, actualizaciones y compatibilidad

Esta página indica qué sistemas admite GladTerm, qué cambia una actualización y en qué interfaces pueden confiar los scripts y las extensiones. También enumera las [promesas a partir de la 1.0.0](#promises-from-100-on), que todavía no se aplican.

## Plataformas admitidas

| Sistema | Estado |
|---|---|
| Linux x64 y ARM64, glibc 2.39 o posterior, X11 o Wayland | Plataforma principal. Consulta los [paquetes](linux-release.md#choose-a-package). |
| macOS 11 o posterior, Intel y Apple silicon | Versión preliminar temprana, sin notarizar. Consulta [macOS](macos.md). |
| Windows 11 x64 y ARM64 | Versión preliminar temprana, sin firmar. El instalador acepta Windows 10 desde la versión 1809, que no se ha probado. Consulta [Windows](windows.md). |

Una compilación desde el código fuente en Linux puede funcionar con una glibc más antigua o necesitar una más reciente, según la máquina de compilación.

## Actualizaciones

GladTerm nunca instala una actualización por sí mismo. Una actualización reemplaza archivos. Las ventanas abiertas y el servicio con tus terminales siguen ejecutando la versión anterior hasta que los [reinicias](guide/README.md#restart-after-an-update).

- **Servicio y ventana.** Usa la misma versión de ambos, también en los hosts remotos. Después de una actualización pueden diferir durante un tiempo. Los programas en ejecución continúan. Si el servicio es demasiado antiguo para comprobar permisos, la ventana rechaza la mayoría de los comandos más nuevos. Los comandos anteriores `cli` y `lua` siguen funcionando. Una comprobación nueva en alguno de ellos solo funciona cuando ambos son nuevos. `gladterm update status` compara las versiones.
- **Ajustes.** Una versión más nueva lee los ajustes de una anterior. No se garantiza poder volver atrás. A partir de la 1.0.0-alpha.1, una versión anterior sigue abriendo una ventana con ajustes más nuevos, usa sus valores predeterminados para los que no conoce y los conserva en el archivo. En cambio, una [regla para agentes](guide/configuration.md#cli-permissions) con un valor desconocido se rechaza. Las versiones anteriores a esa [necesitan una copia del archivo antiguo](linux-release.md#remove-or-roll-back).
- **Correcciones.** Todavía no hay una rama para versiones antiguas, así que una corrección llega con la siguiente versión.

## Qué tiene versión

| Interfaz | Versión | Nombres desconocidos |
|---|---|---|
| Línea de comandos, `gladterm GROUP COMMAND` | Ninguna. `gladterm --version` muestra la versión publicada. | Un comando u opción desconocidos fallan con el código 6. |
| `--json` | Ninguna | Pueden aparecer campos nuevos en cualquier momento. Ignora los que no conozcas. |
| `settings.json` | Ninguna. `gladterm settings schema` muestra el esquema de la versión instalada. | Se notifican al iniciar, se sustituyen por los valores predeterminados y se conservan en el archivo. Los valores desconocidos de las reglas para agentes se rechazan. |
| `keys.json` | Ninguna | Una acción desconocida se notifica, se omite y se conserva. |
| `tui.json`, `acp.json`, `hosts.json` | Ninguna | Error |
| Temas de color, `.gladtheme.json` | `version` 1 | Otra versión o un campo desconocido es un error. |
| Disposiciones guardadas | Ninguna | No están pensadas para otros programas |
| Complementos en carpetas, `plugin.toml` | `api = 0`, [experimental](worker.md#plugins-in-folders-experimental) | Otra versión o un campo desconocido es un error. |
| Hooks de Chat, adaptadores de Chat, vistas de panel fijo, `startup.lua`, `window.lua` | Ninguna | Consulta la [guía de extensiones](extensions/README.md). |
| [MCP](mcp.md) | Las versiones fechadas del estándar MCP | `initialize` responde a una versión desconocida con 2025-11-25. Una solicitud que indica su propia versión se rechaza salvo que sea 2026-07-28. |
| Protocolo entre la ventana, la línea de comandos y el servicio | Ninguna | Las solicitudes desconocidas se rechazan. El servicio ignora los campos desconocidos, excepto en `command` y `authorize`, donde los rechaza. Una ventana los rechaza, excepto en `list`. |

El protocolo del socket es interno. Usa la línea de comandos, Lua o MCP en lugar de comunicarte con el socket.

## Para scripts

- Usa `--json` y comprueba el [código de salida](cli.md#exit-codes). El texto para las personas puede cambiar en cada versión, y también el de los errores. El `code` de un error JSON está pensado para scripts.
- El código de salida 4 significa que el comando puede haberse ejecutado. Compruébalo antes de repetirlo.
- `gladterm wait`, `cli`, `lua` y `actions` son anteriores a los demás comandos y tienen [sus propios códigos de salida](cli.md#exit-codes).
- Los comandos no se apoderan del teclado a menos que añadas `--focus` o que ese sea su propósito, como en `tab focus`.

## Durante la alfa y la beta

Los comandos, las opciones, los campos JSON, los ajustes y las interfaces de extensión todavía pueden cambiar. Las pruebas evitan que eso ocurra por accidente. Comparan el código fuente con [los nombres de la 1.0.0-alpha.1](../control/src/commands/published.txt) y fallan si desaparece algo de lo siguiente:

- un comando, una opción, una alternativa que la [referencia de comandos](commands.md) enumera después de “One of”, un campo JSON de sus tablas o un código de salida
- un ajuste, su tipo o una de sus alternativas
- un [ID de acción](actions.md), a menos que el antiguo siga funcionando en `keys.json` y en los scripts

Las pruebas no detectan un cambio de significado, y no cubren las funciones de Lua, los complementos ni los comandos anteriores `wait`, `cli` y `lua`. Tampoco cubren los campos dentro de una lista JSON ni los valores de los campos JSON.

## Promesas a partir de la 1.0.0

Estas promesas empiezan con la primera versión estable. Hasta entonces se aplica la sección anterior.

1. **Estable:** los comandos de la [referencia de comandos](commands.md) con sus opciones, códigos de salida y campos JSON, los ID de acción, `settings.json`, `keys.json`, `tui.json`, `acp.json`, `hosts.json`, los temas con `version` 1 y las funciones documentadas para `startup.lua`, `window.lua` y los adaptadores de Chat. Dentro de la serie 1.x, las versiones añaden elementos. No eliminan ni cambian nada.
2. **No estable:** el texto para las personas, las disposiciones guardadas, el protocolo del socket y todo lo marcado como experimental, como los complementos con `api = 0`.
3. **Sustitución de un nombre:** el nombre antiguo funciona durante el resto de la serie 1.x, y las notas de la versión indican el nuevo.
4. **Ajustes:** cada versión 1.x lee los archivos de todas las versiones 1.x anteriores.
5. **Servicio y ventana:** la ventana de una versión 1.x funciona con el servicio de otra en todo lo que ambas conocen.
6. **Correcciones:** la última versión 1.x recibe correcciones, incluidas las de seguridad.
