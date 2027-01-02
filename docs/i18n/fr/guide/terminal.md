# Terminal et clavier

[Guide](README.md) · [Toutes les actions de bureau](../actions.md) · [Onglets et volets](workspace.md)

Un shell démarre dans le **Terminal**. Lorsque GladTerm propose une deuxième vue, la barre de titre affiche **Chat** à gauche et **Terminal** à droite. Sélectionnez **Terminal** pour travailler directement avec le programme.

Dans la fenêtre native, les programmes peuvent demander un curseur en bloc, souligné ou en barre verticale, fixe ou clignotant, avec DECSCUSR. Ils peuvent aussi activer ou désactiver son clignotement avec le mode privé 12. **Toujours faire clignoter le curseur** dans les paramètres du terminal prime sur la demande d’un programme de curseur fixe. Les volets sans focus affichent un contour.

La grille dessine des soulignements simples, doubles, ondulés, pointillés et tiretés. Une syllabe ou un émoji peut occuper plusieurs cellules. Si les cellules partagent le même style, la syllabe ou l’émoji est sélectionné dans son ensemble.

La grille dessine elle-même les lignes, cadres, blocs, nuances, motifs braille, segments d’invite et symboles de branches Git, afin qu’ils se rejoignent sans espace à toute taille de police et à toute échelle. La ligne d’état sous le message du chat fait de même.

Le service conserve l’historique de défilement en mémoire et supprime les lignes les plus anciennes lorsque la limite est atteinte. Le shell conserve séparément son propre historique de commandes.

## Trouver une commande

Cliquez sur le logo GladTerm en haut à gauche pour ouvrir les **Paramètres**. Sélectionnez **Hôtes** pour vous connecter à un autre ordinateur. Choisissez **Basculer en plein écran** dans la palette de commandes pour passer en plein écran.

Cliquez sur **+** pour démarrer un shell. Survolez **+** pour les programmes ou **Nouveau volet** pour les outils afin de [choisir un onglet, un volet ou une fenêtre](workspace.md#launch-a-tab-or-split). Survolez la loupe et choisissez **Commandes** pour ouvrir la palette de commandes. C’est une section de la [fenêtre de recherche](#scroll-and-find). Les programmes continuent de s’exécuter derrière une boîte de dialogue ouverte. Dans une boîte de dialogue, **Tab**, **Shift+Tab** et les touches fléchées permettent de passer d’un bouton à l’autre, un anneau identifie celui qu’actionne **Entrée** et **Esc** annule. Dans un terminal, **Tab** et **Shift+Tab** sont toujours transmis au programme.

- **Ctrl+Shift+P** ouvre la palette de commandes. Recherchez par titre, identifiant d’action ou raccourci affiché. Essayez `pane.balance` dans un onglet divisé en volets, sélectionnez la ligne et appuyez sur **Entrée**. La fenêtre de recherche se ferme et la commande s’exécute dans l’onglet actif.
- **Ctrl+Alt+K** ouvre l’[éditeur de raccourcis](configuration.md#keyboard-shortcuts).
- **Ctrl+Alt+H** ouvre l’aide. Ce guide indique les raccourcis par défaut sous Linux. Un environnement de bureau peut intercepter un raccourci avant qu’il parvienne à GladTerm.

## Sélectionner, copier et coller

Faites glisser le pointeur d’un bord d’un caractère à l’autre pour sélectionner uniquement ce dernier. La sélection s’aligne sur la limite de cellule la plus proche et préserve l’intégrité des caractères larges. Double-cliquez sur un mot ou cliquez trois fois sur une ligne logique visible, retours automatiques compris. Pour sélectionner au-delà de l’écran, cliquez au début, faites défiler jusqu’à l’autre extrémité et utilisez **Shift+click**. Vous pouvez aussi maintenir le bouton gauche enfoncé et actionner la molette pendant le déplacement. Relâchez pour terminer. Un nouveau clic lance une nouvelle sélection. Le redimensionnement, les changements apportés aux lignes sélectionnées ou la perte de l’historique conservé peuvent invalider la sélection. Maintenez **Shift** pour sélectionner ou effectuer un clic droit lorsqu’une application de terminal a capturé la souris.

**Paramètres → Terminal** comporte deux options indépendantes, désactivées par défaut. **Coller avec Ctrl+V** utilise les mêmes vérifications du presse-papiers que **Ctrl+Shift+V**. Si le presse-papiers ne contient qu’une image, le programme reçoit Ctrl+V, pour que Claude Code puisse la joindre. **Copier le texte sélectionné avec Ctrl+C** copie une sélection ou transmet sinon Ctrl+C au programme. Désélectionnez le texte avant d’interrompre une commande en cours. Laissez Ctrl+V désactivé si vous l’utilisez pour une saisie littérale dans un shell ou la sélection de blocs dans Vim.

Les programmes du volet qui a le focus peuvent copier du texte avec OSC 52, par exemple lorsque vous sélectionnez du texte dans Claude Code. Vim, Neovim et tmux nécessitent leur propre option OSC 52. Cela fonctionne aussi par SSH, ne nécessite aucun utilitaire tel que `wl-copy` et accepte jusqu’à environ 768 KiB. GladTerm ignore les requêtes des autres volets, des fenêtres inactives et des sessions que vous regardez seulement. Une fenêtre qui redevient active dans les deux secondes accepte encore la requête, car un outil tel que `wl-copy` peut prendre le focus un instant. Les programmes ne peuvent jamais lire le presse-papiers. Pour désactiver cette fonctionnalité, décochez **Paramètres → Terminal → Autoriser les programmes à copier dans le presse-papiers**. Un service de sessions lancé avant une mise à niveau doit d’abord être [redémarré](../linux-release.md#switch-the-daemon).

Les programmes qui capturent la souris peuvent recevoir des événements verticaux et horizontaux de la molette. GladTerm prend en charge les anciennes coordonnées de cellules et les [formats de coordonnées étendus de xterm](https://invisible-island.net/xterm/ctlseqs/ctlseqs.html#h3-Extended-coordinates) UTF-8 (1005), SGR (1006) et SGR pixels (1016). Les pixels se rapportent aux cellules de 9 par 19, taille communiquée aux programmes qui la demandent. Cette taille est identique à toute taille de police et à toute échelle, dans les volets comme par SSH. Un programme utilisant SGR reçoit un événement de relâchement distinct pour chaque bouton enfoncé. Maintenez **Shift** pendant le défilement pour consulter plutôt l’historique local.

| Dans la grille du terminal | Action |
|---|---|
| Ctrl+Shift+C ou Ctrl+Insert | Copie la sélection. Ctrl+C seul est transmis au programme par défaut. |
| Ctrl+Shift+V | Colle le presse-papiers |
| Shift+Insert ou clic du milieu | Colle la sélection primaire de Linux. Un programme utilisant la souris peut recevoir le clic lui-même. |
| Clic droit | Ouvre le menu du terminal par défaut. Si **Paramètres → Terminal → Clic droit pour copier ou coller** est activé, copie le texte sélectionné et le désélectionne, ou colle si rien n’est sélectionné. |
| Shift+right-click | Ouvre le menu du terminal même lorsqu’un programme capture la souris. |
| Ctrl+click sur un emplacement source | Ouvre `src/main.rs:12:4` ou `/path/file#L12` dans l’éditeur. Les chemins relatifs utilisent le répertoire de travail du processus local au premier plan au moment du clic. Sous Windows, un chemin situé sur un autre ordinateur, comme `\\server\share\main.rs:12` ou un chemin sur un lecteur réseau connecté, ne s’ouvre que si ce répertoire est sur le même partage ou lecteur. Dans un terminal SSH, le fichier [s’ouvre dans Fichiers sur l’hôte](remote.md#look-at-files-on-the-host) et jamais sur cet ordinateur. Une adresse `file://` de cet ordinateur fonctionne de la même façon, même sans numéro de ligne et comme cible d’un lien OSC 8, par exemple ceux de `ls --hyperlink`. Si elle désigne un dossier, il s’ouvre dans Fichiers. Les sockets explicites et les programmes capturant la souris conservent leur propre comportement. |
| Ctrl+= ou Ctrl++ / Ctrl+- / Ctrl+0 | Agrandit, réduit ou réinitialise la police de la grille de ce volet |

Relâcher le pointeur après une sélection écrit aussi celle-ci dans la sélection Linux PRIMARY. D’autres applications peuvent la lire. Les deux modes de collage rejettent les caractères de contrôle. Les retours à la ligne et les tabulations nécessitent que le programme active le mode de collage encadré (bracketed paste). Si le collage est bloqué, supprimez tout retour à la ligne final ou collez une ligne à la fois. GladTerm n’ajoute pas de touche Entrée. Un programme interactif peut néanmoins réagir à un seul caractère.

## Utiliser un lecteur d’écran

GladTerm décrit sa fenêtre à Orca sous Linux, à VoiceOver sous macOS et à NVDA ou Narrateur sous Windows. Rien n’est à activer. Cette description n’existe que pendant l’exécution d’un tel programme.

- Le terminal fournit les lignes visibles, le curseur et la sélection. Les nouvelles sorties sont lues lorsque le flux s’interrompt. Pendant un flux prolongé, le texte s’actualise toutes les cinq secondes et seul le dernier écran est pris en compte.
- Sous Linux et macOS, tant qu’un programme lit un mot de passe sans l’afficher, le terminal devient un champ de mot de passe sans texte. Cela inclut le texte au-dessus de l’invite. Le texte revient après **Entrée**.
- Les programmes plein écran comme Vim donnent accès à leur texte pour consultation. Sous macOS et Windows, leurs changements ne sont pas lus à voix haute.
- Dans le chat, chaque message apparaît sous un titre portant le nom de son auteur. Une réponse est lue une fois terminée, dans la limite de 1 000 caractères. Les demandes d’autorisation sont lues immédiatement. Les appels d’outils ne sont pas lus à voix haute.
- Lorsque vous choisissez une réponse au clavier, pour une demande d’un agent concernant GladTerm, avant un collage ou dans un [formulaire du chat](../agents.md#answer-questions-and-permission-requests-in-chat), la réponse sélectionnée est lue. Un choix qui autorise davantage que cette seule demande annonce aussi « Avertissement ».
- Dans une conversation avec l’IA enregistrée, les touches fléchées lisent les messages l’un après l’autre.
- Dans Fichiers, Git, les listes de Recherche et Paramètres et les menus, les touches fléchées lisent la ligne qu’elles sélectionnent, même si un champ de texte au-dessus garde le focus clavier.
- Les listes, les menus et l’arborescence de Fichiers indiquent la position d’une ligne et le nombre de lignes.
- L’éditeur hexadécimal propose chaque rangée d’octets, et les touches fléchées lisent l’octet sélectionné. L’aperçu d’un fichier Markdown propose ses titres et son texte. Les liens de ce texte nécessitent la souris.
- Les questions, les erreurs et les avis sont lus une fois à leur apparition. Un dialogue propose tout son texte. La question d’un agent destinée à GladTerm nomme le raccourci qui y déplace le clavier.
- Les onglets et volets invisibles ne fournissent rien. Une fenêtre n’annonce rien pendant que vous êtes dans une autre. Une question qui y attend est lue à votre retour. Les avis et les erreurs apparus pendant votre absence sont alors lus aussi.
- Un onglet indique si son agent travaille, vous attend, a échoué ou a terminé.

GladTerm ne peut pas détecter une invite de mot de passe sous Windows, à l’intérieur de SSH, de tmux ou d’un programme qui lit les touches individuellement, comme `sudo` lorsqu’il affiche des astérisques. GladTerm ne communique aucun caractère que le programme n’affiche pas, mais le texte autour de l’invite reste lisible. Un lecteur d’écran qui prononce lui-même les touches, comme NVDA ou VoiceOver, peut toujours prononcer ce que vous y tapez. Désactivez d’abord son écho clavier. Un service de sessions datant d’avant une mise à niveau ne signale aucune saisie masquée tant que vous ne l’avez pas [redémarré](../linux-release.md#switch-the-daemon).

## Enregistrer une capture d’écran

Survolez la clé à droite des onglets ou cliquez dessus, puis pointez sur **Capture d’écran**. Appuyez sur **Ctrl+Shift+J** pour ouvrir le même menu depuis le clavier. Les touches fléchées permettent de s’y déplacer, **→** ou **Entrée** ouvre un sous-menu, **←** revient en arrière et **Esc** ferme un niveau à la fois.

- **Sélectionner une zone** (**Ctrl+Shift+S**) ouvre la boîte de dialogue de capture d’écran de votre bureau, où vous choisissez n’importe quelle partie de n’importe quel écran. GladTerm déplace le résultat dans votre dossier de captures d’écran, de sorte que la copie enregistrée dans leur propre dossier par des bureaux comme GNOME disparaît. L’annulation n’enregistre rien. Sous Linux, cela nécessite `xdg-desktop-portal` avec un backend adapté à votre bureau. Sous Windows, appuyez plutôt sur **Win+Shift+S**.
- **Tout le contenu** répertorie toutes les vues ouvertes capables d’enregistrer la totalité de leur contenu, à commencer par la vue actuelle. Un terminal inclut la ligne conservée la plus ancienne jusqu’à l’écran en direct, soit jusqu’à 4 000 lignes d’historique plus l’écran. Un onglet en arrière-plan est enregistré sans y basculer. Si la sortie change pendant l’exportation, attendez la fin de la commande et réessayez. Un programme plein écran utilisant l’écran alternatif dispose de sa propre grille sans l’historique du shell.
- **Capture d’écran défilante** est expérimentale. Elle [assemble une page de n’importe quelle application](#join-a-long-page-with-scroll-select) pendant que vous faites défiler son contenu.

Associez un raccourci à **Capturer la vue entière** (`screenshot.all`) dans Raccourcis clavier pour enregistrer directement la vue actuelle.

Les images vont dans le dossier local **Pictures/GladTerm**. Choisissez-en un autre sous **Paramètres → Outils et notifications → Dossier des captures d’écran**. Une notification en haut à droite affiche le chemin pendant dix secondes, avec **Ouvrir**, **Copier l’image**, **Copier le chemin** et **Ouvrir le dossier parent**. **Ouvrir** affiche l’image dans l’éditeur, où le crayon en dessous permet de [la recadrer et de l’annoter](workspace.md#edit-a-picture). Les images de plus de 8 192 pixels de hauteur ou de largeur, de plus de 32 MiB sur disque ou de plus de 128 MiB en mémoire sont trop grandes pour l’éditeur et s’ouvrent dans l’application par défaut. La notification ne prend jamais le focus clavier. Si l’enregistrement échoue, elle en explique la raison et reste visible jusqu’à sa fermeture. Les images des terminaux, des fichiers et des différences sont aussi nettes que leur fenêtre : avec une échelle d’affichage de 200 %, elles ont deux fois plus de pixels dans chaque direction. Au-delà de 160 millions de pixels, GladTerm utilise une échelle inférieure, jusqu’à 100 %. L’image d’un terminal ne contient que la grille, sans les onglets, la sélection ni le curseur clignotant. Vérifiez que l’image ne contient pas de données privées avant de la partager.

L’exportation de l’historique de défilement nécessite un service de sessions prenant en charge les captures d’écran. Après une mise à niveau, [redémarrez le service](README.md#restart-after-an-update). D’ici là, la notification indique que le service de sessions est trop ancien. **Sélectionner une zone** fonctionne avec n’importe quel service.

### Enregistrer un fichier entier ou une vue des différences

**Tout le contenu** répertorie également les fichiers texte et les différences Git ouverts et enregistre chacun sous forme d’une seule grande image verticale.

- **Éditeur** enregistre le texte complet, y compris les modifications non enregistrées et les lignes repliées, avec les numéros de ligne, les marques Git et le thème et la police actuels. Le retour automatique à la ligne se comporte comme dans le volet. Si **Retour à la ligne automatique** est désactivé, l’image s’élargit jusqu’à 2 400 pixels de texte et ne scinde que les lignes plus longues. Si vous sélectionnez du texte, seules les lignes sélectionnées sont enregistrées, dans leur intégralité.
- **Git** enregistre les différences ouvertes, en vue unifiée ou côte à côte. Si la vue n’affiche qu’une partie des différences, une note apparaît à la fin.

Une image d’un fichier ou de différences contient au maximum 10 000 lignes et 160 millions de pixels. Au-delà, sélectionnez moins de lignes ou ouvrez les différences d’un seul fichier. Les vues hexadécimales, les archives, les images, les fichiers de plus de 64 MiB, l’arborescence des fichiers, l’historique des commits et la liste du contrôle de version ne peuvent pas être enregistrés de cette manière.

### Assembler une longue page avec Capture d’écran défilante

**Capture d’écran défilante** crée une seule grande image verticale de tout contenu défilant, dans n’importe quelle application. Cette fonctionnalité expérimentale nécessite Linux.

1. Dans l’application, rendez-vous à l’endroit où l’image doit commencer. Choisissez **Outils → Capture d’écran → Capture d’écran défilante**, puis sélectionnez la fenêtre ou l’écran dans la boîte de dialogue du bureau. Préférez la fenêtre : aucune autre fenêtre ne peut la recouvrir dans l’image.
2. Faites glisser le pointeur sur la partie qui défile, en excluant les barres latérales et les barres d’outils. Sans zone délimitée, **Entrée** capture le tout. **Esc** annule. Si GladTerm recouvre l’application sur un écran partagé, choisissez **Reprendre dans 3 secondes** et ramenez l’application au premier plan.
3. Faites lentement défiler l’application vers le bas. Revenez ensuite et appuyez sur le bouton rouge **Arrêter**, qui remplace la clé.

GladTerm enregistre l’image dans le [dossier des captures d’écran](#save-a-screenshot). Il n’assemble deux images que lorsque leur chevauchement laisse une seule correspondance claire. Faites défiler de moins de la moitié de la hauteur délimitée à la fois. Après un saut plus important, remontez jusqu’à ce que les lignes précédentes redeviennent visibles, puis poursuivez. Si la fin n’a pas tenu, la notification indique qu’il peut manquer du contenu. Une longue succession de lignes identiques ne donne pas non plus de correspondance claire et est omise. Les barres qui restent en place apparaissent une seule fois. L’image s’arrête à 30 000 pixels.

Votre environnement de bureau demande chaque fois une autorisation et indique que l’écran est partagé jusqu’à l’arrêt. GladTerm ne mémorise aucune autorisation, masque le pointeur et n’envoie aucune entrée à l’application. Les images restent sur cet ordinateur.

Le bureau nécessite le portail ScreenCast et PipeWire. Sous Debian et Ubuntu, installez `gstreamer1.0-tools`, `gstreamer1.0-pipewire`, `gstreamer1.0-plugins-base` et `gstreamer1.0-plugins-good`. GladTerm indique le nom de tout paquet manquant. Dans une session X11, la fonctionnalité ne fonctionne que si le bureau fournit le même portail. Beaucoup ne le font pas.

## Choisir une couleur

Choisissez **Choisir une couleur** dans le menu Outils, puis cliquez sur n’importe quel point de vos écrans. GladTerm copie la couleur sous la forme `#rrggbb` et l’affiche dans une notification. Cela utilise le même service de bureau que **Sélectionner une zone** et n’est pas disponible sous Windows.

## Défiler et rechercher

Associez des raccourcis à `scroll.line_up` et `scroll.line_down` dans Raccourcis clavier pour vous déplacer ligne par ligne. Sur l’écran normal, utilisez la molette, **Shift+PageUp** ou **Shift+PageDown**. **Shift+Home** accède à la ligne conservée la plus ancienne et **Shift+End** revient à la sortie en direct. La saisie ramène également à la sortie en direct. **Ctrl+Shift+Up** et **Ctrl+Shift+Down** passent à l’invite précédente et suivante. Les nouveaux onglets Bash et Zsh [marquent leurs invites](../startup.md#marks-of-prompts-and-commands). Ces deux raccourcis ne figurent pas dans Raccourcis clavier et ne peuvent pas être modifiés. Les programmes plein écran utilisant l’écran alternatif reçoivent eux-mêmes les touches de défilement.

Cliquez sur la loupe ou appuyez sur **Ctrl+Shift+F** ou **Ctrl+Alt+P** pour rechercher. La recherche s’ouvre dans sa propre fenêtre, une par fenêtre principale. Déplacez-la sur le côté pour garder les terminaux visibles. Réduire la fenêtre principale ne la ferme pas. Survolez la loupe pour choisir directement une section. Dans la fenêtre de recherche, **Ctrl+Tab** parcourt **Terminal**, [Fichier](workspace.md#search-a-project), [Conversations avec l’IA](../agents.md#search-saved-conversations), **Commandes** et **Aide**. Le texte saisi pour la recherche reste affiché lorsque vous passez de l’une des trois premières sections à une autre. Le **×** d’un champ l’efface, et **Ctrl+Z** rétablit le texte.

Saisissez du texte provenant de la sortie du terminal, un titre d’onglet ou un numéro de PTY. **Ctrl+Shift+F** commence par le terminal actuel. [Cochez d’autres sessions](#choose-sessions) pour les inclure dans la recherche. Tant que **Terminal** est ouvert, les terminaux mettent en évidence chaque correspondance sur leur écran et la correspondance sélectionnée se distingue.

1. Appuyez sur **Ctrl+Shift+F** dans le terminal et tapez une requête littérale. Tant que la fenêtre de recherche est ouverte, appuyez sur ce raccourci dans un autre terminal pour y rechercher le même texte. Les sessions déjà cochées le restent.
2. Les majuscules et minuscules correspondent entre elles. Basculez **Respecter la casse** avec **Alt+C** et **Regex** avec **Alt+R**. Essayez par exemple `error|warning` avec Regex activé.
3. Utilisez **↑** ou **↓** pour sélectionner une ligne. Chaque ligne logique apparaît une seule fois, avec toutes les correspondances visibles en surbrillance. **F3** et **Shift+F3** parcourent les correspondances individuelles, y compris le texte répété dans une même ligne. **Entrée**, **F3**, **Shift+F3** et un clic ramènent le terminal au premier plan et le font défiler jusqu’à la ligne physique où la correspondance commence, même sur une ligne renvoyée automatiquement à la ligne. La fenêtre de recherche reste ouverte.
4. **Copier la ligne** ou **Ctrl+C** copie toute la ligne. Tant que du texte est sélectionné dans le champ de recherche et que vous n’êtes pas passé à une correspondance, **Ctrl+C** copie ce texte. **Ctrl+Shift+C** copie toujours la ligne. Un observateur peut rechercher et copier, mais pas faire défiler. **Esc** ferme la fenêtre, supprime les surbrillances et revient au terminal.
5. Les résultats restent fixes à mesure que de nouvelles sorties arrivent. Si l’écran a changé ou si un déplacement vers une correspondance est refusé, utilisez **F5** pour prendre un nouvel instantané avec la même requête et les mêmes options.

La recherche dans le terminal lit chaque écran sélectionné et son historique conservé. Le service conserve au maximum 4 000 lignes d’historique et limite chaque instantané à 4 MiB. Les trames écrasées d’une interface textuelle (TUI) et les fichiers journaux externes sont exclus de la recherche. Dans le chat, **Ctrl+Shift+F** recherche dans [la conversation actuelle](../agents.md#long-conversations-and-search), vos messages et les réponses. Pour rechercher dans la grille sous-jacente depuis le chat, appuyez sur **Ctrl+Alt+P**.

Pour abandonner les lignes précédentes, revenez au **Terminal**, appuyez sur **Ctrl+Shift+P**, recherchez **Effacer l’historique du terminal** et appuyez sur **Entrée**. Cette action supprime immédiatement les lignes conservées de la session pour tous les observateurs et ramène la zone visible à l’écran en direct. L’écran actuel, l’historique des commandes du shell, les événements du chat et les copies déjà effectuées dans la recherche ou le presse-papiers restent intacts. L’action n’envoie aucune frappe au programme en cours. Vous devez avoir le contrôle de la session et utiliser l’écran normal. Vous pouvez associer un raccourci à `terminal.clear_scrollback` dans Raccourcis clavier.

### Ce que la recherche mémorise

Chaque section s’ouvre avec le texte, les options et le dossier que vous y avez utilisés en dernier, même après un redémarrage. L’ancien texte est sélectionné, de sorte que la frappe le remplace. **Commandes** démarre toujours sans texte. **Terminal** mémorise si vous avez recherché dans le terminal actuel ou dans toutes les sessions (**Tous**), mais aucune autre sélection. Si une session suivie par **Fichier** ou **Conversations avec l’IA** s’est terminée, ces sections suivent plutôt le terminal actif.

Certaines recherches définissent leur propre portée, comme **Ctrl+Shift+F**, **Conversations associées** et `gladterm search window` avec une requête. Elles ne changent pas la portée mémorisée tant que vous ne modifiez rien. Pour tout effacer, appuyez sur **Réinitialiser** (**Alt+R**) sous **Paramètres → Rechercher**.

Si **Fichier** ou **Conversations avec l’IA** ne trouve rien alors que des filtres sont actifs, ceux-ci sont indiqués. Choisissez **Effacer les filtres** ou appuyez sur **Alt+F**.

La recherche conserve ces éléments dans le fichier non chiffré `~/.local/state/gladterm/search.json`, que seul votre compte peut lire. Les textes de plus de 4 KiB ne sont pas conservés.

### Choisir des sessions

Cliquez sur le bouton sous la requête ou appuyez sur **Alt+Down** pour répertorier toutes les sessions de cette fenêtre et les autres sessions utilisant les mêmes services. Le terminal actif porte la mention **(Actuel)** et c’est initialement le seul coché, à moins que **Ctrl+Alt+P** n’ouvre la recherche après une dernière recherche dans **Tous**. Chaque coche s’applique immédiatement, et le bouton affiche le nom, le nombre de sessions ou **Tous**.

- La case **Tous** en haut est remplie lorsque toutes les sessions sont cochées. Cliquez dessus ou appuyez sur **Alt+A** pour les cocher ou les décocher toutes.
- Dans la liste ouverte, déplacez-vous avec **↑** et **↓**, cochez ou décochez avec **Espace** et fermez avec **Esc**.
- Les coches appartiennent aux sessions. Changer d’onglet ne déplace que la mention **(Actuel)**.
- Avec **Tous**, les résultats incluent également les titres des volets d’outils, et les sessions qui démarrent plus tard sont aussi cochées.

Lorsque plusieurs sessions sont cochées, chaque résultat indique sa source. Appuyez sur **Entrée** sur un onglet ou un volet pour lui donner le focus. Il est possible de rechercher et de copier dans les sessions d’autres fenêtres ou dans les sessions détachées, mais pas d’y défiler. La recherche n’attache jamais une session ni n’en prend le contrôle. Si certaines sessions sont indisponibles, survolez le nombre pour en savoir plus. Utilisez **F5** pour réessayer ou actualiser la sortie modifiée.

La recherche du terminal lit la grille originale et les sorties conservées. Le texte masqué par un hook d’affichage du chat peut encore y apparaître.

## Afficher des images

Les programmes peuvent afficher des images entre le texte d’un terminal. Aucun réglage n’est nécessaire.

- **SIXEL** fonctionne avec des programmes comme `img2sixel`, `chafa` et `gnuplot`. Une image est liée aux lignes qu’elle occupe. Elle défile avec elles, et le texte ultérieur remplace ce qu’elle recouvre. Une fenêtre plus étroite la coupe au bord.
- **Kitty graphics** fonctionne avec les transferts directs en RVB, RGBA et PNG. Les images peuvent comporter plusieurs trames d’animation. Seules les images visibles bougent, et aucune ne bouge si le système demande une réduction des animations.
- **Unicode placeholders** permet aux images Kitty de fonctionner à l’intérieur de tmux. Autorisez-les avec `set -g allow-passthrough on` dans tmux.
- Les images en ligne **iTerm2** fonctionnent au format PNG, y compris celles de l’`imgcat` actuel.

### Images dans Claude Code

En [rendu plein écran](https://code.claude.com/docs/en/fullscreen), Claude Code 2.1.346 et les versions suivantes affichent de petites vignettes pour les images que vous collez ou qu’il lit. Cliquez sur l’une d’elles pour l’agrandir. Claude Code n’active cela de lui-même que dans les terminaux qu’il connaît par leur nom. GladTerm définit donc deux [variables documentées](https://code.claude.com/docs/en/env-vars) pour Claude Code et aucun autre programme, sauf si vous les avez déjà définies : `CLAUDE_CODE_IMAGE_THUMBNAILS=1` et `CLAUDE_CODE_FORCE_TERMINAL_IMAGES=1`. La seconde affiche aussi les images des mods de Claude Code.

- **Pour désactiver**, mettez `export CLAUDE_CODE_IMAGE_THUMBNAILS=0` dans les réglages de votre shell, ou `"env": {"CLAUDE_CODE_IMAGE_THUMBNAILS": "0"}` dans les paramètres de Claude Code.
- **Où cela fonctionne.** Pour Claude Code lancé depuis le menu **+**, `gladterm claude` et `claude` dans un onglet Bash ou Zsh par défaut, sous Linux et macOS. Après `command claude`, avec votre propre alias ou fonction nommé `claude`, ou dans un autre shell, définissez vous-même les deux variables.
- **tmux et screen.** GladTerm n’y définit rien, car Claude Code afficherait des cadres vides tant que tmux ne transmet pas les images. Avec `allow-passthrough` activé, vous pouvez définir les deux variables dans tmux. Si Claude Code lance lui-même tmux ou un autre terminal, celui-ci les hérite. Supprimez-y `CLAUDE_CODE_FORCE_TERMINAL_IMAGES` si vous voyez des cadres vides.
- **SSH.** Un `claude` que vous lancez dans une session SSH ne reçoit pas les variables. Définissez-les sur cet ordinateur, mais seulement pour les sessions venant d’un terminal qui affiche les images. Dans les [onglets d’un hôte GladTerm](../remote.md#full-desktop-tabs-over-ssh), lancez Claude Code avec `gladterm claude`. Il les définit à cet endroit.

### Limites

Les images restent lorsque vous fermez la fenêtre et rouvrez la session. Elles disparaissent avec leurs lignes de l’historique de défilement. Si vous changez la largeur pendant qu’un programme en plein écran tel que Vim s’exécute, les images et les repères d’invite antérieurs ont disparu à sa fermeture. Copier du texte à côté d’une image n’inclut pas celle-ci.

Cliquez avec le bouton droit sur une image pour l’utiliser en dehors du programme. Ces entrées se placent au-dessus des entrées habituelles du menu :

- **Ouvrir dans l’éditeur** l’affiche dans la visionneuse d’images de GladTerm, et **Ouvrir avec l’application par défaut** dans celle de votre système.
- **Copier l’image** copie l’image elle-même. **Copier le chemin** copie le chemin complet d’un fichier la contenant, que vous pouvez coller dans n’importe quel programme.
- **Enregistrer l’image sous…** demande un emplacement, puis affiche les mêmes liens qu’après une capture d’écran.

Si un programme utilise la souris, comme Claude Code, maintenez **Shift** pendant le clic droit. Faites de même si **Clic droit pour copier ou coller** est activé dans les Paramètres. Vous obtenez toujours l’image entière, à sa taille réelle et avec sa transparence, même si le terminal l’affiche plus petite ou la coupe. Une animation donne l’image affichée au moment du clic. Vous obtenez l’image sur laquelle vous avez cliqué, même si elle sort de l’écran ou si le programme la remplace pendant que le menu est ouvert. Cela fonctionne aussi pour une session sur un hôte distant. Le fichier est alors sur cet ordinateur.

Un programme n’envoie que les pixels, GladTerm ne connaît donc pas le fichier d’origine. **Ouvrir dans l’éditeur**, **Ouvrir avec l’application par défaut** et **Copier le chemin** écrivent un fichier PNG tel que `terminal-picture-2027-01-01-124705-0123456789abcdef.png`, que vous seul pouvez lire. La même image réutilise le même fichier. Les fichiers se trouvent dans `~/.cache/gladterm/terminal-pictures` sous Linux, `~/Library/Caches/gladterm/terminal-pictures` sous macOS et `%LOCALAPPDATA%\gladterm\terminal-pictures` sous Windows. Ils restent après la fermeture de la fenêtre, pendant 30 jours après la dernière utilisation. S’ils occupent ensemble plus de 256 MB, les plus anciens disparaissent plus tôt, mais aucun de ceux utilisés au cours de la dernière semaine. GladTerm fait le ménage lorsque vous utilisez l’image suivante. Une image que vous avez modifiée, ou enregistrée à cet endroit sous un autre nom, est conservée. Utilisez **Enregistrer l’image sous…** pour celles que vous voulez garder.

Chaque terminal conserve au maximum 64 images, pour un total de 8 millions de pixels et de 6 MiB. Toutes les images d’une animation sont comptabilisées. Les images les plus anciennes disparaissent d’abord. Une image plus grande n’est pas affichée. Ensemble, toutes les animations d’un terminal peuvent peindre environ 33 millions de pixels. Un programme qui en nécessite davantage reçoit une erreur et peut renvoyer l’image. Les programmes ne peuvent pas forcer GladTerm à lire une image depuis un fichier ou la mémoire partagée.

## Méthodes de saisie

Terminez le choix d’une suggestion ou annulez la composition avant de changer de volet, de changer de vue ou d’envoyer un brouillon. Si une invite jaune apparaît, lisez le pied de page. Un changement de vue en attente peut demander **Esc** seul pour confirmer ou **F6** pour annuler. La méthode de saisie peut intercepter le premier Esc. Dans un terminal actif, Esc est transmis au programme en cours.

Sous X11, Fcitx5 peut indiquer que la méthode de saisie est inactive. Des suggestions masquées ou un état indisponible peuvent nécessiter une confirmation supplémentaire. Sous Wayland, une méthode de saisie lente peut également retarder le changement de vue. Si le collage ouvre une vérification, examinez la cible et le texte avant de cliquer sur **Coller une fois**. Au clavier, **Entrée** annule tant que vous n’avez pas sélectionné **Coller une fois** avec **→** ou **Tab**. Reprenez la saisie comme indiqué dans le pied de page.

## Chat

Exécutez `claude`, `codex` ou `opencode` dans un nouvel onglet Bash ou Zsh par défaut, puis appuyez sur **F6** pour passer au chat. Le sélecteur de la barre de titre indique toujours deux vues de la même conversation. Dans un tel onglet, **Ctrl+Z** ne suspend aucun de ces programmes, car aucun shell ne pourrait les relancer.

Vos messages et les réponses affichent le Markdown mis en forme. Seul un message qui contient du Markdown a le bouton Markdown à côté de **Copier** et **Citer**. Il affiche le texte source, et un second clic rétablit la mise en forme. **Copier** copie toujours le texte source. Les boutons apparaissent quand le pointeur survole le message. Sur un écran tactile, un premier appui à leur emplacement les affiche et un second les actionne. La page [Mode chat](../theme.md#chat-mode) des paramètres permet de les afficher en permanence et de modifier les bulles.

**Désactiver le mode chat**, sur la même page, laisse les agents dans leur terminal. Un chat ouvert revient à son terminal et conserve son brouillon. Il attend d’abord que l’agent signale un message en cours d’envoi, pendant 15 secondes au plus, et que vous ayez fini de composer du texte avec une méthode de saisie. Rien de nouveau ne peut être envoyé pendant ce temps. Si aucun signalement n’arrive, ou si vous appuyez sur **F6** plus tôt, le texte envoyé reste en brouillon. Regardez le terminal avant de l’envoyer à nouveau. **F6** et les commandes qui ouvrent le chat indiquent seulement que le chat est désactivé, et aucun chat ne lit de conversation. L’adaptateur d’OpenCode lit toujours sa session, car l’état de l’agent en provient. Une conversation via ACP n’a pas de terminal et reste dans le chat. Désactivez de nouveau cette option et appuyez sur **F6** pour continuer.

[OpenCode](../agents.md#opencode-in-chat) nécessite la version 2. Sous Linux, cela fonctionne aussi pour Antigravity (`agy`). Le chat affiche chacune de ses réponses une fois terminée, et ses modifications sans vue des différences. Consultez [Antigravity dans son terminal](../agents.md#antigravity-in-its-terminal).

Un autre programme ACP reconnu n’a pas ce sélecteur, car GladTerm ne peut pas afficher sa conversation dans le chat. Pour démarrer une autre conversation avec le même agent, cliquez avec le bouton droit sur son onglet et choisissez **Nouvelle conversation ACP**, ou trouvez-la dans la palette de commandes. Elle s’ouvre dans un nouvel onglet du même dossier. Votre programme continue de tourner dans son propre onglet.

Une conversation via ACP comporte un **Journal de connexion** dans le même menu et dans la palette de commandes. **F6** bascule entre le chat et le journal. **Revenir au chat** dans la barre de titre ferme aussi le journal.

Dans un chat Claude Code local, développez un groupe d’appels d’outils et cliquez sur **Edit**, **MultiEdit** ou **Write** pour voir les modifications enregistrées, puis cliquez à nouveau pour les masquer. Si le chat ne trouve pas la transcription dans le dossier de projet attendu, il n’utilise un autre dossier de projet Claude Code que lorsqu’un seul fichier correspond à l’identifiant de session complet.

Saisissez `/` au début du brouillon du chat et continuez à taper pour filtrer par nom. Cliquez sur une suggestion, ou choisissez-la avec les touches fléchées puis **Tab** ou **Entrée**. Le texte est inséré afin que vous puissiez le vérifier. **Échap** ferme la liste.

- Claude Code affiche les commandes courantes, les compétences de `.claude/skills/NAME/SKILL.md` et les commandes Markdown de `.claude/commands`, à la fois depuis votre dossier personnel et depuis les dossiers allant du projet à la racine de son dépôt. Par exemple, `commands/tools/check.md` apparaît sous la forme `/tools:check`. Un `CLAUDE_CONFIG_DIR` absolu remplace `~/.claude`.
- Pour Codex, saisissez `$` afin de lister les compétences de `.agents/skills` dans le projet et votre dossier personnel, et celles de `$CODEX_HOME/skills` (normalement `~/.codex/skills`).

Le chat effectue la recherche sur l’ordinateur où la session s’exécute lorsque vous ouvrez la liste, et réutilise le résultat pendant dix secondes. Il lit le début de chaque fichier, n’utilise que l’en-tête et écarte les compétences que vous ne pouvez pas appeler vous-même. Les compétences des extensions ne figurent pas dans la liste. **Suggestions du terminal** affiche la liste du programme lui-même.

Cliquez sur **Tâches** au-dessus de la zone de message pour voir la liste complète de Claude Code ou Codex tant qu’il reste du travail.

Lorsque vous faites défiler vers le haut ou changez d’onglet, **Nouveaux messages** marque la première arrivée et **Dernier message** affiche leur nombre. Dans le chat, appuyez sur **Alt+Shift+Page Up** ou **Alt+Shift+Page Down** (Option au lieu d’Alt sous macOS) pour aller à votre message précédent ou suivant.

Dans le chat, **Entrée** envoie le message lorsque l’envoi est possible et **Shift+Enter** ajoute une ligne. Vous pouvez aussi écrire à Codex pendant qu’il travaille. Le chat affiche le message comme **En file d’attente** tant que Codex le garde dans sa liste. Avec Claude Code, Codex et Antigravity, **Esc** deux fois [arrête le tour et **Shift+Tab** change de mode](../agents.md#stop-a-turn-or-change-the-mode-in-chat). Consultez la [configuration des agents](../agents.md) et les [extensions](../extensions/README.md).
