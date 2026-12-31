# Indexar los nombres y el contenido de los archivos

Abre **Ajustes → Buscar** (**Ctrl+9** en Ajustes) para elegir qué carpetas indexar. GladTerm muestra los sistemas de archivos locales montados. Solo examina las carpetas que elijas.

1. Selecciona un disco o una partición, usa **Añadir carpeta…** (**Alt+O**), o copia una ruta absoluta y pulsa **Ctrl+V**. Usa **F5** para actualizar la lista después de montar una unidad.
2. Selecciona **Nombres de archivo** (**Alt+1**) o **Contenido de archivos** (**Alt+2**). Los índices son independientes. Elige **Crear índice** (**Alt+B**). En el caso de un índice de contenido, comprueba la carpeta y el aviso de privacidad. Haz clic en **Crear índice**, o pulsa **Tab** y después **Enter**. **Esc** lo rechaza.
3. Para abarcar todo el ordenador, repite el procedimiento con cada sistema de archivos local en el que quieras buscar. Indexar `/` no incluye un punto de montaje independiente como `/home`. Examinar un disco completo puede llevar mucho tiempo.
4. Pulsa **Ctrl+Alt+F** para abrir **Archivo** y luego elige **Todas las carpetas indexadas** (**Alt+A**). Una sola consulta busca nombres en las raíces seleccionadas y texto en las carpetas con un índice de contenido. Elige **Buscar solo por nombre de archivo** (**Alt+1**) para omitir el texto. Se busca en una carpeta que hayas añadido tú mismo aunque las reglas de exclusión de una carpeta superior la omitan. Selecciona un resultado y pulsa **Intro** para abrirlo. **Ctrl+Shift+C** copia la ruta. Para sustituir texto, selecciona una sola carpeta y desactiva **Buscar solo por nombre de archivo**.

Para excluir una carpeta desde Ajustes, elige **Excluir carpeta…** (**Alt+E**) o pega su ruta absoluta con **Alt+V**. Al cambiar una exclusión, se eliminan los índices afectados y se reconstruyen los índices de las carpetas que la contienen. Si cancelas esa reconstrucción o no se puede volver a indexar una carpeta, crea de nuevo los índices que falten. Quitar una exclusión no vuelve a añadir automáticamente a la lista una raíz eliminada.

Las actualizaciones automáticas son opcionales. Pulsa **Alt+A** en **Ajustes → Buscar** para activarlas o desactivarlas. Mientras se ejecuta la aplicación, la primera comprobación de baja prioridad empieza después de 30 segundos. Las siguientes empiezan cinco minutos después de la última comprobación. Solo se actualizan los índices existentes. También puedes reconstruir un índice manualmente.

## Buscar en una carpeta

Haz clic en la ruta de **Archivo** o pulsa **Ctrl+L** para escribir la ruta de una carpeta o [elegirla en el menú](workspace.md#search-a-project). La búsqueda en directo es la opción predeterminada. **Usar el índice de búsqueda** (**Alt+X**) utiliza un índice guardado. **Crear índice** (**Alt+B**) y **Eliminar índice** (**Alt+D**) se aplican al índice de nombres cuando está marcada la opción **Buscar solo por nombre de archivo**, y al índice de contenido cuando no lo está. Al crear un índice se indexa toda la carpeta seleccionada, con independencia de la consulta o el patrón de archivos actuales.

Usa **Cancelar** para detener la creación de un índice. Cerrar la ventana de búsqueda o cambiar de carpeta cancela la creación pendiente. Si cancelas una reconstrucción manual, el índice anterior permanece intacto. Los índices se conservan al reiniciar la aplicación.

## Contenido de archivos

Busca texto literal, como `load_config` o `窗口`. **Del índice** significa que GladTerm ha utilizado el índice de contenido para descartar archivos sin cambios que no pueden contener el texto. Aun así recorre el árbol de directorios, comprueba los metadatos y busca posibles coincidencias en los archivos actuales. Los archivos nuevos y modificados, así como el texto del editor sin guardar, se buscan directamente. Para los archivos abiertos por segmentos, la búsqueda en Archivo lee el archivo guardado en el disco. Guarda primero el segmento actual para incluir sus cambios. Reconstruye el índice para acelerar las búsquedas después de modificar muchos archivos.

**En directo** significa que GladTerm ha buscado sin utilizar el índice. Esto sucede cuando se utilizan expresiones regulares, cuando las búsquedas incluyen archivos ocultos o ignorados y cuando los términos son demasiado cortos para filtrar por tres bytes UTF-8 consecutivos, como `ab`. Un solo carácter chino puede bastar. Los archivos que no pueden beneficiarse del filtro, incluidos los archivos UTF-16, se buscan directamente. Si falta un índice o no se puede leer, también se recurre a la búsqueda en directo. Una búsqueda nunca crea un índice que falte.

## Nombres de archivo

Introduce un nombre de archivo, un patrón como `*.rs` o parte de una ruta relativa como `src/editor`. Cada búsqueda indexada comprueba si ha habido cambios en los directorios de la lista guardada de carpetas o actualizaciones de las reglas de exclusión. Si cambias el nombre de un archivo dentro de `src`, GladTerm vuelve a examinar la rama modificada y copia los demás nombres guardados en una lista de sustitución. Editar solo el texto de un archivo no modifica la lista. Un cambio en la raíz seleccionada, en una regla de exclusión heredada o en una lista con entradas omitidas puede requerir un examen completo.

GladTerm intenta actualizar una vez por consulta. Si falta la lista, no se puede leer, está ocupada o cambia con demasiada rapidez, la ventana de búsqueda indica **En directo** y el programa busca directamente. Incluir archivos ocultos o ignorados también utiliza una búsqueda en directo. Usa **Crear índice** para forzar un examen nuevo. Las carpetas que no puedes abrir se cuentan como omitidas. Si hay entradas omitidas, comprueba los permisos de las carpetas o elige una carpeta más pequeña.

## Privacidad y eliminación

Ambos índices guardan la carpeta seleccionada y los metadatos de validación en archivos privados sin cifrar. El índice de nombres también guarda rutas relativas e indicadores de archivo o directorio. El índice de contenido guarda huellas de los metadatos de los archivos y de secuencias cortas de bytes. Esas huellas pueden dar pistas sobre textos privados. Ningún índice almacena el cuerpo de los archivos, los términos de búsqueda ni las modificaciones sin guardar. Si tus archivos son sensibles, elige un ámbito reducido.

Los indexadores omiten las entradas ocultas e ignoradas, los enlaces simbólicos, los subárboles montados, los sistemas de archivos virtuales y las carpetas sensibles, como `.ssh`, `.gnupg`, `credentials` y `keyrings`. Estas exclusiones se aplican a la creación de índices. Las búsquedas en directo siguen respetando las opciones de búsqueda seleccionadas.

Usa **Eliminar índice** (**Alt+D**) con la carpeta y el ámbito originales para eliminar su índice. Tus archivos y el otro índice permanecen intactos. El perfil estándar de Linux mantiene ambos directorios en `$XDG_STATE_HOME/gladterm/` (de forma predeterminada, `~/.local/state/gladterm/`).

| Ámbito | Directorio | Límite por carpeta seleccionada |
|---|---|---|
| Nombres de archivo | `name-index/` | 256 MiB |
| Contenido de archivos | `content-index/` | 1 GiB o 4 194 304 huellas, lo que se alcance primero |

Las búsquedas de conversaciones de IA guardadas tienen [su propio índice](../agents.md#the-local-index-of-conversations), que sí contiene texto.

Una reconstrucción necesita temporalmente espacio para una segunda copia. Si se alcanza el límite, elige una carpeta más pequeña o busca en directo. Para borrar todos los índices de un tipo de un perfil, cierra GladTerm y elimina solo el directorio correspondiente a ese tipo.
