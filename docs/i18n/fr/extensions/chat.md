# Adaptateurs et points d’entrée de chat

[Guide des extensions](README.md) · [Démarrage](startup.md)

Le chat combine des messages venant d’une source structurée, un éditeur local et un état fourni par l’adaptateur. La CLI d’origine conserve son authentification, ses outils et l’état de sa conversation. **Adaptateur** affiche la source des événements, le programme de premier plan, la méthode d’envoi, les points d’entrée chargés et les raisons de la suspension de la saisie. **Copier les détails** omet le brouillon et le corps des messages.

| Point de départ | Ce que GladTerm peut faire |
|---|---|
| Une CLI démarrée dans un shell existant | [Raccourcis du shell et programmes de premier plan](../agents.md#bash-and-zsh-shortcuts) |
| Une nouvelle session gérée de Claude Code ou de Codex | Observer les événements documentés de la TUI d’origine et conditionner l’envoi dans le chat aux vérifications d’écran propres à l’application |
| Un programme possédant son propre JSONL ou observateur d’événements | Transformer les enregistrements en [Lua](#write-an-adapter) et éventuellement déclarer une invite de ligne fixe |
| Un journal enregistré de notifications ACP | Afficher les mises à jour et copier un brouillon |
| Un serveur ACP stdio de confiance | Démarrer une nouvelle [session ACP en direct](#live-acp) avec messages, annulation et demandes d’autorisation |

Ouvrir le chat ne peut pas installer rétroactivement une source d’événements dans un processus actif. Les événements d’un fichier ne peuvent pas autoriser une action. Utilisez **F6** pour inspecter le programme d’origine, ou le terminal de diagnostic en mode ACP.

## Premier adaptateur sans modèle

Examinez [length.chat.lua](../../plugins/length.chat.lua). Il démarre Bash Readline, compte les caractères et consigne le nombre de caractères. Aucune ligne saisie n’est évaluée comme commande.

```sh
./gladterm plugin install plugins/length.chat.lua
./gladterm run length
```

Saisissez `hello` et appuyez sur Entrée. Cherchez une réponse contenant un **5** en gras. Appuyez sur **F6**, saisissez quelques caractères dans l’invite d’origine, puis revenez au chat. L’envoi devrait être suspendu. Effacez la ligne sur l’écran d’origine pour le rétablir. Pour ouvrir un autre onglet local, appuyez sur **Ctrl+Shift+X**, sélectionnez `length.chat.lua` et choisissez **Ouvrir l’onglet Chat**. Les raccourcis de lancement local sont masqués si un `--socket` est fourni explicitement.

### Relecture hors ligne

Gardez l’adaptateur installé. Cette commande n’utilise que votre fichier de test, la conversion installée et les points d’entrée d’affichage. Elle affiche du JSON contenant l’état, les paragraphes et les groupes. Elle n’appelle jamais `launch`, ne se connecte jamais à un PTY et n’envoie aucune saisie.

```sh
file=$(mktemp)
printf '%s\n' '{"event":"input"}' '{"event":"length","n":1,"size":5}' '{"event":"ready"}' > "$file"
./gladterm plugin replay length "$file"
rm "$file"
```

Terminez la dernière ligne par un saut de ligne. Testez les fragments de messages suivis d’un instantané final, les événements d’outils entrelacés, les demandes d’autorisation encore en attente, les tours interrompus et les identifiants de sessions mélangés. Relire une transcription ne permet pas de valider la reconnaissance de l’écran ou l’envoi des messages. Pour ces aspects, utilisez le [test d’interface graphique](../../native-ui/tests/harness.py). Retirez l’exemple installé avec `./gladterm plugin remove length.chat.lua` une fois terminé.

## Écrire un adaptateur

Nommez le fichier `NAME.chat.lua` en suivant les [règles de nommage des extensions](README.md#installation-and-recovery). Réservez `claude` et `codex` à leurs identités intégrées. Spécifiez une valeur `chat.title` non vide sur une seule ligne, de 48 caractères au maximum, et `chat.program`, le nom de base de l’exécutable de 128 octets au maximum, selon les mêmes règles.

L’exemple suivant suppose que **votre propre** programme implémente déjà `--events PATH` et émet les champs source illustrés. Adaptez l’exécutable et la conversion à son API réelle. L’[exemple length](../../plugins/length.chat.lua) est autonome.

```lua
chat = {title = "My agent", program = "my-agent"}

function launch(ctx)
    return {argv = {"my-agent", "--events", ctx.events}}
end

function handle(row)
    if row.kind == "answer" then
        return {type = "message", session = row.session, id = row.id, text = row.body}
    end
    if row.kind == "heartbeat" then return {type = "skip"} end
    error("Unknown event. Check the original program and update this mapping.")
end
```

Installez avec `./gladterm plugin install /path/to/NAME.chat.lua` et utilisez `./gladterm run NAME`. Le [contrat de lancement](../chat-adapters.md#minimal-interface) comprend `ctx.cwd`, `ctx.args`, `ctx.events` et `ctx.plugin_dir`. La fonction de conversion s’exécute dans son propre état [Lua restreint](README.md#lua-environment-and-trust) et reçoit **un enregistrement source** à chaque appel. **F5** recharge la conversion et relit le fichier à partir de sa première ligne. Utilisez une nouvelle session pour toute modification du lancement ou de l’observateur en amont. L’ouverture automatique du chat nécessite un onglet local contrôlé et, pour une TUI Lua, peut attendre l’activation du collage encadré. Si la vue reste vide, inspectez le démarrage ou la connexion sur la grille.

### Événements sémantiques

Renvoyez une table plate par enregistrement. Incluez `type` et une chaîne `session` non vide. Conservez une seule session par fichier. Utilisez des chaînes d’identifiants non vides. À l’exception du texte des messages, les valeurs doivent être des lignes uniques non vides de 256 caractères au maximum, sans caractères de contrôle ni substitutions de direction. La seule exception est `{type = "skip"}` pour une ligne connue sans intérêt. Respectez l’ordre des événements, gardez les identifiants stables et arrêtez-vous en cas d’état inconnu. Un producteur d’événements Rust peut sérialiser directement [Record et Event](../../native-ui/plugin-api/src/harness.rs), puis utiliser `function handle(row) return row end`.

| `type` | Champs supplémentaires | Signification |
|---|---|---|
| `submitted` | `text` facultatif | L’application a observé un envoi par l’utilisateur. Préférez un marqueur pour que l’onglet qui envoie puisse fournir sa copie locale. |
| `message.delta` | `id`, `text` | Ajoute un fragment à ce message de l’assistant. |
| `message.end` | `id` | Termine un flux existant et conserve le texte qu’il a accumulé. |
| `message` | `id`, `text` | Instantané complet, remplaçant les fragments transmis plus tôt. À utiliser à la place de `message.end`. |
| `tool` | `id`, `name`, `phase` | Met à jour une carte d’outil par identifiant. Exemples : `pending`, `in_progress`, `completed` et `failed`. |
| `permission` | `id` | Ajoute une demande d’autorisation en attente. |
| `resolved` | `id` | Résout uniquement la demande correspondante. |
| `idle`, `busy`, `failed`, `interrupted` | Aucun | Signale explicitement l’état du programme. Seul l’état inactif sans autorisation en attente peut permettre l’envoi. |

Le journal source d’un adaptateur Lua peut contenir jusqu’à 1 MiB. Le résultat d’un appel Lua est limité à 256 KiB et le cumul des données converties à 4 MiB. En plus des limites Lua par appel, la conversion vérifie le temps écoulé avant chaque ligne, y compris les enregistrements ignorés. Le premier lot dispose de 1 seconde et les lots suivants de 350 ms. Limitez la taille des journaux à la source. N’enregistrez que les champs nécessaires et évitez les messages utilisateur, les arguments des outils, les données d’authentification et le raisonnement privé. Les journaux sources sont en texte brut, même si la fonction de conversion abandonne des champs.

### Choisir la politique de saisie

1. **Brouillon uniquement.** C’est la valeur par défaut d’une fonction de conversion personnalisée. Entrée insère un saut de ligne. Copiez le brouillon, utilisez **F6**, vérifiez la destination et collez manuellement. Préférez ce mode pour les TUI plein écran, la saisie masquée ou les invites ambiguës.
2. **Invite exacte sur une ligne.** Pour un éditeur de ligne simple, ajoutez `chat.prompt = "Text> "` à la portée du fichier. Utilisez 1–128 octets ASCII imprimables avec au moins un caractère autre qu’une espace, et incluez les espaces de fin. Émettez `submitted` à la réception effective et `idle` seulement lorsque le programme est prêt. L’hôte exige une seule ligne imprimable de 64 KiB au maximum, le bon processus de premier plan, une invite visible vide avec son curseur, des lignes vides en dessous, la grille primaire à jour, le collage encadré, aucune capture de souris ni demande d’autorisation en attente, un état de saisie stable et des révisions concordantes pour les événements et l’écran. La confirmation envoie un seul collage encadré protégé par des vérifications, suivi de Retour. L’hôte ne réessaie jamais en cas d’absence d’accusé de réception. Inspectez d’abord le programme d’origine. Ce mode ne peut pas détecter les brouillons masqués ni rendre atomique l’accès simultané au fichier d’événements et au PTY. Les détecteurs d’écran complexes nécessitent toujours Rust.
3. **Source intégrée.** Omettez `handle` et `prompt` si vous spécifiez `chat.source`. `"acp"` lit les notifications `session/update` existantes d’une session et permet de copier un brouillon. `"claude"` ou `"codex"` nécessite le `program` correspondant et le format réel de l’observateur [Claude](../../src/bin/gladterm-claude.rs) ou [Codex](../../src/bin/gladterm-codex/events.rs). Le lanceur doit toujours fournir ces données. Associer manuellement un fichier ne peut pas autoriser l’envoi direct.

### OpenCode avec la TUI d’origine

Le [lanceur et convertisseur Lua](../../plugins/opencode.chat.lua) utilise une [extension du serveur OpenCode](../../plugins/opencode/index.js) pour observer une seule session. Examinez les deux fichiers. En supposant que `config` pointe sur la [racine de configuration](README.md#installation-and-recovery) de l’application de bureau et que la destination soit nouvelle, exécutez ce qui suit.

```sh
./gladterm plugin install plugins/opencode.chat.lua
mkdir -p "${config:?}/plugins/opencode"
cp -i plugins/opencode/index.js "$config/plugins/opencode/"
./gladterm run opencode
```

Le lanceur définit `OPENCODE_CONFIG_CONTENT` pour ce processus et démarre une session autonome privée. Changer de session dans OpenCode laisse le chat associé à la session d’origine. Copiez un brouillon et utilisez **F6** pour coller, vérifier et envoyer dans OpenCode. Traitez les autorisations dans OpenCode aussi. Pour retirer l’extension, supprimez `opencode.chat.lua` par la commande de gestion des extensions et effacez le fichier complémentaire `index.js` installé. [Exemple d’intégration](../../tests/opencode_live.py)

## Claude Code et Codex gérés

Utilisez `./gladterm claude` ou `./gladterm codex`. Dans un onglet local, survolez **+** pour [choisir une destination](../guide/workspace.md#launch-a-tab-or-split) et cliquez sur **Claude Code** ou **Codex**. Les raccourcis **Ctrl+Shift+A** et **Ctrl+Shift+D** lancent ces agents dans de nouveaux onglets. Ces lancements créent des PTY distincts et utilisent le répertoire courant de l’onglet source. Pour spécifier un répertoire précis, ajoutez `--cd DIR` sur la ligne de commande. Le service doit trouver la CLI d’origine dans son PATH. Effectuez la configuration, les choix de confiance et la connexion dans l’interface d’origine. Dès que l’hôte reconnaît une invite vide et prête, le chat peut s’ouvrir automatiquement.

- **Claude Code** utilise des points d’entrée de commande `--settings` temporaires par session. Le contenu de l’assistant nécessite `MessageDisplay` et l’autorisation d’exécuter les points d’entrée. L’[observateur](../../src/bin/gladterm-claude.rs) écrit les événements sélectionnés, en ignorant les enregistrements des sous-agents. Un marqueur `UserPromptSubmit` indique la réception par le programme. Il ne dit rien sur la fin du travail du modèle. Le chat transmet les [commandes](../agents.md#native-commands-in-chat) à la CLI d’origine et affiche le terminal pour les choix interactifs. Répondez aux questions et aux demandes d’autorisation dans le [formulaire du chat](../agents.md#answer-questions-and-permission-requests-in-chat) ou dans le programme d’origine. Vous pouvez aussi [arrêter un tour](../agents.md#stop-a-turn-or-change-the-mode-in-chat) dans le chat.
- **Codex** utilise un app-server privé par session et un observateur. L’exécutable d’origine doit prendre en charge les sockets Unix pour `app-server --listen` et `--remote`. L’[adaptateur](../../native-ui/src/worker/adapters.rs) suit une seule conversation principale. Un changement de conversation, une déconnexion ou un ordre d’événements inattendu peuvent interrompre cette représentation. Démarrez une nouvelle session gérée si la conversation change. Distinguer un texte indicatif d’un vrai brouillon peut nécessiter l’information de style atténué, qui peut manquer à un service plus ancien.
- **Envoi.** Il nécessite une source prête, l’identité du processus de premier plan et des vérifications propres à l’application de la grille active, du curseur, des styles et du collage encadré. Appuyez sur **Entrée** ou **Envoyer** pour un message normal, sur **Shift+Enter** pour un saut de ligne. Utilisez 64 KiB au maximum. Le chat retire d’abord les sauts de ligne finaux et les caractères invisibles, mais conserve les émojis et les symboles de polices d’icônes. L’hôte vérifie à nouveau les conflits avant d’écrire. Le chat ne répond jamais de lui-même à une demande d’autorisation. Décidez dans son formulaire ou dans la TUI d’origine. Un changement de version, de thème ou de mode peut suspendre l’envoi.
- **Conflit de brouillons.** Si l’hôte peut lire une seule ligne visible avec le curseur à sa fin, **Brouillon dans le terminal** propose **Ajouter au chat**. Le texte visible est alors ajouté localement, puis un seul **Ctrl+U** est demandé dans le terminal vérifié. Si l’original reste en place, utilisez **Modifier dans le terminal** pour le vérifier et l’effacer avant l’envoi. Un texte multiligne ou replié, les pièces jointes et les valeurs masquées peuvent être impossibles à reconstruire.
- **Cycle de vie.** Utilisez `--detach` pour obtenir un identifiant, puis `./gladterm attach ID` pour vous connecter.

[Test d’interface graphique Claude](../../native-ui/tests/claude_chat.py) · [Test d’interface graphique Codex](../../native-ui/tests/codex_chat.py) · [Vérifications de l’écran](../../native-ui/src/chat.rs)

## Points d’entrée de chat

Installez des fichiers Lua UTF-8 de confiance directement sous `chat-hooks/` dans la racine de configuration de l’application de bureau. Ils s’exécutent dans l’ordre trié des noms de fichiers, avec un état par script pour chaque chat actif. La sortie de l’un devient l’entrée du suivant. Pour essayer les exemples, examinez [confidentialité](../../plugins/chat-hooks/10-privacy.lua) et [langue](../../plugins/chat-hooks/20-language.lua), puis copiez-les.

```sh
case "$XDG_CONFIG_HOME" in
  /*) config="$XDG_CONFIG_HOME/gladterm" ;;
  *)  config="$HOME/.config/gladterm" ;;
esac
mkdir -p "$config/chat-hooks"
cp -i plugins/chat-hooks/10-privacy.lua plugins/chat-hooks/20-language.lua "$config/chat-hooks/"
```

Appuyez sur **F5** dans chaque chat géré. Un brouillon sortant contenant `private@example.com` est modifié pour afficher `[email]`. Un brouillon contenant des caractères Han reçoit une demande de réponse en chinois. Examinez et confirmez le texte modifié. `PRIVATE:` bloque le brouillon. Ces exemples remplacent une seule adresse littérale et utilisent une heuristique approximative sur les caractères. Pour les désactiver, retirez les fichiers installés du répertoire et rechargez.

```lua
function handle(event)
    if event.harness ~= "length" then return {} end
    if event.kind == "before_prompt_send" and event.text:find("PRIVATE:") then
        return {block = "Remove private details and send again."}
    end
    if event.kind == "before_message_display" and event.complete then
        return {text = "**Result**\n" .. event.text}
    end
    return {}
end
```

| `event.kind` | Données transmises et moment d’exécution |
|---|---|
| `before_prompt_send` | `text` est le brouillon soumis. `initial = false` et `complete = true`. Les commandes natives et les demandes de suggestions du terminal passent aussi par ce point d’entrée. Une réécriture ne peut introduire un nouveau préfixe de commande (`!` ou `/`). Les autres réécritures montrent un nouveau brouillon à vérifier. L’envoi suivant réexécute toute la chaîne : évitez donc les préfixes à répétition. Le chat en mode brouillon uniquement n’a pas d’action d’envoi. |
| `before_message_display` | `text` est le corps cumulé du message assistant qui a changé, transmis une fois par lot avant la mise en page Markdown. `initial` marque la lecture initiale et `complete` un message terminé. Un rechargement traite de nouveau l’historique. |

La valeur de `event.harness` nomme l’agent :

- `claude`, `codex`, `opencode` ou `agy` (Antigravity) dans le chat intégré de ces programmes
- le nom de fichier sans `.chat.lua` pour un adaptateur de chat
- le NAME indiqué au lancement pour l’[ACP en direct](#live-acp), par exemple `claude-agent-acp`. Depuis le menu **+**, c’est l’ID de l’entrée, c’est-à-dire le nom de l’exécutable pour une entrée intégrée.

Des noms identiques dans des modes différents partagent les mêmes points d’entrée : OpenCode est `opencode` dans son terminal comme via ACP. Un point d’entrée qui protège du texte privé ne devrait pas du tout vérifier `event.harness`, car une liste de noms oublie tous les agents que vous ajoutez par la suite.

Renvoyez `{}` pour conserver le texte, `{text = "..."}` pour le remplacer par 64 KiB au maximum ou `{block = "reason"}` pour arrêter le traitement. Les clés inconnues provoquent un échec. Les erreurs d’envoi conservent le brouillon. En cas d’erreur d’affichage, examinez l’écran d’origine avec F6. Les points d’entrée peuvent voir les textes entrants et sortants. Ils ne peuvent pas changer les outils, les autorisations ou les vérifications d’envoi. Le contenu de l’écran, les fichiers d’événements bruts et les premiers fragments en cours de transmission peuvent encore contenir du texte privé. [Implémentation des points d’entrée](../../native-ui/src/worker/hooks.rs)

## ACP en direct

Depuis un onglet local, survolez **+**, cliquez avec le bouton droit sur **OpenCode** et choisissez **OpenCode ACP**. Vous pouvez aussi trouver **Nouvel OpenCode** dans la palette de commandes ou exécuter `gladterm cli chat opencode`. Sélectionnez la [barre d’état](../agents.md#reading-live-acp-status) pour connaître le modèle, l’intensité du raisonnement, le contexte, la consommation et l’activité indiqués. Les valeurs fournies par les agents sont indicatives. Elles ne peuvent pas autoriser un outil.

Une connexion locale ACP v1 via stdio démarre une nouvelle session d’agent. **F6** affiche un terminal de diagnostic en lecture seule dans ce mode. L’agent communique sur les flux standard et n’a pas de TUI interactive dans cette session. Installez et authentifiez séparément le programme choisi. Chaque programme détermine les comptes et les modèles pris en charge ainsi que la facturation.

| Commande | Exécutable requis |
|---|---|
| `./gladterm run opencode --acp` | `opencode acp` |
| `./gladterm run claude --acp` | `claude-agent-acp` |
| `./gladterm run codex --acp` | `codex-acp` |
| `./gladterm run my-agent --acp -- --stdio` | Un programme `my-agent` de confiance qui accepte ces arguments |

Le lanceur recherche dans les entrées absolues du PATH de l’appelant. Le processus enfant hérite de l’environnement du service. Utilisez `--cd DIR` ou `--detach` selon les besoins. L’ACP local ne peut pas utiliser le transfert `--socket`. N’exécutez que des agents de confiance avec des autorisations adaptées au projet.

- Entrée envoie un seul message texte non vide de 64 KiB au maximum. Shift+Enter insère un saut de ligne. Un seul tour peut s’exécuter à la fois. **Arrêter** demande l’annulation du tour et annule les demandes d’autorisation en attente. Attendez que l’agent termine le tour.
- Examinez la demande d’autorisation en direct dans son intégralité, la commande et le répertoire avant de choisir **Autoriser une fois** ou **Refuser**. L’autorisation nécessite une option à usage unique sans ambiguïté et des détails clairs. Le refus utilise une option de refus à usage unique lorsqu’elle existe, sinon l’annulation. Les agents peuvent déjà disposer d’autorisations. Relire un journal ne peut rien autoriser.
- **F5** reconstruit la vue et les points d’entrée. `./gladterm attach ID` peut reconnecter un agent en cours d’exécution. Le socket auxiliaire privé fait confiance aux processus du même utilisateur. Le fichier d’événements peut contenir la sortie de l’assistant, les types d’outils, les identifiants, l’état, les erreurs et une ligne abrégée par appel, par exemple sa commande ou son chemin. Le [journal géré](../agents.md#long-conversations-and-search) effectue sa rotation entre les tours. Si un seul tour épuise la capacité du journal, vérifiez votre travail avant de démarrer une autre session.
- L’[utilitaire auxiliaire](../../src/bin/gladterm-acp/main.rs) limite les lignes du protocole à 8 MiB et les autorisations en attente à 16. Une demande dont l’affichage dépasse 44 000 caractères ne peut pas être approuvée. Le démarrage a un délai d’expiration de 90 secondes. Si une annulation reste sans confirmation pendant 12 secondes, la connexion se ferme. Vérifiez l’état du projet avant de poursuivre.
- Reprenez une [conversation enregistrée](../agents.md#continuing-a-saved-acp-conversation) avec `--resume ID` si l’agent le permet. La connexion interactive ACP, les images, le choix du modèle et les demandes de fichiers ou de terminal au client ne sont pas couverts par cette implémentation. Voir les [tests de protocole](../../tests/test_acp.py) et l’[intégration OpenCode](../../tests/opencode_acp.py).
