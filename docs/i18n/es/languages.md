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

## Updating translations

1. On the desktop, keep the English source text next to the control. Use `tr("Settings")` for static text and `msg("Font size {} px", &[&size])` for a message with values. Preserve the count and order of substitutions. Update each desktop source catalog, including [French](../native-ui/locales/fr.json) and [Simplified Chinese](../native-ui/locales/zh-CN.json) using the same English keys. Use the platform resource systems for mobile.
2. Run the generator below. It generates Traditional Chinese resources from the Simplified Chinese sources **only**. Change the Simplified Chinese source to clarify ambiguous terms. Keep generated files under version control. Never edit them by hand.
3. Review the rendered result. Check long French text, terminal and editor focus, compact windows and untranslated application data. Add a language by registering its locale and its catalog in [i18n.rs](../native-ui/src/i18n.rs) and adding the platform resources.

```bash
python3 -m pip install OpenCC==1.4.1
python3 scripts/localize.py
python3 scripts/localize.py --check
```

The [generator](../scripts/localize.py) runs upstream [OpenCC](https://github.com/BYVoid/OpenCC) with the [s2twp profile](https://github.com/BYVoid/OpenCC/blob/master/data/config/s2twp.json). It checks the conversion of the font term before writing files. This profile includes Taiwan regional vocabulary. Conversion can still depend on word segmentation and context. There is no AI translation stage. The applications load the resulting resources directly, so OpenCC and its dictionaries add no runtime dependencies. The build scripts refresh the relevant files when the source has a newer timestamp. Use `--check` to check the contents independently of timestamps, or `--platform desktop`, `android` or `ios` to update just one platform.

The desktop [language test](../native-ui/tests/language.py) changes the live language, searches for a translated action, creates a tab, submits a real Bash command and checks persistence on reopen. Run it from a built Linux checkout.

```bash
native-ui/tests/run.sh native-ui/tests/language.py
```
