# GladTerm sous macOS

GladTerm pour macOS est une version préliminaire, sans signature Apple. Les [versions publiées](https://github.com/gladoffice/gladterm/releases) après 1.0.0-alpha.0.dev.8 comprennent une image disque pour chaque processeur.

GladTerm nécessite macOS 11 ou une version ultérieure sur les Mac Intel ou à puce Apple. Les tests automatisés s’exécutent uniquement sur les Mac de GitHub sous macOS 15. Le paquet est testé sur les deux types de processeurs, le code source sur Intel. Les tests utilisent des programmes de remplacement pour Codex, Claude Code et les agents ACP, et non les programmes réels. Une personne a ouvert GladTerm sur un MacBook Pro Intel sous macOS 11 et cela a fonctionné. macOS 12 à 14 n’ont pas été testés. Personne n’a encore essayé manuellement la version pour puce Apple.

## Installer

Avec [Homebrew](https://brew.sh), une commande installe l’application adaptée à votre processeur ainsi que la commande `gladterm`. [Autorisez ensuite le premier lancement](#open-an-application-that-is-not-notarized).

```bash
brew install --cask gladoffice/tap/gladterm
```

Si vous avez déjà installé GladTerm depuis une image disque, mettez-le d’abord à la corbeille et retirez le lien que vous avez créé dans `/usr/local/bin/gladterm`. Les paramètres restent en place.

Sans Homebrew, utilisez une image disque.

1. Exécutez `uname -m`. Choisissez l’image `x86_64` sur Intel et `aarch64` si la commande affiche `arm64`.
2. Comparez les sommes de contrôle. Les deux fichiers doivent se trouver dans le répertoire courant.

   ```bash
   shasum -a 256 -c gladterm-*-macos-*.dmg.sha256
   ```

   Avec la [CLI GitHub](https://cli.github.com/), vous pouvez aussi vérifier que le processus de publication de GladTerm a compilé cette image.

   ```bash
   gh attestation verify gladterm-*-macos-*.dmg --repo gladoffice/gladterm \
     --signer-workflow gladoffice/gladterm/.github/workflows/preview.yml
   ```

3. Ouvrez l’image et faites glisser **GladTerm** dans **Applications**. Le service ne démarre pas depuis l’image ou un fichier téléchargé qui n’a jamais été déplacé.
4. Pour la ligne de commande, créez un lien vers le programme à l’intérieur de l’application. `/usr/local/bin` peut ne pas encore exister sur une puce Apple.

   ```bash
   sudo mkdir -p /usr/local/bin
   sudo ln -s /Applications/GladTerm.app/Contents/MacOS/gladterm /usr/local/bin/gladterm
   gladterm --version
   ```

Dans le Finder, **Ouvrir avec** propose GladTerm pour le texte brut et les dossiers. Choisissez **Autre…** pour le reste. Ce n’est le programme par défaut pour aucun d’entre eux, sauf si vous [le choisissez](guide/workspace.md#open-files-with-gladterm). Si un fichier a démarré GladTerm, cliquez sur son icône dans le Dock ou appuyez sur **Command+N** pour ouvrir votre fenêtre habituelle avec la disposition enregistrée.

### Ouvrir une application non notariée

GladTerm n’a pas encore de compte Apple Developer. L’application possède une signature ad hoc, qui protège contre l’altération mais ne désigne pas de développeur. macOS bloque donc le premier lancement d’un téléchargement.

1. Ouvrez GladTerm une fois. Dans l’avertissement, choisissez **Terminé**, et non **Mettre à la corbeille**.
2. Ouvrez **Réglages Système → Confidentialité et sécurité**, descendez jusqu’à **Sécurité** et choisissez **Ouvrir quand même** à côté de GladTerm.
3. Confirmez avec votre mot de passe.

Ne procédez ainsi que pour un fichier dont vous avez comparé la somme de contrôle à celle du processus de publication de GladTerm. Homebrew la compare pour vous, et ses installations nécessitent les mêmes trois étapes. Depuis un terminal, `xattr -d -r com.apple.quarantine /Applications/GladTerm.app` a le même effet.

Une signature ad hoc change à chaque compilation. Après une mise à jour, macOS peut de nouveau demander l’accès à des dossiers, au microphone ou à d’autres applications.

## Clavier

Command est réservée à GladTerm, Control au programme dans le terminal. Option permet de saisir des caractères ou sert de touche Alt pour le programme. Les raccourcis non répertoriés dans ce tableau utilisent Command là où les [actions de bureau](actions.md) et les autres guides indiquent Ctrl. Vos propres raccourcis les remplacent.

La fenêtre affiche les raccourcis avec les symboles des menus Mac : ⌃ Control, ⌥ Option, ⇧ Shift et ⌘ Command. Cmd+Shift+P dans ce tableau apparaît comme ⇧⌘P.

| Objectif | Touches |
| --- | --- |
| Nouvelle fenêtre | Cmd+N |
| Nouvel onglet, fermer le volet | Cmd+T, Cmd+W. Également Cmd+Shift+T, Cmd+Shift+W |
| Onglet suivant, précédent | Ctrl+Tab, Ctrl+Shift+Tab. Également Cmd+Shift+], Cmd+Shift+[ |
| Aller à l’onglet 1 à 9 | Cmd+1…9. Également Cmd+Option+1…9 |
| Diviser à droite, diviser en dessous | Cmd+D, Cmd+Shift+D |
| Volet suivant, précédent | Cmd+Shift+Space ou Cmd+], Cmd+[ |
| Donner le focus à un volet dans une direction | Cmd+Option+arrow |
| Agrandir un volet | Cmd+Shift+Enter |
| Copier, coller | Cmd+C, Cmd+V. Également Cmd+Shift+C, Cmd+Shift+V |
| Replier, déplier dans l’éditeur | Cmd+Option+[, Cmd+Option+] |
| Rechercher dans le terminal, le chat ou l’éditeur | Cmd+F |
| Occurrence suivante | Cmd+G ou F3. Shift+F3 revient en arrière |
| Effacer l’historique du terminal | Cmd+K dans un terminal |
| Défiler vers le début ou la fin | Cmd+Home, Cmd+End |
| Invite précédente, suivante | Cmd+Shift+Up, Cmd+Shift+Down |
| Chat et terminal | Cmd+L ou F6 |
| Rechercher des fichiers, des conversations avec l’IA | Cmd+Shift+F, Cmd+Shift+Y |
| Nouveau Codex | Cmd+Shift+I |
| Palette de commandes, Aide | Cmd+Shift+P, Cmd+? |
| Paramètres | Cmd+, |
| Réduire, plein écran | Cmd+M, Ctrl+Cmd+F |
| Masquer, quitter | Cmd+H, Cmd+Q |
| **Éditeur** | |
| Remplacer, tout remplacer | Cmd+Option+F, Cmd+Option+Enter |
| Aller à la ligne | Ctrl+G |
| Sélectionner l’occurrence suivante, toutes les occurrences | Cmd+D, Cmd+Shift+L |
| Ajouter un curseur | Option+click |
| **Fichiers** | |
| Nouveau fichier, nouveau dossier | Cmd+Option+N, Cmd+Shift+N |
| Afficher ou masquer les noms commençant par un point | Cmd+Shift+. |
| Dupliquer, propriétés | Cmd+D, Option+Enter |
| Mettre à la corbeille | Cmd+Backspace ou Delete |
| Précédent, suivant, dossier parent | Cmd+[, Cmd+], Cmd+Up |
| Copier le chemin, le chemin relatif, le nom | Cmd+Shift+C, Cmd+Option+Shift+C, Cmd+Option+C |
| **Panneaux, recherche et paramètres** | |
| Une option de la vue | Cmd+Option et la lettre ou le chiffre. Les autres guides indiquent Alt |
| Fichiers masqués dans une recherche, conversations associées | Cmd+Option+Y |
| Supprimer un index | Cmd+Option+Backspace |
| Menu de Fichiers ou de l’éditeur | Cmd+Option+O |
| Page de paramètres | Cmd+digit |

**Déplacer vers…** dans Fichiers n’a pas de touche ici, car Cmd+M réduit la fenêtre. La vue qui a le focus clavier décide, si bien que Cmd+D sélectionne l’occurrence suivante dans l’éditeur et duplique dans Fichiers.

Dans les champs de texte et l’éditeur :

| Touches | Action |
| --- | --- |
| Option+Left, Option+Right | Se déplacer de mot en mot |
| Cmd+Left, Cmd+Right | Aller au début ou à la fin de la ligne |
| Cmd+Up, Cmd+Down | Aller au début ou à la fin du texte |
| Option+Backspace, Option+Delete | Supprimer un mot |
| Cmd+Backspace | Supprimer jusqu’au début de la ligne |

Ajoutez Shift pour sélectionner pendant le déplacement. Dans le terminal, Option+Left et Option+Right envoient Esc b et Esc f, Cmd+Left et Cmd+Right envoient Ctrl+A et Ctrl+E, et Cmd+Backspace envoie Ctrl+U. Un programme qui active le protocole clavier Kitty reçoit Option avec une flèche tel quel, mais aucune des combinaisons avec Command.

Avec la souris, Cmd+click ouvre un lien ou ajoute à une sélection, Shift+click l’étend, et Cmd avec la molette permet de zoomer sur les images et les icônes de Fichiers. Ctrl+click équivaut à un clic droit. Shift+drag sélectionne du texte pendant qu’un programme utilise la souris.

- Option sert de touche Alt dans le terminal avec les dispositions de clavier US et ABC. Avec d’autres dispositions, elle saisit des caractères comme `@` et `[`.
- Avec la disposition US, Option+E, I, N, U et la touche d’accent grave commencent un accent.
- Cmd+[ et Cmd+] nécessitent une disposition qui saisit les crochets sans Option. Sur un clavier français, maintenez Shift pour les chiffres.
- Maintenir une lettre la répète.

## Emplacement des fichiers

| Fichiers | Emplacement |
| --- | --- |
| Paramètres, raccourcis, extensions, `startup.lua` | `~/.config/gladterm/` ou `$XDG_CONFIG_HOME/gladterm/` |
| Disposition des fenêtres, index de recherche contenant le texte des conversations enregistrées des agents, vérification des mises à jour | `~/.local/state/gladterm/` ou `$XDG_STATE_HOME/gladterm/` |
| Sockets de contrôle et événements de chat | `gladterm-<uid>/` dans le répertoire affiché par `getconf DARWIN_USER_DIR` |

Une valeur absolue de `XDG_RUNTIME_DIR` remplace le dernier répertoire. Gardez-la courte, car macOS limite les chemins de sockets à 103 octets. Le fichier `.lock` à côté d’un socket indique que son propriétaire tourne encore.

Les nouveaux shells sont des shells de connexion, comme dans Terminal. Zsh lit aussi `~/.zprofile`. Bash lit `/etc/profile` et le premier fichier existant parmi `~/.bash_profile`, `~/.bash_login` et `~/.profile`, mais pas `~/.bashrc`. Si aucune locale n’est définie, comme dans le Finder, le service utilise `LC_CTYPE=UTF-8`. GladTerm recherche les agents dans `PATH`, votre répertoire personnel, `/opt/homebrew/bin` et `/usr/local/bin`.

## Mettre à jour ou désinstaller

Terminez vos sessions et arrêtez d’abord le service. Remplacer l’application ne change pas un service en cours. Si vous l’avez déjà remplacée, [redémarrez la fenêtre et le service](guide/README.md#restart-after-an-update).

```bash
gladterm list
gladterm stop
```

Pour mettre à jour, quittez GladTerm et remplacez l’application dans **Applications**. Le Finder refuse tant que GladTerm est ouvert. Avec Homebrew, exécutez `brew update && brew upgrade --cask gladterm`. macOS demande de nouveau s’il faut ouvrir la nouvelle version. Pour désinstaller, mettez GladTerm à la corbeille et retirez le lien dans `/usr/local/bin`. Les paramètres et l’état enregistré restent en place jusqu’à ce que vous les supprimiez.

```bash
sudo rm /usr/local/bin/gladterm
rm -r ~/.config/gladterm ~/.local/state/gladterm
```

Avec Homebrew, exécutez plutôt `brew uninstall --cask gladterm`. Ajoutez `--zap` pour supprimer aussi les paramètres et l’état enregistré.

## Limitations

- Le client GTK et le profil Daily nécessitent Linux.
- Le Bash 3.2 fourni change de dossier lorsque Fichiers le demande, mais son invite conserve l’ancien nom jusqu’à la prochaine pression sur Entrée. La complétion de Bash nécessite Bash 4 ou une version ultérieure. Zsh n’est pas concerné.
- Un programme qui lit les lignes entières reçoit au maximum 1 023 octets par ligne. GladTerm refuse un collage plus long plutôt que de laisser macOS le couper.
- Lorsqu’un shell se termine, macOS déconnecte du terminal ses programmes d’arrière-plan. Ils continuent de tourner, mais leur sortie ultérieure est perdue.
- Les nouvelles sessions utilisent le moteur libghostty. Personne ne l’a encore utilisé sur macOS et ses développeurs ne le testent que sur macOS 14 ou ultérieur. **Paramètres → Terminal → Moteur du terminal** propose aussi Alacritty.
- La sélection par défilement et la sélection primaire n’existent pas ici. Les menus les omettent.
- `gladterm screenshot` capture les terminaux et, après une sélection de votre part, l’écran. Les captures d’une fenêtre, d’un onglet, d’une vue et `gladterm screenshot color` nécessitent Linux.
- Fichiers ne peut pas ouvrir les dossiers SFTP de GNOME. Montez plutôt un système de fichiers SSH.
- macOS masque l’environnement de ses propres programmes. Les changements de dossier dans `/bin/zsh` nécessitent alors de recourir à une commande `cd` que vous devez vérifier.
- Les aperçus de PDF nécessitent Poppler, comme sous Linux, par exemple depuis Homebrew. Les documents bureautiques nécessitent aussi LibreOffice dans **Applications**.
- Lorsqu’on quitte l’application, elle demande quoi faire des documents et des brouillons non enregistrés. Cette demande arrête aussi une fermeture de session utilisateur ou un redémarrage. Choisissez de nouveau l’action après y avoir répondu.
- Par défaut, le texte que vous ajoutez à une image utilise la police Source Han Sans fournie pour le chinois, le japonais et le coréen. Son menu de polices omet les polices que seul CoreText peut dessiner, telles que PingFang dans les nouvelles versions de macOS.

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
