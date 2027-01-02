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
     --signer-workflow gladoffice/gladterm/.github/workflows/preview.yml \
     --source-ref refs/tags/vVERSION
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

Les nouveaux shells lisent les mêmes fichiers de démarrage que dans Terminal. Zsh et Fish sont des shells de connexion, et Zsh lit aussi `~/.zprofile`. Bash n’est pas un shell de connexion : `shopt login_shell` est donc désactivé et `~/.bash_logout` ne s’exécute pas. Il lit tout de même `/etc/profile` et le premier fichier existant parmi `~/.bash_profile`, `~/.bash_login` et `~/.profile`, mais pas `~/.bashrc`. Si aucune locale n’est définie, comme dans le Finder, le service utilise `LC_CTYPE=UTF-8`. GladTerm recherche les agents dans `PATH`, votre répertoire personnel, `/opt/homebrew/bin` et `/usr/local/bin`.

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
rm -f ~/Library/Preferences/dev.gladterm.desktop.plist
```

Avec Homebrew, exécutez plutôt `brew uninstall --cask gladterm`. Ajoutez `--zap` pour supprimer aussi les paramètres et l’état enregistré.

## Limitations

- Le client GTK nécessite Linux.
- Le Bash 3.2 fourni change de dossier lorsque Fichiers le demande, mais son invite conserve l’ancien nom jusqu’à la prochaine pression sur Entrée. La complétion de Bash nécessite Bash 4 ou une version ultérieure. Zsh n’est pas concerné.
- Un programme qui lit les lignes entières reçoit au maximum 1 023 octets par ligne. GladTerm refuse un collage plus long plutôt que de laisser macOS le couper.
- Lorsqu’un shell se termine, macOS déconnecte du terminal ses programmes d’arrière-plan. Ils continuent de tourner, mais leur sortie ultérieure est perdue.
- Les nouvelles sessions utilisent le moteur libghostty. Personne ne l’a encore utilisé sur macOS et ses développeurs ne le testent que sur macOS 14 ou ultérieur. **Paramètres → Terminal → Moteur du terminal** propose aussi Alacritty.
- La sélection par défilement et la sélection primaire n’existent pas ici. Les menus les omettent.
- `gladterm screenshot` capture les terminaux et, après une sélection de votre part, l’écran. Les captures d’une fenêtre, d’un onglet, d’une vue et `gladterm screenshot color` nécessitent Linux.
- macOS refuse le trousseau de session à tout ce qui est lancé en dehors du bureau. Si une commande passée par SSH a lancé le service, les programmes de tous ses terminaux peuvent paraître déconnectés de leurs comptes, y compris dans une fenêtre que vous ouvrez plus tard sur le Mac. La commande et la fenêtre le signalent. Dès que vos sessions peuvent se terminer, choisissez **Redémarrer le service** dans **Paramètres → À propos et mises à jour**.
- Fichiers ne peut pas ouvrir les dossiers SFTP de GNOME. Montez plutôt un système de fichiers SSH.
- macOS masque l’environnement de ses propres programmes. Les changements de dossier dans `/bin/zsh` nécessitent alors de recourir à une commande `cd` que vous devez vérifier.
- Les aperçus de PDF nécessitent Poppler, comme sous Linux, par exemple depuis Homebrew. Les documents bureautiques nécessitent aussi LibreOffice dans **Applications**.
- Lorsqu’on quitte l’application, elle demande quoi faire des documents et des brouillons non enregistrés. Cette demande arrête aussi une fermeture de session utilisateur ou un redémarrage, tout comme une opération sur des fichiers en cours. Choisissez de nouveau l’action après y avoir répondu.
- Par défaut, le texte que vous ajoutez à une image utilise la police Source Han Sans fournie pour le chinois, le japonais et le coréen. Son menu de polices omet les polices que seul CoreText peut dessiner, telles que PingFang dans les nouvelles versions de macOS.
