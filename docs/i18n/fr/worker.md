# Étendre GladTerm

## Points d’extension

Utilisez un [adaptateur de chat](chat-adapters.md) pour démarrer un programme et afficher ses messages. Le [guide des extensions](extensions/README.md) couvre les points d’entrée de chat, les scripts de démarrage et les vues des panneaux fixes.

### Chat intégré et programmes d’origine

Les sessions gérées de Claude Code et Codex utilisent des adaptateurs Rust intégrés. Voir l’[intégration des agents](agents.md) pour le contrôle des sessions, les demandes d’autorisation et la gestion des événements. Ce qu’un agent peut faire avec la ligne de commande relève de [règles spécifiques](cli.md#permissions-of-agents).

### Ajouter des points d’entrée Lua au chat intégré

Exécutez ces commandes depuis la racine du dépôt pour essayer les exemples dans votre chat local. GladTerm laisse les exemples désactivés par défaut.

```sh
dir="${XDG_CONFIG_HOME:-$HOME/.config}/gladterm/chat-hooks"
mkdir -p "$dir"
cp -i plugins/chat-hooks/10-privacy.lua "$dir/"
cp -i plugins/chat-hooks/20-language.lua "$dir/"
```

Revenez à un chat géré et appuyez sur **F5**. Saisissez `你好`, une espace et `private@example.com`, puis appuyez sur Entrée. Le brouillon devrait maintenant indiquer `请用中文回答。` en première ligne et `你好 [email]` à la suivante. Vérifiez-le et renvoyez-le. Les points d’entrée bloquent les messages contenant `PRIVATE:`. Pour les désactiver, retirez les scripts du répertoire et appuyez sur F5 dans chaque chat ouvert. L’[exemple d’e-mail](../plugins/chat-hooks/10-privacy.lua) remplace une adresse précise. L’[exemple de langue](../plugins/chat-hooks/20-language.lua) vérifie une plage courante de caractères Han et peut confondre du texte japonais ou du code avec du chinois.

Les fichiers `.lua` ordinaires de ce répertoire s’exécutent dans l’ordre des noms de fichiers. Chaque script reçoit en entrée la sortie du précédent. Chacun possède un état Lua distinct sur le thread de travail du chat actuel. Le rechargement recrée les états, et quitter la vue les libère. Le point d’entrée est `function handle(event)`. La valeur de `event.harness` est `claude`, `codex` ou le nom de fichier d’un adaptateur de chat tiers sans le suffixe `.chat.lua`. Le [mode ACP](agents.md#two-way-acp) utilise NAME indiqué au lancement. Les deux modes utilisent les mêmes points d’entrée pour un nom donné. Le chat en mode brouillon uniquement ne comporte pas d’action d’envoi.

| event.kind | event.text | Moment d’exécution du point d’entrée |
| --- | --- | --- |
| `before_prompt_send` | Brouillon actuel | Lorsque vous cliquez sur Envoyer ou appuyez sur Entrée. Si un point d’entrée modifie le brouillon, le chat affiche le texte révisé et exécute de nouveau toute la chaîne à votre confirmation. Traiter le même contenu de nouveau devrait le laisser inchangé. `gladterm agent message` exécute la même chaîne, même quand aucun chat n’est ouvert, et n’envoie rien si un point d’entrée modifie ou bloque le texte. |
| `before_message_display` | Texte complet du message de l’assistant accumulé jusqu’à présent | Une fois par message modifié dans chaque lot d’événements, avant la mise en page Markdown. Le rechargement traite aussi les enregistrements existants. |

`event.initial` indique si le chat lit les premiers enregistrements. `event.complete` indique si l’adaptateur a marqué le message comme terminé. Pour l’envoi d’un brouillon, ces valeurs sont respectivement `false` et `true`. Renvoyez `{}` pour conserver le texte d’origine, `{text = "…"}` pour le remplacer ou `{block = "reason"}` pour arrêter le traitement. Les points d’entrée peuvent renvoyer jusqu’à 64 KiB de texte. L’envoi nécessite toujours un brouillon de 64 KiB au maximum et un état approprié de l’écran d’origine. Si un script de saisie échoue, le chat conserve le brouillon. Si le traitement de la sortie échoue, appuyez sur F6 pour voir l’écran d’origine. Les scripts ne peuvent modifier ni les outils, ni les autorisations, ni les conditions d’envoi.

Les points d’entrée s’exécutent dans un [Lua restreint](../shared/lua_script.rs), avec 8 MiB par état. Chaque appel dispose d’un budget d’environ 2 millions d’instructions ou 100 ms de temps processeur, vérifié à intervalles d’instructions. Les scripts n’ont accès ni aux fichiers ni au réseau. Chargez uniquement des scripts de confiance, puisqu’ils peuvent lire les messages et les réponses. L’écran d’origine et le fichier d’événements peuvent toujours contenir des réponses non filtrées, et du texte sensible peut apparaître dans les fragments transmis avant le filtrage. Les filtres d’affichage ne constituent pas une frontière de sécurité.

### Ajouter la traduction ou le masquage de données sensibles

Si vous étendez les points d’entrée, laissez d’abord les utilisateurs choisir leur langue préférée. Pour la détection automatique, ne comptez que le langage naturel, en excluant le code, les chemins et les citations. Privilégiez la préférence de la session lorsque les messages sont courts ou multilingues. Pour que le modèle d’origine réponde dans une langue donnée, ajoutez la préférence par le point d’entrée d’envoi du programme d’origine. Pour préserver la conversation originale, traduisez les passages de prose terminés de façon asynchrone, paragraphe par paragraphe. Conservez le texte d’origine, le code, les destinations des liens et le libellé exact des demandes d’autorisation. Relire l’historique ne doit jamais envoyer un nouveau message au modèle d’origine.

Examinez les modifications du texte sortant avant l’envoi.

## Ajouter une vue personnalisée dans un panneau fixe

Une vue dans un panneau fixe peut afficher une liste de vérification ou de commandes courantes. Elle possède son propre état Lua.

```sh
views="${XDG_CONFIG_HOME:-$HOME/.config}/gladterm/views"
mkdir -p "$views"
cp -i plugins/views/snippets.lua "$views/"
```

Appuyez sur **Ctrl+Shift+P**, recherchez **snippets** et appuyez sur **Entrée**. Cliquez sur **Show Rust checks** pour changer de liste de commandes, puis cliquez sur **Copier** sur une ligne pour copier cette commande. Copier une commande ne modifie pas le terminal. Après avoir édité la copie installée, cliquez sur **Recharger** pour la recharger et réinitialiser l’état temporaire de la vue. Cliquez sur le bouton de fermeture de la barre de titre de la vue pour libérer l’instance. Pour désinstaller la vue, fermez-la et supprimez la copie installée.

Utilisez la palette de commandes ou `gladterm plugin open snippets` pour ouvrir une vue. `gladterm plugin reload snippets` affiche une erreur dans le fichier, le cas échéant. Voir les [commandes d’extensions](cli.md#plugins-ssh-hosts-and-updates).

Par exemple, enregistrez ce fichier sous `review.lua` dans le même répertoire, rouvrez la palette de commandes et sélectionnez **review**.

```lua
local checked = false
function view(event)
    if event.id == "check" then checked = not checked end
    return {
        {kind = "heading", text = "Pre-commit checks"},
        {kind = "text", text = event.root},
        {kind = "copy", text = "git diff --cached --check"},
        {kind = "button", id = "check", text = checked and "Checked, click to undo" or "Mark as checked"},
    }
end
```

Le premier appel à `view(event)` reçoit `kind = "open"`. Cliquer sur un bouton ordinaire déclenche un appel avec `kind = "click"` et l’`id` du bouton. Renvoyez la nouvelle disposition complète à chaque fois. Les lignes apparaissent de haut en bas dans l’ordre du tableau et vous pouvez les faire défiler si elles débordent. L’hôte dessine et gère directement les boutons Copier, sans fonction de rappel Lua ni valeur masquée à copier.

- Renvoyez 1 à 64 lignes. Définissez le `kind` de chaque ligne à `heading`, `text`, `copy` ou `button`. Le champ `text` doit être une ligne unique non vide de 1 024 caractères imprimables au maximum. Chaque bouton nécessite aussi un `id` unique dans la disposition, de 1 à 32 lettres ASCII, chiffres, tirets ou traits de soulignement.
- `event.root` est le chemin du projet sur le contrôleur local.
- Chaque vue ouverte a son propre thread de travail Lua. Les scripts peuvent atteindre 256 KiB et le tas Lua est limité à 8 MiB. Le chargement et chaque fonction de rappel disposent de budgets séparés d’environ 2 millions d’instructions ou 100 ms de temps processeur, selon la première limite atteinte. Si une limite est atteinte ou si une autre erreur survient, la vue en affiche la cause. Corrigez le problème et cliquez sur **Recharger**. Le shell reste utilisable. N’installez que des scripts de confiance. Les points d’entrée Lua ne peuvent pas interrompre une fonction C en cours d’exécution, et un plantage de la machine virtuelle peut affecter le processus entier.

Après la compilation, exécutez `native-ui/tests/run.sh native-ui/tests/dock_plugin.py` pour tester l’installation, les changements de listes de commandes, la copie, les délais d’expiration, le rechargement après correction et la fermeture de la vue sous Xvfb avec un HOME isolé.

## Se rétablir après une erreur de script

Une vue fixe, un convertisseur de chat et ses points d’entrée conservent leur code chargé quand vous remplacez ou supprimez un fichier. **Recharger** dans un panneau fixe ou **F5** dans le chat lance un nouveau processus de travail avec les fichiers désormais présents sur le disque. Un point d’entrée supprimé sort de la chaîne. Pour une vue ou un adaptateur manquant, restaurez le fichier avant de recharger, ou fermez la vue. Si un point d’entrée d’envoi échoue, vérifiez le brouillon avant de l’envoyer à nouveau. Un motif de blocage vous indique ce qu’il faut changer dans le brouillon.

Un [producteur d’événements Rust](chat-adapters.md#events) s’exécute comme programme d’origine dans son pseudo-terminal. L’application de bureau lit ses événements sur un fil de travail du chat. Fermer le chat arrête ce fil et laisse le programme tourner. Démarrez une nouvelle session pour utiliser une fonction de lancement modifiée. Si le fichier d’événements dépasse 1 Mio, continuez dans le terminal et raccourcissez le journal à la source.

GladTerm affiche jusqu’à 512 caractères d’une erreur de script ou d’un motif de blocage sur une seule ligne.

Après la compilation, exécutez `python3 native-ui/tests/plugin_offline.py` pour tester les échecs du lanceur et de la relecture sans affichage ni service. Exécutez `native-ui/tests/run.sh native-ui/tests/plugin_stress.py` pour tester dix vues ouvertes, les mises à jour, la suppression, la saisie au clavier et le nettoyage des processus de travail.

## Extensions en dossier (expérimental)

Une extension en dossier possède ses propres images et peut dessiner à plusieurs emplacements. Cette interface est expérimentale. Sa version est `api = 0` et elle peut changer dans n’importe quelle version de GladTerm, sans transition.

```sh
gladterm plugin install plugins/blob
gladterm plugin list
```

Ouvrez **Extensions** avec **Ctrl+Shift+X** et activez **Blob**. L’[exemple](../plugins/blob/main.lua) se place au-dessus de la zone de message du chat et dans la barre d’état d’un volet, et s’anime pendant que l’agent travaille. Son panneau figure dans la palette de commandes sous **blob**. Un nouveau dossier est toujours désactivé. Les paramètres indiquent le nom, la version, l’ID, les emplacements, les [parties qu’elle peut remplacer](#replace-a-part-of-the-window), les événements et les fichiers d’une extension avant que vous ne l’activiez.

**Installer et mettre à jour.** La commande installe un nouveau dossier. Elle lit les fichiers avant de demander l’autorisation pour un agent. Pour examiner vous-même un dossier ou mettre à jour une copie existante, copiez son chemin absolu, ouvrez **Extensions** et choisissez **Coller le chemin**. Examinez les lignes retirées et ajoutées ainsi que les tailles et les sommes de contrôle des ressources binaires ou volumineuses. **Retour** annule. **Installer** ou **Mettre à jour** n’écrit que les octets examinés. Si les fichiers installés ont changé pendant l’examen, recommencez.

GladTerm vérifie une copie temporaire à côté de la destination et la met en place en la renommant. La dernière version reste dans `plugins/.ID.previous`. La mise à jour d’une extension activée la recharge dans cette application de bureau. Les autres applications de bureau en cours d’exécution peuvent utiliser `gladterm plugin reload ID`. Pour supprimer le dossier, sa sauvegarde et son [état enregistré](#saved-state), désactivez d’abord l’extension puis exécutez `gladterm plugin remove ID`. L’installation, la mise à jour, la suppression et l’activation d’une extension oublient toutes ses réponses [**Toujours autoriser**](#buttons-that-run-a-command) et l’autorisation d’exécuter son [programme](#a-program-of-the-plugin), car les fichiers sous cet ID peuvent être différents.

Pour désactiver une extension, utilisez son interrupteur, **Désactiver cette extension** dans le menu contextuel de ses zones (sauf le coin du chat, transparent à la souris), ou `gladterm plugin off blob`. **Désactiver toutes les extensions** dans la palette de commandes les arrête toutes. `gladterm --no-plugins` et `GLADTERM_NO_STARTUP=1` démarrent l’application de bureau sans aucune extension.

### Fichiers

`plugins/ID/` contient `plugin.toml`, `main.lua` et les images. L’ID est le nom du dossier et compte de 1 à 32 lettres ASCII, chiffres, tirets ou traits de soulignement.

```toml
id = "blob"
name = "Blob"
version = "1.0"
api = 0
places = ["composer", "status", "dock"]
```

Ces champs sont obligatoires, sauf qu’une extension avec [`replaces`](#replace-a-part-of-the-window) peut omettre `places`. `events` et `program` sont facultatifs, voir les [événements](#events) et [un programme](#a-program-of-the-plugin). Un champ, un emplacement ou un événement inconnu est une erreur. Utilisez au plus 256 fichiers et 256 sous-dossiers, jusqu’à quatre niveaux de profondeur. Une extension peut avoir jusqu’à 16 Mio au total, 16 Kio pour le manifeste, 256 Kio pour `main.lua` et 1 Mio par autre fichier. Utilisez des fichiers ordinaires et des noms portables. Les liens, les fichiers spéciaux, les barres obliques inverses et les noms de périphériques Windows sont des erreurs.

Ajoutez une ligne telle que `refresh = 5` pour appeler `view` toutes les cinq secondes pour chaque emplacement visible de la fenêtre active. Indiquez un nombre entier de secondes, au moins un. Sans cette ligne, `view` ne s’exécute que lorsque quelque chose change.

Ajoutez `themes = ["colors/night.json"]` pour proposer des fichiers de thème du dossier. Choisissez **Importer un thème** à côté d’un fichier dans **Extensions** pour le prévisualiser dans l’importateur de thèmes habituel. L’installation, la mise à jour ou l’activation d’une extension n’applique jamais un thème.

| Emplacement | Où |
| --- | --- |
| `composer` | Au-dessus de la zone de message du chat, sur 96 pixels de haut au maximum. Il disparaît pendant que le volet attend une autorisation ou une réponse. |
| `status` | La barre d’état d’un volet. Un volet étroit l’omet. |
| `dock` | Un panneau que vous ouvrez depuis la palette de commandes ou avec `gladterm plugin open ID` |
| `tab` | À côté du point d’activité d’un onglet de terminal visible. Chaque extension dispose d’au plus 24 pixels de large. Les onglets étroits l’omettent. |
| `toolbar` | À côté de l’état de la fenêtre quand celle-ci fait au moins 1 050 pixels de large et qu’il reste de la place après les commandes des onglets. Les boutons rejoignent l’ordre de navigation au clavier de la barre. |
| `strip` | Sous la grille d’un terminal que vous contrôlez. Choisissez **Paramètres → Terminal → Hauteur de la bande des extensions** (24 à 96 pixels, 48 par défaut). Les volets bas l’omettent. |
| `corner` | En bas à droite de la liste des messages du chat. Uniquement `image` et `text`, éventuellement en lignes ou en colonnes. Les clics et le défilement atteignent les messages. Il disparaît tant qu’une réponse est attendue. |

Jusqu’à trois extensions se partagent chaque emplacement hors d’un panneau fixe, dans l’ordre de `enabled_plugins`. La bande ne prend des lignes au terminal qu’après qu’une extension y a renvoyé un arbre pour la première fois. Les résultats `nil` ultérieurs et les questions en attente laissent l’espace réservé vide, pour que le terminal garde sa taille. Désactiver la dernière extension qui utilise la bande rend l’espace à la grille.

### Remplacer une partie de la fenêtre

Une extension peut proposer de dessiner certaines parties de la fenêtre à la place de GladTerm :

```toml
replaces = ["empty-window", "chat-welcome", "tab-content", "status-content"]
```

| Partie | Ce que c’est |
| --- | --- |
| `empty-window` | La page d’une fenêtre sans onglets, et l’espace à côté d’un panneau fixe |
| `chat-welcome` | La page d’un chat sans messages. Elle disparaît tant que le volet attend une réponse. |
| `tab-content` | La marque et le titre d’un onglet de terminal visible, mais pas d’un onglet étroit. Uniquement `image`, `icon`, `text` et `original`, éventuellement en lignes ou en colonnes. Les clics, le glisser-déposer, l’infobulle, le point d’activité et le bouton de fermeture restent ceux de l’onglet. Le menu de l’onglet permet de désactiver l’extension. |
| `status-content` | La gauche de la barre d’état avec le numéro du terminal. GladTerm la dessine lorsqu’il y a un message, dans un volet étroit et pour un terminal distant. |

Rien ne change tant que vous n’avez pas choisi l’extension pour une partie dans **Extensions**, sous son interrupteur. Une partie n’a qu’une extension à la fois : en choisir une autre la remplace. `plugin_parts` dans `settings.json` conserve ce choix. Un agent ne peut pas le modifier.

`view(ctx)` reçoit le nom de la partie dans `ctx.place`. La partie peut contenir une fois `{kind = "original"}`, c’est-à-dire ce que GladTerm y aurait dessiné. GladTerm dessine lui-même toute la partie pendant que l’extension démarre, lorsque `view` renvoie `nil` ou ne répond pas pendant cinq secondes, et après une erreur ou lorsque vous désactivez l’extension.

La grille du terminal, la zone de message, les demandes d’autorisation et autres questions, les vérifications avant collage et les paramètres ne peuvent pas être remplacés.

### `view(ctx)` et `on(event)`

`view(ctx)` renvoie ce qu’il faut dessiner à un emplacement, ou `nil` pour ne rien afficher. GladTerm l’appelle lorsqu’un emplacement visible a besoin d’un nouvel affichage, et ne l’appelle jamais pour animer une image.

| Champ | Valeur |
| --- | --- |
| `place` | L’un des noms d’emplacement et de partie ci-dessus |
| `width`, `height` | La place disponible en pixels |
| `dark`, `language` | L’apparence et la langue de la fenêtre |
| `pane`, `session` | Des nombres, ou `nil` |
| `agent` | Par exemple `claude`, ou `nil` |
| `status` | `ready`, `working`, `approval`, `blocked`, `completed` pendant cinq secondes après un tour, `failed`, `interrupted`, `running`, `exited`, `unavailable` ou `unknown` |
| `certain` | Indique si l’agent a signalé lui-même cet état. Sinon, GladTerm l’a lu à l’écran. |
| `tool` | Le type de l’outil en cours, à savoir `command`, `read`, `edit`, `search`, `agent` ou `other`, ou `nil`. Seul le chat le connaît, et pas pour tous les agents. |

Une extension ne reçoit jamais de commandes, de chemins, de messages ni le contenu d’un terminal.

`on(event)` est facultatif. Un appui sur un bouton l’appelle avec `kind = "click"` et l’`id` du bouton. Tous les emplacements visibles sont ensuite redessinés.

### Événements

Nommez dans `plugin.toml` les autres événements que l’extension souhaite recevoir, par exemple `events = ["agent.status", "pane.focused"]`. `click`, `result` et `program` n’ont pas besoin d’entrée. `event.kind` contient le nom.

| Événement | Champs |
| --- | --- |
| `agent.status` | `session`, `agent`, `status`, `previous`. Pour chaque session locale, avec les mots de `gladterm events` |
| `agent.tool` | `session`, `pane`, `agent` et `tool`, qui vaut `nil` une fois l’outil terminé. Uniquement pour l’agent d’un emplacement où l’extension est visible, et une fois pour chacun de ces emplacements |
| `command.finished` | `session` et `exit_code`, s’il est connu. Nécessite l’intégration au shell |
| `pane.focused` | `pane` et `session`, qui vaut `nil` pour un outil ou un terminal distant |
| `theme.changed` | `dark` |
| `program` | `data`, un message du [programme](#a-program-of-the-plugin) |
| `result` | `command`, `id` du bouton s’il en a un, `ok`, et `value` ou `error` |

Une extension ne reçoit des événements que tant que l’un de ses emplacements est visible. Un emplacement vide compte aussi : `view` peut donc renvoyer `nil` jusqu’à ce que quelque chose se produise. GladTerm ne demande `agent.status` et `command.finished` au service que tant qu’une extension visible les souhaite, et pour `agent.status` le service vérifie toutes les sessions une fois par seconde. Parmi plusieurs événements d’un même type et d’une même session qui attendent une extension lente, seul le plus récent arrive.

Les événements ne font qu’informer. Ils ne peuvent rien arrêter ni modifier, et ne contiennent ni commande, ni chemin, ni texte. Les seules exceptions sont la `value` d’une commande que l’extension a lancée elle-même et les `data` de son propre programme.

### État enregistré

Une extension peut conserver une petite valeur, comme un compteur ou un choix de l’utilisateur :

```lua
function on(event)
    if event.id == "add" then saved.set({count = (saved.get() or {count = 0}).count + 1}) end
end
```

`saved.set(value)` accepte du texte, un nombre, un booléen ou une table, jusqu’à 64 KiB en JSON et 16 niveaux, et `nil` la supprime. `saved.get()` renvoie la dernière valeur ou `nil`. Utilisez les deux à l’intérieur de `view` et de `on`. GladTerm écrit la valeur après l’appel, sauf si l’appel a échoué, dans un fichier que vous seul pouvez lire. Il s’agit de `~/.local/state/gladterm/plugins/ID.json` ou d’un fichier sous `XDG_STATE_HOME`, et de `%LOCALAPPDATA%\gladterm\plugins\ID.json` sous Windows. N’y conservez pas de mots de passe.

La valeur survit aux mises à jour et à la désactivation de l’extension. `gladterm plugin remove ID` la supprime. Avec plusieurs applications de bureau, la dernière qui écrit l’emporte. Un fichier endommagé compte comme une absence de valeur.

### Boutons qui lancent une commande

Un bouton avec `run` au lieu de `on(event)` lance une [commande de GladTerm](commands.md) :

```lua
{kind = "button", text = "Split", run = {"pane split", side = "right"}}
{kind = "button", text = "Read", id = "read", run = {"terminal read", {pane = 3}}}
```

Il prend la forme de `gladterm.command` : le nom, les arguments par nom, et une table avec `pane`, `session`, `tab` ou `focus`. Sans cible, il agit sur le volet de l’emplacement. L’infobulle affiche la commande entière. Tant que la fenêtre affiche une grille de terminal, elle ne contient que le nom de la commande, ou l’ID de l’extension pour les autres boutons. Tant qu’une réponse est attendue, les extensions n’ont pas d’infobulles. Les lecteurs d’écran entendent toujours la commande entière.

- Seule votre propre pression le lance, avec la souris, le clavier ou un lecteur d’écran. Lua, un événement et `gladterm plugin press` ne le peuvent pas. Une touche maintenue compte une fois, au moment où vous la relâchez. Une pression dans les 0,4 seconde qui suivent l’apparition ou le changement de la commande ne compte pas, pas plus qu’une pression sur une vue qui appartient encore au volet que vous venez de quitter. Le clavier atteint les boutons de `toolbar`, voir son emplacement ci-dessus.
- L’appelant est l’extension, en tant que `plugin:ID`, et non vous. Les [autorisations des agents](cli.md#permissions-of-agents) s’appliquent à elle : la disposition est autorisée ; la lecture, la saisie et la gestion demandent. Elle ne peut pas écrire dans le dossier des paramètres de GladTerm.
- La saisie dans un terminal existant demande à chaque fois, même si la saisie est autorisée dans les paramètres. La question affiche le texte entier et le terminal. Elle est refusée tant qu’un agent y attend une approbation.
- **Toujours autoriser** est lié à l’ID et dure jusqu’à ce que vous mettiez à jour, supprimiez ou activiez l’extension. Une réponse à la question d’une version antérieure n’est pas enregistrée. Si vous modifiez vous-même les fichiers d’une extension activée, elle reste. Vous pouvez aussi la retirer dans les paramètres.
- Les boutons ne peuvent pas lancer `events`, `permission`, les commandes du lanceur comme `guide`, les commandes avec un mot de passe, ni quoi que ce soit hors du catalogue. Une commande compte au plus 1024 caractères.
- Si l’extension s’arrête, sa question ouverte disparaît et GladTerm n’attend plus sa commande. Ce que la commande a déjà fait reste. Un échec apparaît dans la fenêtre, et `result` en informe l’extension.
- Au plus huit commandes d’une extension peuvent être en cours ou avoir un résultat qu’elle n’a pas encore lu.

### Un programme de l’extension

Une extension qui a besoin de fichiers, du réseau ou d’un autre langage peut apporter un programme. Contrairement à Lua, **il peut faire tout ce que vous pouvez faire, et GladTerm ne peut pas le limiter.**

```toml
program = ["python3", "helper.py"]
```

La liste contient le programme et ses arguments, sans shell, sur 512 octets au maximum. Un simple nom est cherché dans le `PATH` de l’application de bureau. Un nom avec une barre oblique, comme `./tool`, est un fichier de l’extension, qui doit avoir le droit d’exécution. L’installation ne conserve pas ce droit : nommez plutôt un interpréteur. Le programme démarre dans le dossier de l’extension.

- Il ne démarre jamais de lui-même. Activez l’extension puis **Exécuter son programme** sous elle dans **Extensions**, qui affiche la commande entière. Un agent ne peut pas le faire, et une extension ne peut pas le faire pour elle-même.
- Votre réponse vaut exactement pour ces fichiers. La mise à jour d’une extension dotée d’un programme désactive l’extension. Si un fichier change d’une autre façon, l’extension s’arrête à son prochain démarrage et le signale. Désactivez puis réactivez **Exécuter son programme** pour autoriser les nouveaux fichiers. Le programme doit donc écrire ses propres fichiers ailleurs.
- Il démarre avec l’extension, lorsqu’un de ses emplacements est visible pour la première fois, et se termine avec elle. Chaque processus de l’application de bureau a le sien. Désactiver l’extension termine aussitôt le programme et ce qu’il a lancé, sans signal qu’il puisse traiter. Sous Linux et macOS, un processus qui quitte son groupe de processus peut subsister. Sur ces systèmes, la fermeture de l’application de bureau ne termine que le programme lui-même : ce qu’il a lancé doit donc se terminer tout seul.
- `gladterm --no-plugins` et `GLADTERM_NO_STARTUP=1` ne démarrent aucun programme.

Les deux côtés envoient une valeur JSON par ligne. Lua envoie avec `program.send(message)`, et chaque ligne du programme arrive dans `on(event)` avec `kind = "program"` et la valeur dans `data` :

```lua
function on(event)
    if event.kind == "program" then branch = event.data.branch end
end

function view(ctx)
    if program and not asked then asked = program.send({ask = "branch"}) end
    return {kind = "text", text = branch or "…"}
end
```

```python
import json, sys
for line in sys.stdin:
    print(json.dumps({"branch": "main"}), flush=True)
```

`program` vaut `nil` tant que vous n’avez pas autorisé le programme. `program.send` n’attend jamais. Il renvoie `false` si le programme est terminé ou si 16 messages attendent déjà. Un message fait au plus 64 KiB sur 16 niveaux, et une table vide devient `{}`, comme dans l’état enregistré. Une table est soit une liste sans trous, soit une table dont les clés sont du texte. Si 16 lignes du programme attendent, il doit attendre lui aussi. Les lignes arrivent aussi quand aucun emplacement n’est visible.

Une ligne qui n’est pas du JSON ou qui est trop longue arrête l’extension. Il en va de même d’un programme qui se termine par une erreur. Les paramètres et `gladterm plugin status` affichent la raison avec la dernière ligne de sa sortie d’erreur. GladTerm ne le redémarre qu’avec **Recharger** ou `gladterm plugin reload ID`. Un programme qui se termine sans erreur n’est pas relancé, et l’extension continue.

### Ce qu’une extension peut dessiner

| `kind` | Champs |
| --- | --- |
| `row`, `column` | `children`, `gap`, `align` (`start`, `center`, `end`) |
| `text` | `text`, `style` (`body`, `heading`, `muted`, `code`), `color` |
| `image` | `file`, `label`, `width`, `height` |
| `icon` | `file` (SVG), `label`, `size`, `color` |
| `button` | `id` ou `run`, `text` ou `icon` avec `label` |
| `copy` | `text` |
| `progress` | `value` de 0 à 1 |
| `original` | Aucun. Uniquement dans une [partie que l’extension remplace](#replace-a-part-of-the-window) |

`color` vaut `text`, `muted`, `accent`, `warning` ou `error`. Une image a besoin d’un `label` pour les lecteurs d’écran. Une image animée se répète tant que l’état est `working` et n’est jouée qu’une fois sinon. Elle reste immobile si le système demande de réduire les animations.

### Limites

- Un arbre compte au plus 200 éléments sur 8 niveaux et 16 KiB de texte.
- `view` et `on` s’exécutent au plus dix fois par seconde. Seul l’état le plus récent compte. Toutes les images avancent ensemble, au plus cinq fois par seconde. Chaque étape redessine toute la fenêtre : donnez donc peu d’images à une animation. Les images restent immobiles dans une fenêtre inactive. GladTerm ne demande rien de nouveau tant qu’aucun emplacement n’est visible.
- Chaque appel est soumis aux limites d’une [vue dans un panneau fixe](#add-a-custom-docked-view). Une extension ne peut en outre utiliser qu’une seconde de temps processeur au maximum par période de dix secondes.
- Un fichier image fait au plus 1 MiB, et l’ensemble des images décodées d’une extension au plus 16 MiB. Un fichier SVG fait au plus 64 KiB, et l’ensemble des SVG 256 KiB.
- Toute erreur arrête l’extension. Les paramètres et le panneau affichent la raison et **Recharger**. GladTerm ne la redémarre jamais de lui-même.

Une extension ne peut ni envoyer de message, ni saisir du texte, ni répondre à une demande d’autorisation, ni lancer un programme de sa propre initiative. Seule votre pression sur un [bouton avec une commande](#buttons-that-run-a-command) le peut, avec votre autorisation. La seule exception est [son propre programme](#a-program-of-the-plugin) une fois que vous l’avez autorisé, que GladTerm ne peut pas limiter. Un appui sur elle laisse le clavier là où il était, sauf qu’un appui dans un autre volet sélectionne ce volet, comme partout dans celui-ci. N’installez tout de même que des extensions de confiance, car Lua s’exécute dans le processus de l’application de bureau.

`native-ui/tests/run.sh native-ui/tests/plugin_packages.py` teste l’interrupteur, l’exemple et une extension qui occupe tous les emplacements à côté d’une demande d’autorisation. `plugin_parts.py`, dans le même dossier, remplace chaque partie et vérifie qu’elle revient après des erreurs. `plugin_program.py` teste la réponse au sujet d’un programme, sa fin et les fichiers modifiés.
