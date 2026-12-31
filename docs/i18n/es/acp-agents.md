# Iniciar otros agentes ACP

Para el [panel de terminal actual](agents.md#bash-and-zsh-shortcuts), usa `gladterm inline` en lugar de `gladterm run` en estos ejemplos. Al ejecutar la CLI original de un agente ACP en el terminal, su TUI permanece abierta. Haz clic con el botón derecho en su pestaña y elige **Nueva conversación ACP** para iniciar una conversación independiente en otra pestaña.

En una ventana local de escritorio, sitúa el puntero sobre **+**. Cada vez que se abre el lanzador, comprueba los programas instalados, incluidos Claude Code, Codex y OpenCode. Solo aparecen archivos ejecutables. Selecciona un destino y haz clic en el agente. Los agentes cuyo [programa de terminal reconoce GladTerm](agents.md#launch-from-the-desktop) se inician allí. Haz clic con el botón derecho y elige la opción que termina en **ACP** para utilizar Chat mediante ACP. Los agentes que solo tienen un comando ACP inician Chat directamente. Sitúa el puntero sobre el agente para comprobar qué se ejecutará al hacer clic. El menú comprueba las rutas de los ejecutables sin ejecutar agentes ni iniciar sesión. Omite el ejecutable intermediario del instalador de Copilot para VS Code. El nombre de un ejecutable por sí solo no garantiza su compatibilidad.

GladTerm comprueba los directorios absolutos del PATH del escritorio, después `~/.local/bin` y luego la instalación predeterminada de Node.js mediante NVM en `$NVM_DIR` o `~/.nvm`. Los valores predeterminados numéricos, como `24`, `24.21` y `v24.21.0`, seleccionan la instalación coincidente más reciente. Los alias `node` y `stable` seleccionan la versión instalada más reciente. Para otros alias, inicia GladTerm desde un shell que tenga la versión deseada en PATH. La búsqueda continúa en `~/.cargo/bin`, `~/.bun/bin`, `~/.local/share/pnpm` y `~/.npm-global/bin`. OpenCode, Kimi Code y Grok también comprueban sus propios directorios `~/.opencode/bin`, `~/.kimi-code/bin` y `~/.grok/bin`, respectivamente. Al iniciar desde el menú, se pasa la ruta absoluta del programa al servicio, de modo que un lanzador de npm como `codebuddy --acp` puede utilizar su propia instalación de Node.js.

Los [preajustes de escritorio](../native-ui/src/tabs/launcher/acp.rs) abarcan 46 nombres de ejecutables distintos, tras combinar las entradas duplicadas de Kimi y OpenCode en el registro. Google Antigravity utiliza el [comando oficial `agy acp`](https://antigravity.google/docs/cli/acp/). Si están instalados, Antigravity y OpenCode aparecen en ese orden al final de la primera fila. Sitúa el puntero sobre OpenCode para ver `OpenCode TUI    opencode`. Un clic inicia este programa de terminal. **OpenCode ACP** en el menú contextual ejecuta `opencode acp`. Claude Agent y Codex ACP requieren sus respectivos adaptadores. Si Claude Code o Codex también están instalados, búscalos en el menú contextual de su icono. Los accesos directos habituales de Claude Code y Codex siguen ejecutando sus TUI nativas. Si instalas un programa en un directorio ya incluido en PATH, vuelve a abrir el lanzador. Si cambias PATH, reinicia el escritorio desde ese entorno. Los alias y funciones del shell son locales a este. Utiliza la línea de comandos para indicar un ejecutable personalizado u otros argumentos.

Primero instala un agente de confianza e inicia sesión siguiendo sus propias instrucciones. En un directorio de proyecto, inicia una conversación nueva con el ejecutable instalado. Coloca sus argumentos ACP después del segundo separador `--`.

```sh
gladterm run freehand --acp -- acp
gladterm run kimi --acp -- acp
gladterm run qodercli --acp -- --acp
gladterm run gemini --acp -- --acp
gladterm run qwen --acp -- --acp --experimental-skills
```

Para OpenCode, Claude Agent y Codex, utiliza los [comandos integrados](agents.md#two-way-acp). Estos tres cuentan con pruebas de integración. Una TUI en ejecución no se puede transferir a una sesión ACP nueva iniciando otro programa.

[Freehand 0.1.4 o posterior](https://github.com/microsoft/FreeHand/blob/main/docs/acp.md) utiliza `freehand acp`. Inicia sesión primero con `freehand login`. Freehand puede ejecutar comandos locales sin solicitar permiso mediante ACP. Úsalo solo en un entorno de confianza. Para aislar un proyecto, utiliza un contenedor o una máquina virtual.

## Lanzadores ACP personalizados

Abre **Ajustes → Agentes** y elige **ACP**, o pulsa **Ctrl+,**, **Ctrl+5** y **Alt+2**. La lista empieza por los agentes instalados. Los preajustes de los demás programas aparecen en **No instalados**. El interruptor de cada agente permite [ocultarlo en el menú **+**](agents.md#choose-and-change-agents). Usa **Crear** para añadir otro comando, o selecciona un preajuste para sustituir su comando e imagen de marca. Configura únicamente programas de confianza. Al comprobar un adaptador, se ejecuta el ejecutable seleccionado con los permisos de tu cuenta.

| Campo | Ejemplo | Funcionamiento |
|---|---|---|
| ID | `my-agent` | Usa el nombre del comando CLI que se ejecuta en primer plano para habilitar la acción de Chat en Terminal. Si el ID nuevo se deja vacío, se utiliza el nombre del archivo ejecutable, en Windows sin la extensión. El ID de un preajuste no se puede cambiar. |
| Nombre | `My Agent` | Aparece en el menú Nuevo, la pestaña y Chat. |
| Ruta del archivo | `/opt/My Agent/bin/my-agent` | Introduce el nombre del ejecutable o su ruta absoluta sin comillas. |
| argv | `serve --stdio --profile 'Local work'` | Usa comillas para los argumentos que contienen espacios. En Windows, una barra invertida es un carácter normal, excepto justo delante de una comilla doble. No se invoca ningún shell. Las variables, los patrones de comodines y las tuberías se interpretan literalmente. Usa la configuración de autenticación del propio agente. Los argumentos aparecen en las descripciones emergentes y se guardan como texto sin formato. |
| SVG | `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><circle cx="8" cy="8" r="7" fill="teal"/></svg>` | Pega, si quieres, una imagen vectorial de hasta 256 KiB. Comprueba la vista previa. Los archivos externos y las imágenes ráster incrustadas están deshabilitados. |

**Comprobar adaptador** o **Ctrl+Enter** solicita únicamente la inicialización de ACP v1, con un tiempo de espera de 90 segundos. No crea una sesión ni envía una instrucción. Una respuesta correcta no comprueba el inicio de sesión ni el acceso al modelo. **Guardar** o **Ctrl+S** hace que el lanzador esté disponible en todas las ventanas. **Descartar** elimina los cambios sin guardar del formulario. **Esc** cierra los ajustes una vez que hayas guardado o descartado los cambios. Sitúa el puntero sobre **+** y haz clic en el logotipo para iniciar una conversación nueva. Si el agente también tiene un programa de terminal, haz clic en el logotipo con el botón derecho y elige la opción que termina en **ACP**. Una personalización del preajuste solo modifica el comando ACP. La pestaña **TUI** contiene el programa de terminal.

Selecciona una entrada guardada y usa **Restablecer** para restaurar un lanzador integrado, cuyo estado activado o desactivado se conserva, o **Eliminar** para borrar uno personalizado. Confirma el cambio. Los procesos existentes conservan sus argumentos de inicio. Solo se guardan los campos que difieren del preajuste, en `acp.json`, dentro del [directorio de configuración del perfil](guide/configuration.md). Los inicios explícitos desde la línea de comandos utilizan sus propios argumentos.

## Encontrar un punto de entrada

Estos candidatos proceden del [registro ACP](https://github.com/agentclientprotocol/registry) y de sus [metadatos de distribución](https://cdn.agentclientprotocol.com/registry/v1/latest/registry.json) a fecha de 16 de diciembre de 2026. Las entradas incluyen puentes creados por la comunidad e ID antiguos. La inclusión en esta lista no garantiza la compatibilidad, la aprobación del proveedor ni los derechos de redistribución de un logotipo.

Los nombres de los agentes enlazan a las imágenes del registro para facilitar su identificación. El [registro exige iconos monocromos](https://github.com/agentclientprotocol/registry/blob/main/CONTRIBUTING.md). Todas las compilaciones utilizan las mismas [marcas gráficas en color incluidas](../NOTICE.md#product-names-trademarks-and-fair-use), cuando están disponibles, en Nuevo, las pestañas y Chat. Algunas entradas utilizan el logotipo de una familia de productos, como Kimi para Kimi Code, Snowflake para Cortex Code y LangChain para DeepAgents. La tabla muestra los nombres de los ejecutables de Linux x86-64 cuando están disponibles y, si no, los nombres de paquetes. En el caso de un paquete, consulta su documentación para conocer el comando instalado. Los nombres de los paquetes y los ID del registro no siempre son comandos. Consulta la ayuda de tu versión antes de utilizar estos argumentos. Si no se indican argumentos, omite el separador. GladTerm espera un servidor ACP v1 en la entrada y salida estándar. Un servidor puede omitir los datos de modelo, uso o tareas.

| Agente | ID del registro | Ejecutable o paquete | Argumentos |
|---|---|---|---|
| [Amp](https://cdn.agentclientprotocol.com/registry/v1/latest/amp-acp.svg) | `amp-acp` | `amp-acp` | — |
| [Antigravity](https://cdn.agentclientprotocol.com/registry/v1/latest/antigravity-acp.svg) | `antigravity-acp` | `agy` | `acp --process-per-session` |
| [DeepSeek Harness](https://github.com/deepseek-ai/deepseek-harness/blob/master/docs/cli-help.md) | preajuste local | `dsh` | `--profile acp` |
| [Auggie CLI](https://cdn.agentclientprotocol.com/registry/v1/latest/auggie.svg) | `auggie` | `@augmentcode/auggie` (paquete) | `--acp` |
| [Autohand Code](https://cdn.agentclientprotocol.com/registry/v1/latest/autohand.svg) | `autohand` | `autohand` | `--acp` |
| [Bob](https://cdn.agentclientprotocol.com/registry/v1/latest/bob.svg) | `bob` | `@ibm/bob` (paquete) | `acp` |
| [Claude Agent](https://cdn.agentclientprotocol.com/registry/v1/latest/claude-acp.svg) | `claude-acp` | `claude-agent-acp` | — |
| [Cline](https://cdn.agentclientprotocol.com/registry/v1/latest/cline.svg) | `cline` | `cline` (paquete) | `--acp` |
| [CodeBuddy Code](https://cdn.agentclientprotocol.com/registry/v1/latest/codebuddy-code.svg) | `codebuddy-code` | `@tencent-ai/codebuddy-code` (paquete) | `--acp` |
| [Codex](https://cdn.agentclientprotocol.com/registry/v1/latest/codex-acp.svg) | `codex-acp` | `@agentclientprotocol/codex-acp` (paquete) | — |
| [Cortex Code](https://cdn.agentclientprotocol.com/registry/v1/latest/cortex-code.svg) | `cortex-code` | `cortex` | `acp serve` |
| [Corust Agent](https://cdn.agentclientprotocol.com/registry/v1/latest/corust-agent.svg) | `corust-agent` | `corust-agent-acp` | — |
| [crow-cli](https://cdn.agentclientprotocol.com/registry/v1/latest/crow-cli.svg) | `crow-cli` | `crow-cli` | `acp` |
| [Cursor](https://cdn.agentclientprotocol.com/registry/v1/latest/cursor.svg) | `cursor` | `cursor-agent` | `acp` |
| [DeepAgents](https://cdn.agentclientprotocol.com/registry/v1/latest/deepagents.svg) | `deepagents` | `deepagents-acp` (paquete) | — |
| [Devin](https://cdn.agentclientprotocol.com/registry/v1/latest/devin.svg) | `devin` | `devin` | `acp` |
| [DimCode](https://cdn.agentclientprotocol.com/registry/v1/latest/dimcode.svg) | `dimcode` | `dimcode` (paquete) | `acp` |
| [Dirac](https://cdn.agentclientprotocol.com/registry/v1/latest/dirac.svg) | `dirac` | `dirac-cli` (paquete) | `--acp` |
| [Factory Droid](https://cdn.agentclientprotocol.com/registry/v1/latest/factory-droid.svg) | `factory-droid` | `droid` (paquete) | `exec --output-format acp-daemon` |
| [fast-agent](https://cdn.agentclientprotocol.com/registry/v1/latest/fast-agent.svg) | `fast-agent` | `fast-agent-acp` (paquete) | `-x` |
| [Freehand](https://github.com/microsoft/FreeHand/blob/main/docs/acp.md) | preajuste local | `freehand` | `acp` |
| [Gemini CLI](https://cdn.agentclientprotocol.com/registry/v1/latest/gemini.svg) | `gemini` | `@google/gemini-cli` (paquete) | `--acp` |
| [GitHub Copilot](https://cdn.agentclientprotocol.com/registry/v1/latest/github-copilot-cli.svg) | `github-copilot-cli` | `@github/copilot` (paquete) | `--acp` |
| [GitLab Duo](https://cdn.agentclientprotocol.com/registry/v1/latest/gitlab-duo.svg) | `gitlab-duo` | `duo-linux-x64` | `acp` |
| [GLM Agent](https://cdn.agentclientprotocol.com/registry/v1/latest/glm-acp-agent.svg) | `glm-acp-agent` | `glm-acp-agent` (paquete) | — |
| [goose](https://cdn.agentclientprotocol.com/registry/v1/latest/goose.svg) | `goose` | `goose` | `acp` |
| [Grok Build](https://cdn.agentclientprotocol.com/registry/v1/latest/grok-build.svg) | `grok-build` | `@xai-official/grok` (paquete) | `agent stdio` |
| [Harn](https://cdn.agentclientprotocol.com/registry/v1/latest/harn.svg) | `harn` | `harn` | `serve acp` |
| [Junie](https://cdn.agentclientprotocol.com/registry/v1/latest/junie.svg) | `junie` | `junie` | `--acp=true` |
| [Kilo](https://cdn.agentclientprotocol.com/registry/v1/latest/kilo.svg) | `kilo` | `kilo` | `acp` |
| [Kimchi](https://cdn.agentclientprotocol.com/registry/v1/latest/kimchi.svg) | `kimchi` | `kimchi` | `--mode acp` |
| [Kimi CLI (Legacy)](https://cdn.agentclientprotocol.com/registry/v1/latest/kimi.svg) | `kimi` | `kimi` | `acp` |
| [Kimi Code](https://cdn.agentclientprotocol.com/registry/v1/latest/kimi-code.svg) | `kimi-code` | `@moonshot-ai/kimi-code` (paquete) | `acp` |
| [Kiro CLI](https://cdn.agentclientprotocol.com/registry/v1/latest/kiro.svg) | `kiro` | `kiro-cli` | `acp` |
| [MiniMax Code](https://cdn.agentclientprotocol.com/registry/v1/latest/minimax-code.svg) | `minimax-code` | `@minimax-ai/code-acp` (paquete) | `acp` |
| [Minion Code](https://cdn.agentclientprotocol.com/registry/v1/latest/minion-code.svg) | `minion-code` | `minion-code` (paquete) | `acp` |
| [Mistral Vibe](https://cdn.agentclientprotocol.com/registry/v1/latest/mistral-vibe.svg) | `mistral-vibe` | `vibe-acp` | — |
| [Muse Code](https://cdn.agentclientprotocol.com/registry/v1/latest/muse-code.svg) | `muse-code` | `muse` | `acp` |
| [Nova](https://cdn.agentclientprotocol.com/registry/v1/latest/nova.svg) | `nova` | `@compass-ai/nova` (paquete) | `acp` |
| [OpenCode](https://cdn.agentclientprotocol.com/registry/v1/latest/opencode.svg) | `opencode` | `opencode` | `acp` |
| [OpenCode (ID antiguo)](https://cdn.agentclientprotocol.com/registry/v1/latest/opencode-v2.svg) | `opencode-v2` | `opencode` | `acp` |
| [pi ACP](https://cdn.agentclientprotocol.com/registry/v1/latest/pi-acp.svg) | `pi-acp` | `pi-acp` (paquete) | — |
| [Poolside](https://cdn.agentclientprotocol.com/registry/v1/latest/poolside.svg) | `poolside` | `pool-linux-amd64` | `acp` |
| [Qoder CLI](https://cdn.agentclientprotocol.com/registry/v1/latest/qoder.svg) | `qoder` | `@qoder-ai/qodercli` (paquete) | `--acp` |
| [Qwen Code](https://cdn.agentclientprotocol.com/registry/v1/latest/qwen-code.svg) | `qwen-code` | `@qwen-code/qwen-code` (paquete) | `--acp --experimental-skills` |
| [siGit Code](https://cdn.agentclientprotocol.com/registry/v1/latest/sigit.svg) | `sigit` | `sigit-linux-amd64` | — |
| [Stakpak](https://cdn.agentclientprotocol.com/registry/v1/latest/stakpak.svg) | `stakpak` | `stakpak` | `acp` |
| [VT Code](https://cdn.agentclientprotocol.com/registry/v1/latest/vtcode.svg) | `vtcode` | `vtcode` | `acp` |
