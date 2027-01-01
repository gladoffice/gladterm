# Preparar y crear commits con cambios locales

[Guía](README.md) · [Consultar el historial y comparar parches](workspace.md#inspect-git-changes)

Abre **Git** con **Ctrl+Shift+G** y elige **Control de versiones**. Comprueba la carpeta y la rama que aparecen encima de la lista. Normalmente Git muestra el [mismo proyecto que Archivos](workspace.md#change-the-project-of-files-and-git). Para [permanecer en otro repositorio](workspace.md#inspect-git-changes), pulsa **Ctrl+L**, escribe su ruta y pulsa **Intro**. Aunque hayas abierto una subcarpeta, la lista abarca todo el árbol de trabajo, incluidos los archivos preparados desde otro cliente Git.

| Sección | Selecciona un archivo para comparar | Acción |
|---|---|---|
| Cambios preparados | El último commit y el índice | **Sacar archivo del área de preparación** conserva tu copia de trabajo. |
| Cambios | El índice y el archivo guardado en el disco | **Preparar archivo** prepara todo el archivo guardado, incluida su eliminación. |
| Archivos sin seguimiento | Un archivo vacío y el archivo nuevo | **Preparar archivo** añade solo este archivo al índice. |

Un archivo puede aparecer tanto en **Cambios preparados** como en **Cambios**. Selecciona cada entrada para ver qué líneas se incluirán en el commit y cuáles permanecerán en el disco. En ese caso, **Preparar archivo** sustituye la versión preparada por el archivo guardado, y **Sacar archivo del área de preparación** la descarta. Si tiene líneas que no están en el archivo guardado, cópialas antes desde el parche. Alterna entre la vista unificada y la vista en paralelo mediante el pie del parche. Elige **Atrás** para regresar a la lista. Si guardas un archivo mientras tienes su parche abierto, la lista se actualiza al volver.

1. Guarda las ediciones pendientes que quieras incluir. Haz clic en el signo más junto a cada archivo para prepararlo. Haz clic en el signo menos para sacar un archivo del área de preparación.
2. Revisa **Cambios preparados**. Introduce un mensaje de commit y elige **Crear commit con los cambios preparados**. Vuelve a comprobar el repositorio y el mensaje antes de confirmar. El commit incluye todo el índice. Al cerrar Git, se te pregunta antes de descartar un mensaje. GladTerm deja intactos los cambios no preparados y los archivos sin seguimiento, y nunca envía el commit a un repositorio remoto.
3. Selecciona **Historial** para consultar el nuevo commit. La lista sigue los commits y los cambios de rama hechos en un terminal o en otro cliente mientras se muestran sus primeras filas.

Si un archivo o el índice han cambiado desde que los revisaste, comprueba primero las nuevas diferencias. Si una operación falla, puedes seguir editando el mensaje. Usa Git en el terminal para resolver conflictos de fusión, gestionar rebases en curso, firmar commits o utilizar hooks personalizados o filtros clean. Aquí GladTerm necesita Git 2.26 o posterior. El panel rechaza los repositorios que definen hooks en su propia configuración de Git y no permite escrituras cuando Git no puede devolver una lista de cambios completa e inequívoca. Los repositorios anidados, los árboles de trabajo vinculados dentro del proyecto y los submódulos modificados aparecen atenuados. Prepáralos en el terminal.

## Usar Git con el teclado

**Ctrl+Shift+G** da el foco del teclado a Git. En todas las listas, **↑** y **↓** seleccionan una fila, **Page Up**, **Page Down**, **Home** y **End** permiten desplazarse más lejos, e **Intro** equivale a hacer clic en la fila.

| Lista | Teclas |
|---|---|
| **Historial** | **Intro** abre el commit. Los commits anteriores se cargan al llegar al final. |
| Un commit u otro parche | **Intro** copia la línea. **←** y **→** van al bloque de cambios anterior y siguiente. **F** muestra **Cambios en los archivos** o vuelve al parche. |
| **Cambios en los archivos** | **Intro** lleva al archivo en el parche. **Alt+H** abre sus [conversaciones relacionadas](workspace.md#find-related-conversations). |
| **Control de versiones** | **Intro** muestra el parche del archivo. **Espacio** prepara o retira el archivo del área de preparación. **Tab** va al mensaje de commit y vuelve a la lista. |
| Un parche en **Control de versiones** | **Espacio** prepara o retira del área de preparación el bloque de cambios que contiene la línea seleccionada. Una línea en el borde izquierdo marca ese bloque. |
| **Ramas** | **Intro** solicita confirmación antes de cambiar a la rama. |
| **Commit por línea** | **Intro** abre el commit de la línea. |

**Alt+Left** vuelve a la lista. **Esc** vuelve al terminal. Un campo con el foco del teclado conserva sus teclas.

En la primera fila de cada vista de Git están sus botones y la rama. Debajo están la carpeta y **Actualizar**. Al actualizar, se vuelve a cargar lo que muestra la vista y se conserva la vista en paralelo. Hasta que termina, los botones para preparar o retirar del área de preparación están deshabilitados. Un parche abierto permanece abierto mientras su archivo tenga cambios en esa sección. El commit, archivo o rama seleccionados siguen seleccionados. Si ese elemento desaparece, no hay ninguna selección, e **Intro** y **Espacio** no hacen nada hasta que pulses una tecla de dirección.

Sin pulsar **Actualizar**, un panel de Git visible sigue lo que otros programas preparan, confirman en commits o cambian de rama, y los archivos guardados en la carpeta principal del proyecto y en las carpetas que muestra un panel de Archivos visible. Tu mensaje y el archivo seleccionado se conservan, y una lista de cambios desplazada mantiene su posición. Un parche abierto, una lista de ramas y un **Historial** o un **Árbol de trabajo** que hayas desplazado se quedan como están. **Atrás** carga la nueva lista y **Actualizar** lo carga todo. Elige **Actualizar** después de que un programa haya cambiado archivos en otras carpetas, después de `git push` y para actualizar **Commit por línea**. Un panel oculto no lee nada hasta que se vuelve a mostrar.

## Preparar parte de un archivo

Selecciona un archivo de texto modificado en **Cambios**. Cada bloque que empieza por `@@` es un bloque de cambios. Haz clic en **Preparar bloque de cambios** junto al bloque que quieras. La lista se vuelve a abrir para que puedas revisar esa parte en **Cambios preparados** y el resto en **Cambios**. Elige **Sacar bloque del área de preparación** en el parche preparado para retirar solo ese bloque del índice. Ninguna de las dos acciones modifica el archivo en el disco.

Las acciones por bloques requieren un parche completo de un archivo de texto UTF-8 normal cuyos permisos no hayan cambiado. Para los archivos nuevos, eliminados o binarios, utiliza la acción sobre todo el archivo. Si el parche ha cambiado desde que lo abriste, actualiza y revísalo de nuevo.

## Crear ramas o cambiar entre ellas

En **Control de versiones**, elige **Ramas** para ver las ramas locales y sus últimos commits. La rama actual aparece resaltada.

- Elige **Crear rama**, escribe un nombre y confirma con **Crear rama y cambiar a ella**. La rama nueva empieza en el commit actual. Los cambios preparados y no preparados se conservan.
- Selecciona una rama existente y comprueba su nombre y su commit antes de confirmar con **Cambiar de rama**. Primero guarda los cambios abiertos y crea un commit con los cambios en archivos bajo seguimiento o muévelos. Git detiene el cambio de rama si fuera a sobrescribir un archivo sin seguimiento o ignorado.
- En un clon parcial, como los creados con `--filter=blob:none`, un cambio de rama solo empieza si el contenido de la otra rama está en este equipo. De lo contrario, GladTerm indica que uses Git en la terminal y deja tus archivos como están. Esto también cuenta los archivos fuera de un sparse checkout.

Estos controles funcionan localmente. Nunca obtienen ni envían datos de un repositorio remoto, fuerzan un cambio de rama ni guardan cambios automáticamente en el stash. Usa un terminal para las ramas remotas, los hooks o los filtros.

## Encontrar el commit de una línea

Abre un archivo bajo seguimiento en **Editor**. En el panel Git, elige **Commit por línea** junto a **Control de versiones**. Cada fila muestra el ID del commit, el autor, el número de línea y el texto de `HEAD`. Sitúa el puntero encima para ver el asunto y el ID completo del commit. Haz clic en una línea para consultar el parche de ese commit. El texto incluido en el commit puede diferir de tu copia de trabajo. Una vista previa parcial termina en la última línea completa que devolvió Git.
