# GladTerm en macOS

GladTerm para macOS es una versión preliminar en una fase temprana sin firma de Apple. Las [versiones](https://github.com/gladoffice/gladterm/releases) posteriores a 1.0.0-alpha.0.dev.8 incluyen una imagen de disco para cada tipo de CPU.

GladTerm necesita macOS 11 o posterior en Intel o Apple silicon. Las pruebas automatizadas se ejecutan únicamente en los Mac de GitHub con macOS 15. El paquete se prueba en ambos tipos de CPU y el código fuente en Intel. Para Codex, Claude Code y los agentes ACP se usan programas de prueba en lugar de los programas reales. Una persona abrió GladTerm en un MacBook Pro Intel con macOS 11 y funcionó. No se ha probado en macOS 12 a 14. Nadie ha utilizado todavía manualmente la versión de Apple silicon.

## Instalación

Con [Homebrew](https://brew.sh), un solo comando instala la aplicación correspondiente a tu CPU y el comando `gladterm`. Después, [autoriza el primer inicio](#open-an-application-that-is-not-notarized).

```bash
brew install --cask gladoffice/tap/gladterm
```

Si habías instalado GladTerm desde una imagen de disco, muévelo primero a la papelera y quita el enlace que hubieras creado en `/usr/local/bin/gladterm`. Los ajustes se conservan.

Sin Homebrew, usa una imagen de disco.

1. Ejecuta `uname -m`. Elige la imagen `x86_64` si tienes Intel y `aarch64` si el comando imprime `arm64`.
2. Compara la suma de comprobación. Ambos archivos tienen que estar en el directorio actual.

   ```bash
   shasum -a 256 -c gladterm-*-macos-*.dmg.sha256
   ```

   Con [GitHub CLI](https://cli.github.com/) también puedes comprobar que la imagen se generó mediante el flujo de publicación de GladTerm.

   ```bash
   gh attestation verify gladterm-*-macos-*.dmg --repo gladoffice/gladterm \
     --signer-workflow gladoffice/gladterm/.github/workflows/preview.yml
   ```

3. Abre la imagen y arrastra **GladTerm** a **Aplicaciones**. El servicio no se inicia desde la imagen ni desde una descarga que nunca se haya movido.
4. Para usar la línea de comandos, crea un enlace al programa contenido en la aplicación. Puede que `/usr/local/bin` aún no exista en Apple silicon.

   ```bash
   sudo mkdir -p /usr/local/bin
   sudo ln -s /Applications/GladTerm.app/Contents/MacOS/gladterm /usr/local/bin/gladterm
   gladterm --version
   ```

En Finder, **Abrir con** ofrece GladTerm para texto sin formato y carpetas. Usa **Otra…** para el resto. No es la aplicación predeterminada de ningún tipo, salvo que [la elijas expresamente](guide/workspace.md#open-files-with-gladterm). Si GladTerm se inició al abrir un archivo, haz clic en su icono del Dock o pulsa **Command+N** para abrir tu ventana habitual con la disposición guardada.

### Abrir una aplicación no notarizada

GladTerm todavía no dispone de una cuenta Apple Developer. La aplicación tiene una firma ad hoc que protege frente a daños, pero no identifica a un desarrollador. Por ello, macOS bloquea el primer inicio de una aplicación descargada.

1. Abre GladTerm una vez. En el aviso, elige **Done** («Listo»), no **Move to Trash** («Mover a la papelera»).
2. Abre **Ajustes del Sistema → Privacidad y seguridad**, desplázate hasta **Seguridad** y elige **Open Anyway** junto a GladTerm.
3. Confirma con tu contraseña.

Hazlo solo con un archivo cuya suma de comprobación hayas comparado con la del flujo de trabajo de GladTerm. Homebrew realiza esa comparación por ti y las instalaciones hechas con él requieren los mismos tres pasos. Desde una terminal, `xattr -d -r com.apple.quarantine /Applications/GladTerm.app` tiene el mismo efecto.

Una firma ad hoc cambia con cada compilación. Después de una actualización, macOS puede pedirte otra vez acceso a carpetas, al micrófono o a otras aplicaciones.

## Teclado

Command pertenece a GladTerm y Control al programa de la terminal. Option permite introducir caracteres o actúa como Alt para el programa. Los atajos que no aparecen en esta tabla usan Command donde las [acciones del escritorio](actions.md) y las demás guías indican Ctrl. Tus propios atajos los sustituyen.

La ventana muestra los atajos con los símbolos de los menús de Mac: ⌃ Control, ⌥ Option, ⇧ Shift y ⌘ Command. Cmd+Shift+P, en esta tabla, se muestra como ⇧⌘P.

| Objetivo | Teclas |
| --- | --- |
| Ventana nueva | Cmd+N |
| Pestaña nueva, cerrar panel | Cmd+T, Cmd+W. También Cmd+Shift+T, Cmd+Shift+W |
| Pestaña siguiente, anterior | Ctrl+Tab, Ctrl+Shift+Tab. También Cmd+Shift+], Cmd+Shift+[ |
| Ir a una de las pestañas 1 a 9 | Cmd+1…9. También Cmd+Option+1…9 |
| Dividir a la derecha, dividir abajo | Cmd+D, Cmd+Shift+D |
| Panel siguiente, anterior | Cmd+Shift+Space o Cmd+], Cmd+[ |
| Llevar el foco a un panel en una dirección | Cmd+Option+arrow |
| Ampliar un panel | Cmd+Shift+Enter |
| Copiar, pegar | Cmd+C, Cmd+V. También Cmd+Shift+C, Cmd+Shift+V |
| Plegar y desplegar en el Editor | Cmd+Option+[, Cmd+Option+] |
| Buscar en la terminal, Chat o el Editor | Cmd+F |
| Siguiente coincidencia | Cmd+G o F3. Shift+F3 va a la anterior |
| Borrar historial | Cmd+K en una terminal |
| Desplazarse al principio o al final | Cmd+Home, Cmd+End |
| Prompt anterior, siguiente | Cmd+Shift+Up, Cmd+Shift+Down |
| Chat y terminal | Cmd+L o F6 |
| Buscar archivos, conversaciones de IA | Cmd+Shift+F, Cmd+Shift+Y |
| Nuevo Codex | Cmd+Shift+I |
| Paleta de comandos, Ayuda | Cmd+Shift+P, Cmd+? |
| Ajustes | Cmd+, |
| Minimizar, pantalla completa | Cmd+M, Ctrl+Cmd+F |
| Ocultar, salir | Cmd+H, Cmd+Q |
| **Editor** | |
| Reemplazar, reemplazar todo | Cmd+Option+F, Cmd+Option+Enter |
| Ir a la línea | Ctrl+G |
| Seleccionar la siguiente coincidencia, todas las coincidencias | Cmd+D, Cmd+Shift+L |
| Añadir un cursor | Option+click |
| **Archivos** | |
| Archivo nuevo, carpeta nueva | Cmd+Option+N, Cmd+Shift+N |
| Mostrar u ocultar los nombres que empiezan por un punto | Cmd+Shift+. |
| Duplicar, propiedades | Cmd+D, Option+Enter |
| Mover a la papelera | Cmd+Backspace o Delete |
| Atrás, Adelante, carpeta superior | Cmd+[, Cmd+], Cmd+Up |
| Copiar ruta, ruta relativa, nombre | Cmd+Shift+C, Cmd+Option+Shift+C, Cmd+Option+C |
| **Paneles, búsqueda y ajustes** | |
| Una opción de la vista | Cmd+Option y la letra o el dígito. Las demás guías indican Alt |
| Archivos ocultos en una búsqueda, conversaciones relacionadas | Cmd+Option+Y |
| Eliminar un índice | Cmd+Option+Backspace |
| Menú de Archivos o del Editor | Cmd+Option+O |
| Página de ajustes | Cmd+digit |

**Mover a…** en Archivos no tiene ninguna tecla asignada aquí, porque Cmd+M minimiza la ventana. La vista que tiene el foco del teclado decide: Cmd+D selecciona la siguiente coincidencia en el Editor y duplica en Archivos.

En los campos de texto y en el Editor:

| Teclas | Acción |
| --- | --- |
| Option+Left, Option+Right | Mover el cursor por palabras |
| Cmd+Left, Cmd+Right | Ir al principio o al final de la línea |
| Cmd+Up, Cmd+Down | Ir al principio o al final del texto |
| Option+Backspace, Option+Delete | Borrar una palabra |
| Cmd+Backspace | Borrar hasta el principio de la línea |

Añade Shift para seleccionar al mover el cursor. En la terminal, Option+Left y Option+Right envían Esc b y Esc f, Cmd+Left y Cmd+Right envían Ctrl+A y Ctrl+E, y Cmd+Backspace envía Ctrl+U. Un programa que activa el protocolo de teclado de Kitty recibe Option con una flecha como tal, pero ninguna de las teclas con Command.

Con el ratón, Cmd+click abre un enlace o añade a una selección, Shift+click la amplía, y Cmd con la rueda cambia el zoom de las imágenes y de los iconos de Archivos. Ctrl+click equivale al clic derecho. Shift+drag permite seleccionar texto mientras un programa usa el ratón.

- Option actúa como Alt en la terminal con las distribuciones de teclado de EE. UU. y ABC. Con otras distribuciones permite introducir caracteres como `@` y `[`.
- Con la distribución de EE. UU., Option+E, I, N, U y la tecla del acento grave inician una secuencia para un acento.
- Cmd+[ y Cmd+] necesitan una distribución que permita introducir corchetes sin Option. En un teclado francés, mantén pulsada Shift para los dígitos.
- Mantener pulsada una letra la repite.

## Dónde están los archivos

| Archivos | Ubicación |
| --- | --- |
| Ajustes, teclas, complementos, `startup.lua` | `~/.config/gladterm/` o `$XDG_CONFIG_HOME/gladterm/` |
| Disposición de ventanas, índices de búsqueda con el texto de las conversaciones de agentes guardadas, comprobación de actualizaciones | `~/.local/state/gladterm/` o `$XDG_STATE_HOME/gladterm/` |
| Sockets de control y eventos de Chat | `gladterm-<uid>/` en el directorio que imprime `getconf DARWIN_USER_DIR` |

Un valor absoluto de `XDG_RUNTIME_DIR` sustituye el último directorio. Usa una ruta corta porque macOS limita las rutas de socket a 103 bytes. El archivo `.lock` al lado de un socket indica que el proceso propietario sigue en ejecución.

Los shells nuevos son shells de inicio de sesión, como en Terminal. Zsh también lee `~/.zprofile`. Bash lee `/etc/profile` y el primero que exista entre `~/.bash_profile`, `~/.bash_login` y `~/.profile`, no `~/.bashrc`. Si no se ha establecido una configuración regional, como en Finder, el servicio usa `LC_CTYPE=UTF-8`. GladTerm busca los agentes en `PATH`, tu directorio personal, `/opt/homebrew/bin` y `/usr/local/bin`.

## Actualización o desinstalación

Primero termina tus sesiones y detén el servicio. Sustituir la aplicación no cambia un servicio en ejecución. Si ya la has sustituido, [reinicia la ventana y el servicio](guide/README.md#restart-after-an-update).

```bash
gladterm list
gladterm stop
```

Para actualizar, sal de GladTerm y sustituye la aplicación en **Aplicaciones**. Finder no lo permite mientras GladTerm está abierto. Con Homebrew, ejecuta `brew update && brew upgrade --cask gladterm`. macOS vuelve a preguntar si quieres abrir la versión nueva. Para desinstalar, mueve GladTerm a la papelera y quita el enlace de `/usr/local/bin`. Los ajustes y el estado guardado se conservan hasta que los elimines.

```bash
sudo rm /usr/local/bin/gladterm
rm -r ~/.config/gladterm ~/.local/state/gladterm
```

Con Homebrew, ejecuta en su lugar `brew uninstall --cask gladterm`. Añade `--zap` para eliminar también los ajustes y el estado guardado.

## Limitaciones

- El cliente GTK y el perfil Daily necesitan Linux.
- El Bash 3.2 incluido cambia de carpeta cuando lo solicita Archivos, pero su prompt conserva el nombre anterior hasta que vuelvas a pulsar Intro. La función de autocompletado de Bash requiere Bash 4 o posterior. Zsh no está afectado.
- Un programa que lee líneas completas recibe como máximo 1023 bytes por línea. GladTerm rechaza un pegado de mayor longitud en vez de dejar que macOS lo recorte.
- Cuando un shell termina, macOS desconecta de la terminal sus programas en segundo plano. Siguen ejecutándose, pero se pierde su salida posterior.
- Las sesiones nuevas usan el motor libghostty. Todavía nadie lo ha utilizado en macOS y sus desarrolladores solo lo prueban en macOS 14 o posterior. **Ajustes → Terminal → Motor de la terminal** también ofrece Alacritty.
- Aquí no existen la captura con desplazamiento ni la selección primaria. Los menús omiten estas funciones.
- `gladterm screenshot` captura las terminales y, si seleccionas una zona, la pantalla. Las capturas de una ventana, pestaña o vista y `gladterm screenshot color` requieren Linux.
- Archivos no puede abrir las carpetas SFTP de GNOME. Monta en su lugar un sistema de archivos SSH.
- macOS oculta el entorno de sus propios programas. Para cambiar de carpeta en `/bin/zsh` se recurre a un comando `cd` que debes revisar.
- Las vistas previas de PDF requieren Poppler, como en Linux, por ejemplo a través de Homebrew. Los documentos de Office también requieren LibreOffice en **Aplicaciones**.
- Al salir, se pregunta por los documentos y borradores sin guardar. Esto también detiene un cierre de sesión o reinicio. Después, vuelve a elegir cerrar sesión o reiniciar.
- El texto que añadas a una imagen utiliza de forma predeterminada la fuente Source Han Sans incluida para chino, japonés y coreano. Su menú de fuentes omite las fuentes que solo puede representar CoreText, como PingFang en las versiones nuevas de macOS.


## Build an image

Install Rust, Python 3.12 or later with pip, the Xcode command line tools and, for the x86_64 image, nasm.

```bash
scripts/package-macos.sh x86_64
tests/macos-app.sh target/dist/gladterm-*-macos-x86_64.dmg
```

Either CPU can build for both after `rustup target add`. To test the service and command line alone, pass `--without-desktop` before the CPU. The tests run only an image for the current CPU.

The package script signs with [macos-image.sh](../scripts/macos-image.sh). It signs every program in the application, then the application, and turns on the hardened runtime. Without the variables below it signs ad hoc and says so.

| Variable | Meaning |
| --- | --- |
| `GLADTERM_SIGN_IDENTITY` | Developer ID Application certificate in a keychain, by name or SHA-1 |
| `GLADTERM_NOTARY_KEY` | Path of the `.p8` file of an App Store Connect API key |
| `GLADTERM_NOTARY_KEY_ID`, `GLADTERM_NOTARY_ISSUER` | IDs of that key |

With an API key the script sends the application and then the image to Apple, waits for the answers, staples both tickets and asks Gatekeeper. A refusal prints Apple's log and stops the build. Tests cover this path with a certificate made on the runner and a stand-in for Apple's service. It has never run with a real account.

Three programs have [entitlements](../packaging/macos/entitlements.plist): the launcher, the service and the desktop. They let a program in a terminal ask to control other applications and to use the microphone and camera. macOS puts these questions to GladTerm, and the hardened runtime would refuse without asking. The other programs have none. No program may load foreign libraries, create executable memory or be debugged.

To test signing without another build, run the workflow **GladTerm macOS** with the part `window` and the number of an earlier run.

### Sign and notarize releases

The release workflow signs and notarizes as soon as five repository secrets exist. With none of them it builds as before, and the summary of the run says that the images are not signed. With only some of them it stops and names the others.

1. Join the [Apple Developer Program](https://developer.apple.com/programs/enroll/) with an Apple Account that uses two-factor authentication. It costs 99 USD a year. The signature shows the name of the account. That is your legal name for an individual, or the name of an organization, which needs a D-U-N-S number.
2. On a Mac, open **Keychain Access → Certificate Assistant → Request a Certificate From a Certificate Authority**. Enter your email address, choose **Saved to disk** and save the request.
3. As the Account Holder, open [Certificates](https://developer.apple.com/account/resources/certificates/add), choose **Developer ID Application** with the **G2 Sub-CA** and upload the request. Do not choose Apple Development, Apple Distribution or Developer ID Installer. Download the certificate and open it, so that it joins its private key in the keychain **login**.
4. In Keychain Access under **My Certificates**, select the certificate with its private key and export both as `certificate.p12` with a new, long password. Keep a copy of the file and the password offline.
5. In [App Store Connect](https://appstoreconnect.apple.com/access/integrations/api), open **Users and Access → Integrations → App Store Connect API → Team Keys**. Request access if asked, then generate a key with the access **Developer**. Download the `.p8` file, which Apple offers only once. Note the **Key ID** in the list and the **Issuer ID** above it.
6. Add the secrets with [GitHub CLI](https://cli.github.com/), or under **Settings → Secrets and variables → Actions**. The last three commands ask for the value.

   ```bash
   base64 -i certificate.p12 | gh secret set MACOS_CERTIFICATE --repo gladoffice/gladterm
   gh secret set MACOS_NOTARY_KEY --repo gladoffice/gladterm < AuthKey_KEYID.p8
   gh secret set MACOS_CERTIFICATE_PASSWORD --repo gladoffice/gladterm
   gh secret set MACOS_NOTARY_KEY_ID --repo gladoffice/gladterm
   gh secret set MACOS_NOTARY_ISSUER --repo gladoffice/gladterm
   ```

   | Secret | Content |
   | --- | --- |
   | `MACOS_CERTIFICATE` | `certificate.p12` in Base64 |
   | `MACOS_CERTIFICATE_PASSWORD` | Its password |
   | `MACOS_NOTARY_KEY` | The whole text of the `.p8` file |
   | `MACOS_NOTARY_KEY_ID` | Key ID, 10 characters |
   | `MACOS_NOTARY_ISSUER` | Issuer ID, a UUID |

7. Try it without a release. Run **Linux preview packages** by hand on `main` and look for **signed and notarized** in the summary. Apple can take hours for the first submissions of a new account. Download an image from the run in a browser, open it and start GladTerm. macOS should ask only whether to open a file from the internet.
8. Then remove [the steps for an application that is not notarized](#open-an-application-that-is-not-notarized) from this guide, and the word unsigned from the READMEs, the website and the release checklist. The release notes change by themselves.

Everybody who can push a branch can use repository secrets. Give write access only to people you trust with the certificate. Only the release workflow reads these secrets, on version tags and on `main`. The workflow for branches never gets them. If the key or certificate leaks, revoke it on the pages of steps 3 and 5. After a certificate is revoked, macOS can also refuse the images published with it. Developer ID certificates are valid for five years.

### Homebrew

[gladterm.rb.in](../packaging/homebrew/gladterm.rb.in) is the template of the Homebrew Cask for macOS and Linux. It is offered in the organization's own tap, the repository `gladoffice/homebrew-tap`, where each program has one file in `Casks/`. This command prints the Cask of a published release with its checksums.

```bash
scripts/homebrew_cask.py 1.0.0-alpha.1
```

To set up the tap, create the repository with [this README](../packaging/homebrew/README.md) and let the release workflow write to it. The key is valid for that one repository and does not expire.

```bash
gh repo create gladoffice/homebrew-tap --public --description 'Homebrew tap of GladOffice'
ssh-keygen -q -t ed25519 -N '' -C gladterm-release -f tap-key
gh repo deploy-key add tap-key.pub --allow-write --title 'GladTerm releases' --repo gladoffice/homebrew-tap
gh secret set HOMEBREW_TAP_KEY --repo gladoffice/gladterm < tap-key
```

Delete both key files afterward. If the organization forbids deploy keys, allow them under **Settings → Repository → Deploy keys** of the organization. After each release the last job of the workflow writes `Casks/gladterm.rb` and nothing else. Without the secret it only warns, and with a wrong key it fails alone. The release stays published. In both cases, update the tap by hand.

```bash
scripts/update-tap.sh 1.0.0-alpha.1 git@github.com:gladoffice/homebrew-tap.git
```

The official repository has other rules.

| | Own tap | Official homebrew/cask |
| --- | --- | --- |
| Install | `brew install --cask gladoffice/tap/gladterm` | `brew install --cask gladterm` |
| Acceptance | Yours | Review by Homebrew. At least 75 stars, 30 forks or 30 watchers, three times as many if the author submits it, and usually a repository older than 30 days |
| Unsigned application | Installs, but macOS blocks the first launch, also after each update | Refused. Applications must pass Gatekeeper |
| New versions | Our workflow writes them | Homebrew's bot follows `livecheck`, or a pull request with `brew bump-cask-pr` |

Homebrew marks every download for Gatekeeper and has deprecated the option that avoided it, so a Cask does not make an unsigned application easier to open. Offer the Cask to the official repository only after notarization and a stable release. Homebrew asks users to trust an own tap, and the full name in the install command does that for GladTerm alone.

GladTerm recognizes an installation with Homebrew and shows `brew update && brew upgrade --cask gladterm` when a new release exists.
