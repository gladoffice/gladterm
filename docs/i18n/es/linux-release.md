# GladTerm para Linux · v1.0.0-alpha.0.dev.8 prealfa

Estas instrucciones se refieren a **v1.0.0-alpha.0.dev.8** para Linux x64 y ARM64. Consulta las compilaciones disponibles en [GitHub Releases](https://github.com/gladoffice/gladterm/releases). Elige un paquete y sigue las instrucciones enlazadas desde su página de versión. Los archivos de código fuente de GitHub no incluyen binarios. Está prevista una auditoría de seguridad independiente antes de la beta. Mantén instalada otra terminal para recuperar el acceso.

## Qué puedes probar

- Ejecuta `gladterm`, inicia una compilación y cierra la ventana. Elige **Mantener en ejecución** y vuelve a ejecutar `gladterm` para regresar al mismo shell.
- Pasa el puntero sobre **+** para los programas o **Nuevo panel** para las herramientas y [abre una pestaña o una división](guide/workspace.md#launch-a-tab-or-split). Busca en las pestañas y en el historial de terminal desde la barra de título.
- Pulsa **F6** para alternar entre la terminal original y el chat. En el chat puedes responder a muchas [preguntas y solicitudes de permiso](agents.md#answer-questions-and-permission-requests-in-chat). Inicia sesión en tu cuenta desde la CLI original.
- Usa [SSH](remote.md) para observar o controlar una sesión desde un segundo escritorio Linux.

## Elegir un paquete

El flujo de publicación compila los ejecutables una vez por arquitectura en máquinas nativas de Ubuntu 24.04. Los cinco formatos usan los mismos binarios para cada CPU. Ejecuta `uname -m` antes de descargar.

| Salida | Etiqueta de descarga | Sufijo DEB | Otros formatos |
| --- | --- | --- | --- |
| `x86_64` | x64 | `amd64` | `x86_64` |
| `aarch64` | ARM64 | `arm64` | `aarch64` |

Los comandos siguientes muestran nombres de archivo para x64. Para ARM64, sustituye el sufijo por el de la segunda fila. Todos los formatos necesitan bibliotecas del sistema compatibles, un controlador gráfico y un escritorio X11 o Wayland. Un AppImage también necesita una glibc compatible y las bibliotecas de ejecución XCB y xkbcommon.

- **tar.gz** se instala en tu directorio personal sin privilegios de administrador. También es compatible con [Daily](daily.md).
- **AppImage** funciona sin sudo ni entrada en el menú de aplicaciones. Comparte el perfil normal.
- **deb**, **rpm** y **pkg.tar.zst** instalan `/usr/bin/gladterm` y una entrada en el menú para todos los usuarios. El gestor de paquetes comprueba las versiones de las bibliotecas. Un `~/.local/bin/gladterm` existente puede tener prioridad. Comprueba `command -v gladterm` antes de cambiar de método. Todas las instalaciones normales comparten ajustes y sesiones.

La entrada de escritorio de cada formato ofrece GladTerm en el gestor de archivos para abrir archivos de texto, sin establecerlo como aplicación predeterminada. Consulta [Abrir archivos con GladTerm](guide/workspace.md#open-files-with-gladterm). Si solo has descargado el AppImage, no tiene entrada de escritorio. Pásale los archivos directamente, por ejemplo, con `"$image" edit FILE...`.

## Verificar la descarga

Desde **v1.0.0-alpha.0.dev.2**, el flujo de publicación exige una prueba firmada de la procedencia de la compilación para cada paquete binario publicado. En el directorio de descarga, ejecuta el siguiente [comando de la CLI de GitHub](https://cli.github.com/manual/gh_attestation_verify). Sustituye el nombre de archivo Debian por el nombre exacto de lo que has descargado.

```bash
gh attestation verify gladterm-1.0.0-alpha.0.dev.8-linux-amd64.deb \
  --repo gladoffice/gladterm \
  --signer-workflow gladoffice/gladterm/.github/workflows/preview.yml \
  --source-ref refs/tags/v1.0.0-alpha.0.dev.8
```

Esto comprueba que el archivo descargado proviene del flujo de empaquetado de GladTerm para esta etiqueta de versión. Si falla la verificación, detente y comprueba el nombre de archivo y la etiqueta antes de volver a descargar. GitHub almacena la prueba de procedencia firmada por separado. Instalar un paquete local con `apt`, `dnf` o `pacman` no ejecuta esta comprobación.

También puedes comparar la salida de `sha256sum` con el valor SHA-256 en **Assets**, en la página de versión. La versión anterior, **v1.0.0-alpha.0.dev.1**, solo admite esta comprobación del hash.

## Instalar con el script del sitio web

El instalador detecta si tu arquitectura es x64 o ARM64, descarga el archivo comprimido de Linux publicado, comprueba su hash SHA-256 y ejecuta el instalador del archivo. Necesita Bash, curl, tar, gzip y las utilidades básicas de GNU. Ejecútalo como tu usuario habitual.

```sh
curl -fsSL https://gladterm.com/install.sh | sh
```

El comando con la tubería ejecuta código del sitio web. Para leer el script exacto antes de ejecutarlo, guárdalo con `curl -fsSL https://gladterm.com/install.sh -o install.sh`, inspecciónalo y ejecuta `sh install.sh`. Para comprobar de forma independiente la procedencia firmada de la compilación, [verifica el archivo comprimido tú mismo](#verify-the-download) y sigue las instrucciones para instalarlo manualmente.

Abre **GladTerm** desde el menú de aplicaciones o ejecuta `~/.local/bin/gladterm`. El instalador no modifica tu configuración del shell, las sesiones en ejecución ni tu instalación de Daily. Si `gladterm` inicia otra compilación, comprueba `command -v gladterm` y tu `PATH`.

Para actualizar, [cambia de servicio](#switch-the-daemon) y vuelve a ejecutar el comando del sitio web. Para desinstalar, detén el servicio y ejecuta `sh install.sh --uninstall` con el script guardado o usa el siguiente comando. La desinstalación descarga el archivo comprimido verificado para ejecutar el desinstalador que contiene. Se conservan tus ajustes y disposiciones.

```sh
curl -fsSL https://gladterm.com/install.sh | sh -s -- --uninstall
```

## Ejecutar o instalar con Nix

Con [Nix](https://nixos.org/download/) y las funciones `nix-command` y `flakes` activadas, ejecuta GladTerm sin añadirlo a tu perfil.

```sh
nix run github:gladoffice/gladterm
```

Para conservar el lanzador en tu perfil, usa [nix profile add](https://nix.dev/manual/nix/stable/command-ref/new-cli/nix3-profile-add.html). Después podrás usar `gladterm` directamente.

```sh
nix profile add github:gladoffice/gladterm
gladterm --version
```

El flake utiliza el mismo archivo comprimido publicado para x64 o ARM64 que el instalador del sitio web. Nix comprueba el archivo y ajusta los ejecutables para que encuentren las bibliotecas en el almacén de Nix. El primer uso también puede descargar bibliotecas gráficas. Para abrir una ventana necesitas un escritorio gráfico. En un equipo sin entorno gráfico, `nix run github:gladoffice/gladterm -- --version` comprueba la CLI.

Para actualizar, usa el nuevo `gladterm` desde una ventana nueva y [reinicia el servicio](guide/README.md#restart-after-an-update) allí. Antes de quitar la entrada del perfil, [detén el servicio](#switch-the-daemon) mediante `gladterm stop`. Comprueba el nombre de la entrada con `nix profile list` y usa después `nix profile upgrade gladterm` o `nix profile remove gladterm`. Los ajustes y datos de sesión usan el perfil normal de GladTerm.

Para quedarte con una versión concreta, añade a la dirección el ID del commit «Point Linux installers at v…» de esa versión, como en `github:gladoffice/gladterm/COMMIT`. Una etiqueta de versión proporciona la versión anterior, porque el archivo se publica después de crear la etiqueta.

## Instalar un paquete del sistema

**¿Actualizas desde dev.3?** Los paquetes deb y rpm de esa versión instalaban `/usr/lib/gladterm` con permisos `0700` y propietario `root`, de modo que bloqueaban a los usuarios normales. A partir de dev.4, los paquetes de sistema utilizan `/usr/libexec/gladterm` con permisos `0755`. El lanzador permanece en `/usr/bin/gladterm`. Usa el comando habitual de actualización de paquetes que encontrarás abajo. Nunca ejecutes la aplicación de escritorio con sudo.

Verifica la descarga y guarda tu trabajo. Si tienes una instalación que funciona, [detén el servicio](#switch-the-daemon) antes de actualizar. Ejecuta el comando de tu distribución desde el directorio de descarga.

### Ubuntu y Debian

```bash
sudo apt install ./gladterm-1.0.0-alpha.0.dev.8-linux-amd64.deb
```

### Fedora

```bash
sudo dnf install ./gladterm-1.0.0-alpha.0.dev.8-linux-x86_64.rpm
```

### openSUSE

```bash
sudo zypper install --allow-unsigned-rpm ./gladterm-1.0.0-alpha.0.dev.8-linux-x86_64.rpm
```

GitHub proporciona una prueba de procedencia de compilación en lugar de una firma de RPM. Sin la opción indicada, zypper se detiene y pregunta por la firma que falta.

### Arch Linux y Arch Linux ARM

```bash
sudo pacman -U ./gladterm-1.0.0alpha.0.dev.8-1-x86_64.pkg.tar.zst
```

La versión del paquete omite el guion delante de `alpha` porque pacman reserva ese guion para el número de revisión del paquete. La CLI sigue mostrando la versión original. GitHub proporciona una prueba de procedencia de compilación en lugar de una firma de pacman. Si tu política local requiere paquetes firmados, usa el archivo tar.gz o el AppImage verificados.

Inicia `/usr/bin/gladterm` como tu usuario habitual. Encontrarás los avisos y licencias en `/usr/share/doc/gladterm/`.

## Ejecutar un AppImage

Después de [verificar la descarga](#verify-the-download), ejecuta estos comandos desde su directorio como usuario normal.

```bash
image=./gladterm-1.0.0-alpha.0.dev.8-linux-x86_64.AppImage
chmod +x "$image"
"$image"
```

Si FUSE no está disponible, ejecuta `"$image" --appimage-extract-and-run`. Para enumerar sesiones, ejecuta `"$image" list`. Cada compilación almacena sus programas en caché bajo `${XDG_CACHE_HOME:-$HOME/.cache}/gladterm/appimage/` para que el servicio pueda usarlos tras desmontar la imagen.

Para actualizar, descarga y verifica el nuevo archivo con su propio nombre, hazlo ejecutable e inícialo. Si usas un nombre fijo, renombra el archivo nuevo para sustituir al antiguo en el mismo directorio. Escribir directamente en una imagen montada puede fallar con `Text file busy`. Conserva la caché mientras haya sesiones de AppImage en ejecución.

Cada compilación añade su propia carpeta a la caché y GladTerm nunca elimina las antiguas. Para liberar espacio, [detén el servicio](#switch-the-daemon), cierra todas las ventanas de AppImage y elimina después el directorio de caché `appimage`. El próximo arranque volverá a copiar sus programas.

Si tu sistema puede instalar el paquete deb, rpm o de Arch, dale preferencia. En caso contrario, con [Homebrew](https://brew.sh) para Linux, este comando coloca el AppImage en `~/Applications` y añade una entrada de menú y el comando `gladterm`. Deben estar disponibles FUSE y las bibliotecas mencionadas arriba. Una instalación con el script del sitio web utiliza la misma entrada de menú, así que desinstala antes esa instalación.

```bash
brew install --cask gladoffice/tap/gladterm
```

Para actualizar, [detén el servicio](#switch-the-daemon) y ejecuta `brew update && brew upgrade --cask gladterm`. Para desinstalar, ejecuta `brew uninstall --cask gladterm`.

Para eliminar un AppImage que descargaste por tu cuenta, [detén el servicio](#switch-the-daemon) con ese mismo AppImage, elimina el archivo descargado y la carpeta de caché de AppImage cuando no quede ninguna compilación en ejecución.

## Instalar un archivo de versión preliminar

Elige el archivo para tu CPU. Necesitas Bash, una sesión gráfica, un controlador gráfico que funcione, fuentes del sistema y las bibliotecas de ejecución XCB y xkbcommon. El escritorio funciona bajo X11 o Wayland. Los paquetes publicados se compilan en Ubuntu 24.04 con glibc 2.39; por tanto, espera necesitar glibc 2.39 o una versión posterior. Una compilación local puede requerir una versión más reciente si la máquina donde se compila la tiene. Ejecuta `getconf GNU_LIBC_VERSION` para comprobar la de tu equipo. Si un binario informa de que falta una versión de GLIBC, compila desde el código fuente en ese equipo o usa una compilación compatible. No sustituyas las bibliotecas de tu sistema para probar esta versión preliminar.

[Verifica la descarga](#verify-the-download) antes de extraer el archivo.

```bash
bundle=gladterm-1.0.0-alpha.0.dev.8-linux-x86_64
tar -xzf "$bundle.tar.gz" &&
    "./$bundle/scripts/install.sh" &&
    ~/.local/bin/gladterm
```

Después de instalar, abre un shell con **Ctrl+Shift+T** y escribe `pwd`. Cierra su pestaña y elige **Mantener en ejecución**. Pulsa **Ctrl+Shift+O** para abrir Sesiones, selecciona ese shell y pulsa **Intro** para volver al mismo proceso.

Instala como tu propio usuario. Conserva el directorio extraído para desinstalar o volver a la versión anterior. El archivo comprimido incluye las [notas de la versión preliminar](alpha-notes.md), LICENSE, NOTICE.md, SECURITY.md, THIRD-PARTY-LICENSES.txt, los [créditos de los temas](../licenses/theme-licenses.txt) y las licencias tipográficas en `assets/fonts/`. El instalador también coloca la licencia y los avisos de terceros en `~/.local/lib/gladterm/` o en la [carpeta de Daily](daily.md#what-stays-separate). Los enlaces al código fuente y a las guías de desarrollo de esos documentos remiten al repositorio completo.

## Build a preview archive

From a clean source checkout with the desktop dependencies and Rust 1.100.1 active, run the following. The script stops if Git reports local changes, then records the commit that `gladterm --version` prints. For a source tree without Git, set `GLADTERM_BUILD_COMMIT` to the commit it came from. The packaging tests need Xvfb, xauth, xdotool and a software graphics driver such as Mesa Lavapipe. To build the other four formats, install the tools from the [release workflow](../.github/workflows/preview.yml), including makepkg, pacman, fakeroot, libarchive-tools, zstd and squashfs-tools. The AppImage step fetches a pinned Type 2 runtime and checks its SHA-256 digest.

```bash
scripts/package-linux.sh
archive=target/dist/gladterm-1.0.0-alpha.0.dev.8-linux-$(uname -m).tar.gz
tests/linux-preview.sh "$archive"
```

Pass a previous extracted build directory as the second test argument to verify a live upgrade and launch a shell after rollback. For example, run `tests/linux-preview.sh "$archive" /path/to/previous-build`. The test runs a temporary installation with a private home and X server. Only use archives you trust. To build and test the remaining four formats, run the following commands.

```bash
scripts/package-formats.sh "$archive"
tests/linux-packages.sh target/dist 1.0.0-alpha.0.dev.8
```

To test an upgrade, pass the directory containing the verified older packages for this architecture as the third argument to `tests/linux-packages.sh`. Keep just one previous version in that directory. The tests install each system package into a private root, start a terminal, check the Bash result on screen and remove the package. They check that the original shell survives an upgrade and that removal preserves user files. AppImage tests replace a private copy and reconnect to the running shell. The AppImage also includes the runtime source and instructions for rebuilding it.

Run the tests as an ordinary user. Local package transactions require unprivileged user namespaces. The [Linux preview packages workflow](../.github/workflows/preview.yml) tests all five formats on each native architecture. Its Ubuntu runners provide the runtime libraries and check Debian dependencies. The isolated RPM and pacman databases skip dependency resolution, so check dependency installation on Fedora and Arch separately.

A manual run keeps the files under Actions for seven days. Run it on `main` to test attestation and verification without publishing a release. For these builds, verify with `--source-ref refs/heads/main` and `--source-digest` followed by the full commit ID from the run.

Before publishing, confirm the minimum glibc version on the binaries from the workflow, not on a local build. Extract the archive for each architecture and run the following command inside it. Update the [glibc requirement](#install-a-preview-archive) if the highest version is not 2.39.

```bash
objdump -T target/release/* native-ui/target/release/gladterm-ui |
    grep -o 'GLIBC_[0-9.]*' | sort -Vu | tail -n1
```

To publish, wait for **GladTerm Linux** to pass on `main`, then push the matching `v` tag for an alpha, beta or release candidate. Publication requires a matching version, successful CI for the commit, valid package checksums and verified build provenance for the ten Linux packages, both macOS images and the four Windows packages. If a macOS or Windows build fails or its runner never starts, nothing is published, for Linux either. Choose **Re-run failed jobs**, which builds the tagged commit again. The release includes checksum files only for the macOS and Windows packages. The others stay in Actions. Regular branch pushes do not publish downloads. If the release exists but the final **installers** job fails, choose **Re-run failed jobs** within seven days, while the workflow files are available. It updates `packaging/linux.json` without publishing again.

## Instalar desde el código fuente

La plataforma objetivo es Linux con X11 o Wayland y un controlador Vulkan u OpenGL que funcione. La compilación de referencia usó Ubuntu 26.04.1 en x86-64. Instala las [dependencias de compilación](guide/README.md#build-and-install) y [Rust 1.100.1 para el escritorio](../native-ui/README.md#build-and-run). Ejecuta estos comandos desde la raíz del repositorio como tu propio usuario.

```bash
cargo build --release --locked
./native-ui/build.sh
./scripts/install.sh
~/.local/bin/gladterm --version
~/.local/bin/gladterm
```

Con los ajustes de inicio por defecto, el primer arranque abre un shell. Ejecuta `pwd`, cierra toda la ventana y elige **Mantener en ejecución**. Ejecuta `~/.local/bin/gladterm` desde tu terminal original. El shell debería volver a abrirse con la salida de `pwd` aún visible. Para abrir una ventana nueva que deje intacta la disposición guardada, ejecuta `~/.local/bin/gladterm open`.

La instalación normal comparte sesiones y ajustes con la copia del repositorio. Para mantener separadas las terminales de trabajo, sigue las [instrucciones de Daily](daily.md). Actualizar la instalación normal no afecta a Daily.

## Actualizar sin interrumpir el trabajo

Conserva el directorio extraído anterior o la copia funcional del repositorio y sus archivos compilados. Si no tienes una compilación anterior, desinstalar es tu opción de recuperación. Antes de actualizar, haz una copia de seguridad privada de los directorios `gladterm` que se encuentran bajo `${XDG_CONFIG_HOME:-$HOME/.config}` y `${XDG_STATE_HOME:-$HOME/.local/state}`, si existen. Pueden contener datos sensibles. Esta copia de seguridad no puede restaurar procesos en ejecución.

Extrae el nuevo archivo comprimido en un directorio distinto o compila ambos componentes en otra copia del repositorio. Si cambias entre compilaciones preliminares distintas, ejecuta primero `./scripts/install.sh --uninstall` desde el directorio anterior para retirar los programas auxiliares que ya no se usan. Esto deja intactos los programas en ejecución, los ajustes y las disposiciones guardadas. Si indica archivos adicionales, inspecciónalos antes de continuar. Ejecuta luego `./scripts/install.sh` desde el directorio nuevo. Puedes reinstalar directamente la misma compilación. Las ventanas existentes y el servicio conservan el código que ya tienen cargado. La versión que indica la CLI identifica solo el lanzador instalado. Si todavía necesitas una sesión activa, mantén la ventana antigua abierta y pospón el cambio de servicio.

### Cambiar de servicio

Para continuar tras instalar una actualización, usa [Reiniciar servicio](guide/README.md#restart-after-an-update). Enumera lo que finaliza y restaura la disposición. Para desinstalar GladTerm o volver a una versión anterior, detén el servicio tú mismo.

Sustituye `~/.local/bin/gladterm` en los comandos siguientes por `/usr/bin/gladterm` si usas paquetes del sistema, o por la ruta de tu AppImage.

1. Desde otra terminal, ejecuta `~/.local/bin/gladterm list --details`. Consulta a cualquiera que esté usando esas sesiones de forma remota.
2. Guarda tu trabajo, sal de los programas normalmente y copia la salida que necesites. Elimina las sesiones terminadas de **Sesiones**. **Finalizar una sesión descarta su historial y puede terminar programas en ejecución.**
3. Cierra las ventanas de GladTerm. Cuando la lista esté vacía, ejecuta `~/.local/bin/gladterm stop`. Si informa de que quedan sesiones, inspecciónalas antes de continuar.
4. Después de instalar la nueva versión, vuelve a iniciar GladTerm. Si vas a desinstalar o volver a una versión anterior, deja el servicio detenido.

## Desinstalar o volver a una versión anterior

[Detén el servicio](#switch-the-daemon) antes de retirar una instalación que funciona. Para un paquete del sistema, ejecuta `sudo apt remove gladterm`, `sudo dnf remove gladterm` o `sudo pacman -R gladterm`. La configuración de usuario permanece en tu directorio personal. Para volver a una versión anterior, instala luego el archivo del paquete [verificado](#verify-the-download) de esa versión. Para un AppImage, inicia el archivo anterior.

Para una instalación por usuario, ejecuta el desinstalador desde el directorio extraído o la copia del repositorio que instaló la compilación **actual**.

```bash
./scripts/install.sh --uninstall
```

Se elimina la aplicación instalada, la entrada del menú y el icono. Se conservan la configuración, los complementos y las disposiciones guardadas. Si el instalador detecta archivos adicionales en su directorio de instalación, inspecciónalos y mueve los que quieras conservar antes de continuar.

Para volver a una versión anterior, ejecuta `./scripts/install.sh` desde el directorio **anterior** guardado. Instalar directamente archivos antiguos sobre una compilación más reciente puede dejar programas auxiliares que el desinstalador antiguo no reconoce. Conserva por separado la configuración y el estado de la versión más reciente. Inicia `~/.local/bin/gladterm open` y comprueba un shell nuevo.

**dev.8 y versiones anteriores no abren una ventana con ajustes guardados por una versión más reciente.** Basta con cambiar algo en Ajustes o la vista de Archivos, o marcar **Recordar mi elección**. Restaura tu copia del directorio de configuración antes de abrir la versión anterior. Si no tienes una copia, mueve el archivo a otra ubicación para que la versión anterior arranque con los valores por defecto:

```bash
mv ~/.config/gladterm/settings.json ~/.config/gladterm/settings-newer.json
```

**¿Vuelves a dev.3?** Los paquetes deb y rpm de esa versión tienen un [problema con los permisos de directorio](#install-a-system-package). Usa el [archivo comprimido tar.gz de dev.3](https://github.com/gladoffice/gladterm/releases/tag/v1.0.0-alpha.0.dev.3) en su lugar. Si necesitas una copia nueva, verifícala y extráela en otro directorio antes de eliminar la versión más reciente.

```bash
bundle=gladterm-1.0.0-alpha.0.dev.3-linux-x86_64
gh attestation verify "$bundle.tar.gz" \
  --repo gladoffice/gladterm \
  --signer-workflow gladoffice/gladterm/.github/workflows/preview.yml \
  --source-ref refs/tags/v1.0.0-alpha.0.dev.3 &&
    tar -xzf "$bundle.tar.gz"
```

Una vez eliminada la versión más reciente, ejecuta `"./$bundle/scripts/install.sh"` como tu usuario habitual.

## Límites conocidos

- Una sesión sobrevive al cierre de su ventana solo mientras su servicio siga en ejecución. Reiniciar el ordenador finaliza las sesiones, y cerrar la sesión de usuario puede detenerlas. Los agentes compatibles pueden [reanudar sus conversaciones](agents.md#continuing-after-a-restart).
- Usa compilaciones coincidentes en el escritorio y el host. Tras una interrupción de red, inspecciona la terminal activa antes de volver a enviar algo. Es posible que un envío anterior haya llegado al programa.
- Las funciones de los agentes dependen del programa y el método de lanzamiento. Vuelve a Terminal para revisar una solicitud o aprobación que no reconozcas.
- Los [lectores de pantalla](guide/terminal.md#use-a-screen-reader) reciben texto de terminal y del chat, pero nadie ha probado aún Orca en un escritorio real. Consulta la [lista de comprobaciones de publicación](../TODO.md) y la [guía de resolución de problemas](guide/troubleshooting.md).
