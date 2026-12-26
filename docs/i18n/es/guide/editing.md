# Editar un borrador

[Guía](README.md) · [Chat](terminal.md#chat)

En un borrador de Chat, pulsa **Ctrl+Z** para deshacer y **Ctrl+Shift+Z** o **Ctrl+Y** para rehacer. Estos atajos modifican el campo que tiene el foco. En la cuadrícula del terminal original, el programa en ejecución sigue recibiendo sus teclas habituales.

- **Ctrl+Left** y **Ctrl+Right** permiten avanzar o retroceder por palabras en todos los campos de texto y en Editor. Mantén pulsada la tecla Shift para seleccionar. **Ctrl+Backspace** y **Ctrl+Delete** borran una palabra en cada cursor de texto. El desplazamiento por palabras en textos chinos y japoneses se basa en un diccionario.
- Una secuencia continua de escritura cuenta como una sola modificación. Mover el cursor de texto o detenerse un segundo inicia otra. Pegar, cortar, insertar una plantilla o confirmar una sugerencia del método de entrada se deshace en un solo paso.
- Deshacer restaura la selección anterior. Escribe sobre ella para sustituir ese texto. Una modificación nueva descarta los pasos que se podían rehacer.
- **Ctrl+S** guarda un borrador en esta pestaña. **Ctrl+R** abre el campo de búsqueda. Usa **Esc** o **×** para volver al borrador original. Después de elegir un resultado, pulsa **Ctrl+Z** para recuperar el borrador al que sustituyó.

Cada campo conserva en memoria hasta 128 modificaciones y 1 MiB de texto modificado. Una modificación mayor borra el historial de deshacer. Cuando Chat borra un mensaje enviado, también elimina su historial de deshacer. Usa **Ctrl+R** para buscar mensajes guardados. Deshacer nunca retira un mensaje del programa en ejecución.

## Varias selecciones en el editor de archivos

- Pulsa **Ctrl+D** para seleccionar la palabra en la que está el cursor de texto. Vuelve a pulsarlo para añadir la siguiente coincidencia exacta. También puedes seleccionar primero un fragmento. **Ctrl+Shift+L** selecciona todas las coincidencias de la palabra actual o de la selección de una sola línea, hasta un máximo de 10 000. Usa **Reemplazar todo** si hay más.
- Para un patrón, abre **Buscar** con **Ctrl+F**, introduce la consulta y pulsa **Alt+Enter**. Esto selecciona todas las coincidencias y devuelve el foco al editor. La búsqueda respeta las opciones de mayúsculas y minúsculas, palabras completas, expresiones regulares y el ámbito de búsqueda actual.
- **Alt+click** añade o elimina un cursor de texto. Escribe, pega, pulsa Intro o borra texto en cada cursor. Copiar y Cortar unen los fragmentos seleccionados en el orden del documento, separados por un salto de línea.
- **Esc** elimina las selecciones adicionales. **Ctrl+Z** deshace todo un lote de modificaciones a la vez.

## Contraer bloques de código en el editor de archivos

Mueve el puntero sobre el editor para ver las flechas junto a los números de línea. Haz clic en una flecha hacia abajo para ocultar las líneas que corresponden a esa línea. Haz clic en la flecha hacia la derecha o en los tres puntos que siguen a la línea del bloque contraído para mostrarlos de nuevo. La descripción emergente de los puntos indica cuántas líneas están ocultas. Un bloque anidado permanece contraído al volver a expandir el bloque superior.

| Acción | Linux y Windows | macOS |
| --- | --- | --- |
| Contraer el bloque que contiene el cursor de texto. Si repites la acción, se contrae el bloque que lo contiene. | Ctrl+Shift+[ | Cmd+Option+[ |
| Expandir el bloque en el que está el cursor de texto | Ctrl+Shift+] | Cmd+Option+] |

**Contraer todo**, **Expandir todo** y **Contraer hasta el nivel 1** a **3** no tienen atajos asignados inicialmente. Búscalos en la paleta de comandos o en **Contraer bloques**, en el menú contextual del texto, o [asígnales teclas](configuration.md#keyboard-shortcuts). Las teclas solo funcionan mientras el texto tiene el foco. En un terminal se envían al programa. Si tu distribución de teclado no tiene teclas para los corchetes, elige otras.

La contracción de bloques funciona sin un servidor de lenguaje:

- **Markdown** contrae cada encabezado hasta el siguiente encabezado del mismo nivel o de un nivel superior. También se contraen los bloques de código delimitados, los metadatos iniciales, los comentarios y los elementos de listas con sangría. **Contraer hasta el nivel 2** muestra los encabezados de los niveles 1 y 2. Esto también se aplica al seleccionar Markdown como lenguaje de otro archivo.
- **Otros archivos** se contraen por sangría. Las líneas en blanco dentro de un bloque se contraen con él. Una llave de cierre alineada con la cabecera permanece visible. También se pueden contraer las regiones que van de `#region` a `#endregion` y los comentarios `/* */` de varias líneas. Una línea que termina con un corchete, paréntesis o llave de apertura se contrae hasta su delimitador de cierre, aunque haya líneas intermedias con menos sangría. **Contraer hasta el nivel 2** contrae los bloques dentro de los bloques del nivel más externo.

Las flechas arriba y abajo saltan las líneas ocultas. Si una selección abarca un bloque contraído, incluye su contenido al copiarla, sustituirla o eliminarla.

Buscar e Ir a la línea expanden un bloque cuando el cursor de texto entra en él. Editar una cabecera o una línea oculta expande su bloque. Los demás bloques contraídos se mantienen al escribir, deshacer, rehacer, guardar o editar en otra vista y cuando el archivo cambia en el disco. **Descartar** y volver a cargar el archivo expanden todos los bloques. En el límite de un bloque contraído, Delete o Backspace muestran el salto de línea oculto antes de que puedas eliminarlo. Varias modificaciones a la vez pueden expandir los bloques que haya entre ellas. La contracción de bloques es local a esta vista, termina cuando cierras el archivo y nunca modifica el texto guardado.

Desde la línea de comandos, usa `gladterm editor fold` y `gladterm editor unfold` con un número de línea o `--all`, o `gladterm editor fold --level 2`.
