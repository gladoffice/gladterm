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
| `before_prompt_send` | Brouillon actuel | Lorsque vous cliquez sur Envoyer ou appuyez sur Entrée. Si un point d’entrée modifie le brouillon, le chat affiche le texte révisé et exécute de nouveau toute la chaîne à votre confirmation. Traiter le même contenu de nouveau devrait le laisser inchangé. |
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

## Extensions en dossier (expérimental)

Une extension en dossier possède ses propres images et peut dessiner à plusieurs emplacements. Cette interface est expérimentale. Sa version est `api = 0` et elle peut changer dans n’importe quelle version de GladTerm, sans transition.

```sh
plugins="${XDG_CONFIG_HOME:-$HOME/.config}/gladterm/plugins"
mkdir -p "$plugins"
cp -ri plugins/blob "$plugins/"
```

Ouvrez **Extensions** avec **Ctrl+Shift+X** et activez **Blob**. L’[exemple](../plugins/blob/main.lua) se place au-dessus de la zone de message du chat et dans la barre d’état d’un volet, et s’anime pendant que l’agent travaille. Son panneau figure dans la palette de commandes sous **blob**. Un nouveau dossier est toujours désactivé. Les paramètres indiquent les emplacements et les fichiers d’une extension avant que vous ne l’activiez.

Pour désactiver une extension, utilisez son interrupteur, **Désactiver cette extension** dans le menu contextuel de tout ce qu’elle dessine, ou `gladterm plugin off blob`. **Désactiver toutes les extensions** dans la palette de commandes les arrête toutes. `gladterm --no-plugins` et `GLADTERM_NO_STARTUP=1` démarrent l’application de bureau sans aucune extension.

### Fichiers

`plugins/ID/` contient `plugin.toml`, `main.lua` et les images. L’ID est le nom du dossier et compte de 1 à 32 lettres ASCII, chiffres, tirets ou traits de soulignement.

```toml
id = "blob"
name = "Blob"
version = "1.0"
api = 0
places = ["composer", "status", "dock"]
```

Les cinq champs sont obligatoires, et un champ ou un emplacement inconnu est une erreur. Un dossier contient au plus 256 fichiers sur quatre niveaux. Les liens et les noms qu’un autre système ne peut pas enregistrer sont des erreurs.

| Emplacement | Où |
| --- | --- |
| `composer` | Au-dessus de la zone de message du chat, sur 96 pixels de haut au maximum. Il disparaît pendant que le volet attend une autorisation ou une réponse. |
| `status` | La barre d’état d’un volet. Un volet étroit l’omet. |
| `dock` | Un panneau que vous ouvrez depuis la palette de commandes ou avec `gladterm plugin open ID` |

Jusqu’à trois extensions se partagent `composer` ou `status`, dans l’ordre de `enabled_plugins`.

### `view(ctx)` et `on(event)`

`view(ctx)` renvoie ce qu’il faut dessiner à un emplacement, ou `nil` pour ne rien afficher. GladTerm l’appelle lorsqu’un emplacement visible a besoin d’un nouvel affichage, et ne l’appelle jamais pour animer une image.

| Champ | Valeur |
| --- | --- |
| `place` | `composer`, `status` ou `dock` |
| `width`, `height` | La place disponible en pixels |
| `dark`, `language` | L’apparence et la langue de la fenêtre |
| `pane`, `session` | Des nombres, ou `nil` |
| `agent` | Par exemple `claude`, ou `nil` |
| `status` | `ready`, `working`, `approval`, `blocked`, `completed` pendant cinq secondes après un tour, `failed`, `interrupted`, `running`, `exited`, `unavailable` ou `unknown` |
| `certain` | Indique si l’agent a signalé lui-même cet état. Sinon, GladTerm l’a lu à l’écran. |
| `tool` | Le type de l’outil en cours, à savoir `command`, `read`, `edit`, `search`, `agent` ou `other`, ou `nil`. Seul le chat le connaît, et pas pour tous les agents. |

Une extension ne reçoit jamais de commandes, de chemins, de messages ni le contenu d’un terminal.

`on(event)` est facultatif. Un appui sur un bouton l’appelle avec `kind = "click"` et l’`id` du bouton. Tous les emplacements visibles sont ensuite redessinés.

### Ce qu’une extension peut dessiner

| `kind` | Champs |
| --- | --- |
| `row`, `column` | `children`, `gap`, `align` (`start`, `center`, `end`) |
| `text` | `text`, `style` (`body`, `heading`, `muted`, `code`), `color` |
| `image` | `file`, `label`, `width`, `height` |
| `icon` | `file` (SVG), `label`, `size`, `color` |
| `button` | `id`, `text` ou `icon` avec `label` |
| `copy` | `text` |
| `progress` | `value` de 0 à 1 |

`color` vaut `text`, `muted`, `accent`, `warning` ou `error`. Une image a besoin d’un `label` pour les lecteurs d’écran. Une image animée se répète tant que l’état est `working` et n’est jouée qu’une fois sinon. Elle reste immobile si le système demande de réduire les animations.

### Limites

- Un arbre compte au plus 200 éléments sur 8 niveaux et 16 KiB de texte.
- `view` et `on` s’exécutent au plus dix fois par seconde. Seul l’état le plus récent compte. Toutes les images avancent ensemble, au plus cinq fois par seconde. GladTerm ne demande rien de nouveau tant qu’aucun emplacement n’est visible.
- Chaque appel est soumis aux limites d’une [vue dans un panneau fixe](#add-a-custom-docked-view). Une extension ne peut en outre utiliser qu’une seconde de temps processeur au maximum par période de dix secondes.
- Un fichier image fait au plus 1 MiB, et l’ensemble des images décodées d’une extension au plus 16 MiB. Un fichier SVG fait au plus 64 KiB, et l’ensemble des SVG 256 KiB.
- Toute erreur arrête l’extension. Les paramètres et le panneau affichent la raison et **Recharger**. GladTerm ne la redémarre jamais de lui-même.

Une extension ne peut ni envoyer de message, ni saisir du texte, ni répondre à une demande d’autorisation, ni lancer un programme. Un appui sur elle laisse le clavier là où il était, sauf qu’un appui dans un autre volet sélectionne ce volet, comme partout dans celui-ci. N’installez tout de même que des extensions de confiance, car Lua s’exécute dans le processus de l’application de bureau.

`native-ui/tests/run.sh native-ui/tests/plugin_packages.py` teste l’interrupteur, l’exemple et une extension qui occupe tous les emplacements à côté d’une demande d’autorisation.
