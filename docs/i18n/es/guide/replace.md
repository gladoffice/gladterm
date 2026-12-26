# Reemplazar texto en varios archivos

Pulsa **Ctrl+Alt+F** para abrir **Archivo**. Haz clic en la ruta o pulsa **Ctrl+L** para escribir la ruta de una carpeta o [elegirla en el menú](workspace.md#search-a-project). Introduce el texto que quieres encontrar y, si lo deseas, acota el **Patrón de nombre de archivo** a una ruta como `src/**/*.rs`.

**Reemplazar** está disponible cuando hay una sola carpeta seleccionada y **Buscar solo por nombre de archivo** está desactivado. Si es necesario, desactiva **Todas las carpetas indexadas** con **Alt+A** y **Buscar solo por nombre de archivo** con **Alt+1**. El reemplazo cambia los textos coincidentes dentro de los archivos. Los nombres de archivos y carpetas no cambian.

1. Elige **Reemplazar** (**Alt+E**). Introduce el texto de reemplazo o deja el campo vacío para eliminar las coincidencias.
2. Elige **Vista previa de los cambios** (**Ctrl+Enter**). Revisa cada nombre de archivo y número de línea. El texto antiguo aparece en rojo con el nuevo texto debajo. De las líneas largas solo se muestra un fragmento. Cada fila de la lista incluye todas las coincidencias que hay en esa línea del archivo. Pulsa **Ctrl+Shift+C** para copiar la vista previa o **Esc** para volver sin modificar los archivos.
3. Elige **Reemplazar todo** (**Ctrl+Shift+Enter**) para guardar. Mantén abierto el informe hasta que termine la operación. Cada archivo se guarda por separado. Si no se puede guardar un archivo, los demás aún pueden guardarse.
4. Comprueba los archivos guardados y omitidos. Para revertir los cambios guardados correctamente, elige **Deshacer** (**Ctrl+Z**) antes de salir del informe. Al cerrar el informe, el texto original deja de estar disponible para deshacer los cambios. Deshacer omite los archivos editados desde que se guardaron.

Por ejemplo, activa **Expresión regular** (**Alt+R**), busca `item_(\d+)` y reemplázalo por `row_$1`. La vista previa cambia `item_17` a `row_17`. Utiliza `$0` para toda la coincidencia, `${name}` para un grupo con nombre y `$$` para un signo de dólar literal. Si después de un grupo viene una letra, un dígito o un guion bajo, pon el número entre llaves: `${1}_item`, porque `$1_item` hace referencia a un grupo llamado `1_item`. GladTerm rechaza las referencias a grupos que el patrón no contiene. Con la opción Expresión regular desactivada, el texto de reemplazo es literal.

## ¿Qué archivos pueden cambiar?

Solo pueden cambiar los archivos locales revisados. Si la búsqueda alcanza su límite de 2.000 resultados, elige una carpeta más concreta, ajusta el patrón de nombres de archivo o precisa la consulta. La revisión utiliza hasta 64 MiB para las copias del texto original y de las líneas modificadas. Si un archivo supera ese límite, restringe la búsqueda.

Guarda o descarta primero los cambios no guardados del editor. GladTerm omite documentos modificados sin guardar, datos binarios, archivos fuera de la carpeta de búsqueda, enlaces simbólicos, enlaces duros y textos que no estén en UTF-8. Conserva las marcas de orden de bytes de UTF-8 y los finales de línea. Los saltos de línea del texto de reemplazo utilizan los finales de línea de cada archivo. Los archivos que no son de tu propiedad o no puedes sustituir de forma segura conservan su contenido original.

GladTerm vuelve a comprobar los cambios no guardados y compara cada archivo del disco con la copia tomada para la vista previa antes de guardar o deshacer. Si hay un conflicto, no altera el archivo. Revisa el error, actualiza la búsqueda con **F5** y previsualiza los cambios restantes.
