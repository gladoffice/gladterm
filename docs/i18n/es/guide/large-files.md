# Editar un archivo de texto grande

[Guía](README.md) · [Archivos y Editor](workspace.md) · [Edición](editing.md)

Abre un archivo de texto UTF-8 de más de 64 MiB desde **Archivos** o la barra de direcciones del **Editor**. GladTerm carga una página de unos 2 MiB cada vez. La barra sobre el texto muestra el intervalo de bytes en el disco y el tamaño del archivo. Una línea muy larga puede continuar en otra página.

- Utiliza las flechas simples o **Alt+Page Up** y **Alt+Page Down** para avanzar o retroceder una página cada vez. Las flechas dobles o **Alt+Home** y **Alt+End** abren la primera o la última página. Haz clic en la barra de posición para saltar a otra parte del archivo.
- Los números de línea comienzan en 1 en cada página. **Ir a la línea**, **Buscar**, **Reemplazar todo**, las selecciones y la acción de deshacer se aplican solo a la página actual. Los cambios de página borran el historial de deshacer. **Copiar ruta y número de línea** no está disponible porque los números de línea locales no identifican las líneas del archivo completo.
- Los distintos paneles del editor comparten la página activa y sus modificaciones. Guarda o descarta los cambios antes de cambiar de página. Si abres un resultado de la búsqueda Archivo, el editor carga la página donde aparece la coincidencia. Encontrar una línea cercana al final puede llevar tiempo porque GladTerm cuenta los saltos de línea desde el principio. La búsqueda en el proyecto utiliza el archivo guardado en el disco.
- **Ctrl+S** prepara un archivo de reemplazo en la misma carpeta y copia del disco las partes que no has editado. Deja espacio suficiente para otra copia del archivo. El editor comprueba si ha habido cambios en el disco antes de sustituir el original. Si el archivo ha cambiado o falla el guardado, las modificaciones permanecen en el editor. Si no tienes cambios pendientes y el archivo cambia en el disco, el editor lo vuelve a cargar sin que pierdas la página en la que estabas.

La edición por páginas conserva la codificación UTF-8 original, incluida la marca de orden de bytes inicial, si existe. Convierte una copia de un archivo grande a UTF-8 antes de editarlo si utiliza otra codificación.
