# Personalizar GladTerm en Linux

Abre GladTerm y utiliza un shell local. Ejecuta cada ejemplo desde el directorio del código fuente de GladTerm, donde puedes ver `examples/` y `plugins/`. Si
tu shell no encuentra `gladterm`, utiliza `~/.local/bin/gladterm` o, en una copia
compilada del repositorio, `./gladterm`. [GladTerm Daily](daily.md#what-stays-separate) tiene su
propio comando y directorios. Ejecuta solo scripts en los que confíes.

## Abrir tres shells con un solo script

```sh
gladterm lua examples/window.lua "$PWD"
```

En la pestaña nueva **Development**, un shell ocupa el lado izquierdo y dos comparten
el derecho. Los tres se inician en el directorio actual. Pulsa **Ctrl+Shift+Space**
para moverte entre ellos. La pestaña original permanece abierta.

Abre [window.lua](../examples/window.lua) para ver cómo funciona. El primer
argumento se convierte en `arg[1]`, el directorio que se pasa a cada shell. Para crear tu
propia disposición de dos paneles, guarda una copia como `my-layout.lua`, cambia `"Development"`
por el nombre de tu proyecto y elimina la línea que contiene `direction = "down"`.
Ejecuta `gladterm lua my-layout.lua "$PWD"` para probarlo. Cada ejecución crea una
pestaña nueva. Consulta los [scripts de ventana](cli.md#trusted-lua-scripts) para ver más acciones.

### Ejecutar un script automáticamente

GladTerm suele buscar en `~/.config/gladterm/`. Si has definido una ruta absoluta en
`XDG_CONFIG_HOME`, utiliza el subdirectorio `gladterm` de esa ruta. Elige el
hook según lo que quieras cambiar.

- Añade `gladterm.set_tab_title("Work")` a `window.lua` para nombrar la primera pestaña
  de una ventana local nueva. Prueba `gladterm open`. Al restaurar una disposición guardada
  se omite este [hook de ventana](cli.md#on-startup).
- Añade `env.MY_PROJECT = "demo"` a `startup.lua` para cambiar el entorno
  de cada sesión nueva. Abre una pestaña de shell nueva y ejecuta `echo "$MY_PROJECT"`.
  Al volver a conectar con un shell en ejecución, se omite este [hook de sesión](startup.md).

Edita los archivos existentes directamente para conservar los demás ajustes. Elimina las
líneas de ejemplo para deshacer los cambios en las futuras ventanas o sesiones.

## Mantener tus propios comandos en un panel lateral

Una vista anclada sigue visible al cambiar de pestaña. Empieza por la
[vista de fragmentos](../plugins/views/snippets.lua). Copia un comando sin
ejecutarlo.

```sh
case "$XDG_CONFIG_HOME" in
  /*) views="$XDG_CONFIG_HOME/gladterm/views" ;;
  *)  views="$HOME/.config/gladterm/views" ;;
esac
mkdir -p "$views"
cp -i plugins/views/snippets.lua "$views/"
```

Si se te pregunta si quieres sustituir un archivo existente, responde **n** para conservar tus cambios.
Pulsa **Ctrl+Shift+P**, busca **snippets** y pulsa **Intro**.
Haz clic en **Show Rust checks** y después en el botón **Copiar** de la primera fila. Pega el contenido en un
editor de texto para ver `cargo check --workspace`.

Arrastra el encabezado **snippets** al borde derecho de una terminal para dividirla.
Haz clic en **Copiar** de nuevo. La misma lista de Rust sigue abierta. Para volver a verla en todas las pestañas, selecciona **snippets**, haz clic con el botón derecho en la pestaña de nivel superior y
elige **Mover vista al panel derecho anclado**. [Más controles de paneles](guide/workspace.md#launch-a-tab-or-split)

Para personalizarla, ejecuta `echo "$views/snippets.lua"` para obtener la ruta del archivo.
Abre ese archivo en tu editor y sustituye
`"git status --short --branch"` por `"pwd"`. Guarda y haz clic en **Recargar** en
el panel. La lista de Git se vuelve a abrir con `pwd` en primer lugar. Para quitar la vista, ciérrala y borra esa copia. [Más ejemplos de vistas](worker.md#add-a-custom-docked-view)

## Iniciar un adaptador de chat

Examina [el ejemplo](../plugins/length.chat.lua) antes de instalarlo.

```sh
gladterm plugin install plugins/length.chat.lua
gladterm run length
```

Envía un mensaje y comprueba la longitud devuelta. Elimina la copia instalada con `gladterm plugin remove length.chat.lua`. Consulta [Adaptadores de chat](chat-adapters.md) para conocer la interfaz.
