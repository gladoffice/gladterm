# Automatiser GladTerm

Utilisez la [ligne de commande](cli.md) pour contrôler les fenêtres, les terminaux et les agents, une [action de fenêtre](actions.md) pour un raccourci ou la palette de commandes, ou une [extension](extensions/README.md) pour modifier la présentation du contenu. Une fenêtre et un service d’hôte ont des durées de vie différentes. Une action qui réorganise les volets nécessite une application de bureau en cours d’exécution. Une commande qui démarre un PTY détaché peut s’exécuter sur un hôte sans interface graphique.

## Commencer par une fenêtre

Dans un shell local de GladTerm, exécutez ces commandes. Dans une copie de travail, utilisez le chemin absolu du lanceur compilé ou `./gladterm` à la racine du dépôt.

```bash
pane=$(gladterm tab new --title Monitor --json -- top | jq .pane)
gladterm pane split right --pane "$pane"
gladterm pane split down --whole-tab --size 25% --pane "$pane"
gladterm window rename Monitoring
```

La première commande démarre `top` dans un nouvel onglet en arrière-plan. La première division ouvre un shell à sa droite, la seconde un shell sous les deux. Le nom vous aide à trouver la fenêtre dans le sélecteur du bureau. `gladterm window rename --reset` rétablit le titre automatique. Depuis l’extérieur de GladTerm, ajoutez `--window N` avec un numéro issu de `gladterm window list` si plusieurs fenêtres sont ouvertes. Les noms des commandes et des actions sont identiques dans toutes les langues de l’interface.

[Lua](cli.md#trusted-lua-scripts) peut conserver le numéro de volet renvoyé, choisir la cible suivante et construire une disposition complète. Essayez l’[exemple à trois volets](../examples/window.lua) dans une fenêtre locale réservée à cet essai.

```bash
gladterm lua examples/window.lua "$PWD"
```

## Ouvrir plusieurs projets ensemble

Utilisez [project.lua](../examples/project.lua) avec un ou plusieurs répertoires absolus existants. Depuis la racine du dépôt, essayez les projets du cœur de l’application et de son interface de bureau dans une seule fenêtre locale.

```bash
./gladterm lua examples/project.lua "$PWD/control" "$PWD/native-ui"
```

Chaque répertoire obtient un onglet nommé avec deux volets de même taille qui exécutent le shell de l’hôte. Le focus revient au volet de gauche du premier projet. Revenez à votre onglet d’origine pour terminer toute commande en attente. Le script transmet les chemins à l’identique et n’envoie jamais de saisie aux shells.

Avec plusieurs fenêtres, placez `--window ID` après `lua`. Laissez la fenêtre avec ses nouveaux onglets actifs jusqu’à la fin du script. Les commandes de titre et de division ciblent le volet actif. Si un dossier est absent ou si un volet est trop petit pour être divisé, vérifiez `./gladterm cli list` avant de réexécuter le script. Les onglets déjà créés restent ouverts.

## Démarrer des sessions sans fenêtre

Pour créer des sessions indépendamment de l’application de bureau, utilisez les commandes du service. L’exemple suivant crée deux sessions détachées. Ouvrez Sessions avec Ctrl+Shift+O pour vous connecter à l’une ou à l’autre.

```bash
gladterm open --workspace Web --cd "$PWD" --detach
gladterm open --workspace Web --cd "$PWD" --detach -- top
gladterm list --details
gladterm list --json
```

`gladterm terminal new --wait -- make test` exécute un programme dans une session qui lui est propre et affiche sa sortie et son code de retour. La commande elle-même réussit aussi si le programme échoue : un script doit donc lire `.finished.exit_code` avec `--json`. Voir [Terminaux](cli.md#terminals) pour la saisie et l’attente.

Pour agir lorsqu’un agent a besoin de vous, attendez son [état](cli.md#wait-for-a-status). Cette attente n’envoie jamais de saisie. Pour suivre plusieurs changements, utilisez [`gladterm events`](cli.md#events).

```bash
if state=$(gladterm wait "$id" --until ready,approval --timeout 900); then
  notify-send "Session $id" "$state"
fi
```

L’état `ready` peut provenir de [ce qu’affiche l’agent](agents.md#status-of-agents-without-events) et ne prouve pas qu’une tâche a réussi. Le [serveur MCP](mcp.md) n’offre pas cette fonctionnalité, car il ne donne pas accès aux sessions.

## Choisir un déclencheur

| Déclencheur | Où le code s’exécute | Quand l’utiliser |
|---|---|---|
| Un nouveau PTY | [Démarrage du service](startup.md) via Lua ou un exécutable | Définir le répertoire courant, les arguments et l’environnement. Une reconnexion n’exécute pas le point d’entrée. |
| Une nouvelle fenêtre locale issue de `gladterm open` ou de `gladterm`, sans disposition à restaurer | [window.lua](cli.md) dans un processus de lancement distinct | Créer une disposition une seule fois. Les onglets supplémentaires, la connexion, la restauration, le chat géré et les services ciblés explicitement n’exécutent pas ce point d’entrée. |
| Changements d’onglet, de volet, de focus, de titre et de taille | [Événements de fenêtre](#format-a-running-window-with-lua) sur une tâche Lua dédiée | Mettre en forme l’onglet actif, le titre de la fenêtre et un court état dans la barre d’outils. |
| Saisie de l’utilisateur | [Raccourcis clavier et palette](actions.md) | Attribuer une touche ou rechercher une commande. Les vérifications de contexte s’appliquent toujours. |
| Automatisation locale explicite | [Ligne de commande et Lua](cli.md) ou le client Rust | Disposer les fenêtres, lancer les programmes, lire et écrire dans les terminaux, travailler avec les agents et les fichiers. |
| Une modification dans une fenêtre ou une session | [`gladterm events`](cli.md#events) sous forme de lignes JSON | Réagir dans votre propre programme à une commande terminée, à un nouvel état d’agent ou à un volet fermé. |
| Chat et panneaux fixes | [API des extensions](extensions/README.md) | Afficher un document, traiter les clics sur les boutons, transformer un brouillon local ou filtrer un événement de chat pris en charge. |
| Un client MCP | [Entrée-sortie standard locale](mcp.md) | Répertorier des métadonnées de fenêtres limitées. Autoriser explicitement un ensemble fixe d’actions de disposition pour un seul identifiant de fenêtre. |

## Mettre en forme une fenêtre active avec Lua

Créez `~/.config/gladterm/window-events.lua` sur l’ordinateur où s’exécute l’application de bureau. Utilisez `$XDG_CONFIG_HOME/gladterm` si vous définissez un répertoire absolu de configuration. Enregistrez les paramètres avec **Ctrl+,** puis **Ctrl+S** ou exécutez `gladterm plugin reload window-events` pour charger ou recharger ce fichier sans fermer vos sessions. Chaque fenêtre possède son propre état Lua. Par exemple, comptez les changements d’onglets tout en conservant vos noms d’origine dans la [recherche de fenêtres](guide/terminal.md#scroll-and-find) (**Ctrl+Alt+P**) et la CLI.

```lua
local switches = 0

function window(e)
  if e.kind == "tab-changed" then switches = switches + 1 end
  local prefix = e.focused and "● " or "○ "
  return {
    title = prefix .. (e.title or "GladTerm") .. " · " .. e.tab_title,
    tab_title = string.format("%d/%d", e.tab, e.tabs),
    status = string.format("Pane %d · %d switches", e.pane, switches),
  }
end
```

Renvoyez une table à chaque appel. Chaque champ est facultatif. Omettez un champ pour rétablir l’affichage habituel ou renvoyez `{}` pour réinitialiser les trois champs. Utilisez 1–80 caractères imprimables par libellé. `title` est transmis au gestionnaire de fenêtres du bureau et conserve le suffixe **Observation** en mode lecture seule. `tab_title` modifie le libellé de l’onglet actif. `status` apparaît à côté des onglets dans les fenêtres d’au moins 1 050 pixels logiques de large. Les libellés longs peuvent être tronqués.

La fonction de rappel reçoit une nouvelle table contenant les valeurs actuelles. Calculez toujours les libellés à partir de ces valeurs. Des changements rapides peuvent être regroupés en une seule mise à jour.

| Champ | Signification |
|---|---|
| `kind` | `window-opened` pour le premier volet local ou `window-config-reloaded` après l’enregistrement des paramètres. Les événements suivants sont `tab-changed`, `pane-changed`, `window-focus-changed`, `access-changed`, `window-resized`, `layout-changed` ou `title-changed`. |
| `pane`, `session`, `tab` | Identifiant du volet actif de la fenêtre, numéro de session du service et position de l’onglet à partir de 1. Changer de volet dans une division peut modifier le volet sans modifier l’onglet. |
| `tabs`, `panes` | Nombres dans la fenêtre, onglets inactifs et leurs volets compris. |
| `title`, `tab_title` | Nom personnalisé d’origine de la fenêtre ou `nil`, et libellé d’origine de l’onglet actif. Les libellés renvoyés ne remplacent jamais ces valeurs. |
| `focused`, `watching` | Indicateurs de fenêtre de bureau active et d’accès en lecture seule. |
| `width`, `height` | Dimensions de la fenêtre en pixels logiques. |

L’application de bureau locale vérifie ce fichier au lancement, lorsque vous enregistrez les paramètres et avec `gladterm plugin reload window-events`. Le rechargement recrée l’état Lua. Retirez le fichier et enregistrez les paramètres pour l’arrêter. Les lancements avec `--socket` ou `GLADTERM_NO_STARTUP=1` n’exécutent pas le script. Les boîtes de dialogue et les volets SSH utilisent leurs titres habituels. Les gestionnaires ne reçoivent ni la sortie du terminal ni les frappes clavier et ne peuvent pas émettre de commandes. Utilisez des [scripts de disposition](cli.md) pour les actions.

N’utilisez que des scripts de confiance. Une fois cette fonctionnalité activée, une tâche de fond se met en veille entre les changements et exécute le même [environnement Lua restreint](../shared/lua_script.rs) que les points d’entrée de chat, avec une limite de source de 256 KiB, une limite de mémoire Lua de 8 MiB et une vérification d’exécution toutes les 1 000 instructions. Le point d’entrée ne peut pas interrompre les fonctions natives. Une erreur de script arrête la tâche et rétablit les libellés habituels. Corrigez le fichier et enregistrez les paramètres pour réessayer.

## API Rust

La [crate control](../control/src/lib.rs) définit les identifiants, les groupes, les libellés, les descriptions et les valeurs par défaut des actions. La palette, l’éditeur de raccourcis, la CLI, Lua, les vérifications d’actions MCP et la [référence](actions.md) générée partagent ce catalogue. Régénérez la référence depuis le lanceur compilé avec `./gladterm actions --markdown > docs/actions.md`. Les [types de requêtes et le client](../control/src/client.rs) prennent aussi en charge des opérations avec arguments. Il s’agit d’une crate locale non publiée. Un projet Cargo dans un répertoire voisin peut ajouter `gladterm-control = { path = "../gladterm/control" }` sous `[dependencies]`.

```rust
use gladterm_control::{Action, Client, Request};

fn main() -> std::io::Result<()> {
    let window = Client::connect(None)?;
    let pane = window.call(Request::Spawn { cwd: None, argv: vec![] })?;
    println!("Opened pane {}", pane["pane"]);
    window.call(Request::Perform { action: Action::Rename })?;
    Ok(())
}
```

Chaque requête utilise une connexion Unix de courte durée avec un [gestionnaire de fenêtre](../native-ui/src/tabs/control.rs). Ce gestionnaire applique les modifications sur le thread du bureau. La création d’un onglet ou d’un volet divisé attend la connexion du volet. Un collage attend la décision de l’hôte. Une action de boîte de dialogue retourne dès son invocation et peut nécessiter qu’une personne termine l’opération. Un programme lancé peut tout de même se terminer immédiatement. Une déconnexion ou un délai dépassé peut laisser le résultat inconnu. Inspectez la fenêtre avant d’envoyer une autre commande.

## Identité et confiance

- Le service possède l’état du PTY. Utilisez son identifiant d’instance avec le numéro de session. La fenêtre possède les numéros de volets et les positions d’onglets, numérotées à partir de 1. La position change après une réorganisation.
- Un identifiant de fenêtre explicite a la priorité, puis la variable `GLADTERM_WINDOW` du script de fenêtre, puis la fenêtre de contrôle du PTY appelant désigné par `GLADTERM_SESSION`. Sans indication, une fenêtre locale unique peut être sélectionnée. S’il en existe plusieurs, indiquez-en une. Le client conserve la référence à l’inode du socket pendant toute la durée du script.
- Les applications de bureau locales publient un point de terminaison sous le répertoire d’exécution privé de l’utilisateur. Un processus exécuté sous le même compte peut accéder à cette API. Considérez les appelants de la CLI, les extensions locales ayant accès aux processus et les scripts de disposition comme du code de confiance. Les commandes d’un agent reconnu nécessitent les [autorisations des agents](cli.md#permissions-of-agents), qui ne constituent pas une frontière de sécurité. Le processus MCP expose un ensemble plus restreint d’opérations. Ses restrictions s’appliquent seulement aux appels effectués via MCP.
- Les fenêtres lancées avec `--socket` explicite ignorent l’automatisation de fenêtre. `gladterm cli` et les anciens appels Lua omettent les volets SSH lors de la lecture des métadonnées et de la grille. Pour leurs actions relatives, comme passer à l’onglet suivant, utilisez une fenêtre entièrement locale ou sélectionnez explicitement les volets locaux. Travaillez avec les services distants selon la [procédure d’accès distant](remote.md).
- Les lectures d’écran renvoient le texte du terminal, qui peut contenir des données sensibles. `gladterm cli get-text` peut avoir du retard pour les volets masqués, contrairement à `gladterm terminal read`. Aucune commande ne colle le presse-papiers. `gladterm cli send-text` nécessite le terminal local actif et refuse les caractères de contrôle, les compositions en cours et les états de vérification. Même une seule touche imprimable peut répondre à une question de TUI. N’autorisez jamais une opération à partir d’un texte d’écran, d’une relecture ou d’une notification.

## Limites actuelles

Les scripts de disposition s’exécutent jusqu’à leur terme. La fonction de rappel de fenêtre persistante ne peut renvoyer que des libellés. Aucune commande ne répond à la demande d’approbation d’un agent. `gladterm agent draft` remplit la zone de message d’un chat et [ne l’envoie jamais](cli.md#agents). `gladterm editor save-as` crée un fichier à partir d’un document sans nom ou d’une image modifiée. La création d’autres fichiers et la copie de chemins sont laissées au shell. Une séquence de requêtes peut s’entremêler avec la saisie de l’utilisateur. Actualisez les identifiants avant d’agir sur une ancienne sélection. Voir le [guide de migration depuis WezTerm](wezterm.md) pour les correspondances et les lacunes individuelles.

Le [test d’intégration de fenêtre](../native-ui/tests/automation.py) teste la véritable CLI, Lua, MCP via stdio et deux fenêtres de bureau. Lancez-le depuis une copie de travail compilée sous Linux avec `native-ui/tests/run.sh native-ui/tests/automation.py`. Utilisez `native-ui/tests/run.sh native-ui/tests/window_events.py` pour tester les changements de focus, les libellés dynamiques, les rechargements et le rétablissement après une boucle dans un script.
