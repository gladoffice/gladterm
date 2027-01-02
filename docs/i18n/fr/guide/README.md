# Guide d’utilisation de GladTerm

GladTerm exécute votre shell ou programme dans une session de terminal sur un hôte Linux, macOS ou Windows. La fenêtre de bureau se connecte à cette session. Vous pouvez fermer la fenêtre, la rouvrir ultérieurement ou [passer sur une autre machine](remote.md) pendant que le programme continue de tourner.

| Je souhaite… | Commencer ici |
|---|---|
| Ouvrir un shell, essayer une version, mettre à niveau | [Premier lancement](#first-launch) · [Installation](#build-and-install) · [Mise à jour](#update-or-uninstall) · [Isoler une version de développement](#isolate-a-development-build) |
| Copier, coller, rechercher, prendre une capture d’écran, utiliser une méthode de saisie ou un lecteur d’écran, afficher des images | [Terminal et clavier](terminal.md) · [Images](terminal.md#show-pictures) · [Captures d’écran](terminal.md#save-a-screenshot) · [Lecteurs d’écran](terminal.md#use-a-screen-reader) |
| Lire du Markdown ou travailler avec un agent | [Chat](terminal.md#chat) |
| Agencer des fenêtres, scinder des volets ou modifier des fichiers | [Colorer, dupliquer ou rouvrir un onglet](workspace.md#arrange-tabs-and-panes) · [Déplacer un onglet ou un volet dans une nouvelle fenêtre](workspace.md#move-work-to-another-window) · [Scinder un panneau fixe épinglé](workspace.md#split-a-pinned-dock) · [Éditeur](workspace.md#edit-a-local-file) · [Ouvrir des fichiers depuis le gestionnaire de fichiers](workspace.md#open-files-with-gladterm) · [Fichiers volumineux](large-files.md) · [Repli de code](editing.md#fold-code-in-the-file-editor) · [Index de recherche](index.md) · [Git](workspace.md#inspect-git-changes) |
| Modifier une image, lire un son ou une vidéo, ouvrir une archive | [Éditeur d’images](workspace.md#edit-a-picture) · [Sons](workspace.md#play-a-sound-file) · [Vidéos](workspace.md#play-a-video) · [Archives](workspace.md#extract-and-compress-archives) · [Documents Office](workspace.md#preview-an-office-document) · [Aperçus d’autres formats](workspace.md#preview-other-formats) |
| Suivre des agents ou retrouver un shell actif | [Sessions et notifications](workspace.md#sessions-and-notifications) · [Rattacher et restaurer](workspace.md#reattach-and-restore) · [État des agents](../agents.md#status-of-agents-without-events) · [Reprendre les agents après un redémarrage](../agents.md#continuing-after-a-restart) |
| Modifier les couleurs, les polices, les raccourcis ou le démarrage | [Personnaliser GladTerm](../customize.md) · [Préférences](configuration.md) · [Référence des actions](../actions.md) |
| Ajouter un adaptateur ou modifier les nouvelles sessions | [Guide des extensions](../extensions/README.md) |
| Contrôler les fenêtres, les terminaux et les agents depuis un shell, un script ou un agent | [Ligne de commande et Lua](../cli.md) · [Toutes les commandes](../commands.md) · [Autorisations des agents](../cli.md#permissions-of-agents) · [MCP](../mcp.md) · [Passer de WezTerm à GladTerm](../wezterm.md) · [Compatibilité](../compatibility.md) |
| Se connecter via SSH ou vérifier une tâche depuis un téléphone | [Accès bureau et mobile](remote.md) |
| Résoudre une erreur | [Dépannage](troubleshooting.md) |

## Premier lancement

Après l’[installation](#build-and-install), choisissez **GladTerm** dans le lanceur du bureau ou exécutez `gladterm`. Le premier lancement ouvre un seul terminal. Cliquez sur **Nouveau volet** pour **Fichiers**, **Git** et **Sessions**. Pour démarrer avec Fichiers et Sessions à gauche, activez le panneau fixe dans [Démarrage](configuration.md#startup). Les lancements suivants [restaurent la fenêtre principale](workspace.md#restore-a-window) si possible. Pour repartir de zéro, faites un clic droit sur le lanceur et choisissez **New terminal window** ou exécutez `gladterm open`.

Pour une prise en main rapide, utilisez un projet doté d’un shell ordinaire et sans scripts de démarrage personnalisés.

1. Exécutez `gladterm` dans un répertoire de projet. Tapez `pwd` dans le shell. Utilisez la fenêtre principale pour cette prise en main, car `gladterm open` ne modifie pas la disposition enregistrée.
2. Survolez **+**, sélectionnez **Scinder à droite**, puis cliquez sur **Terminal** pour ouvrir un deuxième shell à côté du premier. **Ctrl+Shift+Space** parcourt les volets. Appuyez sur **Ctrl+Shift+P** pour rechercher une commande par nom.
3. Cliquez sur le **×** en haut à droite et choisissez **Laisser tourner**. Dans le terminal d’origine, exécutez `gladterm list --details`. Les deux sessions devraient toujours y figurer.
4. Exécutez `gladterm`. Les deux shells devraient se rouvrir côte à côte. Pour terminer un shell, tapez `exit` dans celui-ci. GladTerm conserve le dernier écran jusqu’à ce que vous supprimiez la session.

Le service démarre à la demande et hérite de son environnement de lancement, notamment de `SHELL` et de `PATH`. Les variables d’un autre terminal, telles que `TMUX` et `TERM_PROGRAM`, n’atteignent pas les sessions. Pour définir volontairement une telle variable, utilisez [`startup.lua`](../startup.md) ou le fichier de démarrage de votre shell. Il utilise à défaut `/bin/sh` si `SHELL` n’est pas défini. Windows [privilégie d’abord PowerShell](../windows.md#shells). Les sessions dépendent de la continuité d’exécution du service. La déconnexion du compte peut arrêter les processus utilisateur, et le redémarrage de l’ordinateur les termine. Les agents pris en charge peuvent ensuite [reprendre leurs conversations](../agents.md#continuing-after-a-restart).

Pour exécuter un programme spécifique, indiquez sa commande après `--`, par exemple `gladterm open -- top`. Pour démarrer un shell sans ouvrir de fenêtre de bureau, utilisez `gladterm open --detach` et rattachez-vous plus tard à la session depuis Sessions.

## Compiler et installer

Pour utiliser une version Linux publiée, choisissez le [programme d’installation du site](../linux-release.md#install-with-the-website-script), [Nix](../linux-release.md#run-or-install-with-nix) ou un [paquet de distribution](../linux-release.md#install-a-system-package). Sur Mac, suivez [GladTerm sous macOS](../macos.md) pour installer la première version d’aperçu. Pour Windows 11, une nouvelle version d’aperçu avec un programme d’installation non signé est disponible. Consultez [GladTerm sous Windows](../windows.md).

Pour compiler GladTerm, utilisez un environnement de bureau Linux avec X11 ou Wayland, un pilote Vulkan ou OpenGL opérationnel, [rustup](https://rustup.rs), un compilateur C, pkg-config et Python 3. Pour [la version allégée de FFmpeg](../../native-ui/README.md#build-and-run), qui lit les vidéos et certains sons, et affiche les photos HEIC, installez aussi make, pip et, sur x64, nasm. La compilation du bureau utilise Python pour actualiser les traductions. Installez la version amont d’OpenCC avec `pipx install OpenCC==1.4.1` et assurez-vous que `opencc` est dans PATH lorsque vous régénérez le chinois traditionnel. Sous Ubuntu, les paquets de compilation et de polices courants comprennent les suivants.

```bash
sudo apt install build-essential nasm pkg-config python3 python3-pip pipx libxkbcommon-dev libxkbcommon-x11-dev \
  libwayland-dev libfontconfig1-dev libfreetype-dev fonts-dejavu-core \
  fonts-noto-core fonts-noto-cjk fonts-noto-color-emoji
```

Choisissez un pilote graphique pour votre système, par exemple `mesa-vulkan-drivers` pour le matériel pris en charge par Mesa. Compilez les deux projets depuis la racine du dépôt. `rust-toolchain.toml` sélectionne Rust 1.100.1 pour l’ensemble du dépôt, et la première commande l’installe si nécessaire.

```bash
rustup toolchain install
cargo build --release --locked
./native-ui/build.sh
./gladterm
```

Pour conserver une copie indépendante du répertoire de compilation, exécutez le programme d’installation sous votre compte utilisateur habituel.

```bash
./scripts/install.sh
~/.local/bin/gladterm --help
```

Le programme d’installation place une copie dans `~/.local/lib/gladterm`, un lanceur dans `~/.local/bin`, ainsi qu’une entrée de bureau et une icône sous `$XDG_DATA_HOME` (normalement `~/.local/share`). Ajoutez `~/.local/bin` au `PATH` de votre shell si nécessaire. Vous pouvez aussi utiliser `./gladterm` depuis le dépôt chaque fois que ce guide utilise `gladterm`.

## Mettre à jour ou désinstaller

Mettez GladTerm à jour de la même façon que vous l’avez installé. Le [guide d’installation](../linux-release.md) couvre chaque paquet en détail.

| Installation | Mise à jour |
| --- | --- |
| Script du site | Exécutez à nouveau `curl -fsSL https://gladterm.com/install.sh \| sh` |
| Archive tar.gz | Extrayez la nouvelle archive et exécutez son `scripts/install.sh` |
| Paquet deb, rpm ou Arch | Téléchargez le nouveau paquet et [installez-le](../linux-release.md#install-a-system-package) avec `apt`, `dnf`, `zypper` ou `pacman` |
| AppImage | [Remplacez le fichier](../linux-release.md#run-an-appimage) par le nouveau et rendez-le exécutable |
| Profil Nix | Exécutez `nix profile upgrade gladterm` |
| Application macOS | Quittez GladTerm et remplacez-le dans Applications |
| Homebrew | Exécutez `brew update && brew upgrade --cask gladterm` |
| Programme d’installation Windows | [Exécutez le nouveau programme d’installation](../windows.md#update) |
| ZIP pour Windows | Terminez vos sessions et fermez toutes les fenêtres. Ouvrez PowerShell dans le dossier de GladTerm, exécutez `.\gladterm.exe stop` et fermez PowerShell. Ensuite, [remplacez le dossier](../windows.md#update) |
| Copie locale du code source | Récupérez la nouvelle version et suivez les étapes ci-dessous |

Les fenêtres ouvertes et le service en cours conservent la version qu’ils ont chargée. [Redémarrez-les](#restart-after-an-update) pour utiliser la nouvelle version.

### Redémarrer après une mise à jour

**Redémarrer la fenêtre** sous **Paramètres → À propos et mises à jour** ou la commande `gladterm restart window` démarre l’application de bureau installée avec les mêmes fenêtres. Les sessions continuent de tourner. Toutes les fenêtres du même processus redémarrent ensemble. GladTerm refuse le redémarrage et ne modifie rien tant que l’une d’elles contient des modifications non enregistrées, un brouillon, une opération en cours telle qu’une opération sur les fichiers, un onglet d’un autre hôte ou une vue d’une extension. Si le nouveau programme ne démarre pas dans les 20 secondes, les anciennes fenêtres restent ouvertes. `startup.lua` et `window.lua` ne sont pas exécutés à nouveau.

**Redémarrer le service** ou la commande `gladterm restart service` remplace le service local. **Cela termine tous les terminaux.** GladTerm répertorie d’abord les sessions, y compris celles sans onglet, et les programmes qui y tournent. Rien ne se termine tant que vous n’avez pas confirmé. La disposition est ensuite rétablie et les shells redémarrent dans leurs dossiers, sans leur historique. Si **Restaurer la disposition précédente** et **Reprendre les conversations des agents** sont activés, les conversations d’agents enregistrées [reprennent](../agents.md#continuing-after-a-restart) lorsque vous ouvrez leurs onglets. Si une session ou un autre programme démarre après l’affichage de la liste, GladTerm ne termine rien et affiche la nouvelle liste. Un programme portant le même nom que celui de la liste est terminé sans nouvelle question. Enregistrez d’abord votre travail et ne lancez rien dans ces terminaux avant la fin du redémarrage.

- Les autres processus GladTerm, par exemple une fenêtre avec son propre `--socket`, doivent être fermés avant le redémarrage du service. Un service écoutant sur un autre socket ou sur un hôte distant n’est jamais redémarré.
- Pour une commande, y compris venant d’un agent, la fenêtre affiche une question similaire à une [demande d’autorisation](configuration.md#cli-permissions). Elle ne prend jamais le focus clavier. Cliquez sur une réponse ou appuyez d’abord sur **Ctrl+Alt+G**. L’option « Toujours autoriser » ne couvre pas cette demande.
- Sans fenêtre ouverte, `gladterm restart service` affiche la liste. La commande affiche également une valeur. Ajoutez `--yes VALUE` pour terminer précisément ces sessions. Exécutez-la en dehors de GladTerm.
- Si un redémarrage s’interrompt à mi-chemin, la nouvelle fenêtre indique pourquoi et nomme un fichier de disposition. Exécutez `gladterm layout restore --file FILE` pour ouvrir ce qui manque.
- Nix et les AppImage conservent chaque version dans son propre dossier : une copie ne peut donc pas redémarrer en tant que version plus récente. GladTerm refuse et l’indique. Fermez ses fenêtres et ouvrez la nouvelle version. Si À propos y indique que le service est plus ancien, redémarrez le service depuis cette fenêtre. Les sessions continuent de tourner jusque-là.
- Si le service est déjà dans la version installée, la question indique qu’un redémarrage ne la modifie pas.
- Sous Windows, le programme d’installation doit d’abord mettre les nouveaux programmes en place. Une copie ZIP ne peut pas être remplacée pendant son exécution ; consultez [Mise à jour](../windows.md#update).

Si le service en cours n’est pas celui installé, À propos l’indique. Le service d’une version antérieure peut être redémarré de la même façon.

### Notifications de mise à jour

Environ cinq secondes après le démarrage, puis une fois par jour, GladTerm demande à GitHub sa dernière version publiée. Lorsqu’une version plus récente existe, une icône apparaît à droite de la barre de titre. Cliquez dessus pour lire les notes de version, voir comment mettre votre installation à jour et ouvrir la page de publication dans votre navigateur. **Ignorer cette version** masque l’icône jusqu’à la publication d’une version plus récente. GladTerm ne télécharge ni n’installe jamais de mise à jour.

Désactivez **Rechercher des mises à jour** sous **Paramètres → À propos et mises à jour** pour arrêter les vérifications automatiques. **Vérifier maintenant** dans la même page et la commande **Rechercher des mises à jour** fonctionnent également avec les vérifications automatiques désactivées. Un échec de vérification automatique reste silencieux et attend le lendemain.

Chaque vérification consiste en une seule requête HTTPS vers `api.github.com` pour connaître la [dernière version](https://api.github.com/repos/gladoffice/gladterm/releases/latest) publique. Ses seuls en-têtes sont `Host`, `Accept: */*` et `User-Agent: GladTerm`. Elle ne transmet aucun identifiant, aucun compte ni la version installée. Comme pour toute requête, GitHub voit votre adresse IP. GladTerm respecte `HTTPS_PROXY`, `ALL_PROXY` et `NO_PROXY`. Il conserve l’heure de la dernière vérification, la dernière version publiée et la version que vous avez ignorée dans `update.json`, dans son dossier d’état, normalement `~/.local/state/gladterm`, pour que les autres fenêtres et le prochain démarrage ne répètent pas la requête.

### Mettre à jour une copie locale du code source

1. Compilez les deux projets. Lors d’un changement de version d’aperçu, suivez le [guide de mise à niveau](../linux-release.md#upgrade-without-interrupting-work). Pour réinstaller la même version compilée, réexécutez `./scripts/install.sh`. Les fenêtres existantes et le service en cours continuent à utiliser les versions qu’ils ont chargées.
2. Pour passer à la nouvelle version compilée, [redémarrez la fenêtre et le service](#restart-after-an-update). Pour arrêter manuellement le service, consultez d’abord `gladterm list --details`. Terminez votre travail dans chaque session que vous souhaitez supprimer et enregistrez tout brouillon local. **`gladterm close ID` supprime la session et peut arrêter le programme en cours d’exécution.** Remplacez `ID` par un numéro du service actuel. Supprimez également les sessions terminées.
3. Une fois la liste vide, exécutez `gladterm stop`. La prochaine commande `gladterm open` démarre le service local mis à jour. Vous pouvez reporter cette étape tant que vous avez besoin de l’une des sessions.

### Désinstaller

Exécutez `./scripts/install.sh --uninstall` depuis la copie du dépôt. Cette opération laisse en place les processus en cours, les paramètres, les extensions et l’état enregistré des fenêtres.

## Isoler une version de développement

Le lanceur installé et la copie du dépôt utilisent normalement le même service local. Pour tester un service différent sans toucher aux sessions quotidiennes, utilisez un socket privé. Dans un terminal, depuis la copie du dépôt, exécutez ce qui suit et laissez-le tourner.

```bash
dev=$(mktemp -d)
printf '%s\n' "$dev"
./gladterm --socket "$dev/control" serve
```

Dans un deuxième terminal, depuis la même copie du dépôt, remplacez le chemin par celui du répertoire affiché. Conservez le préfixe `--socket` dans **toutes** les commandes de ce test.

```bash
dev=/tmp/REPLACE_WITH_PRINTED_DIRECTORY
./gladterm --socket "$dev/control" open --cd "$PWD" --workspace Dev
./gladterm --socket "$dev/control" list --details
```

Un socket explicite nécessite un service en cours d’exécution. Les raccourcis de bureau des lanceurs d’agents exclusivement locaux ne sont pas disponibles dans ce mode. Pour séparer également les préférences, les scripts de démarrage et les dispositions enregistrées, définissez `XDG_CONFIG_HOME` et `XDG_STATE_HOME` sur de nouveaux répertoires absolus dans **les deux** terminaux avant de démarrer le service et la fenêtre. Le shell utilise toujours votre compte et vos fichiers personnels. Une fois terminé, fermez les sessions de test et arrêtez le service de test au premier plan avec **Ctrl+C** dans le premier terminal.
