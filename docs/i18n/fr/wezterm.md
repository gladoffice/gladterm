# Passer de WezTerm à GladTerm

Commencez par [une fenêtre Linux locale](guide/README.md#first-launch). Conservez votre configuration du shell. Recréez vos raccourcis dans GladTerm et adaptez vos scripts en fonction de leur rôle. GladTerm ne charge pas `wezterm.lua`, n’accepte pas les connexions au multiplexeur de WezTerm et ne partage pas les PTY actifs avec un autre terminal.

- **Trouvez une commande** avec Ctrl+Shift+P. Recherchez par libellé, identifiant d’action ou raccourci. Ctrl+Shift+X ouvre Extensions.
- **Modifiez les raccourcis** avec Ctrl+Alt+K. Ctrl+Alt+H ouvre l’aide. Utilisez `gladterm actions` pour connaître les identifiants d’actions de votre version installée.
- **Laissez un programme tourner** avec Ctrl+Shift+W et **Laisser tourner**, ou choisissez **Détacher le volet** dans la palette de commandes. Ctrl+Shift+O affiche les sessions de l’hôte actif pour vous permettre de vous reconnecter.
- **Revenez à l’écran d’origine** avec F6 dans une session TUI gérée. Une [session ACP en direct](extensions/chat.md#live-acp) ouvre plutôt les diagnostics. Si vous avez démarré une conversation ACP distincte depuis une TUI active, revenez à son onglet d’origine.

Accédez directement aux [scripts](#port-a-script), aux [raccourcis](#move-your-key-bindings), à la [ligne de commande](#control-a-window-from-the-shell), aux [événements](#replace-window-event-handlers), aux [sessions distantes](#move-between-machines) ou au [comportement du terminal](#check-terminal-behavior).

## Adapter un script

Déterminez d’abord à quoi s’applique la modification. Une **session** se trouve sur un hôte. Un **volet** peut afficher une session de terminal ou un outil. Un **onglet** contient une [disposition de volets divisés et de vues superposées](guide/workspace.md#arrange-existing-views). Rouvrir une session peut lui attribuer un autre volet et un autre onglet. Un numéro de session d’hôte n’a de sens que sur l’instance de service qui l’a attribué. Un numéro de volet appartient à sa fenêtre. Un indice d’onglet désigne une position susceptible de changer.

| Fonction de WezTerm | Par où commencer dans GladTerm |
|---|---|
| [Mux](https://wezterm.org/config/lua/wezterm.mux/index.html) pour laisser tourner les tâches | `gladterm open --detach -- top` démarre un PTY sans fenêtre. `gladterm list --json` répertorie les sessions de l’hôte, y compris celles détachées. `gladterm attach ID --watch` ouvre une vue en lecture seule. |
| [MuxWindow](https://wezterm.org/config/lua/mux-window/index.html) et [MuxTab](https://wezterm.org/config/lua/MuxTab/index.html) pour disposer un projet | Utilisez [`gladterm cli`](cli.md#control-a-running-desktop) ou exécutez un fichier Lua sur une fenêtre ouverte. GladTerm conserve la géométrie des volets divisés sur le bureau. Créer deux sessions détachées ne suffit pas à les disposer. |
| [Window](https://wezterm.org/config/lua/window/index.html) pour exécuter des actions | Utilisez `gladterm.perform("pane.balance")` dans un script de fenêtre. Il n’existe pas d’objet Lua équivalent pour le positionnement, les tables de touches, l’état de l’IME ou les substitutions arbitraires de configuration par fenêtre. |
| [Pane](https://wezterm.org/config/lua/pane/index.html) pour inspecter un programme | Répertoriez les volets et lisez explicitement le texte du terminal. Pour des informations sur les processus de l’hôte, essayez `gladterm list --details`. Il n’existe pas d’API complète pour les zones sémantiques, la sélection préservant les séquences d’échappement ou l’injection de sortie. |
| [Démarrage de l’interface graphique](https://wezterm.org/config/lua/gui-events/gui-startup.html) pour disposer les onglets | Exécutez [un script de fenêtre](cli.md#trusted-lua-scripts) manuellement avec `gladterm lua FILE`. Voir les [règles de démarrage](cli.md#on-startup) avant d’automatiser cette opération. Chaque nouveau PTY ainsi créé possède son propre point d’entrée de démarrage. |
| Préparer l’environnement des processus enfants | Le [démarrage sur l’hôte](extensions/startup.md#global-startup) s’exécute une fois par **nouveau PTY**, y compris lors de la division d’un volet. Il peut modifier `argv`, `cwd` et `env`. Une reconnexion n’exécute pas ce script. Évitez de démarrer de nouveaux terminaux depuis ce script. |
| Actions dépendant du contenu | Les [adaptateurs de chat](extensions/chat.md#write-an-adapter) utilisent les événements explicites des agents. |

### Ouvrir un onglet et le diviser

Ouvrez une fenêtre locale de GladTerm. Exécutez ces commandes dans un terminal distinct afin de pouvoir saisir la suivante après que GladTerm a déplacé le focus. Depuis une copie du code source, utilisez `./gladterm` à la racine du dépôt.

```sh
gladterm cli list-windows
gladterm cli spawn --cwd "$PWD"
gladterm cli set-tab-title "Build"
gladterm cli split-pane --right --cwd "$PWD" -- top
gladterm cli perform pane.balance
gladterm cli list --json
```

Vous devriez voir un shell et `top` côte à côte dans **Build**. Appuyez sur `q` dans `top` pour quitter celui-ci. Si plusieurs fenêtres sont ouvertes, choisissez un identifiant de fenêtre dans `list-windows` et ajoutez `--window ID` juste après `cli` dans les autres commandes. Chaque commande utilise le volet qui a le focus au moment de son exécution. Évitez de changer de volet pendant le script.

Pour regrouper ces opérations, enregistrez le texte suivant sous `layout.lua` et exécutez une fois `gladterm lua layout.lua` avec une fenêtre locale ouverte. L’[exemple à trois shells](../examples/window.lua) utilise la même API sans démarrer `top`.

```lua
local shell = gladterm.spawn({cwd = "/tmp"})
gladterm.set_tab_title("Monitor")
gladterm.split_pane({direction = "right", cwd = "/tmp", argv = {"top"}})
gladterm.perform("pane.balance")
gladterm.activate_pane(shell.pane)
```

Pour lancer un programme, transmettez-le sous forme de tableau d’arguments. Cela évite de saisir une commande shell dans le programme, quel qu’il soit, qui lit actuellement le PTY. N’exécutez que des scripts de confiance.

Pour des intégrations Rust, associez les mêmes identifiants d’actions au [catalogue Rust partagé](../control/src/lib.rs). Par exemple, `pane.balance` correspond à `Action::Balance`. Parcourez `Action::ALL` pour construire une liste de sélection à partir des libellés, des raccourcis par défaut et des descriptions.

## Transférer vos raccourcis clavier

L’[index des affectations de touches de WezTerm](https://wezterm.org/config/lua/keyassignment/index.html) répertorie 84 noms, dont des alias et des entrées propres à certaines versions. La colonne de gauche regroupe ces noms par tâche. Celle de droite indique la méthode la plus proche et souligne les différences. Le [catalogue des actions de bureau](cli.md#actions) indique les commandes auxquelles attribuer un raccourci. Les gestes à la souris et les commandes shell ci-dessous constituent des solutions de remplacement.

Quelques [raccourcis par défaut de WezTerm](https://wezterm.org/config/default-keys.html) méritent une attention particulière.

- Survolez **+**, choisissez une direction de division, puis sélectionnez **Terminal** pour démarrer un shell. Utilisez **Ctrl+Alt+arrow** pour déplacer le focus.
- **Ctrl+Shift+K** ouvre ou active l’[éditeur](guide/workspace.md#edit-a-local-file). Votre historique reste intact. **Ctrl+Shift+R** ouvre la commande Renommer.
- **Ctrl+Shift+Space** parcourt les volets. **Ctrl+Shift+P** ouvre la palette de commandes.
- **Ctrl+Alt+9** sélectionne le neuvième onglet, même si d’autres le suivent. Pour retrouver le dernier onglet par son nom, appuyez sur Ctrl+Alt+P et choisissez l’onglet correspondant. `tab.last` désigne l’onglet que vous utilisiez précédemment.

### Onglets, volets et espaces de travail

| Affectation WezTerm | Méthode GladTerm |
|---|---|
| [`SpawnTab`](https://wezterm.org/config/lua/keyassignment/SpawnTab.html), [`SpawnCommandInNewTab`](https://wezterm.org/config/lua/keyassignment/SpawnCommandInNewTab.html) | `tab.new` (Ctrl+Shift+T) démarre un shell dans le répertoire courant du terminal sélectionné. Utilisez `cli spawn` pour spécifier un répertoire et un programme. |
| [`SpawnWindow`](https://wezterm.org/config/lua/keyassignment/SpawnWindow.html), [`SpawnCommandInNewWindow`](https://wezterm.org/config/lua/keyassignment/SpawnCommandInNewWindow.html) | `window.new` (Ctrl+Shift+N) ouvre une fenêtre avec un shell. Utilisez `gladterm open -- top` pour un autre programme. |
| [`ShowTabNavigator`](https://wezterm.org/config/lua/keyassignment/ShowTabNavigator.html), [`ActivateTab`](https://wezterm.org/config/lua/keyassignment/ActivateTab.html) | `terminal.search_window` (Ctrl+Alt+P) recherche dans les onglets, les volets et la sortie des terminaux. Ctrl+Alt+1 à 9 accèdent directement à une position. GladTerm compte à partir de 1. |
| [`ActivateTabRelative`](https://wezterm.org/config/lua/keyassignment/ActivateTabRelative.html), [`ActivateTabRelativeNoWrap`](https://wezterm.org/config/lua/keyassignment/ActivateTabRelativeNoWrap.html), [`ActivateLastTab`](https://wezterm.org/config/lua/keyassignment/ActivateLastTab.html) | `tab.next` et `tab.previous` parcourent les onglets en boucle. `tab.last` revient à l’onglet actif précédent. Il n’existe pas de raccourci distinct qui s’arrête aux extrémités. |
| [`MoveTab`](https://wezterm.org/config/lua/keyassignment/MoveTab.html), [`MoveTabRelative`](https://wezterm.org/config/lua/keyassignment/MoveTabRelative.html) | Faites glisser l’onglet jusqu’à n’importe quel trait d’insertion. `tab.move_left` et `tab.move_right` le déplacent d’une position. Aucun argument d’indice absolu n’est prévu. |
| [`SplitHorizontal`](https://wezterm.org/config/lua/keyassignment/SplitHorizontal.html), [`SplitVertical`](https://wezterm.org/config/lua/keyassignment/SplitVertical.html), [`SplitPane`](https://wezterm.org/config/lua/keyassignment/SplitPane.html) | Utilisez `pane.split_right`, `pane.split_down`, `pane.split_left` ou `pane.split_up`. Utilisez `cli split-pane` pour fournir une commande. |
| [`ActivatePaneDirection`](https://wezterm.org/config/lua/keyassignment/ActivatePaneDirection.html), [`ActivatePaneByIndex`](https://wezterm.org/config/lua/keyassignment/ActivatePaneByIndex.html), [`PaneSelect`](https://wezterm.org/config/lua/keyassignment/PaneSelect.html) | Ctrl+Alt+arrow active un volet voisin. `pane.next` et `pane.previous` parcourent les volets dans l’ordre de leur disposition. Utilisez `cli activate-pane` avec un **identifiant de volet**. Pas de calque de sélection numéroté. |
| [`AdjustPaneSize`](https://wezterm.org/config/lua/keyassignment/AdjustPaneSize.html) | Faites glisser le séparateur ou utilisez `pane.widen`, `pane.narrow`, `pane.taller` et `pane.shorter`. Ces actions déplacent le séparateur correspondant le plus proche par pas de cinq points de pourcentage, dans les limites de taille. `pane.balance` partage chaque zone divisée en deux moitiés égales. |
| [`RotatePanes`](https://wezterm.org/config/lua/keyassignment/RotatePanes.html) | `pane.rotate` déplace chaque terminal vers la position suivante de la disposition. Il n’existe pas d’argument de direction. |
| [`TogglePaneZoomState`](https://wezterm.org/config/lua/keyassignment/TogglePaneZoomState.html), [`SetPaneZoomState`](https://wezterm.org/config/lua/keyassignment/SetPaneZoomState.html) | `pane.zoom` (Ctrl+Shift+Z) active ou désactive le zoom. Ne répétez pas à l’aveugle une action de bascule. |
| [`CloseCurrentPane`](https://wezterm.org/config/lua/keyassignment/CloseCurrentPane.html), [`CloseCurrentTab`](https://wezterm.org/config/lua/keyassignment/CloseCurrentTab.html) | Utilisez `pane.close` pour un volet, `tab.close` pour l’onglet entier. Le [menu de l’onglet](guide/workspace.md#close-panes-and-tabs) propose aussi `tab.close_others` et `tab.close_right`. Ces actions suivent les [paramètres de fermeture](guide/configuration.md#closing). Utilisez `pane.detach` pour toujours laisser la session tourner. |
| [`SwitchToWorkspace`](https://wezterm.org/config/lua/keyassignment/SwitchToWorkspace.html), [`SwitchWorkspaceRelative`](https://wezterm.org/config/lua/keyassignment/SwitchWorkspaceRelative.html) | Ouvrez `session.list` (Ctrl+Shift+O), puis appuyez sur G pour regrouper par projet, répertoire ou nom d’espace de travail (`--workspace NAME`). Choisissez une session à laquelle vous connecter. Les groupes ne permettent pas de masquer ou de parcourir des fenêtres entières. |
| [`AttachDomain`](https://wezterm.org/config/lua/keyassignment/AttachDomain.html), [`DetachDomain`](https://wezterm.org/config/lua/keyassignment/DetachDomain.html) | `host.connect` (Ctrl+Shift+H) ouvre Hôtes. Détachez les vues une par une. Voir [Sessions distantes](#move-between-machines). |

### Sélection, saisie et historique

| Affectation WezTerm | Méthode GladTerm |
|---|---|
| [`SelectTextAtMouseCursor`](https://wezterm.org/config/lua/keyassignment/SelectTextAtMouseCursor.html), [`ExtendSelectionToMouseCursor`](https://wezterm.org/config/lua/keyassignment/ExtendSelectionToMouseCursor.html), [`ClearSelection`](https://wezterm.org/config/lua/keyassignment/ClearSelection.html) | Faites glisser pour sélectionner, double-cliquez sur une unité de texte, triple-cliquez sur une ligne logique visible, ou cliquez une fois pour effacer la sélection. Maintenez Shift enfoncé pour sélectionner lorsque l’application gère la souris. |
| [`CompleteSelection`](https://wezterm.org/config/lua/keyassignment/CompleteSelection.html), [`Copy`](https://wezterm.org/config/lua/keyassignment/Copy.html), [`CopyTo`](https://wezterm.org/config/lua/keyassignment/CopyTo.html) | Relâchez pour définir la sélection primaire de Linux. `terminal.copy` (Ctrl+Shift+C ou Ctrl+Insert) écrit dans le presse-papiers. Le texte sélectionné peut être lisible par d’autres applications du bureau. |
| [`Paste`](https://wezterm.org/config/lua/keyassignment/Paste.html), [`PasteFrom`](https://wezterm.org/config/lua/keyassignment/PasteFrom.html), [`PastePrimarySelection`](https://wezterm.org/config/lua/keyassignment/PastePrimarySelection.html) | `terminal.paste` (Ctrl+Shift+V) utilise le presse-papiers. `terminal.primary` (Shift+Insert) utilise la sélection primaire. Examinez toute demande de confirmation de collage. |
| [`OpenLinkAtMouseCursor`](https://wezterm.org/config/lua/keyassignment/OpenLinkAtMouseCursor.html), [`CompleteSelectionOrOpenLinkAtMouseCursor`](https://wezterm.org/config/lua/keyassignment/CompleteSelectionOrOpenLinkAtMouseCursor.html) | Ctrl-clic (Cmd-clic sous macOS) sur un lien OSC 8 vers une page web ou un fichier de cet ordinateur, ou sur un chemin avec un numéro de ligne, tel que `src/main.rs:12`, l’ouvre. Dans les programmes en plein écran, seules les pages web s’ouvrent. Survolez le lien pour inspecter la destination. |
| [`ActivateCopyMode`](https://wezterm.org/config/lua/keyassignment/ActivateCopyMode.html) | Utilisez la sélection à la souris ou **Rechercher dans le terminal** pour copier un résultat. Il n’existe pas de curseur de sélection au clavier en mode dédié. |
| [`QuickSelect`](https://wezterm.org/config/lua/keyassignment/QuickSelect.html), [`QuickSelectArgs`](https://wezterm.org/config/lua/keyassignment/QuickSelectArgs.html) | Aucun équivalent. Recherchez dans la sortie avec `terminal.find` et copiez la ligne, ou sélectionnez le texte dans la grille. |
| [`Search`](https://wezterm.org/config/lua/keyassignment/Search.html) | Dans Terminal, `terminal.find` (Ctrl+Shift+F) recherche du texte littéral dans le terminal courant, dans une fenêtre distincte. [Cochez d’autres sessions](guide/terminal.md#choose-sessions) pour rechercher dans plusieurs volets. Alt+C active ou désactive la distinction de casse et Alt+R les expressions régulières. Ctrl+Shift+C copie la ligne du résultat. Entrée y accède lorsque vous contrôlez la session, tout en laissant la recherche ouverte. |
| [`ScrollByPage`](https://wezterm.org/config/lua/keyassignment/ScrollByPage.html), [`ScrollToTop`](https://wezterm.org/config/lua/keyassignment/ScrollToTop.html), [`ScrollToBottom`](https://wezterm.org/config/lua/keyassignment/ScrollToBottom.html) | Shift+PageUp ou Shift+PageDown, Shift+Home ou Shift+End. Ces raccourcis s’appliquent à l’historique normal. Les programmes utilisant l’écran alternatif contrôlent leur propre défilement. |
| [`ScrollByCurrentEventWheelDelta`](https://wezterm.org/config/lua/keyassignment/ScrollByCurrentEventWheelDelta.html), [`ScrollByLine`](https://wezterm.org/config/lua/keyassignment/ScrollByLine.html) | Attribuez des raccourcis à `scroll.line_up` et `scroll.line_down` pour défiler une ligne à la fois. Réglez la distance de défilement à la molette dans les paramètres. |
| [`ScrollToPrompt`](https://wezterm.org/config/lua/keyassignment/ScrollToPrompt.html) | Ctrl+Shift+Up et Ctrl+Shift+Down permettent de sauter d’une invite à l’autre. Les nouveaux onglets Bash et Zsh [les repèrent par des marques](startup.md#marks-of-prompts-and-commands). |
| [`ClearScrollback`](https://wezterm.org/config/lua/keyassignment/ClearScrollback.html), [`ResetTerminal`](https://wezterm.org/config/lua/keyassignment/ResetTerminal.html) | Choisissez **Effacer l’historique du terminal** dans la palette de commandes ou attribuez un raccourci à `terminal.clear_scrollback`. Cette action supprime pour tout le monde les lignes antérieures de la session sur l’hôte et préserve la grille active. La réinitialisation n’a pas d’action de bureau. Exécutez `gladterm terminal reset --session N`, qui supprime l’écran et l’historique et laisse le programme en cours d’exécution. |
| [`SendKey`](https://wezterm.org/config/lua/keyassignment/SendKey.html), [`SendString`](https://wezterm.org/config/lua/keyassignment/SendString.html) | Utilisez le clavier pour les touches de l’application. `cli send-text` envoie du texte à un volet avec des contrôles de saisie distincts. Il n’existe pas d’affectation générale de touches synthétiques. |
| [`CharSelect`](https://wezterm.org/config/lua/keyassignment/CharSelect.html) | Utilisez la méthode de saisie du bureau ou collez depuis le sélecteur de caractères du système. |

### Palette de commandes, tables de touches et boîtes de dialogue

| Affectation WezTerm | Méthode GladTerm |
|---|---|
| [`ActivateCommandPalette`](https://wezterm.org/config/lua/keyassignment/ActivateCommandPalette.html) | `commands.open` (Ctrl+Shift+P). Certaines actions nécessitent la vue Terminal, une connexion active ou un volet divisé. |
| [`ShowLauncher`](https://wezterm.org/config/lua/keyassignment/ShowLauncher.html), [`ShowLauncherArgs`](https://wezterm.org/config/lua/keyassignment/ShowLauncherArgs.html) | Utilisez la palette pour les commandes enregistrées, `session.list` pour vous connecter à une session, ou `chat.claude` et `chat.codex` pour les lanceurs locaux. Pas d’options configurables pour le lanceur. |
| [`DisableDefaultAssignment`](https://wezterm.org/config/lua/keyassignment/DisableDefaultAssignment.html), [`Nop`](https://wezterm.org/config/lua/keyassignment/Nop.html) | Supprimez un raccourci dans `keys.open` pour le libérer. L’application peut alors recevoir la touche. Cela ne crée pas une action qui absorbe cette touche. |
| [`ActivateKeyTable`](https://wezterm.org/config/lua/keyassignment/ActivateKeyTable.html), [`PopKeyTable`](https://wezterm.org/config/lua/keyassignment/PopKeyTable.html), [`ClearKeyTableStack`](https://wezterm.org/config/lua/keyassignment/ClearKeyTableStack.html) | Attribuez des raccourcis aux actions individuelles. Pas de pile de modes définie par l’utilisateur, de séquence préfixe ni de délai d’expiration. |
| [`Multiple`](https://wezterm.org/config/lua/keyassignment/Multiple.html), [`EmitEvent`](https://wezterm.org/config/lua/keyassignment/EmitEvent.html) | Appelez plusieurs actions dans un script Lua explicite. Les appels sont des opérations distinctes. Pas de bus d’événements utilisateur général ni de raccourci à plusieurs actions. |
| [`PromptInputLine`](https://wezterm.org/config/lua/keyassignment/PromptInputLine.html), [`InputSelector`](https://wezterm.org/config/lua/keyassignment/InputSelector.html), [`Confirmation`](https://wezterm.org/config/lua/keyassignment/Confirmation.html) | Les boîtes de dialogue intégrées de renommage, de recherche et de vérification couvrent des tâches précises. Pas de fonctions de rappel génériques pour des boîtes de dialogue liées aux touches. |
| [`ReloadConfiguration`](https://wezterm.org/config/lua/keyassignment/ReloadConfiguration.html) | Les fenêtres ouvertes appliquent aussitôt les modifications des paramètres, des raccourcis et des thèmes. F5 recharge les points d’entrée de chat. Les fichiers de démarrage de l’hôte s’appliquent aux futurs PTY. Pas de rechargement Lua global unique. |
| [`ShowDebugOverlay`](https://wezterm.org/config/lua/keyassignment/ShowDebugOverlay.html) | Démarrez GladTerm depuis un shell pour voir les diagnostics. Pas de console Lua interactive dans la fenêtre. |

### Fenêtres du bureau et polices

| Affectation WezTerm | Méthode GladTerm |
|---|---|
| [`ActivateWindow`](https://wezterm.org/config/lua/keyassignment/ActivateWindow.html), [`ActivateWindowRelative`](https://wezterm.org/config/lua/keyassignment/ActivateWindowRelative.html), [`ActivateWindowRelativeNoWrap`](https://wezterm.org/config/lua/keyassignment/ActivateWindowRelativeNoWrap.html) | Changez de fenêtre à l’aide du bureau. `cli --window ID` sélectionne la fenêtre sur laquelle agir, sans faire office de raccourci pour lui donner le focus sur le bureau. |
| [`ToggleFullScreen`](https://wezterm.org/config/lua/keyassignment/ToggleFullScreen.html), [`StartWindowDrag`](https://wezterm.org/config/lua/keyassignment/StartWindowDrag.html) | Utilisez `window.fullscreen` pour le plein écran. Faites glisser une partie vide de la barre de titre pour déplacer la fenêtre. |
| [`SetWindowLevel`](https://wezterm.org/config/lua/keyassignment/SetWindowLevel.html), [`ToggleAlwaysOnBottom`](https://wezterm.org/config/lua/keyassignment/ToggleAlwaysOnBottom.html), [`ToggleAlwaysOnTop`](https://wezterm.org/config/lua/keyassignment/ToggleAlwaysOnTop.html) | Utilisez les commandes de superposition de votre gestionnaire de fenêtres, lorsqu’il les prend en charge. |
| [`Hide`](https://wezterm.org/config/lua/keyassignment/Hide.html), [`HideApplication`](https://wezterm.org/config/lua/keyassignment/HideApplication.html), [`Show`](https://wezterm.org/config/lua/keyassignment/Show.html), [`QuitApplication`](https://wezterm.org/config/lua/keyassignment/QuitApplication.html) | Utilisez `window.minimize` ou `window.maximize` pour la fenêtre de bureau actuelle. Fermer une fenêtre [demande ce qu’il faut faire de ses sessions](guide/configuration.md#closing). Pas de raccourci global pour masquer ou quitter l’application. |
| [`IncreaseFontSize`](https://wezterm.org/config/lua/keyassignment/IncreaseFontSize.html), [`DecreaseFontSize`](https://wezterm.org/config/lua/keyassignment/DecreaseFontSize.html), [`ResetFontSize`](https://wezterm.org/config/lua/keyassignment/ResetFontSize.html) | Ctrl+=, Ctrl+- et Ctrl+0 modifient ou rétablissent la taille du texte de la grille active. Définissez la valeur par défaut dans `settings.open` (Ctrl+,). |
| [`ResetFontAndWindowSize`](https://wezterm.org/config/lua/keyassignment/ResetFontAndWindowSize.html) | `font.reset` rétablit la taille configurée. Redimensionnez la fenêtre séparément. |

## Contrôler une fenêtre depuis le shell

L’[index de la ligne de commande de WezTerm](https://wezterm.org/cli/cli/index.html) répertorie 17 sous-commandes de `wezterm cli`. Dans le tableau, ajoutez le code commençant par une sous-commande à la suite de `gladterm cli --window ID`. Les commandes commençant par `gladterm` s’exécutent indépendamment. Interrogez `gladterm cli list-windows --json` pour connaître les cibles avant de copier un script d’une fenêtre à une autre.

| Sous-commande WezTerm | Équivalent ou alternative dans GladTerm |
|---|---|
| [`list`](https://wezterm.org/cli/cli/list.html) | `list --json` renvoie une fenêtre et ses volets. Utilisez `gladterm list --json` pour obtenir l’inventaire distinct des sessions de l’hôte. |
| [`list-clients`](https://wezterm.org/cli/cli/list-clients.html) | `gladterm cli list-windows --json` affiche les fenêtres locales. Il omet les clients sur les autres machines. |
| [`spawn`](https://wezterm.org/cli/cli/spawn.html) | `spawn --cwd /tmp -- top` ouvre un onglet. Pour une fenêtre distincte, utilisez `gladterm open --cd /tmp -- top`. |
| [`split-pane`](https://wezterm.org/cli/cli/split-pane.html) | `split-pane --right --cwd /tmp -- top` divise le volet actif. Les autres côtés sont `--left`, `--top` ou `--bottom` (par défaut). Les commandes de création et de division renvoient les numéros de volets. |
| [`activate-tab`](https://wezterm.org/cli/cli/activate-tab.html) | `activate-tab --tab-index 1` sélectionne le premier onglet. Convertissez les positions de WezTerm qui commencent à zéro. Pour un déplacement relatif, utilisez `perform tab.next` ou `perform tab.previous`. |
| [`activate-pane`](https://wezterm.org/cli/cli/activate-pane.html) | `activate-pane --pane-id N` prend le numéro de volet de la fenêtre. Recherchez-le à nouveau après avoir détaché ou restauré le volet. |
| [`get-pane-direction`](https://wezterm.org/cli/cli/get-pane-direction.html) | `get-pane-direction left` interroge le voisin du volet actif. |
| [`activate-pane-direction`](https://wezterm.org/cli/cli/activate-pane-direction.html) | `activate-pane-direction right` déplace le focus vers ce voisin. |
| [`adjust-pane-size`](https://wezterm.org/cli/cli/adjust-pane-size.html) | `adjust-pane-size wider`. Les autres choix sont `narrower`, `taller` et `shorter`. Ces actions procèdent par pas proportionnels. |
| [`zoom-pane`](https://wezterm.org/cli/cli/zoom-pane.html) | `zoom-pane` active ou désactive le zoom du volet qui a le focus. |
| [`move-pane-to-new-tab`](https://wezterm.org/cli/cli/move-pane-to-new-tab.html) | `move-pane-to-new-tab` sort un volet d’une zone divisée et le place dans son propre onglet, sans redémarrer son programme. |
| [`set-tab-title`](https://wezterm.org/cli/cli/set-tab-title.html) | `set-tab-title "Tests"` nomme l’onglet actif. |
| [`set-window-title`](https://wezterm.org/cli/cli/set-window-title.html) | Utilisez `gladterm cli set-window-title "Build"` pour cette fenêtre. Passez `""` pour revenir au titre automatique. |
| [`rename-workspace`](https://wezterm.org/cli/cli/rename-workspace.html) | Choisissez un nom de groupe lors de la création d’une session avec `gladterm open --workspace Web`. Pas de renommage groupé. |
| [`get-text`](https://wezterm.org/cli/cli/get-text.html) | `get-text --pane-id N` lit le dernier instantané de la grille visible. Les volets inactifs peuvent ne pas être à jour. Pour l’historique, les plages de lignes ou `--ansi`, utilisez `gladterm terminal read`. |
| [`send-text`](https://wezterm.org/cli/cli/send-text.html) | `send-text --pane-id N "hello"` cible le volet actif. Les retours à la ligne sont refusés. Aucun appui sur Entrée n’est ajouté. Pour les autres volets, plusieurs lignes ou des touches, utilisez [`gladterm terminal send`](cli.md#terminals). Même un seul caractère peut déclencher une commande dans une TUI. Vérifiez la cible avant tout envoi. |
| [`kill-pane`](https://wezterm.org/cli/cli/kill-pane.html) | `gladterm pane close --pane N --keep` laisse tourner le programme. `--end` termine la session pour tous les clients connectés. |

Pour un client IA local, [`gladterm mcp`](mcp.md) propose une interface plus restreinte sur stdio. Son outil par défaut répertorie les métadonnées des fenêtres et des volets, sans les titres ni le texte du terminal. `gladterm mcp --window ID --layout` autorise également certains changements de disposition et de focus. Ces outils ne peuvent ni saisir du texte, ni lancer de programmes, ni terminer de sessions.

## Remplacer les gestionnaires d’événements de fenêtre

Les [12 événements de fenêtre de WezTerm](https://wezterm.org/config/lua/window-events/index.html) sont distincts des [événements de l’interface graphique](https://wezterm.org/config/lua/gui-events/index.html). La [fonction de rappel de fenêtre de GladTerm](automation.md#format-a-running-window-with-lua) reçoit des instantanés lorsque l’état visible change. Adaptez vos fonctions de formatage à `function window(e)`. GladTerm ne charge pas les gestionnaires `wezterm.on`.

| Événement WezTerm | À utiliser ou à laisser de côté |
|---|---|
| [`augment-command-palette`](https://wezterm.org/config/lua/window-events/augment-command-palette.html) | La palette lit le catalogue partagé des actions de bureau. Les scripts utilisateur ne peuvent pas y ajouter de commandes. |
| [`format-tab-title`](https://wezterm.org/config/lua/window-events/format-tab-title.html) | Renvoyez `tab_title` depuis la fonction de rappel pour l’onglet local actif. Utilisez Ctrl+Shift+R ou `gladterm.set_tab_title` pour changer le nom enregistré. |
| [`format-window-title`](https://wezterm.org/config/lua/window-events/format-window-title.html) | Renvoyez `title`. Utilisez `e.title` pour inclure un nom statique défini par `gladterm.set_window_title`. Les indicateurs d’observation et de SSH restent sous le contrôle de l’application de bureau. |
| [`new-tab-button-click`](https://wezterm.org/config/lua/window-events/new-tab-button-click.html) | Attribuez un raccourci à `tab.new` ou utilisez un script de lancement. Pas d’interception des clics. |
| [`update-status`](https://wezterm.org/config/lua/window-events/update-status.html), [`update-right-status`](https://wezterm.org/config/lua/window-events/update-right-status.html) | Renvoyez `status` pour afficher un court libellé dans les fenêtres larges. Les mises à jour suivent les événements, sans minuterie périodique. |
| [`open-uri`](https://wezterm.org/config/lua/window-events/open-uri.html) | Faites un Ctrl-clic (Cmd-clic sous macOS) sur un [lien](guide/terminal.md). Pas de substitution globale du gestionnaire d’ouverture d’URI. |
| [`bell`](https://wezterm.org/config/lua/window-events/bell.html) | Pas de fonction de rappel utilisateur pour la sonnerie du terminal. Les [notifications](guide/workspace.md#read-notifications) sont distinctes. |
| [`user-var-changed`](https://wezterm.org/config/lua/window-events/user-var-changed.html) | Utilisez les [événements sémantiques](extensions/chat.md#semantic-events) dans le chat pour les programmes qui coopèrent. Pas d’abonnement aux changements des variables de volets. |
| [`window-config-reloaded`](https://wezterm.org/config/lua/window-events/window-config-reloaded.html) | Enregistrez les paramètres ou exécutez `gladterm plugin reload window-events` pour recharger le fichier Lua. Le nouvel état reçoit `window-config-reloaded`. |
| [`window-focus-changed`](https://wezterm.org/config/lua/window-events/window-focus-changed.html) | Vérifiez `e.focused` lors de `window-focus-changed` ou de toute autre mise à jour. |
| [`window-resized`](https://wezterm.org/config/lua/window-events/window-resized.html) | Utilisez `e.width` et `e.height` pour les pixels logiques. Lisez les dimensions des cellules du PTY avec `cli list --json`. |

## Passer d’une machine à l’autre

WezTerm propose des [domaines de multiplexeur](https://wezterm.org/multiplexing.html) et un [client SSH](https://wezterm.org/ssh.html). Pour un shell distant ordinaire, continuez à utiliser `ssh host` dans Terminal. Pour garder les sessions actives indépendamment de cette connexion, utilisez la [configuration d’hôte distant](guide/remote.md) de GladTerm.

1. Exécutez la même version de GladTerm sur deux ordinateurs de confiance. Voyez [quels systèmes peuvent servir d’hôte et d’application de bureau](guide/remote.md). Sur l’hôte, démarrez si nécessaire un service et une session avec `gladterm open --detach`. L’hôte possède le PTY, l’historique, le shell et l’application.
2. Vérifiez la clé de l’hôte et configurez votre alias OpenSSH sur l’ordinateur de bureau. Ouvrez Hôtes avec Ctrl+Shift+H et fournissez l’alias ainsi que le chemin du socket de contrôle de l’hôte. La connexion utilise le transfert de socket Unix.
3. Connectez-vous ou observez depuis Sessions. Plusieurs observateurs peuvent partager l’écran. Un seul client contrôle la saisie et la taille du terminal. Choisissez **Libérer** sur ce client, puis **Contrôler** sur l’autre pour transférer le contrôle. Les nouveaux onglets suivent l’hôte actif. Les vues Fichiers et Git font toujours référence au projet de l’ordinateur de bureau.
4. Après déconnexion, utilisez F5 dans le volet déconnecté pour vous reconnecter. Inspectez l’écran avant de reprendre la saisie. Ne répétez jamais une commande précédente simplement parce que la réponse a été perdue.

Un client peut partir et revenir pendant que le service de l’hôte continue de tourner. Pour [enregistrer une disposition](guide/workspace.md#restore-a-window), fermez toute la fenêtre en laissant vos onglets ouverts. Exécutez `gladterm` pour la restaurer automatiquement. Reconnectez-vous séparément aux autres cibles SSH. Un service redémarré ne peut pas ressusciter ces processus. Gardez l’interface de contrôle des fenêtres du bureau en local. Le transfert du socket de l’hôte donne accès aux sessions et doit être limité à un compte de confiance.

## Vérifier le comportement du terminal

**Rendu.** GladTerm dessine avec GPUI, avec des dispositions Terminal et chat distinctes. L’application active voit des lignes et des colonnes. Le contenu des cartes du chat peut revenir à la ligne sans déplacer le curseur de l’application. Utilisez les [paramètres](guide/configuration.md) pour choisir une famille à chasse fixe installée, la taille du texte, le comportement de la molette et les couleurs. [Importez les couleurs](theme.md#save-and-exchange-colors) de WezTerm ou de nombreux autres terminaux. La [configuration des polices](https://wezterm.org/config/lua/config/font.html) et l’[option de moteur de rendu](https://wezterm.org/config/lua/config/front_end.html) de WezTerm sont propres à son moteur.

**Protocoles.** La [grille](../src/screen.rs) annonce `TERM=xterm-256color` via le [lanceur de session](../src/session.rs). Essayez le mode applicatif des touches de direction, les rapports de souris SGR, le focus et le collage encadré dans les programmes que vous utilisez réellement. Les programmes du volet qui a le focus peuvent copier avec OSC 52, mais jamais lire le presse-papiers. GladTerm prend en charge SIXEL, les graphismes Kitty envoyés par le terminal, animations comprises, les PNG intégrés d’iTerm2, la négociation du clavier Kitty et modifyOtherKeys de xterm. Une valeur de `TERM` identique ne suffit pas à établir la compatibilité.

**Historique et intégration au shell.** La grille conserve 4 000 lignes d’historique et limite l’instantané de recherche de chaque terminal à 4 MiB. La recherche réunit les fragments de lignes produits par les retours à la ligne visuels. Si votre méthode de travail dépend d’un [historique](https://wezterm.org/config/lua/config/scrollback_lines.html) plus important, enregistrez explicitement les sorties importantes. L’[intégration de WezTerm au shell](https://wezterm.org/shell-integration.html) utilise OSC 7 pour les répertoires courants, OSC 133 pour les limites des invites et OSC 1337 pour les variables de volets. GladTerm utilise OSC 133 pour les sauts entre les invites et pour [`gladterm events`](cli.md#events). Il n’utilise jamais OSC 7 pour choisir un dossier et ne possède pas de variables de volets. Les sessions peuvent être [regroupées par projet, dossier courant ou espace de travail](guide/workspace.md#how-groups-work). Après un `cd`, une session passe dans son nouveau projet ou dossier à la prochaine actualisation. Utilisez `gladterm cli spawn --cwd "$PWD"` depuis un shell local pour passer explicitement son répertoire courant.
