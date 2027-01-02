# GladTerm v1.0.0-beta.1 : bêta

Voici les changements depuis la [v1.0.0-alpha.1](https://github.com/gladoffice/gladterm/blob/v1.0.0-alpha.1/docs/alpha-notes.md).

GladTerm est un terminal pour celles et ceux qui gardent ouverts de nombreux shells et agents de programmation. Les programmes continuent de tourner quand vous fermez la fenêtre. Fichiers, un éditeur, Git et un chat pour des agents comme Claude Code et Codex se trouvent à côté. Il est conçu d’abord pour Linux. macOS et Windows sont des aperçus précoces. Gardez un autre terminal installé.

- **Linux, x64 et ARM64 :** exécutez `curl -fsSL https://gladterm.com/install.sh | sh` ou [choisissez un paquet](linux-release.md#choose-a-package). Il faut glibc 2.39 ou une version ultérieure, comme dans Ubuntu 24.04.
- **macOS 11 ou version ultérieure :** c’est un premier aperçu, encore très peu testé. [Ouvrez l’image disque](macos.md#install) correspondant à votre processeur. L’application n’est pas notariée par Apple : macOS bloque donc le premier lancement tant que vous ne l’avez pas [autorisé](macos.md#open-an-application-that-is-not-notarized).
- **Windows 11, x64 et ARM64 :** c’est un premier aperçu, encore très peu testé. [Lancez le programme d’installation ou extrayez le ZIP](windows.md#choose-a-package). Le programme d’installation n’est pas signé : SmartScreen [affiche donc un avertissement](windows.md#open-an-unsigned-installer) et le Contrôle intelligent des applications peut le bloquer.

Nouveautés de cette version :

- **Les fichiers d’un hôte SSH, sans montage.** Consultez, recherchez et modifiez le projet d’un terminal SSH, et voyez ses modifications et son historique dans Git. **Ctrl+click** sur un emplacement comme `src/main.rs:12` dans ce terminal ouvre le fichier de l’hôte.
- **Signets et fichiers récents.** Cliquez sur le signet dans l’adresse de Fichiers ou de l’Éditeur pour garder un dossier ou un fichier à portée de main. L’Éditeur liste aussi les 100 derniers fichiers que vous avez ouverts.
- **Des images dans Claude Code.** Ses petits aperçus fonctionnent désormais dans le terminal, et le chat montre les images que Claude Code lit ou vous envoie. Faites un clic droit sur une image du terminal pour l’ouvrir, la copier ou l’enregistrer.
- **Un chat avec des bulles des deux côtés.** Vos messages sont à droite et ceux de l’agent à gauche. Vous pouvez aussi les placer tous à gauche.
- **Le chat montre davantage du travail.** Vous voyez la liste des tâches de Claude Code et Codex, les changements d’une modification de Claude Code et un trait au-dessus des nouveaux messages.
- **Écrivez à Codex pendant qu’il travaille.** Le chat envoie votre message pendant le tour. Vos propres commandes et compétences sont aussi dans le chat : tapez `/` pour Claude Code ou `$` pour Codex.
- **Rouvrez ce que vous avez fermé en dernier.** **Ctrl+Alt+Shift+T** ramène désormais aussi les volets et les vues comme Fichiers ou Git, et pas seulement les onglets.
- **Des protections plus strictes.** Plusieurs d’entre elles ont changé, nous vous recommandons donc de mettre à jour. Les nouvelles règles d’autorisation ne s’appliquent entièrement qu’après le redémarrage des fenêtres ouvertes et du service.

Lisez d’abord [Avant la mise à niveau](#before-you-upgrade) si vous utilisez des scripts ou si vous avez des brouillons enregistrés dans le chat.

## Avant la mise à niveau

L’installation de nouveaux fichiers ne change ni les fenêtres ouvertes ni le service en cours d’exécution. Ils gardent l’ancienne version jusqu’à leur redémarrage. Redémarrez les deux, les fenêtres et le service : ce n’est qu’alors que les nouvelles règles d’autorisation s’appliquent entièrement.

1. Enregistrez votre travail et tout ce que vous avez modifié dans les Paramètres, y compris les nouveaux hôtes. Envoyez vos brouillons du chat ou copiez-les dans un fichier, même ceux enregistrés avec **Ctrl+S** : ils sont perdus quand une fenêtre redémarre ou se ferme. Si vous avez choisi **Terminer les sessions** sous **Paramètres → Terminal → À la fermeture d’une fenêtre**, mettez **Toujours demander** et enregistrez. Sinon, fermer une fenêtre met fin à ses programmes, parfois sans question.
2. Faites une copie privée de `~/.config/gladterm` et `~/.local/state/gladterm`. Sous Windows, copiez `%APPDATA%\gladterm` et `%LOCALAPPDATA%\gladterm`. Si vous avez défini `XDG_CONFIG_HOME` ou `XDG_STATE_HOME`, copiez plutôt le dossier `gladterm` qui s’y trouve.
3. Installez la nouvelle version comme décrit ci-dessous pour votre paquet. Le script du site web et Nix la reçoivent quelques minutes après la publication. Vos terminaux continuent, sauf avec Homebrew et le ZIP Windows.
4. Quand vos programmes ont terminé, choisissez **Redémarrer le service** dans **Paramètres → À propos et mises à jour**. **Cela met fin à tous les terminaux et supprime leur historique.** D’ici là, les nouvelles règles d’autorisation ne s’appliquent pas entièrement et certains autres changements ne fonctionnent pas. Après une mise à jour avec Homebrew ou le ZIP Windows, cette étape est inutile.

Comment faire l’étape 3 :

- **deb, rpm, paquet Arch, tar.gz ou script du site web :** installez-le, puis choisissez **Redémarrer la fenêtre** dans **Paramètres → À propos et mises à jour**.
- **AppImage :** téléchargez le nouveau fichier et rendez-le exécutable. Fermez toutes les fenêtres avec **Laisser tourner** et ouvrez le nouveau fichier.
- **Nix :** exécutez `nix profile upgrade gladterm`, ou `nix run --refresh github:gladoffice/gladterm` si vous le lancez ainsi. Fermez toutes les fenêtres avec **Laisser tourner** et rouvrez GladTerm.
- **Homebrew sous macOS ou Linux :** terminez vos sessions, quittez GladTerm et exécutez `gladterm stop` dans un autre terminal. Exécutez-y ensuite `brew update && brew upgrade --cask gladterm`.
- **Image disque macOS :** fermez toutes les fenêtres avec **Laisser tourner** et quittez GladTerm. Remplacez-le dans **Applications** et rouvrez-le.
- **Programme d’installation Windows :** lancez-le et conservez le choix **Keep all sessions running** (laisser tourner toutes les sessions). Choisissez ensuite **Redémarrer la fenêtre** dans **Paramètres → À propos et mises à jour**.
- **ZIP Windows :** terminez vos terminaux et fermez toutes les fenêtres. Exécutez `.\gladterm.exe stop` dans le dossier de GladTerm avec un autre terminal, remplacez le dossier et ouvrez GladTerm.

`gladterm stop` refuse tant que `gladterm list` affiche une session, même si son programme est terminé. Enregistrez la sortie dont vous avez besoin, puis supprimez chaque session avec `gladterm close ID`. **Cela met fin à son programme et supprime son historique.**

Sous macOS, vous devez de nouveau [autoriser le premier lancement](macos.md#open-an-application-that-is-not-notarized).

**Redémarrer la fenêtre** refuse tant qu’une fenêtre contient des modifications non enregistrées, un brouillon, un onglet d’un autre hôte ou une vue d’extension. Fermez-les d’abord.

**Hôtes distants :** mettez aussi à jour GladTerm sur chaque hôte SSH. Les deux côtés doivent avoir la même version, et un redémarrage ici ne redémarre pas le service là-bas. **Fichiers sur l’hôte** ne fonctionne qu’après le démarrage du service de l’hôte avec la nouvelle version.

Pour revenir en arrière, terminez vos terminaux, fermez toutes les fenêtres et exécutez `gladterm stop` dans un autre terminal. Réinstallez ensuite l’ancienne version. La v1.0.0-alpha.1 remplace FFmpeg et 7-Zip dans son dossier, même si vous y avez mis les vôtres. Sous Windows, elle supprime aussi les fichiers aux noms tels que `gladterm.exe.old-1`. Déplacez d’abord vos propres copies. La v1.0.0-alpha.1 s’ouvre avec des paramètres plus récents et utilise ses valeurs par défaut pour ceux qu’elle ne connaît pas. Les versions plus anciennes ont besoin de votre copie.

### Ce qui se comporte différemment

Les raccourcis donnés ici sont ceux de Linux et Windows. macOS utilise **Command** pour la plupart. **Paramètres → Raccourcis clavier** montre les vôtres.

- **Les numéros des pages des paramètres ont changé.** La nouvelle page Mode chat a **Ctrl+4**. Agents est désormais **Ctrl+5**, Langue **Ctrl+6**, Hôtes **Ctrl+7**, Extensions **Ctrl+8**, Raccourcis clavier **Ctrl+9** et Rechercher **Ctrl+0**. Outils et notifications n’a plus de numéro.
- **Plus d’historique des brouillons dans le chat.** **Ctrl+S** et **Ctrl+R** n’enregistrent plus et ne retrouvent plus les brouillons de la zone de message, et le bouton a disparu. Pour les messages envoyés, utilisez la loupe du chat ou **Conversations avec l’IA** (**Ctrl+Alt+A**).
- **L’index des conversations est reconstruit.** La première recherche dans **Conversations avec l’IA** peut donc être plus longue. L’index de l’ancienne version disparaît après une semaine sans utilisation.
- **La molette avance de plusieurs lignes dans `less` et `man`.** Avant, c’était une seule. **Lignes par cran** dans **Paramètres → Terminal** fixe ce nombre, 3 par défaut.
- **Davantage de touches avec Ctrl font ce qu’elles font dans xterm.** **Ctrl+Shift+\\** ne faisait rien auparavant. Désormais, ce raccourci quitte de nombreux programmes, comme **Ctrl+\\**.
- **Git et l’Éditeur suivent d’eux-mêmes les autres programmes** tant que vous les voyez. L’Éditeur ne recharge un fichier que si vous n’avez pas de modifications non enregistrées. Git a encore besoin d’**Actualiser** dans certains cas, par exemple après `git push`.
- **Page Up et Page Down** déplacent le curseur d’un écran dans les éditeurs de texte et hexadécimal. Avec **Shift**, ils sélectionnent.
- **Voyez la commande entière d’un agent avant de l’autoriser.** Les réponses qui autorisent une longue commande ne fonctionnent qu’après que sa fin a été visible. **End** y mène. Si la fenêtre change de taille, regardez de nouveau la fin.
- **Certains agents attendent un clic après un redémarrage.** Si un agent a signalé sa propre commande de reprise, il ne continue de lui-même que si cette commande n’ajoute rien à celle qui a démarré sa session. Une autre conversation, un autre modèle, fournisseur ou niveau de réflexion ne pose pas de problème. Pour toute autre différence, le volet affiche la commande et **Continuer ici**.
- **Toujours autoriser dure jusqu’à ce que vous le retiriez dans les Paramètres.** Une fois retiré et enregistré, les agents déjà en cours sont eux aussi de nouveau soumis à la question.
- **Sous Linux et macOS, le dossier par défaut du service doit être privé.** Les commandes `gladterm` ne se connectent que s’il vous appartient et que les autres utilisateurs n’y ont aucun accès, comme avec le mode 0700. L’erreur nomme le dossier. Un socket choisi avec `--socket` dans un autre dossier n’est pas concerné.
- **Les variables des autres terminaux n’atteignent pas vos programmes.** Cela concerne `TERM_PROGRAM`, `TMUX`, `VTE_VERSION`, `WT_SESSION` et d’autres semblables. Si vous en définissez une volontairement, faites-le dans le fichier de démarrage de votre shell. `startup.lua` fonctionne aussi, mais les nouveaux onglets n’ont alors ni marques d’invite ni raccourcis du shell.
- **Les Paramètres restent ouverts tant qu’un agent, un hôte ou un fichier JSON a des modifications non enregistrées.** Enregistrez-les ou abandonnez-les d’abord. Cela vaut aussi avant d’enregistrer une autre page.
- **L’Éditeur garde un document dont le fichier a disparu,** par exemple après sa suppression par un autre programme. **Enregistrer** ne recrée pas le fichier.
- **Windows et GNOME signalent le travail non enregistré** avant une déconnexion, un redémarrage ou un arrêt. Si vous continuez quand même, ce travail est perdu. GNOME poursuit de lui-même après environ une minute si vous n’annulez pas. Il ne demande que si GladTerm figure dans le menu des applications, ce qu’une AppImage ne fait pas d’elle-même. Un arrêt ou un redémarrage forcé, par exemple pour une mise à jour pendant la nuit, ne demande rien.
- **Deux fichiers de même nom dans une archive ZIP, 7z ou RAR sont tous deux conservés.** Le second reçoit un numéro, comme dans `name_1.txt`. Sous macOS et Windows, cela inclut `README` et `readme`.
- **Git exécute le premier `git` de votre `PATH`** sous Linux et macOS, par exemple celui de Homebrew ou de Nix. Il faut Git 2.26 ou une version ultérieure.
- **Une nouvelle question dans le chat n’accepte aucune touche pendant une demi-seconde.** Cela vaut pour les formulaires, les cartes d’autorisation et l’invite d’origine. Les lettres que vous étiez en train de taper ne peuvent donc pas y répondre. Une touche maintenue ne compte qu’après son relâchement. Les clics comptent immédiatement.
- **Entrée est ignorée pendant une seconde après un collage refusé**, dans tous les programmes, pour qu’elle ne puisse pas exécuter ce qui reste à l’invite. Vous pouvez continuer à taper.
- **Les très longues commandes slash destinées à Codex sont refusées dans le chat**, car Codex prend plus de 1 000 caractères pour du texte ordinaire. Utilisez **F6**.
- **GladTerm définit deux variables pour Claude Code :** `CLAUDE_CODE_IMAGE_THUMBNAILS` et `CLAUDE_CODE_FORCE_TERMINAL_IMAGES`. Pour désactiver les images, mettez la première à `0`. Dans tmux et screen, et dans un `claude` que vous lancez via SSH, GladTerm ne définit rien.
- **Sous Linux, les notifications portent le nom GladTerm.** Si vous aviez créé des règles pour `gladterm-ui` dans les réglages de votre bureau, recréez-les.

### Pour les scripts et les agents

- **`gladterm wait` et `gladterm agent wait` se terminent avec le code de sortie 3** environ cinq secondes après le départ de l’agent, sauf si vous attendez aussi `exited`. Auparavant, il pouvait prendre l’état du shell pour celui de l’agent.
- **`gladterm agent message --wait` se termine avec le code de sortie 4** si GladTerm ne peut pas savoir quelle réponse correspond à votre message. Vérifiez le terminal et ne le renvoyez pas.
- **`gladterm agent message` exécute vos hooks d’invite** même quand aucun chat n’est ouvert. Si un hook modifie ou bloque le texte, rien n’est envoyé.
- **`gladterm agent draft` est refusé** tant que la zone de message a le focus clavier, même si elle est vide. `--replace` refuse aussi si Annuler ne pouvait pas rétablir l’ancien brouillon.
- **`gladterm terminal close` exige `--force`** également quand le shell lui-même attend une saisie, par exemple dans `read`. Cela fonctionne dans les shells qui marquent leurs commandes, comme les nouveaux onglets Bash, Zsh et PowerShell, sauf si vous utilisez `startup.lua`. `gladterm pane close --end` l’exige aussi pour les tâches en arrière-plan.
- **`gladterm editor find` nécessite l’autorisation Lecture.** Par défaut, GladTerm vous demande votre accord avant qu’un agent l’utilise.
- **`gladterm cli send-text` et `gladterm.send_text` en Lua sont refusés** tant que l’agent de ce terminal attend une approbation.
- **Deux numéros différents pour une même cible provoquent une erreur** avec le code de sortie 6. Répéter le même numéro fonctionne toujours. `--tab` est aussi une erreur si l’onglet a plusieurs terminaux possibles. Utilisez alors `--pane`.
- **`gladterm terminal wait --text` et `--regex`** renvoient une position après la ligne qui correspond. La même correspondance n’est pas comptée de nouveau. Pour un programme qui continue sur cette ligne, utilisez la position moins 1.
- **Les scripts Lua** doivent lister de nouveau les terminaux ou en ouvrir un après le redémarrage du service. Les anciens numéros de session sont refusés.
- **`gladterm file checksum --save`** n’écrit pas dans un lien symbolique.
- **`gladterm layout save` refuse une disposition qui ne pourrait pas être restaurée**, par exemple avec plus de 16 fenêtres ou 200 volets.
- **`gladterm skill --install`** ne remplace pas un fichier que vous avez modifié.

## Ce qui change dans beta.1

Les changements de [Ce qui se comporte différemment](#what-behaves-differently) ne sont pas répétés ici.

### Nouveautés

#### Chat

- **Messages des deux côtés.** Vos messages sont à droite et ceux de l’agent à gauche, dans des bulles. **Copier**, **Citer** et les autres boutons d’un message apparaissent quand le pointeur le survole.
- **Une page pour le chat dans les paramètres.** **Paramètres → Mode chat** place tous les messages à gauche, élargit les bulles à la largeur du chat ou affiche toujours les boutons. **Désactiver le mode chat** laisse les agents dans leur terminal.
- **Vos propres messages** gardent leurs retours à la ligne et affichent leur Markdown mis en forme, comme les réponses. Un message avec du Markdown, le vôtre ou une réponse, a un bouton qui montre sa source.
- **Les vidéos que Claude Code envoie** ont un petit aperçu. Cliquez dessus pour lire la vidéo dans l’Éditeur.
- **Faites un clic droit sur une image du chat** pour l’ouvrir dans l’Éditeur ou une autre application, la copier ou l’enregistrer.
- **Tâches.** Une ligne au-dessus de la zone de message indique combien de tâches de Claude Code ou Codex sont terminées et laquelle est en cours. Cliquez dessus pour la liste complète. Elle disparaît quand tout est fait.
- **Changements d’une modification.** Dans un chat Claude Code local, cliquez sur **Edit**, **MultiEdit** ou **Write** pour voir ce qui a changé. Cliquez de nouveau pour le masquer. Cela fonctionne aussi au clavier.
- **Nouveaux messages.** Si des réponses arrivent pendant que vous lisez plus haut ou dans un autre onglet, un trait marque la première et **Dernier message** affiche leur nombre.
- **Passez d’un de vos messages à l’autre** avec **Alt+Shift+Page Up** et **Alt+Shift+Page Down** (Option au lieu d’Alt sous macOS).
- **Commandes et compétences.** La liste après `/` comprend vos propres commandes et compétences Claude Code, de votre dossier personnel et du projet. Dans Codex, `$` liste vos compétences. En choisir une ne fait que remplir le texte. Les compétences fournies avec les extensions de ces programmes ne sont pas listées.
- **Messages à Codex pendant un tour.** Codex ajoute le message au tour en cours ou le garde pour le suivant. Le chat l’affiche **En file d’attente** tant que Codex le garde.
- **Davantage de changements de fichiers sous forme de formulaire.** Quand Claude Code modifie plusieurs endroits d’un fichier, le chat affiche maintenant la demande sous forme de formulaire. Sous Linux, il le fait aussi quand Antigravity veut créer un fichier et propose de toujours autoriser l’accès. En cas de doute, l’invite d’origine reste.
- **Sortie des commandes locales.** Si vous avez tapé `claude` dans un shell, le chat affiche les commandes que Claude Code exécute lui-même, comme `/context`, et ce qu’elles affichent.
- **Raisons de l’attente.** Le chat nomme davantage d’écrans qui l’empêchent d’envoyer, comme une question sur la confiance accordée à un dossier ou un quota épuisé dans Antigravity.
- **Dialogues des serveurs MCP.** Dans une session Claude Code locale, le chat affiche l’invite d’origine quand un serveur MCP vous demande quelque chose.
- **Demandes dans les notifications du bureau.** Tant qu’un onglet affiche le chat, une notification peut montrer la commande, le nom du fichier ou la première ligne d’une question. Activez **Afficher les demandes des agents sur le bureau** dans les Paramètres. C’est désactivé par défaut, car le texte peut apparaître sur l’écran de verrouillage. GladTerm masque les secrets probables mais peut en manquer.
- **Sélectionnez le texte des lignes d’état** sous la zone de message en faisant glisser, en double-cliquant ou en triple-cliquant.
- **Les avertissements de Codex** apparaissent sous forme de ligne dans le chat, par exemple quand sa revue automatique refuse quelque chose.
- **Réponses après un tour.** Le chat affiche ce qu’un agent ACP écrit de lui-même, par exemple à la fin d’une commande en arrière-plan.
- **Les conversations Codex compressées** (`.jsonl.zst`) peuvent être lues et recherchées.
- **Images et fichiers de Claude Code.** Dans une conversation locale, le chat montre de petits aperçus des images que Claude Code lit. Les fichiers qu’il vous envoie apparaissent comme un de ses messages, avec légende, taille et aperçus. Si vous avez tapé `claude` dans un shell, le chat montre aussi les images que vous collez.
- **Les constats d’une revue** faite par Claude Code apparaissent sous forme de liste.

#### Terminal et onglets

- **Des images dans Claude Code.** Ses aperçus demandent Claude Code 2.1.346 ou une version ultérieure avec le rendu plein écran, sous Linux ou macOS. Lancez-le depuis le menu **+**, avec `gladterm claude` ou dans un onglet Bash ou Zsh.
- **Utilisez ailleurs une image du terminal.** Faites un clic droit dessus pour l’ouvrir dans l’Éditeur ou votre application par défaut, la copier ou copier son chemin, ou l’enregistrer. Maintenez **Shift** pendant le clic droit dans un programme qui utilise la souris, comme Claude Code, ou si un clic droit colle.
- **Rouvrez aussi les volets et les vues fermés.** **Ctrl+Alt+Shift+T** rétablit l’onglet, le volet ou la vue que vous avez fermé en dernier, comme Fichiers ou Git, mais pas Fichiers sur l’hôte. Appuyez de nouveau pour le précédent, jusqu’à dix. Les volets et les vues sont oubliés quand leur fenêtre se ferme.
- **Un message clair quand on ne peut plus ouvrir de terminaux.** Il vous demande de fermer certains terminaux dont vous n’avez pas besoin.

#### Fichiers et Éditeur

- **Fichiers sur l’hôte.** Choisissez cette entrée dans le menu de l’onglet d’un terminal SSH ou dans la palette de commandes. La vue montre les textes jusqu’à 4 MiB et les images jusqu’à 8 MiB, et cherche par texte ou par nom. **Ctrl+S** enregistre vos modifications. Les modifications et l’historique Git sont en consultation seule. Juste avant d’enregistrer, GladTerm vérifie si le fichier a changé entre-temps, et dans ce cas ne l’écrase pas. Si la connexion s’arrête pendant l’enregistrement, il vous le dit quand il ne peut pas connaître le résultat.
- **Signets** pour un maximum de 100 dossiers et 100 fichiers, partagés par toutes les fenêtres. Ils suivent un fichier que vous renommez ou déplacez dans GladTerm.
- **Fichiers ouverts récemment.** Cliquez sur l’adresse dans l’Éditeur ou appuyez sur **Ctrl+L**. Tapez une partie d’un nom pour filtrer la liste. **Effacer l’historique** la vide pour toutes les fenêtres et conserve vos signets.
- **Tâches dans Markdown.** Cliquez sur une case de l’aperçu pour la cocher ou la décocher. **Enregistrer**, **Abandonner** et **Ctrl+Z** fonctionnent comme après une saisie. Les cases dans un tableau ne réagissent pas.
- **Davantage au clavier.** Le sélecteur de couleur pour dessiner sur les images et la liste des encodages fonctionnent désormais avec les touches fléchées.

#### Paramètres

- **Extensions** affiche le nom, la version, les emplacements et les fichiers de chaque extension d’un dossier avant que vous l’activiez. Les différences sont aussi montrées avant une mise à jour.
- **Hauteur de la bande des extensions** règle la place des extensions sous le terminal, de 24 à 96 pixels.
- **Parties de la fenêtre.** Sous une extension activée, un interrupteur par partie indique si c’est l’extension ou GladTerm qui la dessine.
- **Alt+I** affiche l’aide, et **Alt+S** ouvre le fichier JSON d’une page.

#### Ligne de commande et extensions

- **Des extensions dans des dossiers, à titre expérimental.** Une extension peut dessiner dans les onglets, la barre d’outils, la barre d’état, le chat et un panneau. `gladterm plugin install FOLDER` en installe une et la laisse désactivée tant que vous ne l’activez pas. Un bouton d’extension peut exécuter une commande GladTerm, mais seulement quand vous appuyez dessus. Les [autorisations des agents](cli.md#permissions-of-agents) s’y appliquent. N’installez que des extensions de confiance.
- **Les extensions peuvent remplacer des parties de la fenêtre :** la fenêtre vide, la page d’accueil du chat, le titre d’un onglet et la gauche de la barre d’état. Si l’extension échoue ou est désactivée, GladTerm les dessine lui-même.
- **Les extensions peuvent enregistrer un petit état et préparer un brouillon pour vous.** Un bouton peut placer du texte dans la zone de message vide du chat. Il demande d’abord si la zone ne peut pas tout afficher, et il n’envoie jamais.
- **Désactivez les extensions** avec `gladterm plugin off`, avec **Désactiver toutes les extensions** dans la palette de commandes, ou démarrez avec `gladterm --no-plugins`.
- **Complétion pour Fish.** Chargez [une fois](cli.md#shell-completion) le fichier du code source, et **Tab** complète les commandes GladTerm.
- **`gladterm permission list`** nomme aussi les sessions dans lesquelles un agent a une autorisation jusqu’à leur fin.
- **[Une page sur la compatibilité](compatibility.md).** Elle indique les systèmes pris en charge, ce qu’une mise à jour change et ce sur quoi les scripts peuvent compter.

#### macOS

- **Une explication pour les programmes qui semblent déconnectés.** Si une commande via SSH a démarré le service, les programmes de ses terminaux ne peuvent pas utiliser le trousseau de session. GladTerm le dit désormais et indique quoi faire.
- **Les programmes d’un terminal peuvent demander l’accès** au Bluetooth, aux contacts, aux calendriers, aux photos et à votre position. macOS vous le demande. Cela n’a pas encore été essayé sur un vrai Mac.

### Modifications

#### Chat

- **L’attente s’arrête après 15 secondes.** Si un programme ne confirme pas un message, le chat cesse d’attendre et garde votre brouillon. Vérifiez le terminal avant de le renvoyer.
- **De brèves erreurs de lecture** ne ferment plus le chat. Il réessaie pendant trois secondes sans rien envoyer.
- **Les plans** ne peuvent être approuvés dans le chat que si le plan entier est visible. Si l’aperçu devait en masquer une partie, le chat affiche la source.
- **Vos invites s’affichent telles que vous les avez écrites.** Des caractères comme `**` et `#` ne disparaissent plus.

#### Terminal et onglets

- **Les questions d’autorisation sont plus strictes.** **Autoriser une fois** pour un terminal ne vaut que tant que le même programme y tourne. Si quelque chose a changé, GladTerm refuse la commande. La question montre les caractères invisibles et le numéro du terminal.
- **La fermeture est plus prudente.** GladTerm vérifie de nouveau juste avant de fermer et vous interroge sur le travail ou les programmes apparus depuis votre réponse.
- **Le collage est revérifié** juste avant que le texte atteigne le programme.
- **Les commandes ne tapent pas dans un terminal** dont l’écran montre une question d’autorisation que GladTerm connaît.
- **Les invitations pour un autre appareil** expirent au bout de deux minutes, même si l’ordinateur se met en veille entre-temps.
- **Un double-clic ne compte qu’une fois** sur une question ou un bouton comme **Indexer le fichier**, **Tout remplacer** ou **Oublier**. Il n’actionne plus aussi ce qui apparaît au même endroit.
- **Un meilleur fonctionnement avec un lecteur d’écran.** Les listes annoncent votre position, et les dialogues, les questions et les erreurs sont lus. L’état de l’agent d’un onglet, les sommes de contrôle et les lignes du menu Outils le sont aussi. Une fenêtre reste silencieuse pendant que vous en utilisez une autre.
- **Les messages et les avis** suivent leur terminal dans une autre fenêtre.
- **Davantage d’agents sont reconnus correctement.** Seize agents ont été lancés avec leurs vrais programmes. Cursor garde son nom et son logo, Cline et Gemini CLI indiquent qu’ils posent une question sur un dossier, et Kilo et Letta montrent quand ils sont prêts.

#### Fichiers et Éditeur

- **Enregistrer sous** ne remplace ni ne supprime plus un fichier qu’un autre programme a placé au même endroit entre-temps. Si un nouveau fichier n’a pas pu être écrit en entier et qu’il en reste une partie, GladTerm la nomme.
- **Sommes de contrôle.** **Réinitialiser** recalcule immédiatement. Une liste collée est comparée par noms de fichiers complets.
- **Actualiser dans Fichiers** se trouve désormais dans la rangée du haut, à côté de **Dossier parent**. L’adresse a plus de place.
- **Un lien vers un dossier dans Markdown** sans `README.md` sélectionne le dossier dans Fichiers au lieu d’ouvrir un autre programme.

#### Paramètres

- **Le texte atténué et les liens sont plus lisibles** dans tous les thèmes fournis. Dans le thème clair, les libellés, le code en ligne, les couleurs d’état et les cartes d’autorisation le sont aussi.
- **Environ 500 textes traduits** ont été corrigés.

#### Ligne de commande et extensions

- **La complétion Bash et Zsh** connaît davantage de commandes et d’options, comme `inline` et `--no-plugins`.

#### Windows

- **Les nouveaux terminaux voient les variables modifiées.** Un programme installé plus tard est trouvé sans redémarrer le service.
- **Le programme d’installation touche à moins de choses.** Il ne met fin qu’au service du dossier qu’il met à jour, et ne supprime que les fichiers et l’entrée PATH qu’il a notés comme siens. Il ne touche pas aux entrées de menu ni aux dossiers des autres programmes. L’entrée PATH de l’alpha.1 n’a pas cette note : supprimez-la vous-même si vous désinstallez GladTerm.

### Corrections

#### Chat

- **Envoyer** ne reste plus verrouillé dans un onglet masqué, et un message arrivé ne revient plus comme brouillon. Son volet ne peut passer à une autre fenêtre qu’après que l’agent l’a reçu.
- Le chat suit `/clear` et `/resume` également quand vous avez lancé `claude` sans le lanceur de GladTerm.
- Le chat suit `/branch` vers la nouvelle conversation. Cela nécessite Claude Code 2.1.214 ou une version ultérieure.
- Le chat envoie aussi à Codex un message qui se termine par une compétence ou un nom, comme `$review` ou `@name`. Auparavant, le texte restait dans la saisie de Codex.
- Le chat continue après `/tui` et `/restart`, et sur cet ordinateur aussi après `/fork`.
- Les messages précédant une grande image restent dans le chat, et un caractère corrompu ne masque plus un message et ne met plus fin à une session ACP.
- Après avoir approuvé une commande, le chat peut de nouveau envoyer à un Claude Code géré via SSH avant la fin de la commande.
- **Copier** et **Citer** prennent le message entier, même quand le chat n’en montre que la fin.
- **Copier le code** copie toutes les lignes d’un diff.
- Les liens avec des noms chinois, japonais ou coréens dans un tableau gardent leur adresse entière.
- Les réponses d’agents ACP ne disparaissent plus à cause de leurs identifiants de message.
- Une question d’OpenCode à laquelle vous avez répondu se ferme même si une autre attend.
- Après `/fork` ou `/background`, un message ne va qu’à la conversation que le chat affiche. Si GladTerm ne peut pas le savoir, le chat s’arrête et garde votre brouillon.
- Une demande d’OpenCode ou d’un agent ACP montre tout ce qu’elle demande avant que vous puissiez l’autoriser.
- La recherche dans **Conversations avec l’IA** trouve aussi les conversations si le projet ou le dossier d’historique est un lien.
- Une réponse à OpenCode qui a échoué peut être donnée à nouveau.
- Fermer la fenêtre des **Conversations avec l’IA** arrête aussi son indexation.

#### Terminal et onglets

- **Clics sur les notifications.** Sous Wayland, un clic sur une notification du bureau amène désormais la fenêtre GladTerm au premier plan. Avant, le bon onglet s’ouvrait, mais la fenêtre restait derrière les autres programmes. Un clic sur une question de GladTerm affiche maintenant la fenêtre qui la pose.
- La fenêtre ne plante plus au premier lancement après un redémarrage de l’ordinateur.
- Une division manquant de place ne fait plus planter la fenêtre.
- **Backspace** efface un caractère entier dans les programmes qui lisent des lignes, comme `cat`. Auparavant, une partie d’un caractère chinois restait dans la saisie.
- La fermeture d’un terminal met aussi fin aux programmes lancés par son programme, même si un outil comme `nohup` a lancé le service.
- Un clic sur une vue ou une entrée de menu qui vient de se fermer ne met plus fin à la fenêtre.
- Les images copiées dans GladTerm peuvent être collées dans d’autres programmes Linux.
- Une touche encore enfoncée après la fermeture d’un menu ou d’un dialogue ne tape plus dans le terminal.
- Une copie tardive ne remplace plus ce que vous avez copié après elle.
- Un agent terminé ne laisse plus au shell son état ni ses modes de clavier.
- **Ctrl+Z** ne fige plus l’onglet de Codex ou d’OpenCode.
- Un dossier de paramètres lent ou inaccessible n’arrête plus tous les terminaux.
- GladTerm ouvre ses fenêtres même quand un dossier de projet enregistré sur le réseau ne répond pas.
- Sous Linux, les terminaux et les fichiers locaux continuent de fonctionner quand un dossier réseau ne répond pas. Quand plus de 64 actions l’attendent, chacune de plus peut encore retarder les terminaux de quelques secondes.
- La fenêtre de recherche s’ouvre sans attendre ses saisies enregistrées.
- Un terminal mis en sourdine reste silencieux dans toutes les fenêtres.
- Le texte à côté de caractères larges et d’images ne perd plus de lettres avec le moteur Alacritty.
- Une image enregistrée de l’historique de défilement montre les soulignements comme la fenêtre et suit le réglage de réduction des animations.
- **Ctrl+C** et d’autres touches refonctionnent dans le shell après la fermeture de Vim.
- Emacs choisit des couleurs lisibles sur un thème sombre et comprend **Alt+Backspace** et **Alt+Enter**.
- `tput init` et `tset` n’effacent plus l’écran.
- `tmux` démarre aussi quand le service de GladTerm a été lancé dans tmux.
- Les programmes peuvent copier du texte et afficher des images iTerm2 même quand les données contiennent des sauts de ligne, comme les écrit la commande `base64`.
- Les images de l’actuel `imgcat` apparaissent. Elles ont la taille demandée par le programme et rétrécissent pour tenir dans la ligne.
- Les marques d’invite et les images restent avec leur texte quand la largeur change, même si une invite commence au milieu d’une ligne. **Ctrl+Shift+Up** trouve aussi les invites d’avant **Ctrl+L**. Un changement de largeur pendant qu’un programme plein écran tourne les fait encore perdre.
- Une image trop grande pour la puce graphique ne masque plus le reste du terminal.
- Les touches à chiffre comme 1️⃣, et sous Windows les drapeaux de l’Angleterre, de l’Écosse et du pays de Galles, apparaissent comme un seul emoji.
- Sous Windows et macOS, les nouvelles fenêtres, les Paramètres et la Recherche s’ouvrent sur l’écran que vous utilisez, et une fenêtre enregistrée revient sur son écran.
- Une toute petite image reste nette quand on l’agrandit, et ses bords ne prennent plus les couleurs d’autres images.
- Un collage de plus de 128 KiB est refusé sans mettre le terminal en pause.
- Les mouvements de la souris ne peuvent plus bloquer le clavier quand un programme cesse de lire.

#### Hôtes distants

- Après un changement de réseau, **F5** reconnecte un onglet et reprend le contrôle. Si vous avez fermé l’onglet, ouvrez sa session avec **Observer** et choisissez **Contrôler**. Cela fonctionne jusqu’à ce que vous quittiez GladTerm. Les deux ordinateurs ont besoin de la nouvelle version.
- Une redirection de port qui échoue ou `ClearAllForwardings yes` dans vos paramètres SSH n’empêche plus la connexion.
- Vous avez une minute pour confirmer une clé SSH ou toucher une clé de sécurité. **Esc** annule.
- Un long collage arrive sur des connexions plus lentes qu’auparavant. Voir les [limites connues](#known-limits) pour les très longs.
- GladTerm peut se reconnecter après que le système a nettoyé son dossier temporaire.
- Si l’hôte refuse quelque chose, GladTerm donne la raison au lieu de signaler un échec de connexion.

#### Fichiers et Éditeur

- Se déplacer vers la gauche au-delà d’un emoji composé ne fait plus planter la fenêtre.
- **Ctrl+S** pendant que vous dessinez encore sur une image enregistre aussi le trait.
- La fermeture d’une image interroge sur un recadrage ou une taille pas encore appliqués.
- Avec un fichier dans deux Éditeurs, une modification dans l’un ne perturbe plus le texte que vous composez dans l’autre.
- Deux fenêtres d’un même ordinateur ne peuvent plus enregistrer le même fichier sur NFS au même instant et perdre une version.
- Les fichiers peuvent être enregistrés sur des lecteurs réseau sans verrous de fichiers.
- Changer seulement la casse d’un nom fonctionne sur les disques qui l’ignorent.
- Sous Linux, les longues lignes en arabe, en hébreu ou en persan affichent tout leur texte lorsqu’elles passent à la ligne.
- Un lien dans une archive ne peut plus remplacer un autre fichier extrait avant lui.
- Les dossiers copiés conservent leurs autorisations. La copie d’un journal qui grossit encore se termine.
- **Couper** garde le texte si le presse-papiers ne le prend pas.
- Le Contrôle de version ne manque plus les fichiers enregistrés pendant qu’il était occupé.
- La recherche fonctionne dans les dossiers sur les noyaux Linux antérieurs à 5.8.
- Fichiers affiche de nouveau un dossier quand il réapparaît, par exemple après un changement de branche.
- L’aperçu d’un fichier Markdown affiche de lui-même une nouvelle image placée à côté du fichier. Les autres images nouvelles ou modifiées apparaissent tant que leur dossier est ouvert dans Fichiers.
- **Haut** et **Bas** conservent la colonne en passant par des lignes plus courtes.
- Zoomer avec **Ctrl** et un pavé tactile ne saute plus à la taille la plus grande ou la plus petite.
- Une Live Photo garde son bouton vidéo quand vous changez d’onglet pendant son chargement.
- L’Éditeur ne manque plus un changement enregistré pendant qu’il charge encore le fichier.
- Davantage de dessins SVG, comme ceux d’Illustrator, s’ouvrent comme images dans l’Éditeur.
- Vous pouvez déposer dans l’Éditeur un fichier d’un dossier lié.
- Fichiers peut refermer un dossier qu’il ne peut pas lire, et indique quand un dossier ne contient que des éléments masqués.
- Les fichiers ZIP avec d’anciens noms chinois, japonais ou coréens affichent et extraient des noms lisibles sous Linux et macOS. Quelques noms courts peuvent encore être mal devinés.
- Les listes de sommes de contrôle de Windows PowerShell peuvent être lues. Les fichiers qui cachent leur taille, comme `/proc/version`, n’obtiennent plus une somme fausse.
- Commits et Arbre de travail indiquent quand un sous-module pointe vers un autre commit.
- Git ouvre les dépôts d’autres comptes que vous avez ajoutés à `safe.directory`. Cela nécessite Git 2.38 ou une version ultérieure.
- Dans un clone partiel, le changement de branche ne supprime plus de fichiers s’il manque des contenus. GladTerm refuse avant de modifier quoi que ce soit.
- Les fichiers texte dans Git LFS ne paraissent plus entièrement modifiés.
- Si le chargement de la suite de l’historique Git échoue, la liste reste. Les fusions affichent leur patch quelle que soit la valeur de `log.diffMerges`.
- Git remarque les modifications non enregistrées aussi dans les fichiers que vous avez ouverts par un lien.
- Si l’extraction d’une archive échoue à la fin, les fichiers d’autres programmes restent.

#### Paramètres

- La réinitialisation des dernières recherches conserve le regroupement de Sessions.
- Une couleur ou une police modifiée en JSON depuis **À propos et mises à jour** n’est plus perdue à l’enregistrement.
- Les thèmes de couleurs qui sont des liens symboliques apparaissent dans la liste.
- Chaque fenêtre ouverte prend les nouvelles couleurs et polices immédiatement.
- Les thèmes de VS Code, JetBrains et Sublime Text conservent davantage de leurs couleurs.
- **Extensions** et **Hôtes** montrent les changements faits en dehors des Paramètres.
- Si un dossier ne peut pas recevoir d’index de recherche, le message donne la vraie raison.
- Les longs textes restent dans leurs dialogues, et les textes raccourcis s’affichent en entier dans une infobulle.

#### Ligne de commande et extensions

- `gladterm terminal get` et `terminal list` conservent le titre qu’un programme a défini.
- `gladterm terminal read --wrapped` ne saute plus le reste d’une longue ligne.
- `gladterm terminal run` remarque un texte inachevé à l’invite même quand le curseur est à son début.
- `gladterm search terminals` et `gladterm search files` avec `--context` ne renvoient plus un résultat vide quand il y a beaucoup de correspondances.
- Une limite de temps incorrecte est refusée avant l’exécution d’une commande, pas après.
- Une erreur d’extension ou de script tient en une courte ligne qui nomme ce qui a échoué.
- Si une extension ne peut pas être entièrement supprimée, la version installée reste ou le message nomme le dossier restant.

#### Windows

- L’historique d’un terminal reste complet quand la fenêtre change de taille.
- Les lettres tapées avec AltGr, comme `@`, `ą` ou `ś`, arrivent dans le terminal et dans chaque champ de texte au lieu de lancer un raccourci. Cela n’a pas encore été essayé sur un vrai ordinateur.
- Les agents sont reconnus que leur nom de programme soit en majuscules ou en minuscules, comme `PI.EXE`.
- Le chat avec Claude Code fonctionne sans Git for Windows, même si le chemin contient une espace ou des caractères comme `陈`.
- Pi installé par npm revient à sa conversation après un redémarrage.
- Les chemins avec `\` dans les arguments d’un agent restent tels que vous les avez saisis dans les Paramètres.
- **Ctrl+Shift+S** et d’autres touches d’actions que Windows n’a pas sont libres pour vos propres raccourcis.
- `gladterm terminal signal` signale s’il n’a pas pu mettre fin au programme.
- Une commande `gladterm` en attente ne reste plus bloquée après la fermeture du service ou de la fenêtre.
- Un programme relatif comme `.\tool.exe` démarre depuis le dossier du nouveau terminal.

#### macOS

- Les agents qui tournent dans le Python de python.org ou de Homebrew ont désormais un nom et un état.
- Chaque cran de la molette fait défiler le terminal, même quand vous la tournez lentement.

#### Linux

- La désinstallation avec le script d’installation ne supprime que les fichiers qu’un installateur a placés. Elle peut être relancée après une interruption.

#### Application pour téléphone

Les paquets ne contiennent pas d’application pour téléphone. Si vous la compilez vous-même, recompilez-la avec cette version.

- Une ligne restée sans réponse reste en **Envoi incertain** et n’est jamais renvoyée d’elle-même.
- Les brouillons restent si la connexion se perd pendant que l’application est ouverte.

## Limites connues

- **Les terminaux ne vivent qu’aussi longtemps que le service.** Le redémarrage de l’ordinateur ou du service y met fin et leur historique est perdu. Les documents non enregistrés et les brouillons du chat ne sont pas restaurés après un plantage.
- **Les extensions dans des dossiers sont expérimentales.** L’interface peut changer à chaque version. Elles n’ont pas été essayées sous macOS ni Windows.
- **N’ouvrez pas deux fois la conversation d’un agent.** Deux programmes peuvent l’endommager. GladTerm le vérifie et vous interroge s’il ne peut pas le savoir.
- **L’état de certains agents est deviné d’après l’écran.** Amp, Cursor, Devin, Droid et Kiro n’ont pas été testés après connexion.
- **Les questions d’autorisation pour les agents évitent les erreurs.** Elles n’arrêtent pas un programme hostile exécuté sous votre utilisateur, ni un agent à qui l’on a dit de les contourner. Utilisez un bac à sable pour cela.
- **Pas encore d’audit de sécurité indépendant.**
- **N’ouvrez que des dossiers de confiance.** Fichiers et Git y exécutent Git.
- **Un hôte distant nécessite Linux ou macOS.** N’utilisez pas d’hôtes distants sur un ordinateur Windows que d’autres utilisent en même temps.
- **Les lecteurs d’écran** ont été vérifiés par des tests automatiques, et non par une personne qui en utilise un.
- **Les commandes et les options** peuvent encore changer pendant la bêta.
- **macOS** est un aperçu précoce et non notarié. macOS bloque le premier lancement tant que vous ne l’autorisez pas. Il a été très peu testé sur de vrais Mac.
- **Windows** est un aperçu précoce et non signé, SmartScreen affiche donc un avertissement. Il a été très peu testé sur de vrais ordinateurs.
- **Les emojis de plusieurs caractères,** comme les familles, peuvent laisser un vide après eux.
- **Demandes avant une déconnexion.** Ce que font GNOME et KDE est déduit de la lecture de leur code source. Personne ne l’a encore essayé à la main. Sur les autres bureaux, et dans KDE Plasma sous X11, enregistrez d’abord votre travail.
- **Texte hébreu et arabe renvoyé à la ligne.** L’ordre des lignes, le curseur et la sélection ne sont pas encore corrects. Le texte lui-même, la copie et la recherche ne sont pas touchés.
- **Un très long collage sur une liaison lente** peut mettre fin à la connexion.
- **Très nombreuses conversations enregistrées.** Avec bien plus de 10 GB, la recherche d’un texte rare peut prendre des minutes, car l’index contient environ 512 MB.
- **L’enregistrement d’une image du terminal sous un nom existant** peut être refusé sur macOS 15 et les versions suivantes. Choisissez un autre nom.
- **Images dans le chat.** Le chat n’en affiche aucune pour les conversations distantes. Si GladTerm a lancé Claude Code, il omet les images de vos propres messages.
- Installez les programmes d’agents séparément. Les paquets ne contiennent pas d’application pour téléphone.
- **Programmes inclus.** Les paquets contiennent [FFmpeg 8.0.4](https://github.com/FFmpeg/FFmpeg/commit/254f19d922331abe208bd4f0b7df0fb0d493fd4a) et [7-Zip 26.06](https://github.com/ip7z/7zip/commit/d3296e39e1f1f92c7b41c0c3848e65640428d42d). Les liens mènent au code source de ces versions exactes. [NOTICE.md](../NOTICE.md) donne les licences et la manière dont FFmpeg a été compilé.
