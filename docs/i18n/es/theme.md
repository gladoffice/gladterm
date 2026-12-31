# Apariencia de GladTerm y configuración de la terminal

Haz clic en el logotipo o pulsa **Ctrl+,** para abrir la ventana de configuración. **Ctrl+1** abre **Apariencia**, **Ctrl+2** abre **Fuentes y disposición** y **Ctrl+6** abre **Idioma**. En una ventana pequeña, desplázate por la página con la rueda o con **Page Up** y **Page Down**. **Restablecer**, **Cancelar** y **Guardar** permanecen visibles.

Pulsa **Ctrl+F** para buscar en todas las páginas en inglés o en el idioma actual. Los resultados se actualizan mientras escribes. Pulsa **Intro** para abrir el resultado más relevante. **Esc** borra la búsqueda. Puedes seguir usando de **Ctrl+1** a **Ctrl+9** y **Ctrl+0** para cambiar de página, o **Ctrl+S** para guardar, aunque el cuadro de búsqueda tenga el foco. Usa el botón de información para mostrar u ocultar las descripciones.

En las páginas de apariencia y fuentes, **Tab** empieza en el campo **Hexadecimal** o en el nombre de la fuente y recorre los controles en orden. **Shift+Tab** retrocede. Un contorno señala el control actual. **←/→** o **↑/↓** cambian una opción o un número. **Intro** o **Espacio** pulsan un botón, abren una lista o pasan a la opción siguiente. En un valor numérico o un campo de texto, **Intro** guarda los cambios.

## Apariencia

El valor predeterminado de **Barras de desplazamiento** es **Activado**. Cuando el contenido desborda el área visible, arrastra el tirador del borde derecho para desplazarte o haz clic en la pista para saltar a otra posición. Una segunda barra en la parte inferior permite desplazar horizontalmente imágenes ampliadas, páginas y código sin ajuste de línea. El tirador se ensancha al situar el puntero encima. Al desactivar esta opción, se ocultan las barras superpuestas, pero la rueda y los atajos de teclado siguen funcionando. En la terminal, **Shift+Home** y **Shift+End** llevan a la salida más antigua y a la más reciente. Las teclas de dirección siguen enviándose al programa en ejecución.

En **Modo de color**, elige **Oscuro** (predeterminado) o **Claro**. Pulsa **Alt+4** para alternar entre ambos.

Al cambiar de modo se mantiene el esquema actual, incluso si la selección no se ha guardado. Por ejemplo, elige **Brasa** en el modo oscuro y cambia al claro para previsualizar la versión clara de **Brasa**. Al editar un color individual, el esquema se convierte en [**Personalizado**](#save-and-exchange-colors). Cada modo mantiene sus propios colores personalizados. **Cancelar** descarta los cambios de ambos modos.

1. Abre **Esquema de colores** con **Alt+1** y elige **Gris grafito**, **Cielo**, **Negro clásico** (**Blanco clásico** en modo claro), **Orquídea**, **Brasa**, **Marrón oscuro**, **Verde bosque**, **Rojo rubí**, **Laguna** o **Dorado miel**. Gris grafito es el esquema predeterminado de ambos modos. Esta opción controla los colores de la ventana y el chat. Elige por separado los de la terminal y el editor.
2. Haz clic en el lápiz junto a la paleta que quieres editar. Abre **Elemento al que aplicar color** con **Alt+2** y selecciona un elemento o un color de **ANSI 0** a **ANSI 15**. En ambos menús, usa **↑** y **↓** para desplazarte, **Intro** para elegir y **Esc** para cerrar. Para editar directamente un color ANSI, haz clic en su muestra en la vista previa de la terminal. Sitúa el puntero sobre ella para ver el índice y el valor hexadecimal.
3. Haz clic en la muestra de **Color** junto al campo **Hexadecimal** o pulsa **Alt+3**. Arrastra por la franja de tono y elige un matiz en el cuadrado. Usa las teclas de dirección para cambiar la saturación y el brillo, **Alt+←/→** para cambiar el tono y **Shift** para hacer ajustes más pequeños. **Listo** o **Intro** conservan la vista previa. **Restaurar** o **Esc** recuperan el color inicial. Para especificar un color exacto, pulsa **Tab** después de abrir la página Apariencia y escribe un valor hexadecimal como `#38bdf8`.
4. Reduce la **Opacidad del fondo** para ver el escritorio a través de los fondos de los paneles después de guardar. Prueba primero con el 90 %. Los botones ajustan la opacidad en pasos de cinco puntos porcentuales, del 50 % al 100 %. El valor predeterminado es el 100 % (opaco). El efecto requiere un compositor compatible con ventanas transparentes. La composición del escritorio puede consumir más tiempo de GPU, sobre todo cuando se mueven las ventanas situadas detrás de la terminal.
5. Activa **Desenfoque del fondo** o pulsa **Alt+5** en la página Apariencia. El desenfoque está desactivado de forma predeterminada. Ajusta la opacidad por debajo del 100 % y guarda. Al 100 %, GladTerm recuerda el estado del interruptor y omite la solicitud de desenfoque. Un compositor de Wayland compatible controla la intensidad del desenfoque. En X11 y en escritorios sin compatibilidad con el desenfoque, el fondo sigue siendo translúcido. Si el desplazamiento o las animaciones del escritorio parecen más lentos, desactiva primero el desenfoque.

Terminal, Chat, Sesiones, Archivos, Editor y Git mezclan sus fondos con el del escritorio, tanto en las divisiones como en los paneles fijos. El texto, las barras de herramientas, los menús, los campos de entrada, las burbujas de mensajes, las selecciones y los fondos ANSI o RGB explícitos conservan sus colores. Un programa a pantalla completa que pinte todas las celdas puede cubrir el área transparente.

Haz clic en **Terminal**, **Chat** o **Editor** en la vista previa de Apariencia o Fuentes y disposición. Estas pestañas cambian el ejemplo sin alterar tu trabajo. En Apariencia, el ejemplo de la terminal incluye colores ANSI en los que puedes hacer clic. El ejemplo del chat muestra un mensaje, el área de redacción y una línea de estado de muestra. El editor utiliza su propia fuente y resalta una función de Rust.

### Temas de la terminal y del editor

Elige un **Tema de la terminal** (**Alt+7**) para establecer el color de primer plano, el fondo, el cursor, la selección y los 16 colores ANSI predeterminados. **Tema del editor** (**Alt+6**) se establece inicialmente en **Seguir la terminal**. Elige un tema independiente para el editor si quieres colores de sintaxis distintos. La paleta del editor también se aplica al editor JSON de la configuración y a las vistas previas de código fuente de solo lectura. Una importación que contiene solo un tema de terminal no tiene colores de editor correspondientes, por lo que, en ese caso, **Seguir la terminal** utiliza GladTerm.

Abre la [comparación de temas](color-study.html) en el navegador. Si estás explorando GitHub, descarga antes el archivo HTML. Elige un tema de la izquierda y usa **Tema de la terminal** para compararlo con otra paleta de terminal. Coloca el puntero sobre una muestra para ver su color y su contraste con el fondo mostrado.

Los 17 pares son GladTerm (predeterminado), GitHub, Catppuccin, VS Code 2026, VS Code +, One Dark Pro, Dracula Official, Night Owl, Gruvbox, Kanagawa, Modus, Monokai, Paraiso, Rosé Pine, Solarized, Tokyo Night y Xcode. Consulta los [créditos](../NOTICE.md#editor-and-terminal-palettes) para conocer las fuentes y adaptaciones.

**Usar siempre el fondo del esquema de colores** está activado de forma predeterminada. La terminal y el editor comparten el fondo del esquema de colores de la ventana y mantienen sus propios colores de texto, ANSI y de sintaxis. Desactiva esta opción para utilizar el fondo de cada tema. Con GladTerm, ambas vistas usan `#11151f` en modo oscuro y `#f8fbff` en modo claro. El tema GitHub utiliza `#0d1117` y `#f7f7f7`. La exportación siempre utiliza las paletas subyacentes.

### Guardar e intercambiar colores

Selecciona un lápiz y abre **Editar colores** (**Alt+8**). Al guardar los colores editados nunca se modifica el tema original. Se convierten en el tema **Personalizado**, que aparece después de los temas integrados de la lista. El esquema de colores, el tema de la terminal y el tema del editor tienen cada uno un **Personalizado**, que se sustituye con la siguiente edición. Si modificas los colores de otro tema mientras hay un **Personalizado** distinto guardado, aparece un aviso encima de la vista previa. **Guardar como** conserva los colores con un nombre que elijas. También puedes cambiar el nombre de **Personalizado**. Con la siguiente edición se crea entonces uno nuevo. Tanto **Personalizado** como los temas propios se pueden renombrar o eliminar. **Restaurar valores predeterminados** restablece la paleta seleccionada. El botón **Restablecer** de la página restablece todas las preferencias de Apariencia.

**Exportar** guarda inmediatamente la paleta seleccionada en un archivo. **Exportar todos los colores** incluye la ventana, la terminal y el editor. Elige un formato con el ratón o con **↑** y **↓**, y elige una ruta absoluta que no esté en uso. Para importar, selecciona un archivo, revisa la vista previa, elige qué secciones utilizar y confirma. **Guardar** aplica los cambios de la biblioteca junto con la configuración. **Cancelar** descarta los cambios pendientes.

GladTerm detecta el formato de los archivos importados:

| Aplicación | Archivo | Importación | Exportación |
|---|---|---|---|
| GladTerm | `.gladtheme.json` | Ventana, terminal, editor | Ventana, terminal, editor |
| VS Code | `.vsix`, un tema `.json` o el `package.json` de una extensión | Ventana, terminal, editor | Terminal, editor |
| Zed | Tema `.json` | Ventana, terminal, editor | Terminal, editor |
| iTerm2 | `.itermcolors` | Terminal | Terminal |
| Ghostty | Archivo de tema | Terminal | Terminal |
| Kitty | `.conf` | Terminal | Terminal |
| Alacritty, WezTerm | `.toml` | Terminal | Terminal |
| Windows Terminal | Esquema `.json` o el `settings.json` completo | Terminal | Terminal |
| Sublime Text | `.sublime-color-scheme` | Editor | |
| Sublime Text, TextMate | `.tmTheme` | Editor | |
| JetBrains | `.icls` | Editor | |

- Muchos archivos solo contienen colores oscuros o claros. GladTerm rellena ese modo y conserva los colores actuales en el otro. Si un archivo contiene una versión clara y otra oscura de un tema, GladTerm las importa como un par. Si contiene varios temas, elige uno.
- Los formatos de terminal contienen un único modo. Al exportar se utiliza el modo que se muestra en la configuración.
- El editor tiene siete colores de sintaxis. Otras aplicaciones tienen más, por lo que GladTerm elige la correspondencia más próxima. Mezcla los colores transparentes con el fondo.
- Un esquema de JetBrains solo contiene lo que difiere de su esquema padre. GladTerm añade los colores de los padres **Default** y **Darcula**. Con cualquier otro padre, los colores que el archivo omite siguen los colores del texto y del fondo. Si estos también faltan, son negro y blanco.
- **Usar siempre el fondo del esquema de colores** también se aplica a los temas importados. Desactiva esta opción para ver el fondo del tema.
- GladTerm solo lee colores. Nunca ejecuta código de una extensión. Comprueba la licencia de un tema antes de compartirlo.

**Pestaña** da color a las pestañas inactivas. **Instrucción** establece el fondo de tus mensajes en el chat. **Área de redacción** da color al área que rodea el cuadro de texto y **Entrada** al propio cuadro.

La configuración muestra una vista previa del esquema mientras lo editas. Después de guardar, **Estado** también da color a paneles como Sesiones, **Barra de herramientas** da color a los menús, **Pestaña** da color a los controles y **Color de acento** señala acciones y selecciones. Los complementos, el resaltado de sintaxis y los colores de advertencia pueden seguir usando sus propias paletas. Pulsa **Esc** para descartar una vista previa difícil de leer o **Restablecer** para empezar de nuevo.

### Temas de iconos de archivos

**Tema de iconos de archivos**, al final de Apariencia, cambia los iconos en Archivos y en las pestañas del editor. Elige **Material** (predeterminado), **Catppuccin**, **Symbols** o **Seti**. Las muestras junto a la lista muestran el tema seleccionado. Seti no tiene iconos de carpetas, por lo que GladTerm dibuja una carpeta sencilla. Los temas con iconos claros los utilizan en modo claro.

Abre **Importar / exportar** para utilizar un tema de otra aplicación o compartir uno:

- **Importar** lee un archivo `.gladicons`, una extensión de iconos de VS Code en un archivo `.vsix` o el `package.json` de una extensión descomprimida. Descarga extensiones desde [Open VSX](https://open-vsx.org). Si el archivo contiene varios temas, elige uno. GladTerm solo lee las reglas de los iconos y los archivos SVG. Nunca ejecuta código de una extensión. No se pueden importar temas que dibujen los iconos mediante una fuente o mapas de bits.
- **Exportar** guarda el tema seleccionado para **GladTerm** (`.gladicons`) o **VS Code** (`.vsix`). En VS Code, elige **Install from VSIX** en la vista de extensiones.
- **Cambiar nombre** y **Eliminar** aparecen para los temas importados.

**Guardar** conserva una importación. **Cancelar** la descarta.

## Terminal

Abre **Terminal** con **Ctrl+3**. **Líneas por paso de rueda** establece el número de líneas que se desplazan por cada paso de la rueda en el historial de la terminal y en los programas a pantalla completa sin compatibilidad con el ratón, como `less` (1–20; predeterminado: 3). **Clic derecho para copiar o pegar** está desactivado de forma predeterminada. Activa esta opción para copiar el texto seleccionado y quitar la selección con un clic derecho, y pegarlo con otro. **Shift+right-click** siempre abre el menú. Las aplicaciones que reciben eventos del ratón tienen prioridad para recibir los clics derechos normales.

## Idioma

Elige un [idioma](languages.md) por su nombre en el propio idioma, su nombre en inglés o su código ISO. GladTerm guarda el idioma del sistema en el primer inicio. Pulsa **Intro** para abrir la lista y de nuevo para elegir un idioma. Pulsa **Tab** para pasar a **Forma de los caracteres CJK**.

**Forma de los caracteres CJK** elige una fuente de reserva regional de Source Han Sans cuando la fuente seleccionada no contiene un carácter. **Automático** utiliza las formas de los caracteres de China continental para el chino simplificado, las de Taiwán para el chino tradicional, las japonesas para el japonés y las coreanas para el coreano. Los demás idiomas de interfaz siguen la configuración regional del sistema y utilizan por defecto las formas de China continental si no hay preferencias CJK. Elige **CN**, **TW**, **HK**, **JP** o **KR** para anular el valor predeterminado. Las interfaces en chino, japonés y coreano muestran los nombres locales de las regiones en lugar de los códigos. Compara el primer trazo de **门** en la vista previa. Cambiar de región no modifica el texto. Una fuente principal que ya contiene el carácter tiene prioridad.

**Usar comillas y puntos suspensivos chinos** está desactivado de forma predeterminada en todas las regiones. Activa esta opción para usar Source Han Sans en las comillas curvas y los puntos suspensivos dobles (……) de los campos de entrada. TW y HK utilizan sus formas regionales. Las demás regiones utilizan la puntuación del chino continental. Los apóstrofos entre letras o dígitos ASCII conservan la fuente de entrada, como en *don’t*. Esta opción solo afecta a la visualización. La cuadrícula de la terminal y el editor de código conservan sus propias fuentes.

**Alinear caracteres CJK a dos columnas en el editor** está desactivado de forma predeterminada. Cuando se activa con una fuente monoespaciada, el editor centra cada carácter CJK ancho en dos columnas. Las fuentes proporcionales mantienen sus anchuras naturales. La terminal siempre utiliza su cuadrícula.

**Espaciado automático entre texto CJK y latino** añade un espacio de un octavo del ancho de un carácter de ancho completo entre el texto CJK y las letras o los dígitos decimales adyacentes. Se aplica a la interfaz, el cuerpo de los mensajes del chat, los campos de entrada y la línea de estado. El editor, la terminal y los bloques de código delimitados mantienen su propio espaciado.

**Ajustar al espaciado automático los espacios existentes entre texto CJK y texto latino o cifras** hace que un espacio ordinario único en ese mismo límite tenga el aspecto de dicho intervalo en las frases de las respuestas del chat. Por ejemplo, `第3行` y `第 3 行` se ven igual. Los espacios repetidos, los tabuladores, los espacios de no separación y los espacios de ancho completo mantienen su anchura. En los nombres, las rutas, los enlaces, el código, las tablas, tus propios mensajes, los campos de entrada y el resto de la interfaz se muestran todos los espacios. Las dos opciones de espaciado están activadas de forma predeterminada. La normalización no tiene efecto cuando el espaciado automático está desactivado. Al copiar o guardar se conserva el texto original.

## Fuentes y disposición

**Interfaz global** establece la familia y el tamaño base del texto de la interfaz, incluidos la configuración, los menús, los botones del chat y las indicaciones. **Paneles de herramientas** controla los títulos, listas y campos de Sesiones, Archivos, Git y Editor, tanto en paneles fijos como divididos. Los mensajes del chat, el área de entrada y el texto de estado utilizan sus propias funciones tipográficas.

Cada función tipográfica tiene tres campos de fuente, un control de **Tamaño de fuente (px)** y una casilla de **Ligaduras**. **Segunda fuente** y **Tercera fuente** proporcionan los glifos que faltan, en ese orden. Deja un campo en **Automático** o utiliza su botón de borrado para omitirlo. Después de las fuentes elegidas por ti, todas las funciones usan la Source Han Sans regional (en macOS, las fuentes regionales del sistema), la fuente de emoji en color, la fuente Symbols Nerd Font Mono incluida para los iconos de los prompts y archivos, y luego otras fuentes del sistema. En Linux, la fuente en color es la que selecciona Fontconfig para `emoji` o, si no hay ninguna, la Noto Color Emoji incluida.

- Una fuente elegida por ti tiene prioridad sobre la familia regional. Por ejemplo, una segunda fuente japonesa puede proporcionar **门** incluso cuando se ha seleccionado **CN**.
- En Linux, una fuente de reserva que ya está en uso también proporciona el siguiente carácter ausente si lo contiene, incluso si una fuente anterior de la lista lo tiene.
- En la terminal, los símbolos de una columna, como ⏺ y ✻, proceden de Symbols Nerd Font Mono o de la JuliaMono incluida antes que de la familia regional. Los emoji y las banderas utilizan primero la fuente en color. Un símbolo que aún es más ancho que sus celdas se reduce para que quepa.
- La terminal dibuja ella misma los segmentos del prompt, como las flechas de Powerline, sea cual sea la fuente que elijas. Unos pocos bordes poco comunes que no dibuja provienen de JetBrains Mono o JuliaMono cuando la fuente de la terminal no los tiene.
- Los iconos con códigos de caracteres privados se toman de la fuente Symbols, a no ser que una fuente monoespaciada tenga los suyos propios.

Al elegir una función tipográfica también se selecciona el ejemplo correspondiente. Haz clic en otra pestaña de vista previa para comparar el resultado sin cambiar los controles de fuente abiertos. La muestra junto a **Ligaduras** contiene `4!=9`, otros operadores y una combinación de sistemas de escritura. Cambia una fuente o el orden de las fuentes de reserva para comparar los caracteres en la función seleccionada.

Haz clic en una función o pulsa de **Alt+1** a **Alt+8** en el orden que se muestra a continuación. Abre la lista de fuentes con la flecha junto al nombre o pulsa **↓**. Escribe parte de un nombre para filtrar la lista. Haz clic en una familia o utiliza **↑**, **↓** e **Intro**. **Esc** cierra la lista y selecciona el nombre para editarlo.

Los tres menús de fuentes agrupan las familias según su espaciado. **Terminal**, **Editor** y **Estado del chat** muestran primero las familias monoespaciadas. **Interfaz global**, **Paneles de herramientas**, **Chat**, **Entrada** y **Barra inferior** invierten los grupos. La búsqueda conserva los mismos grupos y orden para las familias que coinciden.

- El grupo monoespaciado empieza con **JetBrains Mono**, **Geist Mono** y **Cascadia Code**, seguidas de las familias monoespaciadas instaladas.
- El otro grupo empieza con **Inter**, **IBM Plex Sans** y **Geist**, seguidas de las familias restantes.

La línea de estado del chat usa Geist Mono de forma predeterminada. Las demás funciones usan de forma predeterminada la primera fuente de sus listas. Las selecciones guardadas tienen prioridad. Cada fila muestra una vista previa de su familia. La terminal requiere que `i` y `W` tengan el mismo ancho de avance en la fuente principal. El editor también admite fuentes proporcionales. Los bloques de código del chat usan la fuente y el tamaño de la terminal.

**Ligaduras** está desactivado de forma predeterminada para Terminal y activado para las otras siete funciones. Al desactivarlo se deshabilitan las funciones OpenType `liga`, `clig` y `calt`, lo cual puede afectar tanto a `fi` como a operadores como `->`. En Geist Mono, al activarlo se seleccionan las ligaduras de programación de la fuente (`ss11`) y `liga` sigue desactivada. Los colores, estilos o límites de celda de la terminal pueden dividir un operador. Los sistemas de escritura como el árabe conservan la composición de caracteres que necesitan y el texto original nunca cambia. Usa los controles **−** y **+** para ajustar cada tamaño por separado.

| Función tipográfica | Dónde aparece | Predeterminado (px) | Intervalo (px) |
|---|---|---|---|
| Terminal | Cuadrícula de la terminal y código del chat | 14 | 10–32 |
| Editor | Archivos de texto, números de línea, edición hexadecimal y vistas previas de archivos de solo lectura | 14 | 10–32 |
| Interfaz global | Pestañas superiores, configuración, menús y controles del chat | 14 | 10–24 |
| Paneles de herramientas | Títulos de paneles, listas, barras de direcciones y controles | 14 | 10–24 |
| Chat | Texto, encabezados y tablas del chat | 14 | 10–24 |
| Entrada | Texto del borrador del chat | 14 | 10–24 |
| Barra inferior | Barras de PTY en la terminal y el chat, detalles de Archivos, Editor, Git, pies de las vistas previas y búsquedas | 12 | 10–24 |
| Estado del chat | Estado de la CLI e información del modelo y uso de ACP en el chat | 14 | 10–24 |

Las barras de direcciones de Archivos y Editor usan **Paneles de herramientas**. **Editor** abarca también los bytes hexadecimales y las diferencias de Git. Los ID de commits de Git, los campos monoespaciados y el código del chat usan **Terminal**. Los encabezados del chat son 2 o 4 px mayores que el tamaño del chat. Familias distintas pueden tener letras de distinta altura visible con el mismo tamaño.

Haz clic con el botón derecho en un campo de texto para pegar en la posición del puntero o sustituir la selección. Cortar y copiar requieren una selección dentro de un campo. En el editor de archivos, cortar y copiar también funcionan sobre la línea actual.

En **Ancho del chat**, **Ancho completo** utiliza de forma predeterminada todo el panel. **Ancho de lectura** centra los mensajes y el área de redacción en una columna de hasta 840 px de ancho. La vista previa muestra el cambio de márgenes.

## Modo de chat

El chat muestra tus mensajes a la derecha y las respuestas a la izquierda, cada uno en una burbuja. Las llamadas a herramientas, los avisos y las aprobaciones no tienen burbuja. **Ajustes → Modo de chat** (**Ctrl+4**) tiene estos interruptores, todos desactivados de forma predeterminada:

| Ajuste | Clave JSON | Efecto |
|---|---|---|
| Desactivar modo de chat | `chat_disabled` | Los agentes solo se ejecutan en su terminal. Consulta [Chat](guide/terminal.md#chat). |
| Ocultar líneas de estado | `chat_hide_status` | Oculta las líneas bajo el campo de mensaje, como el modelo y el uso. |
| Mostrar siempre los botones | `chat_buttons` | Si no, **Copiar**, **Citar** y el botón Markdown aparecen cuando el puntero está sobre un mensaje o el teclado está en él. |
| Mensajes en un solo lado | `chat_one_side` | Muestra también tus mensajes a la izquierda. |
| Burbujas de ancho completo | `chat_wide_bubbles` | Los mensajes cortos también ocupan todo el ancho del chat. |

## Guardar o cancelar

**Restablecer** muestra una vista previa de los valores predeterminados únicamente de la página actual. Restablecer Fuentes y disposición abarca las ocho funciones, el ancho del chat y el ajuste de línea. No cambia los colores ni el idioma. Restablecer Idioma selecciona el idioma del sistema y **Automático** para la forma CJK. Desactiva la puntuación china y la alineación a dos columnas, y activa las dos opciones de espaciado automático. Haz clic en **Guardar** o pulsa **Ctrl+S** para aplicar los cambios a todas las ventanas. Para descartar la vista previa, haz clic en **Cancelar** o en la **×** del panel, o pulsa **Esc**.

Elige **Restablecer todo** en la parte inferior de la barra lateral de la configuración o pulsa **Alt+Shift+R**. Al confirmar, se restauran todas las preferencias y atajos de teclado, se descartan las ediciones sin guardar y se conservan los hosts, agentes modificados y personalizados, complementos instalados y sesiones. Los [complementos en carpetas](worker.md#plugins-in-folders-experimental) se desactivan y puedes volver a activarlos. El cuadro de diálogo selecciona primero **Cancelar**. Pulsa **Esc** para cancelar o **Tab** y luego **Intro** para confirmar.

Cambiar la familia o el tamaño de fuente de la terminal restablece el zoom de la cuadrícula en toda la ventana y puede redimensionar el PTY activo si tienes el control. Los cambios en las demás fuentes, los colores y el ancho del chat conservan el zoom de la cuadrícula.

## Editar el archivo a mano

Haz clic en el botón de código de las páginas Apariencia, Fuentes y disposición, Terminal, Modo de chat, Idioma, Herramientas y notificaciones, Permisos de CLI o Acerca de y actualizaciones para editar las preferencias actuales como JSON sin formato. Haz clic de nuevo para validar y previsualizar los cambios, o pulsa **Ctrl+S** para guardar. Los campos omitidos utilizan sus valores predeterminados. El JSON no válido se queda en el editor sin alterar el archivo guardado. **Esc** en el editor descarta las ediciones del texto. Para las demás páginas, consulta los [archivos de configuración](guide/configuration.md).

Para usar un editor externo, edita `~/.config/gladterm/settings.json`. Si `XDG_CONFIG_HOME` contiene una ruta absoluta, usa `$XDG_CONFIG_HOME/gladterm/settings.json`. Incluye solo los campos cuyos valores quieras anular. Las ventanas abiertas [aplican el archivo](guide/configuration.md#changes-from-other-programs) de inmediato. Al guardar desde la configuración se escriben todos los campos. Si el archivo cambió o no pudo leerse desde que se abrió la configuración, al guardar no se toca el archivo y se conservan las ediciones en el formulario. Copia lo que necesites de la vista JSON y vuelve a abrir la configuración.

```json
{
  "appearance": "dark",
  "color_scheme": "graphite-gray",
  "terminal_theme": "gladterm",
  "editor_theme": "follow_terminal",
  "file_icons": "material",
  "use_scheme_background": true,
  "cursor_shape": "solid_block",
  "always_blink": false,
  "minimum_contrast": "4.5",
  "terminal_engine": "libghostty",
  "right_click_copy_paste": false,
  "ctrl_v_paste": false,
  "ctrl_c_copy": false,
  "program_copy": true,
  "shell_marks": true,
  "language": "en",
  "cjk": "auto",
  "chinese_punctuation": false,
  "editor_cjk_columns": false,
  "auto_spacing": true,
  "normalize_spaces": true,
  "font_family": "JetBrains Mono",
  "font_fallbacks": ["", ""],
  "font_ligatures": false,
  "font_size": 14,
  "ui_family": "Inter",
  "ui_fallbacks": ["", ""],
  "ui_ligatures": true,
  "ui_size": 14,
  "pane_family": "Inter",
  "pane_fallbacks": ["", ""],
  "pane_ligatures": true,
  "pane_size": 14,
  "chat_family": "Inter",
  "chat_fallbacks": ["", ""],
  "chat_ligatures": true,
  "chat_disabled": false,
  "chat_hide_status": false,
  "chat_buttons": false,
  "chat_one_side": false,
  "chat_wide_bubbles": false,
  "chat_size": 14,
  "composer_family": "Inter",
  "composer_fallbacks": ["", ""],
  "composer_ligatures": true,
  "composer_size": 14,
  "editor_family": "JetBrains Mono",
  "editor_fallbacks": ["", ""],
  "editor_ligatures": true,
  "editor_size": 14,
  "bar_family": "Inter",
  "bar_fallbacks": ["", ""],
  "bar_ligatures": true,
  "bar_size": 12,
  "status_family": "Geist Mono",
  "status_fallbacks": ["", ""],
  "status_ligatures": true,
  "status_size": 14,
  "full_width": true,
  "wheel_lines": 3,
  "vertical_scrollbars": true,
  "background_opacity": 100,
  "background_blur": false,
  "editor_wrap": true
}
```

Establece `appearance` en `"dark"` o `"light"`. Consulta los ID disponibles y las definiciones completas de colores en [builtins.json](../native-ui/src/theme/builtins.json). Cada entrada asocia un ID con un objeto de tema de la versión 1. Un archivo independiente solo contiene el objeto. Por ejemplo, guarda esto como `themes/Ink.gladtheme.json` junto a `settings.json` y establece `color_scheme` en `"user:Ink"`. Los ID de los temas **Personalizado** son `"custom:interface"`, `"custom:terminal"` y `"custom:editor"`. Sus archivos son `themes/custom-interface.json` y así sucesivamente. Si GladTerm no puede leer un tema personalizado al inicio, usa los colores predeterminados, muestra el motivo sobre la terminal y conserva tu ajuste. Restaura o corrige el archivo. Las ventanas abiertas aplicarán entonces el tema. Un archivo de tema también puede ser un enlace. Al eliminar ese tema en Ajustes solo se quita el enlace.

```json
{
  "version": 1,
  "name": "Ink",
  "light": {
    "ui": {
      "accent": "#0369b1",
      "toolbar": "#e3effb",
      "tab": "#d6e5f5",
      "status": "#eff5fb",
      "foreground": "#193249",
      "background": "#ffffff",
      "chat": "#f7fbff",
      "message": "#dceeff",
      "composer": "#ebf3fc",
      "input": "#ffffff"
    }
  },
  "dark": {
    "ui": {
      "accent": "#38bdf8",
      "toolbar": "#1b2839",
      "tab": "#223146",
      "status": "#151f2c",
      "foreground": "#d9e2ef",
      "background": "#10151e",
      "chat": "#111823",
      "message": "#213149",
      "composer": "#182333",
      "input": "#10151e"
    }
  }
}
```

Usa las mismas secciones (`ui`, `terminal`, `editor` o cualquier combinación) tanto en `light` como en `dark`. Cada sección debe incluir todos sus colores. Si incluyes `ansi`, proporciona los 16 colores en orden de sus índices ANSI, del 0 al 15. GladTerm informa de archivos mal formados, campos desconocidos y valores fuera de rango. Corrige el archivo en un editor o elige otro esquema.

## Qué colores de la terminal cambian

El cliente aplica tus colores al dibujar la cuadrícula. Conserva los colores RGB explícitos, los índices de paleta del 16 al 255 y los colores que la aplicación establece mediante OSC. Las comprobaciones de entrada del chat y los complementos siguen leyendo la trama original de la cuadrícula.

### Los programas siguen tu tema

Los programas pueden solicitar los colores de la terminal con OSC 4 (colores 0–15), 10, 11 y 12. Reciben los de la ventana que controla la sesión, de modo que un programa que elige su propio tema claro u oscuro coincide con el tuyo. Una nueva sesión empieza con los colores de la última ventana que tuvo el control, incluso cuando la crea un script. Antes de que se conecte una ventana, el servicio responde con sus propios colores oscuros.

`CSI ? 996 n` pregunta si la terminal es oscura (`CSI ? 997 ; 1 n`) o clara (`CSI ? 997 ; 2 n`). Un programa que establece el modo privado 2031 recibe el mismo informe cuando esto cambia. La respuesta se deriva del color de fondo en OSC 11. Un programa que solo lo pregunta al inicio conserva su tema hasta que lo reinicias. Claude Code sigue los modos claro y oscuro si eliges **Auto (match terminal)** en `/theme`.

GladTerm envía este informe únicamente al programa que estableció el modo, mientras está en primer plano y lee teclas individuales. Si no tiene certeza, no envía nada, porque el informe aparecería como texto escrito en un prompt. Por eso las shells no reciben informes, ni los programas que se ejecutan a través de `ssh`, `docker`, `sudo` o un script de shell. Sí obtienen una respuesta siempre que la solicitan. Si un comando que ejecutaste desde un programa interactivo como `python` activó el modo y lo dejó activo, un informe todavía puede aparecer allí como texto escrito. Un programa que hayas suspendido no recibe un cambio mientras está suspendido; conocerá el siguiente cambio una vez reanudado.

Esto requiere una ventana y un servicio actualizados. Un servicio antiguo sigue respondiendo con sus colores oscuros.

### Contraste del texto del terminal

Algunos programas escriben texto gris claro incluso sobre un fondo claro. **Ajustes → Apariencia → Contraste del texto de la terminal** oscurece ese texto o lo aclara sobre un fondo oscuro hasta que alcanza la [relación de contraste](https://www.w3.org/TR/WCAG22/#dfn-contrast-ratio) elegida. Elige **3**, **4.5** (predeterminado), **7** o **Desactivado**. El texto que ya es legible conserva su color exacto. El texto tenue necesita dos tercios de la relación seleccionada, por lo que sigue viéndose más débil.

Los caracteres de dibujo de cuadros, bloques, patrones braille y símbolos de Powerline conservan sus colores, al igual que el texto sobre una imagen. El texto del mismo color que su fondo permanece oculto. Solo cambia la representación visual, tanto en la ventana como en las capturas de pantalla. El texto copiado, los complementos y `gladterm terminal read` obtienen el original.

### Límites de los servicios antiguos

Los servicios antiguos pueden carecer de información sobre el origen de un color. En ese caso, el texto y los fondos de la cuadrícula pueden conservar los colores del host. Para tener pleno control sobre los colores ANSI y predeterminados, ejecuta una versión actualizada del servicio en el host. Puedes cambiar los colores sin finalizar las sesiones activas.
