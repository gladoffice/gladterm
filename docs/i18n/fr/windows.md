# GladTerm sous Windows

GladTerm pour Windows est une nouvelle préversion non signée. Les [versions publiées](https://github.com/gladoffice/gladterm/releases) après 1.0.0-alpha.0.dev.8 comprennent un installateur et un ZIP portable pour x64 et ARM64. L’application n’a guère été essayée sur de vrais ordinateurs : gardez donc un autre terminal à portée de main.

GladTerm est conçu pour Windows 11. L’installateur accepte aussi Windows 10 version 1809 ou ultérieure, qui n’a pas été testé. Les tests automatisés du service, de la fenêtre et des paquets s’exécutent sous Windows Server sur GitHub pour x64 et sous Windows 11 pour ARM64, dans les deux cas sans carte graphique. Les tests du service utilisent les vrais PowerShell, cmd et Git Bash, et des programmes de remplacement pour Codex, Claude Code et les agents ACP.

## Choisir un paquet

| Fichier | Utilisation |
| --- | --- |
| `gladterm-VERSION-windows-CPU-setup.exe` | Installateur |
| `gladterm-VERSION-windows-CPU.zip` | Dossier portable sans installation |

Choisissez `x86_64` pour les processeurs x64 d’Intel et d’AMD ou `aarch64` pour les ARM64, par exemple Snapdragon. **Paramètres → Système → Informations système** indique votre architecture sous **Type du système**. Aucun des deux paquets ne nécessite de droits d’administration ni du runtime Visual C++.

Comparez la somme de contrôle du téléchargement au fichier `.sha256` qui l’accompagne.

```powershell
Get-FileHash .\gladterm-*-setup.exe
```

Avec la [CLI GitHub](https://cli.github.com/), vous pouvez aussi vérifier qu’il a été compilé par le processus de publication de GladTerm. Indiquez le nom de fichier exact.

```powershell
gh attestation verify gladterm-VERSION-windows-x86_64-setup.exe --repo gladoffice/gladterm --signer-workflow gladoffice/gladterm/.github/workflows/preview.yml
```

## Ouvrir un installateur non signé

GladTerm n’a pas encore de certificat de signature de code. Microsoft Defender SmartScreen bloque donc l’installateur après un téléchargement depuis le navigateur et affiche **Windows a protégé votre ordinateur**, en indiquant que l’éditeur est inconnu.

1. Comparez d’abord la somme de contrôle.
2. Choisissez **Informations complémentaires**, puis **Exécuter quand même**.

SmartScreen compte séparément les téléchargements de chaque fichier non signé : l’avertissement revient donc à chaque version. Votre organisation peut retirer **Exécuter quand même**. **Smart App Control**, sous Windows 11, peut bloquer les programmes non signés sans possibilité de passer outre. Le désactiver affecte l’ensemble de l’ordinateur : ne le faites pas uniquement pour GladTerm.

Pour le ZIP, ouvrez les **Propriétés** du fichier téléchargé, cochez **Débloquer** puis extrayez-le. Sinon, Windows peut afficher un avertissement pour chaque programme contenu dans l’archive. Dans PowerShell, `Unblock-File` fait la même chose.

## Installer

L’installateur est en anglais ou en chinois et copie GladTerm dans `%LOCALAPPDATA%\Programs\GladTerm` pour votre compte. Il ajoute **GladTerm** au menu Démarrer et propose deux options.

- **Add the gladterm command to PATH** (ajouter la commande gladterm au PATH) est cochée. Ouvrez ensuite un nouveau terminal.
- **Add "Open in GladTerm" to the menu of folders** (ajouter « Ouvrir dans GladTerm » au menu des dossiers) n’est pas cochée. Sous Windows 11, l’entrée se trouve sous **Afficher plus d’options**.

**Ouvrir avec**, dans l’Explorateur, permet d’utiliser GladTerm installé pour tous les fichiers. GladTerm n’est l’application par défaut d’aucun type de fichier, sauf si vous [le choisissez](guide/workspace.md#open-files-with-gladterm). Le désinstallateur retire cette entrée.

Pour utiliser le ZIP, extrayez son dossier dans un emplacement où vous pouvez écrire et ouvrez `gladterm-start.exe`. `gladterm.exe` est la ligne de commande. La copie portable utilise les mêmes paramètres et sessions qu’une installation. Elle ne s’inscrit pas dans **Ouvrir avec**. Vous pouvez toutefois y sélectionner vous-même `gladterm-start.exe`.

## Mettre à jour

Exécutez le nouvel installateur par-dessus l’ancienne version. Si le service de sessions tourne, l’installateur demande quoi faire.

- **Keep all sessions running** (laisser tourner toutes les sessions) est le choix par défaut. L’installateur renomme les programmes en cours d’utilisation en `.exe.old-1` et met les nouveaux à leur place. Les sessions actives et les fenêtres ouvertes restent sur l’ancienne version. Pour changer de version, [redémarrez la fenêtre et le service](guide/README.md#restart-after-an-update). La prochaine mise à jour supprime les anciens fichiers.
- **End all sessions** (terminer toutes les sessions) arrête également les programmes qu’elles contiennent. Si une session ne se termine pas, aucun fichier ne change.
- **Cancel** (annuler) ne change rien.

L’installateur demande confirmation avant de remplacer une version plus récente. Une installation silencieuse la remplace sans poser de question.

Exécutez l’installateur en dehors de GladTerm si vous souhaitez terminer les sessions. Sinon, il s’arrêterait lui-même.

Pour le ZIP, terminez vos sessions, exécutez `gladterm stop`, fermez les fenêtres et remplacez le dossier. Windows ne remplace pas les programmes en cours d’exécution : un redémarrage ne peut donc pas mettre à jour cette copie.

## Désinstaller

Utilisez **Paramètres → Applications → Applications installées**. Si des sessions sont actives, le désinstallateur demande votre accord avant de les terminer. Il attend que vous fermiez les fenêtres ouvertes. Il vous demande ensuite s’il faut aussi supprimer vos paramètres et votre historique. **No** (non) est le choix par défaut et les conserve dans `%APPDATA%\gladterm` et `%LOCALAPPDATA%\gladterm`. Les fichiers que vous avez ajoutés au dossier du programme sont toujours conservés.

Une copie portable n’a pas de désinstallateur. Arrêtez le service et supprimez son dossier.

## Droits d’administration

GladTerm ne s’exécute pas en tant qu’administrateur. Ses paramètres, ses extensions et son environnement appartiennent à votre compte, et tous vos programmes peuvent les modifier. En cas de lancement avec **Exécuter en tant qu’administrateur** ou depuis un terminal avec élévation de privilèges, la fenêtre, le service et toutes les commandes `gladterm` à l’exception de `--version` affichent un message et s’arrêtent. Ouvrez plutôt GladTerm depuis le menu Démarrer ou double-cliquez sur `gladterm-start.exe` du ZIP.

Pour une commande qui nécessite des droits d’administration, utilisez `sudo` dans un onglet. Windows 11 version 24H2 et les versions ultérieures en disposent. Activez **Enable sudo** dans **Paramètres → Système → Advanced** (paramètres avancés) et choisissez **In a new window** (dans une nouvelle fenêtre), l’option par défaut, ou **Input closed** (entrée fermée), qui affiche la sortie dans l’onglet. Évitez **Inline**, car tout programme de votre compte capable de saisir du texte dans l’onglet pourrait alors en saisir dans la commande avec élévation de privilèges.

```powershell
sudo netstat -ab
```

Sans `sudo`, ouvrez un PowerShell avec élévation de privilèges dans sa propre fenêtre.

```powershell
Start-Process powershell -Verb RunAs
```

Un administrateur qui se connecte par le réseau, par exemple en SSH, peut recevoir immédiatement ces droits sans aucune demande de confirmation. GladTerm refuse de s’exécuter dans ce cas aussi. Connectez-vous avec un compte dépourvu de droits d’administration.

GladTerm s’exécute normalement si le contrôle de compte d’utilisateur est désactivé (`EnableLUA` vaut 0) ou si vous utilisez le compte Administrateur intégré sans mode d’approbation administrateur (`FilterAdministratorToken`). Tous les programmes du compte ont alors les mêmes droits et il n’y a donc plus rien à isoler. GladTerm obtient cette information de Windows et des paramètres de l’ordinateur, que seul un administrateur peut modifier. Aucune option ou variable d’environnement ne change ce comportement.

Si vous lancez l’installateur en tant qu’administrateur, il ne propose pas d’ouvrir GladTerm à la fin. Il ne peut pas non plus terminer les sessions, et le désinstallateur non plus. Dans ce cas, aucun des deux ne modifie quoi que ce soit et ils vous demandent de les lancer normalement.

## Installer sans fenêtre

L’installateur vient d’[Inno Setup](https://jrsoftware.org/ishelp/topic_setupcmdline.htm) et accepte ses options. Elles sont utiles pour les scripts.

| Option | Effet |
| --- | --- |
| `/VERYSILENT /SUPPRESSMSGBOXES` | Ne pose aucune question. Les sessions continuent de tourner |
| `/SESSIONS=end` | Termine toutes les sessions. [En tant qu’administrateur](#administrator-rights), ne modifie rien tant que le service tourne et quitte avec le code 7 |
| `/SESSIONS=cancel` | Ne modifie rien tant que le service tourne et quitte avec le code 7 |
| `/MERGETASKS=folder` | Ajoute l’entrée du menu des dossiers. `!folder` la supprime, `!path` ne touche pas à PATH |
| `/DIR="D:\GladTerm"` | Installe dans un autre dossier |
| `/LOG="setup.log"` | Écrit un journal |

Le désinstallateur `unins000.exe` accepte `/VERYSILENT /SUPPRESSMSGBOXES`. Sans fenêtre, il ne termine jamais les sessions de lui-même. Tant que GladTerm tourne, il ne change rien et quitte avec une erreur. Ajoutez `/SESSIONS=end` pour terminer les sessions. Les fenêtres ouvertes l’empêchent toujours de poursuivre. `/DELETEDATA` supprime aussi les paramètres et l’historique.

Une mise à jour conserve le dossier et les options précédents.

## Application de bureau

C’est Windows qui déplace, redimensionne et dispose la fenêtre. Sous Windows 11, survolez le bouton de maximisation pour choisir une disposition. Les raccourcis sont les mêmes que sous Linux. AltGr permet de saisir des caractères, et Ctrl+Alt associé à d’autres touches reste un raccourci.

L’éditeur et Fichiers respectent les règles suivantes de Windows :

- Fichiers déplace ce qu’il supprime vers la Corbeille. Sur un lecteur qui n’en dispose pas, comme la plupart des clés USB et des dossiers réseau, il refuse l’opération et ne change rien.
- Les noms réservés ou modifiés par Windows, tels que `CON` ou un nom terminé par un point, sont refusés. Les fichiers existants portant ces noms ou dont le chemin est très long restent utilisables.
- L’enregistrement préserve les permissions, les attributs et les autres flux d’un fichier. Si un autre programme maintient le fichier ouvert, l’enregistrement échoue et le brouillon reste en place.
- Les dossiers réseau et les fichiers qu’un lecteur cloud n’a pas téléchargés ne reçoivent pas automatiquement de vignettes ni d’informations détaillées.
- Fichiers masque le mode, le propriétaire et le groupe, qui n’existent pas sous cette forme dans Windows.
- Windows ne permet à aucun programme ordinaire, donc pas non plus à GladTerm, de déposer des fichiers sur un programme qui s’exécute en tant qu’administrateur.
- Pendant que vous faites glisser des fichiers sur un programme qui ne répond pas, GladTerm peut aussi se bloquer jusqu’à ce que ce programme réponde ou s’arrête. Windows attend sa réponse.

Les commandes suivantes ne sont pas disponibles. Les menus et la palette de commandes ne les proposent pas :

- Les captures d’écran de zone et la capture d’écran défilante. Appuyez sur Win+Shift+S et collez l’image. `gladterm screenshot pane` et `window` fonctionnent.
- La pipette de couleurs du bureau et la sélection primaire.
- `--env` pour un nouveau volet. Définissez la variable dans le shell.

GladTerm utilise le client OpenSSH de Windows pour les hôtes distants. Celui-ci ne peut pas transférer la connexion vers un socket privé : le tunnel utilise donc une adresse et un port aléatoires accessibles uniquement depuis cet ordinateur. Les programmes des autres utilisateurs connectés au même ordinateur pourraient y accéder tant que la fenêtre est ouverte. N’utilisez pas les hôtes distants sur un ordinateur que d’autres personnes utilisent en même temps que vous.

## Shells

Un nouveau terminal lance le premier programme disponible parmi les suivants : PowerShell 7, Windows PowerShell, cmd. Un chemin absolu de programme dans la variable utilisateur `SHELL` est prioritaire. GladTerm détecte aussi le Bash de Git for Windows et les distributions de WSL.

GladTerm ajoute des marques à l’invite des deux PowerShell. Elles indiquent le début et la fin d’une commande, son code de retour et le dossier courant. Votre profil s’exécute en premier et votre invite reste inchangée. Ces marques nécessitent PSReadLine, que les deux PowerShell chargent par défaut. Dans les autres shells, les commandes fonctionnent sans codes de retour. Pour désactiver les marques dans les nouveaux onglets, décochez **Paramètres → Terminal → Marquer les invites et les commandes dans les shells**. PowerShell continue alors d’indiquer le dossier courant.

Windows n’a pas de groupe de processus de premier plan. GladTerm considère le dernier programme démarré par un shell comme celui de premier plan. Les programmes qui ont leurs propres fenêtres ne comptent pas.

## Fin d’un terminal

Un terminal regroupe tous les programmes qui s’y exécutent. Quand vous le fermez, GladTerm les termine, y compris un serveur sans console. Les programmes qui affichent une fenêtre et ceux qu’ils ont démarrés restent ouverts, car ils peuvent contenir du travail non enregistré. Il en va de même de ce que Codex ou un agent ACP a ouvert lorsque vous quittez l’agent. Si son utilitaire auxiliaire plante ou est arrêté de force, le programme qu’il a démarré se termine aussitôt. Les autres programmes de l’agent peuvent continuer de tourner jusqu’à la fermeture du terminal. Lorsque le shell se termine de lui-même, les programmes dépourvus de sa console restent actifs.

`gladterm terminal signal` connaît les signaux `interrupt`, `terminate` et `kill`. Windows n’a pas d’équivalent des autres.

## Arrêter le service

Le service conserve vos terminaux après la fermeture de la dernière fenêtre. L’installateur peut [mettre à jour GladTerm](#update) pendant qu’il tourne. Terminez vos sessions et arrêtez le service uniquement avant de remplacer les fichiers à la main, par exemple ceux du ZIP.

```powershell
gladterm list
gladterm stop
```

`stop` refuse de s’exécuter tant que des sessions existent. Le redémarrage de l’ordinateur ou la déconnexion de l’utilisateur arrête le service et ses terminaux.

## Emplacement des fichiers

| Fichiers | Emplacement |
| --- | --- |
| Paramètres, raccourcis, extensions, `startup.lua` | `%APPDATA%\gladterm\` |
| Sockets de contrôle et événements de chat | `%LOCALAPPDATA%\gladterm\run\` |
| Plantages du service | `%LOCALAPPDATA%\gladterm\crash.log` |
| Plantages, erreurs et avertissements de l’application de bureau | `desktop.log` dans le répertoire des sockets de contrôle |

Si le service plante, une ligne s’ajoute à `crash.log` avec la version, l’heure, l’emplacement dans le code source et un message fixe. Le journal ne contient jamais de texte du terminal, de session ou de ligne de commande et il repart de zéro après 64 KB. Windows consigne les plantages extérieurs au code de GladTerm dans l’Observateur d’événements, sous **Journaux Windows → Application**.

Les erreurs et avertissements de l’application de bureau sont consignés dans `desktop.log`, dans le répertoire des sockets de contrôle. Le fichier reste sur votre ordinateur. Les chemins de vos fichiers peuvent y apparaître : lisez-le avant de l’envoyer à qui que ce soit.

La première notification ajoute le nom GladTerm sous `HKEY_CURRENT_USER\Software\Classes\AppUserModelId`. Windows en a besoin pour afficher des notifications.

Une valeur absolue de `XDG_CONFIG_HOME` ou de `XDG_RUNTIME_DIR` remplace respectivement le premier ou le deuxième répertoire. `crash.log` est alors dans `$XDG_RUNTIME_DIR\gladterm\`. Windows limite les chemins de sockets à 107 octets.

Les sockets de contrôle sont des sockets Unix, comme sur les autres systèmes. Le répertoire n’est accessible qu’à votre compte et les sockets héritent de cette restriction. GladTerm [ne s’exécute pas en tant qu’administrateur](#administrator-rights).

## Programmes npm

npm installe des programmes tels que Claude Code et Codex avec un lanceur `.cmd`. GladTerm lit le lanceur et démarre directement Node avec son script. Les autres fichiers de commandes passent par cmd, qui ne peut pas prendre tous les arguments au sens littéral. GladTerm refuse de lui transmettre des guillemets, des signes de pourcentage ou des caractères de contrôle.

## Limitations

- Le chat à l’intérieur du terminal d’un shell actif ne fonctionne que pour les agents ACP. Pour un nouvel onglet de chat, utilisez `gladterm claude` ou `gladterm codex`, ou cliquez sur **OpenCode** dans le menu **+**.
- Les programmes qu’un terminal a ouverts sous un autre utilisateur ou avec davantage de droits ne se terminent pas en même temps que lui.
- L’invite de commandes et Git Bash n’indiquent pas à GladTerm si une commande intégrée, telle que `copy`, est en cours. GladTerm demande donc confirmation avant de les fermer dès lors que vous avez saisi quelque chose. Il en va de même pour PowerShell sans PSReadLine. Avec PSReadLine, GladTerm ne pose la question que lorsqu’une commande s’exécute.
- GladTerm ne peut pas détecter qu’un programme lit un mot de passe sans l’afficher. Un [lecteur d’écran](guide/terminal.md#use-a-screen-reader) reçoit alors toujours le texte du terminal, mais pas les caractères masqués.
- Les nouvelles sessions utilisent le moteur libghostty. Personne ne l’a encore utilisé sous Windows et ses développeurs ne testent pas cette version pour ARM64. **Paramètres → Terminal → Moteur du terminal** propose aussi Alacritty.

## Build and test the service

Install Rust and the Visual Studio Build Tools with the C++ workload. For the [libghostty engine](vt.md#build-for-other-targets) also install Python 3.12 or later with pip. Without it, leave out the first command and `--features ghostty`. Every session then uses Alacritty. Then build and test from the root.

```powershell
python scripts/build_ghostty.py
cargo build --release --locked --features ghostty
cargo test --release --locked --features ghostty
python tests/windows/test_service.py
```

To run the desktop from a checkout, build it and put it next to the other programs. Then start `gladterm.exe`.

```powershell
cargo build --release --locked --manifest-path native-ui/Cargo.toml
copy native-ui\target\release\gladterm-ui.exe target\release\
python scripts\fetch_7zip.py target\release
```

Videos, HEIC photos and some sounds need an `ffmpeg.exe`, either on `PATH` or the small one of GladTerm. Its build needs a Unix shell and make. Run `python3 scripts/build_ffmpeg.py --target x86_64-pc-windows-msvc` in WSL, on Linux or on macOS, with [make and nasm](../native-ui/README.md#build-and-run) installed. Use `aarch64-pc-windows-msvc` for ARM64. Copy the folder `target/ffmpeg/x86_64-pc-windows-msvc` to the same place in the checkout on Windows, and then run `python scripts\build_ffmpeg.py target\release` there.

The test copies the programs to a temporary folder and keeps all its data there. To try a build beside an installation, set absolute folders of your own for `XDG_RUNTIME_DIR` and `XDG_CONFIG_HOME`.

## Build the packages

Install Rust, Git for Windows, Python 3.12 or later with pip, [7-Zip](https://www.7-zip.org/), [Inno Setup 6.7](https://jrsoftware.org/isdl.php), and the Visual Studio Build Tools with a Windows SDK and the C++ libraries for the target CPU. An x64 computer can build for both CPUs after `rustup target add`. First build FFmpeg on another system and copy it, as described above.

```powershell
python scripts\package_windows.py x86_64
python scripts\package_windows.py --placeholder all x86_64
```

The packages appear in `target\dist`. `tests\windows_package.py` installs, updates and removes them. It changes your account and PATH, so run it only on a disposable computer.

- [resources.rs](../packaging/windows/resources.rs) gives each program its icon, version and manifest during a normal `cargo build`. The manifest selects UTF-8, per-monitor scaling and long paths. GPUI links its own manifest into the desktop, without UTF-8 and long paths. The package script replaces it.
- [gladterm.ico](../packaging/windows/gladterm.ico) comes from `assets/gladterm.svg` with the dark center of the macOS icon, in nine sizes from 16 to 256 pixels. The smallest is drawn pixel by pixel in `assets/gladterm-16.svg`. `wizard.png` is the same picture for the installer window. Run `node scripts/app-icons.mjs` after changing the logo.
- [gladterm-start](../packaging/windows/programs/src/start.rs) opens GladTerm without a console window and shows errors in a dialog. Start menu, folder menu and installer use it.
- [gladterm.iss](../packaging/windows/gladterm.iss) is the installer. Its Start menu entry has the application ID `gladterm`. The desktop sets the same ID for notifications and taskbar pins.
- [fetch_7zip.py](../scripts/fetch_7zip.py) takes `7z.exe` and `7z.dll` out of the official installer of 7-Zip and checks its SHA-256.
- [build_ffmpeg.py](../scripts/build_ffmpeg.py) builds `ffmpeg.exe`. In the workflow, [a job on Linux](../.github/workflows/ffmpeg-windows.yml) does this for both CPUs.
- The programs contain the C runtime. The script refuses a program that needs the Visual C++ runtime, has the wrong CPU or names a local folder.

### How a package is made

The [workflow](../.github/workflows/windows-package.yml) runs only on demand and for a release. A manual run builds and tests both CPUs or the one you choose. Without `--release` the filename has `test` and the commit in it, and the installer shows them. Only the release workflow passes `--release`. The x64 test of a manual run also updates the last two packages of that branch, with a window and a session open.

`--placeholder all` packages stand-ins in place of every program, `--placeholder desktop` only for the desktop. Both test the installer when a program does not build. Add any further file to `stage` in [package_windows.py](../scripts/package_windows.py). The installer copies the whole folder.

The installer relies on this behavior.

- `gladterm list` prints one session per line and starts with its number. `gladterm close ID` ends it. `gladterm stop` ends an idle service.
- `gladtermd.exe` is the service. Its helpers start from the folder where it started, even after its file was renamed.
- Every `gladterm` command except `--version` ends with code 77 if GladTerm [refuses to run](#administrator-rights). The installer then does not offer to open it or try to end sessions, and `gladterm-start` lets the desktop show the message.
- User data is only in the two [folders above](#where-files-are). An uninstallation with `/DELETEDATA` removes both.

### Publish them

The job `windows` in [preview.yml](../.github/workflows/preview.yml) builds and tests the x64 and ARM64 packages for a release and in a manual run on `main`. They need the same checksums and build provenance as the others. If they fail, nothing is published for any system.

Signing, publishing and the text on the release page follow the packages of that job. To leave out ARM64, give the job `arch: x86_64` and correct the [release notes](alpha-notes.md), the READMEs, the website and this guide.

### WinGet

[packaging/winget](../packaging/winget) has the manifest templates. `scripts/winget.py` fills in the version, checksums and links for a folder with the installers or their `.sha256` files. It leaves out ARM64 if there is no such installer. A manual run of the package workflow for both CPUs validates the result. So does a release.

```powershell
python scripts\winget.py target\dist manifests
winget validate --manifest manifests
```

Nothing is submitted. After a release with Windows installers, a maintainer can propose these files in [microsoft/winget-pkgs](https://github.com/microsoft/winget-pkgs) under `manifests/g/GladOffice/GladTerm/VERSION/`. WinGet compares the checksum, so publish the release first and never replace its files. Afterwards the update notice can offer `winget upgrade GladOffice.GladTerm`.

### Code signing

A signature names the publisher and lets SmartScreen carry its trust from one version to the next. It does not remove the first warnings. Since 2024 that is also true for EV certificates. The table follows [Microsoft's comparison](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/code-signing-options) and the [terms of SignPath Foundation](https://signpath.org/terms.html), read in December 2026.

| Option | Cost | Needs |
| --- | --- | --- |
| Azure Artifact Signing | About $10 a month | A paid Azure subscription and an identity check. Open to organizations in the USA, Canada, the EU and the UK, and to individuals in the USA and Canada. Signs from GitHub Actions |
| OV certificate | $150 to $300 a year | An identity check. The key stays on a hardware token or in a cloud HSM. Only the latter works with GitHub Actions |
| EV certificate | $400 a year or more | As above, with a stricter check and no advantage in SmartScreen |
| SignPath Foundation | Free for accepted open source projects | A public code signing policy, multi-factor authentication and an approval of each release. Windows then names SignPath Foundation as the publisher |
| Microsoft Store | Free as MSIX | A developer account and another package format. An EXE installer in the Store still needs an own certificate |

To add a signature, sign the programs in `stage` before the ZIP and installer are made. Then pass Inno Setup a `SignTool`, so that it also signs the installer and the uninstaller. Use a timestamp, or the signature ends with the certificate.
