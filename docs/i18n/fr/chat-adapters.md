# Ajouter le chat GladTerm à un programme

Installez un fichier `NAME.chat.lua` pour utiliser la liste de conversations intégrée, le rendu Markdown, les cartes d’outils, les brouillons, les citations, l’historique et les [points d’entrée de chat](worker.md#add-lua-hooks-to-built-in-chat). Vous pouvez le faire sans recompiler GPUI. Le programme continue de tourner dans son PTY d’origine. Appuyez sur **F6** pour passer du chat à Terminal et inversement.

| Ce dont vous disposez ou avez besoin | Par où commencer |
|---|---|
| Uniquement le texte à l’écran | Restez dans Terminal jusqu’à ce que le programme expose une [source d’événements](#minimal-interface) fiable. |
| Une source d’événements distincte pour chaque session et une vue de conversation prête à l’emploi | Utilisez `NAME.chat.lua` comme décrit ci-dessous. |
| Modifications des messages ou des réponses d’un chat existant | Utilisez les [points d’entrée d’envoi et d’affichage](worker.md#add-lua-hooks-to-built-in-chat). |

Si le programme fournit déjà un serveur ACP v1 fonctionnel, vous pouvez [démarrer une session ACP bidirectionnelle](agents.md#two-way-acp) sans adaptateur Lua. L’option `source = "acp"` ci-dessous ne fait que lire les notifications d’un fichier existant.

## Essayer le chat sans modèle

Examinez [length.chat.lua](../plugins/length.chat.lua), puis exécutez ces commandes depuis la racine du dépôt.

```bash
./gladterm plugin install plugins/length.chat.lua
./gladterm run length
```

Saisissez `hello` dans la zone de rédaction et appuyez sur **Entrée**. L’exemple utilise Bash Readline pour lire une ligne et compter ses caractères. La réponse affiche **5** en gras. Appuyez sur **F6**, saisissez quelques caractères dans Terminal puis appuyez de nouveau sur **F6**. Le chat suspend l’envoi jusqu’à votre retour dans Terminal et l’effacement de la ligne. L’exemple n’exécute jamais votre saisie comme commande.

Vous pouvez aussi appuyer sur **Ctrl+Shift+X** dans une fenêtre locale, sélectionner `length.chat.lua` et cliquer sur **Ouvrir l’onglet Chat**. Pour utiliser le clavier, déplacez-vous avec les flèches, appuyez sur **Espace** pour sélectionner et sur **Entrée** pour lancer. Le nouvel onglet possède son propre PTY. Le processus et le brouillon de l’onglet d’origine restent intacts. Les fenêtres ouvertes avec `--socket` omettent l’option de lancement local.

L’[exemple OpenCode 2](../plugins/opencode/README.md) associe la TUI d’origine à une extension de serveur. Les événements disponibles varient selon l’application. Dans cet exemple, OpenCode charge lui-même le fichier JavaScript complémentaire. Vous n’en avez pas besoin au quotidien, car [OpenCode possède un chat intégré](agents.md#opencode-in-chat).

## Interface minimale

Cet exemple suppose que le programme accepte `--events FILE` et ajoute des enregistrements JSONL UTF-8 à ce fichier. Adaptez les arguments et la conversion des événements à votre CLI. Si le programme n’a pas d’interface d’événements, trouvez une autre source de données publique fiable.

```lua
chat = { title = "My Agent", program = "my-agent" }

function launch(ctx)
    return { argv = { "my-agent", "--events", ctx.events } }
end

function handle(row)
    if row.kind == "answer" then
        return { session = row.session, type = "message",
                 id = row.id, text = row.body }
    end
    return { type = "skip" }
end
```

- `NAME` est le nom de fichier sans `.chat.lua`. Utilisez un nom unique commençant par une lettre ou un chiffre ASCII.
- `launch(ctx)` s’exécute une fois dans un nouveau PTY. Il peut lire `ctx.cwd`, `ctx.args`, `ctx.events` et `ctx.plugin_dir`. Renvoyez un tableau d’arguments non vide `argv` et, facultativement, une table `env` contenant des noms de variables d’environnement et des valeurs sous forme de chaînes. Le lanceur exécute le programme directement à partir du tableau d’arguments. **Il peut exécuter des commandes avec vos permissions. N’installez que du code de confiance.**
- `handle(row)` s’exécute sur un thread de travail distinct. Renvoyez un événement ou `{type="skip"}` pour chaque enregistrement source. N’ignorez que les enregistrements dont vous savez qu’ils ne sont pas pertinents. Ne déduisez jamais les approbations ou l’état inactif du texte affiché. Si votre adaptateur contrôle l’envoi et rencontre un état inconnu, renvoyez un événement `busy` ou appelez `error("…")`.
- **F5** recharge la copie installée, crée un nouvel état Lua et relit le fichier à partir de la première ligne. Utilisez la même conversion déterministe pour l’historique et les mises à jour en direct. Passer à Terminal libère le thread de travail. Démarrez une nouvelle session après avoir modifié la commande de lancement ou l’observateur d’événements du programme.
- GladTerm installe les extensions dans `${XDG_CONFIG_HOME:-$HOME/.config}/gladterm/plugins`. Exécutez `gladterm plugin remove NAME.chat.lua` pour retirer la copie locale. Les vues ouvertes la libèrent la prochaine fois que vous changez de vue ou rechargez. **Démarrer le programme par son nom dans un shell ordinaire ne met pas en place de source d’événements.**

## Événements

Renvoyez une table plate. Tous les enregistrements sauf `skip` nécessitent des chaînes non vides pour `session` et `type`. Limitez chaque fichier d’événements à une seule session. Les identifiants doivent aussi être des chaînes non vides. Un programme Rust peut sérialiser [`Record` et `Event`](../native-ui/plugin-api/src/harness.rs) et passer chaque ligne dans Lua avec `function handle(row) return row end`.

| `type` | Autres champs | Effet |
|---|---|---|
| `submitted` | `text` facultatif | Confirme que le programme a reçu un envoi utilisateur. Par défaut, n’enregistrez que le marqueur. GladTerm renseigne le texte envoyé depuis cet onglet. |
| `message.delta` | `id`, `text` | Ajoute du texte au message ayant cet identifiant. |
| `message.end` | `id` | Termine un message transmis par fragments et conserve le texte accumulé. |
| `message` | `id`, `text` | Fournit le message final complet, seul ou en remplacement de fragments précédents. Terminez un flux par `message` ou par `message.end`. |
| `tool` | `id`, `name`, `phase` | Met à jour le même appel d’outil sur place. Les phases valides sont `pending`, `in_progress`, `completed` et `failed`. |
| `permission`, `resolved` | `id` | Ouvre ou résout une demande d’autorisation. GladTerm suit les demandes simultanées par identifiant. |
| `idle`, `busy`, `failed`, `interrupted` | Aucun | Met à jour l’état du programme. L’envoi nécessite un événement `idle` explicite et aucune demande d’autorisation en attente. |

Par défaut, ne mettez pas les arguments d’outils, les identifiants d’accès, le raisonnement ni la saisie utilisateur littérale dans les fichiers d’événements. Le journal brut existe en texte clair avant son traitement par Lua. Le service retire le répertoire temporaire lors de la fermeture de session.

Chaque journal source d’un adaptateur Lua peut contenir jusqu’à 1 MiB. Une seule table renvoyée par Lua peut atteindre 256 KiB et le total des données converties peut atteindre 4 MiB. Si vous atteignez une limite, continuez dans Terminal. Voir la [documentation des tâches de traitement](worker.md#add-lua-hooks-to-built-in-chat) pour les limites de chaque appel Lua. Avant de traiter chaque nouvel enregistrement, la tâche vérifie le temps restant dans le lot. La relecture initiale dispose de 1 seconde et les mises à jour en direct de 350 ms par lot.

## Options de saisie

1. **Brouillons uniquement.** Définissez seulement `title` et `program`. **Entrée** insère un saut de ligne. Copiez le brouillon, appuyez sur **F6**, vérifiez l’invite d’origine et collez. Consulter le chat et changer de vue ne modifient pas la saisie du PTY.
2. **Invite fixe sur une seule ligne.** Ajoutez `chat.prompt`, par exemple `"Text> "`. Utilisez ce mode uniquement pour les programmes qui lisent une ligne à la fois, activent le collage encadré et possèdent une invite fixe. L’invite doit contenir 1–128 octets ASCII imprimables. Incluez toutes les espaces de fin. Émettez `submitted` pour chaque saisie acceptée et `idle` lorsque le travail se termine. Si la confirmation est absente, GladTerm conserve le brouillon et ne réessaie pas. Vérifiez Terminal avant de renvoyer.
3. **Formats d’événements intégrés.** Définissez `source = "acp"` dans `chat` pour lire les notifications ACP `session/update` d’une session. Cela donne des brouillons que vous pouvez seulement copier et n’ouvre aucune connexion ACP bidirectionnelle. Pour `source = "claude"` ou `source = "codex"`, le nom du programme doit correspondre à la source et le fichier doit suivre le format de l’observateur [Claude](../src/bin/gladterm-claude.rs) ou [Codex](../src/bin/gladterm-codex/events.rs) de GladTerm. Omettez `prompt` pour les trois formats. Aucun ne nécessite `handle`. Le lanceur doit quand même fournir la source d’événements et la CLI doit prendre en charge le protocole correspondant.

Le chat peut s’ouvrir automatiquement dans un onglet local que vous contrôlez. Un adaptateur Lua tente de basculer une fois que l’application active le collage encadré. Appuyez sur **F6** si la vue reste dans Terminal. Si le chat est vide, appuyez sur **F6** pour rechercher des invites de connexion, des demandes de confiance ou des erreurs de la CLI. Seul un adaptateur de chat installé que GladTerm associe automatiquement peut demander un envoi direct. Joindre manuellement un journal ne donne pas accès à la saisie.

Pour une invite fixe, GladTerm vérifie le programme de premier plan, la fenêtre active, l’état de l’édition et de la méthode de saisie, la ligne d’invite vide et la position du curseur dans la grille d’origine, les lignes vides en dessous, ainsi que les révisions du fichier d’événements et de l’écran. L’envoi est suspendu en mode plein écran, en cas de capture de la souris, de sauts de ligne ou de programme non identifié. Si un point d’entrée d’envoi réécrit le texte, vérifiez-le et confirmez-le à nouveau. GladTerm combine le collage encadré et **Entrée** en une seule écriture protégée par des vérifications.

Ces vérifications ne peuvent pas détecter les états que le programme dissimule à la fois à l’écran et dans le flux d’événements. L’écriture dans le PTY et la mise à jour du journal peuvent toujours se produire séparément. Évitez les correspondances d’invites génériques pour les programmes ayant des brouillons masqués, des boîtes de dialogue d’autorisation qui ressemblent à des invites ordinaires ou plusieurs modes de saisie. Les nouveaux détecteurs de curseur et de style destinés aux TUI complexes nécessitent toujours Rust.

## Relecture hors ligne

```bash
file=$(mktemp)
printf '%s\n' '{"event":"input"}' '{"event":"length","n":1,"size":5}' '{"event":"ready"}' > "$file"
./gladterm plugin replay length "$file"
rm "$file"
```

La commande lit l’extension de chat installée et les points d’entrée d’affichage actuels, puis affiche en JSON l’état, les paragraphes et les groupes. Elle n’exécute pas `launch`, n’ouvre ni fenêtre ni connexion PTY et n’envoie aucune saisie. Terminez la dernière ligne du fichier de test par un saut de ligne.

Utilisez la relecture pour vérifier les messages, les mises à jour des outils et les états d’autorisation. Testez la détection du processus de premier plan, la reconnaissance de l’écran et la saisie dans un vrai terminal. Voir le [test d’interface graphique](../native-ui/tests/harness.py).

### Replay Claude Code and Codex

The [desktop samples](../native-ui/tests/chat_samples/) come from stock Claude Code 2.1.353 and Codex 0.179.0 running under GladTerm on Linux. A loopback test server supplied a simulated request to write a file in a temporary project. The installed CLIs displayed the prompts and permission choices. GladTerm recorded the styled terminal rows and its own projected event stream. No signed-in sessions or production model responses are involved.

Run the offline checks from the repository root with the [desktop build dependencies](../native-ui/README.md) installed. They work without either CLI.

```bash
(cd native-ui && cargo test --release --locked recorded_cli_)
```

The tests distinguish an empty prompt from a real draft containing the exact Codex placeholder. Pressing **Home** can make them look identical. In this case Chat pauses sending and leaves the draft in the terminal. The tests also check that the permission request blocks input and that rejecting it leaves the same interrupted state after reopening Chat.

To capture a new CLI version, first build GladTerm and its desktop client. Run each command separately in a checkout with the indicated CLI on your path.

```bash
native-ui/tests/run.sh native-ui/tests/chat_capture.py claude "$(command -v claude)"
native-ui/tests/run.sh native-ui/tests/chat_capture.py codex "$(command -v codex)"
```

[The capture script](../native-ui/tests/chat_capture.py) uses a fresh home directory, control socket and X display. It checks that pressing **Enter** in Chat leaves the request pending. It then opens the full terminal, presses **Escape** and checks that no file was created. Each command writes or replaces the JSON sample for that version. Only three rows per state are retained. Row numbers are relative to that strip, uniform divider cells are combined, and event IDs are replaced with local identifiers. Review the saved data for identifying details before adding a sample to `CAPTURES` in [chat.rs](../native-ui/src/chat.rs).

#### Recorded conversations

The [recordings](../native-ui/tests/chat_replay/) are written by hand after the formats of the versions below. Each step holds one hook of Claude Code or one app-server message of Codex, and says when a dialog opens or closes and when the program can take a prompt. The launchers turn the steps into journals, and the desktop compares what Chat shows with what the program showed. For Claude Code it also reads the transcript, as Chat does when `claude` was typed in a shell. A test fails if Chat or **Sessions** looks free while a dialog waits or the program works, or if Chat shows text marked as private.

```bash
cargo test --release --locked replay
(cd native-ui && cargo test --release --locked replay::)
```

After a deliberate change to a launcher, set `GLADTERM_UPDATE_REPLAY=1` for the first command to write the journals again. Review the difference.

#### Orders of arrival

Events and screens reach Chat separately. The desktop tests replay each recording against the captured screens of every CLI version in `CAPTURES` and vary the order without any randomness:

- After every event, Chat meets every screen: the empty prompt, a permission request, a command to approve, a question, a plan, a draft, a draft with the cursor at its start, earlier output, a half drawn prompt, an unknown screen and an ended program. This covers all delays between the two.
- Each event is lost once and repeated once. Replies and results of Claude Code also arrive late, because it does not wait for those hooks.
- Chat reopens after each event.

A test fails if Chat can send into anything but an empty prompt, can send between a request and its dialog, offers an answer that the program did not ask for, or would send a message into another conversation. It also fails if a turn, a reply or the outcome of a call is lost, repeated or out of order. In the recorded order, the status must match the program after every step: ready, working, waiting, interrupted or failed. The checks call the same functions as the window. A failure names the CLI versions and prints the shortest list of events that still shows the problem.

Chat stops and leaves the conversation in Terminal if an event is repeated that must not be, such as a part of a reply, or if the start of a turn or a conversation is lost. The tests accept that only for these events.

To cover a new kind of dialog, add its screen to `screens` in [replay.rs](../native-ui/src/worker/replay.rs) and name it in `dialog_of`. A step can say `answered` when the dialog closed before any event reports it.

To compare versions, stock CLIs ran the same script against a loopback test server in temporary home directories on Linux. No model was paid for. Claude Code sent the same 77 hooks with the same fields in all four versions.

| Recorded behavior | Claude Code 2.1.354–2.1.357 | Codex 0.179.0 |
| --- | --- | --- |
| Replies, calls and failed calls in the order of the program | Yes, even when hooks finish out of order | Yes |
| Messages typed during a turn | Yes | Yes |
| **Esc** during a call or a reply | Yes | Yes. Chat can send again at once. A command that ends during the next turn keeps its place. |
| Approval, rejection, questions | Yes, with the question and answer | Yes. A question blocks sending. Chat shows it only as a [form](agents.md#answer-questions-and-permission-requests-in-chat) while it is open. |
| Plans | Full plan below the call | Checklist and proposed plan |
| Failed requests | Error of the program | Error of the program. Retries stay **Working**. |
| Compaction | Yes | Yes |
| Subagents and background tasks | One line for each result. Stopping a subagent also ends its request. | Start of each agent |
| Pictures and long output | Name of the call. Output stays in the program. | Same |
| Resumed conversation | New messages. Earlier ones only if `claude` was typed in a shell. | New messages |
| `/compact`, `/init` and `/review` | Yes. Local commands such as `/status` stay in the program. | Yes |
| `!` shell commands | Only if `claude` was typed in a shell | Yes |
| Journal rotation and partial records | Yes | Yes |

Claude Code 2.1.353 has only the drafts and approval sample above. Claude Code runs no hook for a call that it refuses before asking, so a managed session leaves out that call. Codex reports `sleep` and calls between agents that Chat leaves out too.

The orders of arrival leave out OpenCode, whose log has one writer, and Antigravity, which has no log. For OpenCode only the recorded order is checked. The recordings do not cover the keys that answer a dialog, a dialog that opens more than a second after its event, or a program that changes its conversation on screen before it reports the change. When `claude` was typed in a shell, only the transcript is replayed. Separate tests check prompts that wrap, or that a resized program has not drawn again. Sending waits in both cases.
