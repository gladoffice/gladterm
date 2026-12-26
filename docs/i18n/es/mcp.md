# Servidor MCP de GladTerm

Usa un cliente MCP para inspeccionar ventanas locales de GladTerm. También puedes permitir que un cliente de confianza dé el foco a los paneles existentes de **una sola** ventana y los reorganice. Inicia el servidor en el host del escritorio con el usuario que ejecuta GladTerm. Se comunica por la entrada y la salida estándar y no abre ningún puerto de red.

Las acciones de disposición requieren una ventana con sesiones exclusivamente locales. Utiliza identificadores explícitos de paneles locales en ventanas que combinan sesiones locales y SSH.

## Conectar un cliente

Si tu cliente usa `mcpServers`, añade esta entrada a su configuración. Sustituye `gladterm` por la ruta absoluta del ejecutable si el cliente no lo encuentra en su PATH.

```json
{
  "mcpServers": {
    "gladterm": { "command": "gladterm", "args": ["mcp"] }
  }
}
```

Pide al cliente que enumere las ventanas y muestre el panel activo de cada una. La configuración por defecto expone una herramienta de solo lectura. Para comprobar el resultado directamente desde una copia del repositorio, abre una ventana de GladTerm y ejecuta el siguiente comando en otra terminal.

```sh
./gladterm mcp <<'MCP'
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"check","version":"1"}}}
{"jsonrpc":"2.0","method":"notifications/initialized"}
{"jsonrpc":"2.0","id":2,"method":"tools/list"}
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"gladterm_list_windows","arguments":{}}}
MCP
```

Lee `result.structuredContent.windows` en la respuesta 3. Cada `window` es un identificador numérico de un espacio de trabajo local. Dos espacios de trabajo del mismo proceso tienen identificadores distintos. Cada elemento de `panes` indica un identificador `pane` local a la ventana, la posición `tab` actual (contando desde uno, o `null` si no está en una pestaña), `active`, `watching`, `rows` y `cols`. El mismo JSON está disponible como texto para los clientes que solo muestran `content`. Considera temporales los identificadores de ventana y panel. Actualiza la lista después de reorganizar las pestañas.

## Conceder acceso a la disposición

Sustituye `12345` por un identificador de ventana actual y reinicia el servidor MCP desde tu cliente.

| Argumentos del servidor | Acceso |
| --- | --- |
| `["mcp"]` | Leer los metadatos de todas las ventanas locales |
| `["mcp","--window","12345"]` | Leer metadatos solo de esta ventana |
| `["mcp","--window","12345","--layout"]` | Leer metadatos y modificar la disposición solo de esta ventana |

El cliente no puede cambiar el alcance en una llamada a una herramienta. Consulta el identificador actual después de volver a abrir una ventana. El mismo número puede reutilizarse cuando termina un proceso. **Los cambios de foco afectan a dónde llega tu siguiente pulsación de tecla.** Activa la confirmación en el cliente si alguien va a escribir en la misma ventana. Los cambios de disposición pueden modificar el tamaño de una TUI en ejecución.

| Herramienta | Argumentos de ejemplo | Efecto |
| --- | --- | --- |
| `gladterm_list_windows` | `{}` | Devuelve los metadatos anteriores |
| `gladterm_activate_pane` | `{"pane":3}` | Da el foco al panel indicado |
| `gladterm_activate_tab` | `{"tab":2}` | Selecciona la segunda pestaña |
| `gladterm_layout` | `{"action":"pane.balance"}` | Iguala el tamaño de las divisiones de la pestaña activa |

Solo la primera herramienta está disponible si no se especifica `--layout`. La herramienta de disposición recibe una acción de la siguiente lista.

| Objetivo | Acciones |
| --- | --- |
| Cambiar de pestaña | `tab.next`, `tab.previous`, `tab.last` |
| Reordenar pestañas | `tab.move_left`, `tab.move_right` |
| Dar el foco a paneles | `pane.next`, `pane.left`, `pane.right`, `pane.up`, `pane.down` |
| Cambiar el tamaño de paneles | `pane.widen`, `pane.narrow`, `pane.taller`, `pane.shorter`, `pane.zoom`, `pane.balance` |
| Reorganizar paneles | `pane.rotate`, `pane.to_tab` (mover el panel existente a su propia pestaña) |

Ninguna herramienta expone títulos, texto de terminal, identificadores de instancia del servicio, identificadores de sesión ni contenido del portapapeles. Ninguna inicia un PTY, ejecuta comandos de shell, envía entrada ni aprueba una solicitud. Estas restricciones se aplican a este servidor MCP. Un agente que pueda ejecutar comandos en un shell puede usar en su lugar la [línea de comandos](cli.md), donde se aplican los [permisos de los agentes](cli.md#permissions-of-agents). También se aplican a los agentes que inician este servidor.

## Protocolo y resolución de problemas

- El [transporte stdio](https://modelcontextprotocol.io/specification/2026-07-28/basic/transports/stdio) admite un mensaje JSON-RPC 2.0 UTF-8 por línea, de hasta 1 MiB incluido el salto de línea. Las líneas que superan el límite se descartan hasta el siguiente salto de línea. Cierra stdin para detener el servidor. Las llamadas se ejecutan secuencialmente. Las notificaciones no reciben respuesta ni pueden desencadenar acciones. Cancelar no puede deshacer una acción que ya se envió a una ventana.
- Los [clientes que operan por solicitud](https://modelcontextprotocol.io/specification/2026-07-28/basic/index) pueden usar [server/discover](https://modelcontextprotocol.io/specification/2026-07-28/server/discover), `ping`, `tools/list` y `tools/call`. Incluye `"io.modelcontextprotocol/protocolVersion":"2026-07-28"` y `"io.modelcontextprotocol/clientCapabilities":{}` en `params._meta` en cada solicitud. Una versión no compatible devuelve `-32022`.
- Los [clientes con negociación inicial](https://modelcontextprotocol.io/specification/2025-11-25/basic/lifecycle) pueden negociar `2025-11-25`, `2025-06-18` o `2025-03-26` mediante `initialize` y luego enviar `notifications/initialized`, como en el ejemplo.
- Si una herramienta es desconocida (`-32602`), comprueba `tools/list` y las opciones de lanzamiento. Si recibes `result.isError: true`, comprueba los argumentos contra el esquema de la herramienta y vuelve a inspeccionar la ventana. Algunas acciones requieren varios paneles o pestañas. Evita repetir a ciegas una llamada fallida, especialmente una alternancia de estado o una rotación.
