# Solución de problemas

[Guía](README.md) · [Recuperación de sesiones](workspace.md#reattach-and-restore) · [SSH](remote.md)

Empieza por comprobar el host, el número de sesión y si tienes el control de esta. Antes de repetir un comando o de reenviar una instrucción a un agente, comprueba la pantalla real del programa. La falta de respuesta puede significar que el host recibió la entrada antes de que se perdiera la conexión.

## ¿En qué pantalla estoy?

| Pantalla | Qué hace F5 |
|---|---|
| Sesiones | Actualiza la lista de sesiones del host |
| Búsqueda en terminales | Actualiza las terminales seleccionadas y repite la búsqueda |
| Búsqueda de archivos | Repite la búsqueda de archivos con la carpeta y los filtros actuales |
| Conversaciones con IA | Vuelve a leer los mensajes guardados para incluir tus nuevas instrucciones y las respuestas recientes de los agentes |
| Sin conexión | Vuelve a conectar con la instancia de servicio y sesión originales |

Usa **F6** para alternar entre el programa original y Chat en una sesión gestionada de Claude Code, Codex u OpenCode. En Linux, esto también funciona con [Antigravity](../agents.md#antigravity-in-its-terminal). Las sesiones ACP muestran en su lugar el registro de conexión. Un shell normal no tiene vista de Chat.

## Falta una función nueva tras actualizar

Comprueba primero el lanzador. `gladterm --version` imprime la versión instalada, y `gladterm update service` imprime la versión del servicio en ejecución. **Reiniciar ventana** en **Ajustes → Acerca de y actualizaciones** carga un cliente actualizado. Un servicio que ya estaba en ejecución conserva su código y PTY anteriores. Por ejemplo, la nueva aplicación de escritorio puede [guardar una zona seleccionada](terminal.md#save-a-screenshot) aunque el servicio anterior todavía no permita exportar el historial.

Utiliza el mismo perfil para enumerar sesiones y comprobar si hay trabajo en los shells desvinculados. Para sustituir el servicio, utiliza [Reiniciar servicio](README.md#restart-after-an-update), que pide confirmación antes de terminar nada. Para SSH, comprueba el servicio en el host remoto. Nunca finalices una sesión solo para diagnosticar una diferencia de versiones.

## Bash deja restos de texto al cambiar el tamaño

Si un prompt de colores se ajusta a varias líneas junto a Archivos y Editor y el cursor se desplaza al interior del prompt al ensanchar la ventana, comprueba `bash --version` en el host de la sesión. Los parches GNU [20 de Bash 5.3](https://ftp.gnu.org/gnu/bash/bash-5.3-patches/bash53-020) y [6 de Readline 8.3](https://ftp.gnu.org/gnu/readline/readline-8.3-patches/readline83-006) corrigen el cálculo de la anchura del prompt. Utiliza un paquete con la corrección e inicia un shell nuevo. Volver a vincularte a una sesión conserva el proceso del shell existente.

Bash 5.1 y anteriores también dejan copias de un prompt de una sola línea más ancho que la ventana cuando cambias su tamaño. Bash 5.2 y Zsh 5.8 o posterior vuelven a dibujar ese prompt limpiamente.

Si el host aún no puede actualizarse, un prompt corto evita que se divida en varias líneas. Con un prompt de Bash vacío, ejecuta `PS1='\$ '` para probarlo en este shell. Para mantener la ruta en su propia línea, prueba `PS1='\w\n\$ '`. Ningún comando modifica los archivos de inicio del shell. En las versiones afectadas, Readline puede enviar un desplazamiento del cursor sin borrado cuando pulsas Retroceso. GladTerm debe conservar el texto original para los programas que se desplazan deliberadamente sobre él.

## Sesiones e inicio

- **Se agotó el tiempo de una solicitud de apertura.** Ejecuta `gladterm list --details` en el mismo host, con el mismo prefijo `--socket` si procede. Si hay una sesión nueva, vincúlate a ella. Repetir el lanzamiento puede ejecutar el comando dos veces.
- **El host está ocupado.** Elige **Desvincular panel** en la paleta de comandos para los paneles inactivos y liberar así conexiones. Comprueba los límites de procesos del escritorio, el servicio y SSH si utilizas muchas sesiones.
- **La ventana es de solo lectura.** Pide al cliente que tiene el control que lo ceda. Un cliente desconectado puede conservar el control hasta que el host detecte que la conexión se ha cerrado. Recibir la pantalla final de un programa terminado tampoco deja nada en lo que escribir. En ese caso, inicia un shell nuevo.
- **Se perdió la conexión.** Restablece el túnel o la conexión con el servicio y haz clic en **Volver a conectar**. Si el proceso SSH anterior aún está terminando, espera a que termine. Si el servicio se ha reiniciado, copia cualquier borrador restante y abre una nueva lista de sesiones. Un ID reutilizado puede designar un programa completamente distinto.
- **La última ventana no se ha vuelto a abrir.** Activa **Restaurar la disposición anterior** en [Inicio](configuration.md#startup) y ejecuta `gladterm` sin `open`. Solo la ventana principal guarda su disposición. Una ventana creada con **Nueva ventana** o `gladterm open` no cambia la disposición guardada, aunque sea la última que cierres. Si se recuperan las herramientas, pero faltan las terminales, comprueba que sigue en ejecución el mismo servicio. Si cerraste todas las pestañas antes de cerrar la ventana, es normal que el espacio de trabajo esté vacío. Usa **Ctrl+Shift+O** para volver a vincularte a una sesión. Si falla la conexión o [last-window.json](workspace.md#restore-a-window) está dañado, elige **Reintentar la carga de la lista** para vincularte manualmente. Si el guardado falla, pulsa **Esc** para seguir trabajando y comprueba los permisos de escritura del directorio de estado.
- **Una conversación de un agente no ha continuado.** Lee el motivo en el panel, corrige el problema y elige **Reintentar**. Si el panel ofrece **Continuar aquí**, cierra antes la conversación en todos los demás lugares. Algunos programas y sesiones [no se pueden recuperar](../agents.md#continuing-after-a-restart).
- **El estado de un agente es incorrecto o Desconocido.** Ejecuta `gladterm explain ID` para ver [qué fuente o regla lo determinó](../agents.md#status-of-agents-without-events). Puedes añadir tus propias reglas.
- **Se inicia un shell distinto del esperado.** Comprueba el entorno de lanzamiento y el [script de inicio](configuration.md#what-runs-when-a-session-starts) del servicio. Para probar un shell concreto, ejecuta `gladterm open -- /bin/bash`. Cambiar una variable de entorno en un shell existente solo afecta a sus descendientes.

## Entrada y visualización

- **Escritura en pausa.** Termina o cancela cualquier [composición de un método de entrada](terminal.md#input-methods) y sigue las indicaciones del pie del panel. Tras una conexión lenta o una entrada rechazada, comprueba que el programa no haya recibido un comando incompleto antes de pulsar Intro.
- **Envío en pausa.** Abre **Adaptador**, copia el borrador local y usa **F6** para comprobar el prompt. Resuelve cualquier aprobación pendiente o texto ya introducido en el propio programa. Una coincidencia del programa en primer plano no basta para determinar que el agente esté listo.
- **Atajos inesperados.** Comprueba **Ctrl+Alt+K**. GladTerm omite las entradas de `keys.json` que no puede usar y las indica al abrir la paleta. Si el archivo no es un JSON válido, todos los atajos conservan sus valores predeterminados. Corrige el archivo y las ventanas abiertas aplicarán los cambios de inmediato.
- **GladTerm se abre con los ajustes predeterminados y muestra un error.** No ha podido leer [settings.json](configuration.md#edit-settingsjson) y no modifica el archivo. El mensaje indica el archivo y el lugar del error. Corrígelo en otro editor y todas las ventanas aplicarán los cambios de inmediato. Para empezar de nuevo, usa **Restablecer todo** en Ajustes.
- **Un programa dejó la terminal con colores, caracteres o modos incorrectos.** Ejecuta `gladterm terminal reset --session N`. El programa sigue en ejecución, pero la pantalla y el historial de desplazamiento se borran. Pulsa **Ctrl+L** para volver a dibujar un prompt.
- **Faltan símbolos o el escritorio está en blanco.** Comprueba que la familia tipográfica configurada esté instalada e incluya los glifos necesarios. Verifica la sesión gráfica, el controlador gráfico y los [requisitos de compilación](README.md#build-and-install). En un host sin entorno gráfico puedes usar `gladterm open --detach` y conectarte desde un escritorio en otro equipo.
- **Aparecen controles nuevos, pero una función no está disponible.** Tras instalar, puede que siga en ejecución un servicio antiguo. Conserva intacto el trabajo en curso y [prueba la nueva versión por separado](README.md#isolate-a-development-build). [Cambia de servicio](README.md#update-or-uninstall) cuando termines las sesiones anteriores.
