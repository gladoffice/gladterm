# GladTerm pour Linux · v1.0.0-beta.1

Ces instructions concernent **v1.0.0-beta.1** sous Linux x64 et ARM64. Consultez les [versions sur GitHub](https://github.com/gladoffice/gladterm/releases) pour connaître les versions disponibles. Choisissez un paquet et suivez les instructions indiquées sur la page de sa version. Les archives de code source de GitHub ne contiennent pas de binaires. Aucun tiers indépendant n’a encore examiné la sécurité. Une revue est prévue avant la version 1.0.0. Gardez un autre terminal installé pour pouvoir vous dépanner.

## À essayer

- Exécutez `gladterm`, lancez une compilation et fermez la fenêtre. Choisissez **Laisser tourner** et exécutez de nouveau `gladterm` pour retrouver le même shell.
- Survolez **+** pour les programmes ou **Nouveau volet** pour les outils, afin d’[ouvrir un onglet ou un volet divisé](guide/workspace.md#launch-a-tab-or-split). Recherchez les onglets et l’historique des terminaux depuis la barre de titre.
- Appuyez sur **F6** pour passer du terminal d’origine au chat et inversement. Le chat permet de répondre à de nombreuses [questions et demandes d’autorisation](agents.md#answer-questions-and-permission-requests-in-chat). Connectez-vous via la CLI d’origine.
- Utilisez [SSH](remote.md) pour observer ou contrôler une session depuis un deuxième ordinateur de bureau sous Linux.

## Choisir un paquet

Le processus de publication compile les exécutables une fois par architecture sur des exécuteurs natifs Ubuntu 24.04. Les cinq formats utilisent les mêmes binaires pour un processeur donné. Exécutez `uname -m` avant de télécharger.

| Sortie | Libellé de téléchargement | Suffixe DEB | Autres formats |
| --- | --- | --- | --- |
| `x86_64` | x64 | `amd64` | `x86_64` |
| `aarch64` | ARM64 | `arm64` | `aarch64` |

Les commandes ci-dessous utilisent les noms de fichiers x64. Pour ARM64, remplacez le suffixe par celui de la seconde ligne. Tous les formats nécessitent des bibliothèques système compatibles, un pilote graphique et un bureau X11 ou Wayland. Même une AppImage nécessite une glibc compatible et les bibliothèques d’exécution XCB et xkbcommon.

- **tar.gz** installe l’application dans votre répertoire personnel sans privilèges d’administration.
- **AppImage** s’exécute sans sudo ni entrée dans le menu des applications. Elle partage le profil habituel.
- **deb**, **rpm** et **pkg.tar.zst** installent `/usr/bin/gladterm` et une entrée dans le menu des applications pour tous les utilisateurs. Votre gestionnaire de paquets vérifie les versions des bibliothèques. Un fichier `~/.local/bin/gladterm` existant peut prendre le dessus. Vérifiez avec `command -v gladterm` avant de changer de méthode. Toutes les installations ordinaires partagent les mêmes paramètres et sessions.

L’entrée installée par chaque format propose GladTerm dans le gestionnaire de fichiers pour les fichiers texte, sans en faire l’application par défaut. Voir [Ouvrir des fichiers avec GladTerm](guide/workspace.md#open-files-with-gladterm). Une AppImage que vous avez simplement téléchargée n’a pas d’entrée de menu. Passez-lui plutôt les fichiers, comme avec `"$image" edit FILE...`.

## Vérifier le téléchargement

Depuis **v1.0.0-alpha.0.dev.2**, le processus de publication exige une attestation de provenance de compilation signée pour chaque paquet binaire publié. Dans le répertoire de téléchargement, exécutez la [commande de la CLI GitHub](https://cli.github.com/manual/gh_attestation_verify) suivante. Remplacez le nom du fichier Debian par le nom exact de votre téléchargement.

```bash
gh attestation verify gladterm-1.0.0-beta.1-linux-amd64.deb \
  --repo gladoffice/gladterm \
  --signer-workflow gladoffice/gladterm/.github/workflows/preview.yml \
  --source-ref refs/tags/v1.0.0-beta.1
```

Cette commande vérifie que le fichier téléchargé provient du processus de création des paquets de GladTerm pour ce tag de publication. Si la vérification échoue, arrêtez-vous et vérifiez le nom du fichier et le tag avant de télécharger à nouveau. GitHub conserve l’attestation de provenance signée à part. Installer un paquet local avec `apt`, `dnf` ou `pacman` n’effectue pas cette vérification.

Vous pouvez aussi comparer le résultat de `sha256sum` à l’empreinte SHA-256 qui figure sous **Assets** sur la page de la version. La version antérieure **v1.0.0-alpha.0.dev.1** ne permet que cette vérification d’empreinte.

## Installer avec le script du site web

L’installateur détecte x64 ou ARM64, télécharge l’archive Linux publiée, vérifie son empreinte SHA-256 et exécute l’installateur de l’archive. Il nécessite Bash, curl, tar, gzip et les utilitaires GNU de base. Exécutez-le avec votre compte utilisateur habituel.

```sh
curl -fsSL https://gladterm.com/install.sh | sh
```

La commande avec le tube exécute du code provenant du site web. Pour lire le script exact avant de l’exécuter, enregistrez-le avec `curl -fsSL https://gladterm.com/install.sh -o install.sh`, inspectez-le et exécutez `sh install.sh`. Pour vérifier indépendamment l’attestation de provenance signée, [vérifiez vous-même l’archive](#verify-the-download) et suivez les instructions d’installation manuelle de l’archive.

Ouvrez **GladTerm** depuis le menu des applications ou exécutez `~/.local/bin/gladterm`. L’installateur ne touche ni à la configuration de votre shell, ni aux sessions actives. Si `gladterm` lance une autre version, vérifiez `command -v gladterm` et votre `PATH`.

Pour mettre à jour, [changez de service](#switch-the-daemon) et réexécutez la commande du site web. Pour désinstaller, arrêtez le service et exécutez `sh install.sh --uninstall` avec le script enregistré ou utilisez la commande suivante. La désinstallation télécharge l’archive vérifiée pour en exécuter le désinstallateur. Vos paramètres et dispositions restent en place.

```sh
curl -fsSL https://gladterm.com/install.sh | sh -s -- --uninstall
```

## Exécuter ou installer avec Nix

Avec [Nix](https://nixos.org/download/) et les fonctionnalités `nix-command` et `flakes` activées, exécutez GladTerm sans l’ajouter à votre profil.

```sh
nix run github:gladoffice/gladterm
```

Pour conserver le lanceur dans votre profil, utilisez [nix profile add](https://nix.dev/manual/nix/stable/command-ref/new-cli/nix3-profile-add.html). Vous pouvez ensuite utiliser directement `gladterm`.

```sh
nix profile add github:gladoffice/gladterm
gladterm --version
```

Le flake utilise la même archive x64 ou ARM64 publiée que l’installateur du site web. Nix vérifie l’archive et ajuste les exécutables afin qu’ils trouvent les bibliothèques dans le magasin Nix. La première utilisation peut aussi télécharger des bibliothèques graphiques. Un environnement de bureau graphique est nécessaire pour ouvrir une fenêtre. Sur une machine sans interface graphique, `nix run github:gladoffice/gladterm -- --version` permet de vérifier la CLI.

Pour mettre à niveau, utilisez le nouveau `gladterm` dans une nouvelle fenêtre, puis [redémarrez le service](guide/README.md#restart-after-an-update) depuis cette fenêtre. Avant de retirer l’entrée du profil, [arrêtez le service](#switch-the-daemon) avec `gladterm stop`. Vérifiez le nom de l’entrée avec `nix profile list`, puis utilisez `nix profile upgrade gladterm` ou `nix profile remove gladterm`. Sans entrée dans le profil, `nix run --refresh github:gladoffice/gladterm` récupère la nouvelle version. Sinon, Nix peut utiliser pendant une heure sa copie de l’adresse. Les paramètres et les données de sessions utilisent le profil GladTerm habituel.

Pour rester sur une version donnée, ajoutez à l’adresse l’identifiant de son commit « Point Linux installers at v… », comme dans `github:gladoffice/gladterm/COMMIT`. Un tag de publication indique la version précédente, car l’archive est publiée après le tag.

## Installer un paquet système

**Mise à niveau depuis dev.3 ?** Ses paquets deb et rpm installaient `/usr/lib/gladterm` avec les permissions `0700` et le propriétaire `root`, ce qui bloquait les utilisateurs ordinaires. À partir de dev.4, les paquets système utilisent `/usr/libexec/gladterm` avec les permissions `0755`. Le lanceur reste dans `/usr/bin/gladterm`. Utilisez la commande habituelle de mise à niveau ci-dessous. Ne lancez jamais l’application de bureau avec sudo.

Vérifiez le téléchargement et enregistrez votre travail. Si vous avez une installation fonctionnelle, [arrêtez le service](#switch-the-daemon) avant la mise à niveau. Exécutez la commande de votre distribution depuis le répertoire de téléchargement.

### Ubuntu et Debian

```bash
sudo apt install ./gladterm-1.0.0-beta.1-linux-amd64.deb
```

### Fedora

```bash
sudo dnf install ./gladterm-1.0.0-beta.1-linux-x86_64.rpm
```

### openSUSE

```bash
sudo zypper install --allow-unsigned-rpm ./gladterm-1.0.0-beta.1-linux-x86_64.rpm
```

GitHub fournit une attestation de compilation plutôt qu’une signature RPM. Sans cette option, zypper s’arrête et demande une confirmation à propos de la signature manquante.

### Arch Linux et Arch Linux ARM

```bash
sudo pacman -U ./gladterm-1.0.0beta.1-1-x86_64.pkg.tar.zst
```

La version du paquet omet le tiret avant `alpha`, car pacman réserve le tiret au numéro de révision du paquet. La CLI affiche toujours la version d’origine. GitHub fournit une attestation de compilation plutôt qu’une signature pacman. Si votre politique locale exige des paquets signés, utilisez l’archive tar.gz vérifiée ou l’AppImage.

Lancez `/usr/bin/gladterm` avec votre compte utilisateur habituel. Les mentions et les licences se trouvent dans `/usr/share/doc/gladterm/`.

## Exécuter une AppImage

Après avoir [vérifié le téléchargement](#verify-the-download), exécutez ces commandes depuis son répertoire avec votre compte utilisateur habituel.

```bash
image=./gladterm-1.0.0-beta.1-linux-x86_64.AppImage
chmod +x "$image"
"$image"
```

Si FUSE n’est pas disponible, exécutez `"$image" --appimage-extract-and-run`. Pour répertorier les sessions, exécutez `"$image" list`. Chaque version met ses programmes en cache sous `${XDG_CACHE_HOME:-$HOME/.cache}/gladterm/appimage/` pour que le service puisse les utiliser après le démontage de l’image.

Pour mettre à niveau, téléchargez et vérifiez le nouveau fichier sous son propre nom, rendez-le exécutable et lancez-le. Si vous utilisez un nom de fichier fixe, renommez le nouveau fichier en lui donnant le nom de l’ancien dans le même répertoire. L’écriture directe dans une image montée peut échouer avec `Text file busy`. Conservez le cache tant que des sessions AppImage sont actives.

Chaque version ajoute son propre dossier au cache, et GladTerm ne supprime jamais les anciens. Pour libérer de l’espace, [arrêtez le service](#switch-the-daemon) et fermez toutes les fenêtres AppImage, puis supprimez le répertoire de cache `appimage`. Le prochain lancement recopiera ses programmes.

Préférez le paquet deb, rpm ou Arch si votre système peut en installer un. Sinon, avec [Homebrew](https://brew.sh) pour Linux, cette commande place l’AppImage dans `~/Applications` et ajoute une entrée de menu et la commande `gladterm`. FUSE et les bibliothèques ci-dessus doivent être présents. Une installation issue du script du site web utilise la même entrée de menu : désinstallez d’abord cette installation.

```bash
brew install --cask gladoffice/tap/gladterm
```

Pour mettre à niveau, [arrêtez le service](#switch-the-daemon) et exécutez `brew update && brew upgrade --cask gladterm`. Pour désinstaller, exécutez `brew uninstall --cask gladterm`.

Pour retirer une AppImage que vous avez téléchargée vous-même, [arrêtez le service](#switch-the-daemon) avec cette même AppImage, supprimez le fichier téléchargé et retirez le répertoire de cache AppImage lorsqu’aucune version n’est en cours d’exécution.

## Installer une archive de préversion

Choisissez l’archive de votre processeur. Il vous faut Bash, une session graphique, un pilote graphique opérationnel, des polices système et les bibliothèques d’exécution XCB et xkbcommon. L’application de bureau fonctionne sous X11 ou Wayland. Les paquets de publication sont compilés sous Ubuntu 24.04 avec glibc 2.39 : prévoyez donc glibc 2.39 ou une version ultérieure. Une compilation locale peut exiger la version plus récente propre à la machine de compilation. Exécutez `getconf GNU_LIBC_VERSION` pour vérifier votre machine. Si un binaire signale une version GLIBC manquante, compilez à partir des sources sur cette machine ou utilisez une version compatible. Ne remplacez pas vos bibliothèques système pour cette préversion.

[Vérifiez le téléchargement](#verify-the-download) avant d’extraire l’archive.

```bash
bundle=gladterm-1.0.0-beta.1-linux-x86_64
tar -xzf "$bundle.tar.gz" &&
    "./$bundle/scripts/install.sh" &&
    ~/.local/bin/gladterm
```

Après l’installation, ouvrez un shell avec **Ctrl+Shift+T** et saisissez `pwd`. Fermez son onglet et choisissez **Laisser tourner**. Appuyez sur **Ctrl+Shift+O** pour ouvrir Sessions, sélectionnez ce shell et appuyez sur **Entrée** pour retrouver le même processus.

Installez sous votre propre compte utilisateur. Conservez le répertoire extrait pour la désinstallation ou un retour en arrière. L’archive comprend les [notes de préversion](alpha-notes.md), LICENSE, NOTICE.md, SECURITY.md, THIRD-PARTY-LICENSES.txt, les [crédits des thèmes](../licenses/theme-licenses.txt) et les licences des polices dans `assets/fonts/`. L’installateur place aussi la licence et les mentions des tiers dans `~/.local/lib/gladterm/`. Les liens vers le code source et les guides de développement dans ces documents font référence au dépôt complet.

## Installer à partir du code source

GladTerm vise Linux avec X11 ou Wayland et un pilote Vulkan ou OpenGL opérationnel. La compilation de référence a utilisé Ubuntu 26.04.1 sur x86-64. Installez les [dépendances de compilation](guide/README.md#build-and-install) et [Rust 1.100.1 pour l’application de bureau](../native-ui/README.md#build-and-run). Depuis la racine du dépôt, exécutez les commandes suivantes sous votre propre compte utilisateur.

```bash
cargo build --release --locked
./native-ui/build.sh
./scripts/install.sh
~/.local/bin/gladterm --version
~/.local/bin/gladterm
```

Avec les paramètres de démarrage par défaut, le premier lancement ouvre un shell. Exécutez `pwd`, fermez toute la fenêtre et choisissez **Laisser tourner**. Exécutez `~/.local/bin/gladterm` depuis votre terminal d’origine. Le shell devrait se rouvrir avec le résultat de `pwd` encore visible. Pour ouvrir une nouvelle fenêtre sans modifier la disposition enregistrée, exécutez `~/.local/bin/gladterm open`.

L’installation ordinaire partage les sessions et les paramètres avec la copie de travail du code source.

## Mettre à niveau sans interrompre le travail

Conservez le répertoire précédemment extrait ou la copie de travail fonctionnelle et ses fichiers compilés. Si vous n’avez pas de version antérieure, la désinstallation est votre solution de secours. Avant de mettre à jour, sauvegardez de manière privée les répertoires `gladterm` sous `${XDG_CONFIG_HOME:-$HOME/.config}` et `${XDG_STATE_HOME:-$HOME/.local/state}` s’ils existent. Ils peuvent contenir des données sensibles. Cette sauvegarde ne permet pas de restaurer les processus actifs. Le service garde les terminaux en mémoire et supprime les journaux temporaires du chat à la fin de leurs sessions. La recherche dans les conversations peut reconstruire son index à partir des transcriptions d’origine. Conservez ces transcriptions avec le programme auquel elles appartiennent.

Si l’application de bureau doit remplacer une disposition illisible, ou si vous réinitialisez des paramètres ou des raccourcis illisibles, elle enregistre l’original à côté du fichier, par exemple `last-window.json.backup`, `settings.json.backup` ou `keys.json.backup`. Les suivants se terminent par `.backup-2` à `.backup-5`, puis le dernier nom est réutilisé. Pour restaurer un profil, fermez d’abord les fenêtres, mettez de côté les répertoires actuels de configuration et d’état, puis recopiez les deux répertoires sauvegardés. Une disposition ne peut se reconnecter aux terminaux en cours que sur le même service.

Extrayez la nouvelle archive dans un répertoire distinct ou compilez les deux composants dans une autre copie de travail. Exécutez ensuite `./scripts/install.sh` depuis le nouveau répertoire. Ne désinstallez pas d’abord la version précédente. Le nouvel installateur la remplace, supprime les fichiers devenus inutiles et conserve un autre `ffmpeg` ou `7zz` que vous avez mis à la place du nôtre. Le désinstallateur de la 1.0.0-alpha.1 les supprimerait. Les programmes actifs, les paramètres et les dispositions enregistrées sont conservés. S’il vous demande de déplacer un fichier, rien n’a encore été modifié. Déplacez le fichier et relancez l’installateur. Les fenêtres existantes et le service gardent leur code chargé. La version de la CLI identifie seulement le lanceur installé. Si vous avez encore besoin d’une session active, gardez l’ancienne fenêtre ouverte et reportez le changement de service.

### Changer de service

Pour continuer avec la mise à jour installée, utilisez [Redémarrer le service](guide/README.md#restart-after-an-update). Cette commande répertorie ce qu’elle termine et restaure la disposition. Pour retirer GladTerm ou revenir à une version antérieure, arrêtez vous-même le service.

Remplacez `~/.local/bin/gladterm` ci-dessous par `/usr/bin/gladterm` pour les paquets système ou par le chemin de votre AppImage.

1. Depuis un autre terminal, exécutez `~/.local/bin/gladterm list --details`. Vérifiez auprès de toute personne utilisant ces sessions à distance.
2. Enregistrez votre travail, quittez normalement les programmes et copiez toute sortie dont vous avez besoin. Retirez les sessions terminées de **Sessions**. **Terminer une session efface son historique et peut arrêter des programmes en cours.**
3. Fermez les fenêtres GladTerm. Une fois la liste vide, exécutez `~/.local/bin/gladterm stop`. Si cette commande signale des sessions restantes, inspectez-les avant de poursuivre.
4. Après installation de la nouvelle version, relancez GladTerm. Pour désinstaller ou revenir en arrière, laissez le service arrêté.

## Désinstaller ou revenir à une version antérieure

[Arrêtez le service](#switch-the-daemon) avant de supprimer une installation fonctionnelle. Pour un paquet système, exécutez `sudo apt remove gladterm`, `sudo dnf remove gladterm`, `sudo zypper remove gladterm` ou `sudo pacman -R gladterm`. La configuration utilisateur reste dans votre répertoire personnel. Pour revenir à une version antérieure, installez ensuite son fichier de paquet [vérifié](#verify-the-download). Pour une AppImage, lancez l’ancien fichier.

Pour une installation propre à l’utilisateur, exécutez le désinstallateur depuis le répertoire extrait ou la copie de travail qui a servi à installer la version **actuelle**.

```bash
./scripts/install.sh --uninstall
```

Cela retire l’application installée, l’entrée du menu et l’icône. La configuration, les extensions et les dispositions enregistrées restent en place. Si l’installateur signale des fichiers supplémentaires dans son répertoire d’installation, inspectez-les et déplacez ceux que vous souhaitez conserver avant de poursuivre.

Pour revenir en arrière, exécutez `./scripts/install.sh` depuis le répertoire de la version **précédente** que vous avez conservé. L’installateur de la 1.0.0-alpha.1 remplace vos propres `ffmpeg` ou `7zz` dans `~/.local/lib/gladterm/` : copiez-les d’abord. Installer d’anciens fichiers directement par-dessus une version plus récente peut laisser des fichiers que l’ancien désinstallateur ne reconnaît pas. Si l’installateur de la version 1.0.0-alpha.1 s’arrête alors sur `Cannot replace unmanaged`, exécutez une fois le `./scripts/install.sh --uninstall` plus récent. Si le désinstallateur plus récent signale qu’un fichier a changé, réinstallez la version plus récente puis désinstallez-la. Gardez la configuration et l’état récents à part. Lancez `~/.local/bin/gladterm open` et vérifiez un nouveau shell.

**dev.8 et les versions antérieures n’ouvrent pas de fenêtre avec des paramètres enregistrés par une version plus récente.** Une modification dans les paramètres, une autre vue dans Fichiers ou **Mémoriser mon choix** suffit. Restaurez votre copie du répertoire des paramètres avant d’ouvrir l’ancienne version. Sans copie, déplacez le fichier dans un nouveau dossier et l’ancienne version démarrera avec ses valeurs par défaut :

```bash
config=${XDG_CONFIG_HOME:-$HOME/.config}/gladterm
mv "$config/settings.json" "$(mktemp -d "$config/settings-newer.XXXXXX")/"
```

**Retour à dev.3 ?** Ses paquets deb et rpm rencontrent un [problème de permissions de répertoire](#install-a-system-package). Utilisez plutôt l’[archive tar.gz de dev.3](https://github.com/gladoffice/gladterm/releases/tag/v1.0.0-alpha.0.dev.3). Si vous avez besoin d’une nouvelle copie, vérifiez-la et extrayez-la dans un répertoire distinct avant de supprimer la version plus récente.

```bash
bundle=gladterm-1.0.0-alpha.0.dev.3-linux-x86_64
gh attestation verify "$bundle.tar.gz" \
  --repo gladoffice/gladterm \
  --signer-workflow gladoffice/gladterm/.github/workflows/preview.yml \
  --source-ref refs/tags/v1.0.0-alpha.0.dev.3 &&
    tar -xzf "$bundle.tar.gz"
```

Une fois la version plus récente retirée, exécutez `"./$bundle/scripts/install.sh"` avec votre compte utilisateur habituel.

## Limites connues

- Une session survit à la fermeture de la fenêtre tant que son service tourne. Le redémarrage de l’ordinateur termine les sessions et la fermeture de session utilisateur peut les arrêter. Les agents compatibles peuvent [reprendre leurs conversations](agents.md#continuing-after-a-restart).
- Utilisez des versions correspondantes du bureau et de l’hôte. Après une interruption réseau, inspectez le terminal actif avant de renvoyer quoi que ce soit. Une saisie précédente a peut-être atteint le programme.
- Les fonctionnalités des agents dépendent des programmes et de leur méthode de lancement. Revenez dans Terminal pour examiner une invite ou une demande d’autorisation inhabituelle.
- Les [lecteurs d’écran](guide/terminal.md#use-a-screen-reader) ont accès au texte du terminal et au chat, mais personne n’a encore essayé Orca sur un véritable bureau. Voir la [liste de vérification avant publication](../TODO.md) et le [guide de dépannage](guide/troubleshooting.md).
