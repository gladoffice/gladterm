# Idiomas de la interfaz

Abre **Ajustes** con **Ctrl+,**. Selecciona **Idioma** (**Ctrl+5**) y elige uno de los 42 idiomas de la interfaz. Abre la lista desplegable de idiomas y busca por el nombre en el propio idioma, el nombre en inglés o el código ISO. Prueba con `Français`, `French`, `fr` o `fra`. Utiliza las flechas y **Intro** para elegir, o **Esc** para cerrar la lista. Una vez elegido el idioma, al cerrar la lista, el campo muestra la misma etiqueta que la opción seleccionada, incluido el nombre en inglés si es distinto. Guarda con **Ctrl+S**. Si cancelas, el idioma no cambia. Todas las ventanas utilizan la opción guardada. La [guía de ajustes](theme.md) explica las demás opciones de visualización.

Al seleccionar árabe, hebreo o persa, aparece un aviso antes de guardar. La disposición de derecha a izquierda aún es limitada y el texto o los controles pueden aparecer desordenados.

Haz clic en Ayuda en la página Idioma para ver cómo GladTerm elige una fuente para cada carácter y cuándo la puntuación china no sigue ese orden. Utiliza [Forma de los caracteres CJK](theme.md#language) en la misma página para previsualizar las formas regionales de los caracteres y sustituir la selección automática. **Usar comillas y puntos suspensivos chinos** controla el espaciado de los campos de entrada independientemente de la región. Configura el [espaciado entre sistemas de escritura y las columnas del editor](theme.md#language) en la misma página. **Restablecer** selecciona el idioma del sistema y la opción **Automático** para la forma CJK, desactiva la puntuación china y la alineación en dos columnas, y activa ambas opciones de espaciado automático. Las fuentes y los colores no cambian.

En el primer inicio, GladTerm guarda el idioma a partir del primer valor no vacío de `LC_ALL`, `LC_MESSAGES` y `LANG`. Los cambios posteriores de la configuración regional del sistema no modifican el idioma guardado hasta que restablezcas la página Idioma y guardes los cambios. Si GladTerm no reconoce el idioma, utiliza el inglés. Las configuraciones regionales chinas con Hant, TW, HK o MO seleccionan el chino tradicional. Si el idioma del sistema es el portugués, se usa el portugués de Brasil a menos que la región sea Portugal. Para editar manualmente el campo `language` de `settings.json`, utiliza una etiqueta regional de esta tabla. Los diez primeros idiomas aparecen en el orden indicado; los restantes se ordenan por su código de dos letras.

| Idioma | Nombre en el propio idioma | Configuración regional |
| --- | --- | --- |
| Inglés | English | en |
| Francés | Français | fr |
| Alemán | Deutsch | de |
| Español | Español | es |
| Chino simplificado | 简体中文 | zh-CN |
| Chino tradicional | 繁體中文 | zh-TW |
| Japonés | 日本語 | ja |
| Coreano | 한국어 | ko |
| Portugués (Brasil) | Português (Brasil) | pt-BR |
| Portugués (Portugal) | Português (Portugal) | pt-PT |
| Árabe | العربية | ar |
| Búlgaro | Български | bg |
| Bengalí | বাংলা | bn |
| Catalán | Català | ca |
| Checo | Čeština | cs |
| Danés | Dansk | da |
| Griego | Ελληνικά | el |
| Estonio | Eesti | et |
| Persa | فارسی | fa |
| Finés | Suomi | fi |
| Hebreo | עברית | he |
| Hindi | हिन्दी | hi |
| Croata | Hrvatski | hr |
| Húngaro | Magyar | hu |
| Indonesio | Bahasa Indonesia | id |
| Italiano | Italiano | it |
| Lituano | Lietuvių | lt |
| Letón | Latviešu | lv |
| Malayo | Bahasa Melayu | ms |
| Noruego bokmål | Norsk bokmål | nb |
| Neerlandés | Nederlands | nl |
| Polaco | Polski | pl |
| Rumano | Română | ro |
| Ruso | Русский | ru |
| Eslovaco | Slovenčina | sk |
| Esloveno | Slovenščina | sl |
| Serbio (cirílico) | Српски | sr |
| Sueco | Svenska | sv |
| Tailandés | ไทย | th |
| Turco | Türkçe | tr |
| Ucraniano | Українська | uk |
| Vietnamita | Tiếng Việt | vi |

En la paleta de comandos, puedes buscar en el idioma seleccionado. Un ID de acción como `tab.new` funciona en todos los idiomas. Los scripts, las asignaciones de teclas, los bytes del PTY, la salida de los programas, las respuestas de los modelos, las rutas y las etiquetas de usuario conservan sus valores originales. Un formulario ya abierto puede conservar la indicación original hasta que se vuelva a abrir. Las etiquetas que se generan para los eventos se actualizan con el evento siguiente o al recargar. Los complementos externos proporcionan su propio texto. Algunos diagnósticos del servicio y herramientas de desarrollo permanecen en inglés.

Los [clientes móviles](../mobile/README.md) utilizan los ajustes de idioma del teléfono. La [aplicación Android](../mobile/android/app/src/main/res/) utiliza los recursos de Android. La [aplicación iOS](../mobile/ios/README.md) muestra en tu idioma tanto la interfaz como la solicitud de permiso para acceder a la red local. Ambas traducen los errores de conexión y los mensajes del host que reconocen. El teléfono y el escritorio pueden utilizar idiomas diferentes.

## Actualizar las traducciones

1. En el escritorio, mantén el texto de origen en inglés junto al control. Usa `tr("Settings")` para texto fijo y `msg("Font size {} px", &[&size])` para un mensaje con valores. Conserva el número y el orden de las sustituciones. Actualiza cada catálogo de origen del escritorio, incluidos el [francés](../native-ui/locales/fr.json) y el [chino simplificado](../native-ui/locales/zh-CN.json), con las mismas claves en inglés. En móvil, usa los sistemas de recursos de la plataforma.
2. Ejecuta el generador que aparece abajo. Genera los recursos en chino tradicional **únicamente** a partir de las fuentes en chino simplificado. Cambia la fuente en chino simplificado para aclarar términos ambiguos. Mantén los archivos generados bajo control de versiones. Nunca los edites a mano.
3. Revisa el resultado en pantalla. Comprueba los textos largos en francés, el foco de la terminal y del editor, las ventanas compactas y los datos de aplicación sin traducir. Para añadir un idioma, registra su configuración regional y su catálogo en [i18n.rs](../native-ui/src/i18n.rs) y añade los recursos de cada plataforma.

```bash
python3 -m pip install OpenCC==1.4.1
python3 scripts/localize.py
python3 scripts/localize.py --check
```

El [generador](../scripts/localize.py) ejecuta [OpenCC](https://github.com/BYVoid/OpenCC) sin modificar con el [perfil s2twp](https://github.com/BYVoid/OpenCC/blob/master/data/config/s2twp.json). Comprueba la conversión del término para la fuente tipográfica antes de escribir los archivos. Este perfil incluye vocabulario regional de Taiwán. La conversión aún puede depender de la segmentación de palabras y del contexto. No hay ninguna fase de traducción con IA. Las aplicaciones cargan directamente los recursos resultantes, así que OpenCC y sus diccionarios no añaden dependencias en tiempo de ejecución. Los scripts de compilación actualizan los archivos pertinentes cuando la fuente tiene una marca de tiempo más reciente. Usa `--check` para comprobar el contenido sin depender de las marcas de tiempo, o `--platform desktop`, `android` o `ios` para actualizar una sola plataforma.

La [prueba de idiomas](../native-ui/tests/language.py) del escritorio cambia el idioma en caliente, busca una acción traducida, crea una pestaña, envía un comando real de Bash y comprueba que el cambio se conserva al volver a abrir. Ejecútala desde una copia compilada del repositorio en Linux.

```bash
native-ui/tests/run.sh native-ui/tests/language.py
```
