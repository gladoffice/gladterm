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

### Relire Claude Code et Codex

Les [échantillons de l’application de bureau](../native-ui/tests/chat_samples/) proviennent de Claude Code 2.1.353 et de Codex 0.179.0 non modifiés, exécutés sous GladTerm sur Linux. Un serveur de test en boucle locale a fourni une demande simulée d’écriture d’un fichier dans un projet temporaire. Les CLI installées ont affiché les invites et les choix d’autorisation. GladTerm a enregistré les lignes stylées du terminal et son propre flux d’événements projeté. Aucune session connectée à un compte ni aucune réponse d’un modèle en production n’intervient.

Exécutez les vérifications hors ligne depuis la racine du dépôt, avec les [dépendances de compilation de l’application de bureau](../native-ui/README.md) installées. Elles fonctionnent sans aucune des deux CLI.

```bash
(cd native-ui && cargo test --release --locked recorded_cli_)
```

Les tests distinguent une invite vide d’un vrai brouillon contenant exactement le texte indicatif de Codex. Une pression sur **Home** peut les rendre identiques à l’œil. Dans ce cas, le chat suspend l’envoi et laisse le brouillon dans le terminal. Les tests vérifient aussi que la demande d’autorisation bloque la saisie et que son refus laisse le même état interrompu après la réouverture du chat.

Pour capturer une nouvelle version d’une CLI, compilez d’abord GladTerm et son client de bureau. Exécutez chaque commande séparément dans une copie du dépôt, avec la CLI indiquée dans votre `PATH`.

```bash
native-ui/tests/run.sh native-ui/tests/chat_capture.py claude "$(command -v claude)"
native-ui/tests/run.sh native-ui/tests/chat_capture.py codex "$(command -v codex)"
```

[Le script de capture](../native-ui/tests/chat_capture.py) utilise un répertoire personnel, un socket de contrôle et un affichage X neufs. Il vérifie qu’une pression sur **Entrée** dans le chat laisse la demande en attente. Il ouvre ensuite le terminal complet, appuie sur **Escape** et vérifie qu’aucun fichier n’a été créé. Chaque commande écrit ou remplace l’échantillon JSON de cette version. Seules trois lignes par état sont conservées. Les numéros de ligne sont relatifs à cette bande, les cellules de séparation uniformes sont regroupées et les ID d’événements sont remplacés par des identifiants locaux. Vérifiez que les données enregistrées ne contiennent aucun détail identifiant avant d’ajouter un échantillon à `CAPTURES` dans [chat.rs](../native-ui/src/chat.rs).

#### Comparer avec le vrai programme

[agent_replay.py](../native-ui/tests/agent_replay.py) mène une conversation avec une CLI d’origine dans une vraie fenêtre. Un serveur en boucle locale joue le modèle. Utilisez-le pour vérifier une nouvelle version d’une CLI.

```bash
native-ui/tests/run.sh native-ui/tests/agent_replay.py claude "$(command -v claude)"
native-ui/tests/run.sh native-ui/tests/agent_replay.py codex "$(command -v codex)"
```

Les six tours comprennent une question répétée, une lecture réussie et une lecture échouée, un fichier approuvé et un fichier refusé. Le test lit le chat comme le ferait un lecteur d’écran et le compare avec le journal de conversation de la CLI, avant et après **F5** :

- Le nombre et l’ordre des messages et des appels, le texte de chaque message, ainsi que le nom, la cible et le résultat de chaque appel. Le chat omet la sortie d’un appel : le test ne la compare donc pas.
- Chaque changement d’état dans le chat et de l’état du service : prêt, en cours, en attente d’approbation et interrompu. Aucun des deux ne doit paraître prêt tant que le modèle doit encore une réponse.
- Si le chat peut envoyer pendant que la CLI affiche une demande, ou propose une réponse alors qu’il n’y en a aucune. Le test prélève un échantillon plusieurs fois par seconde. Dès que la demande est à l’écran, il appuie aussi sur **Entrée** avec un brouillon et exécute `gladterm agent message`. Ni l’un ni l’autre ne doit répondre à la demande ni envoyer le brouillon. Avant d’autoriser un fichier, le test vérifie que le chat nomme ce fichier et sélectionne le choix valable pour cette seule fois.

Le résultat indique la version de la CLI. La CI exécute le test avec les [versions épinglées](../tests/agents/package.json).

#### Conversations enregistrées

Les [enregistrements](../native-ui/tests/chat_replay/) sont écrits à la main d’après les formats des versions ci-dessous. Chaque étape contient un point d’entrée de Claude Code ou un message du serveur d’application de Codex, et indique quand un dialogue s’ouvre ou se ferme et quand le programme peut recevoir une invite. Les lanceurs transforment les étapes en journaux, et l’application de bureau compare ce qu’affiche le chat avec ce qu’a affiché le programme. Pour Claude Code, elle lit aussi la transcription, comme le fait le chat quand `claude` a été saisi dans un shell. Un test échoue si le chat ou **Sessions** paraît libre pendant qu’un dialogue attend ou que le programme travaille, ou si le chat affiche un texte marqué comme privé.

```bash
cargo test --release --locked replay
(cd native-ui && cargo test --release --locked replay::)
```

Les quatre versions de Claude Code ont envoyé les mêmes points d’entrée : elles partagent donc un seul jeu d’enregistrements, écrit à la main. Une réussite ne dit rien des différences entre elles. Pour afficher le nombre d’événements, de messages, d’appels et de changements d’état comparés pour chaque programme, ajoutez `-- --show-output` à la seconde commande.

Après une modification volontaire d’un lanceur, définissez `GLADTERM_UPDATE_REPLAY=1` pour la première commande afin de réécrire les journaux. Examinez la différence.

#### Ordres d’arrivée

Les événements et les écrans parviennent au chat séparément. Les tests de l’application de bureau relisent chaque enregistrement avec les écrans capturés de chaque version de CLI de `CAPTURES` et varient l’ordre sans aucun tirage aléatoire :

- Après chaque événement, le chat rencontre tous les écrans : l’invite vide, une demande d’autorisation, une commande à approuver, une question, un plan, un brouillon, un brouillon avec le curseur au début, une sortie antérieure, une invite à moitié dessinée, un écran inconnu et un programme terminé. Cela couvre tous les retards possibles entre les deux.
- Chaque événement est perdu une fois et répété une fois. Les réponses et les résultats de Claude Code arrivent aussi en retard, car il n’attend pas ces points d’entrée.
- Le chat est rouvert après chaque événement. Un test distinct écrit aussi le journal octet par octet et le coupe avant et après la fin de chaque entrée. Une entrée partielle ne compte jamais.

Un test échoue si le chat peut envoyer ailleurs que dans une invite vide, peut envoyer entre une demande et son dialogue, retient un message alors que Claude Code affiche de nouveau son invite vide, propose une réponse que le programme n’a pas demandée ou enverrait un message dans une autre conversation. Il échoue aussi si un tour, une réponse ou le résultat d’un appel est perdu, répété ou dans le désordre. Dans l’ordre enregistré, l’état doit correspondre à celui du programme après chaque étape : prêt, en cours, en attente, terminé, interrompu ou en échec. Les vérifications appellent les mêmes fonctions que la fenêtre. Un échec nomme les versions des CLI et affiche la plus courte liste d’événements qui reproduit encore le problème.

Le chat s’arrête et laisse la conversation dans le terminal si un événement qui ne doit pas être répété l’est, comme une partie d’une réponse, ou si le début d’un tour ou d’une conversation est perdu. Les tests ne l’acceptent que pour ces événements.

Pour couvrir un nouveau type de dialogue, ajoutez son écran à `screens` dans [replay.rs](../native-ui/src/worker/replay.rs) et nommez-le dans `dialog_of`. Une étape peut indiquer `answered` quand le dialogue s’est fermé avant qu’un événement ne le signale.

Pour comparer les versions, les CLI non modifiées ont exécuté le même script face à un serveur de test en boucle locale, dans des répertoires personnels temporaires sur Linux. Aucun modèle n’a été payé. Claude Code a envoyé les mêmes 77 points d’entrée avec les mêmes champs dans les quatre versions.

| Comportement enregistré | Claude Code 2.1.354–2.1.357 | Codex 0.179.0 |
| --- | --- | --- |
| Réponses, appels et appels en échec dans l’ordre du programme | Oui, même quand les points d’entrée se terminent dans le désordre | Oui |
| Messages saisis pendant un tour | Oui | Oui |
| **Esc** pendant un appel ou une réponse | Oui | Oui. Le chat peut envoyer de nouveau aussitôt. Une commande qui se termine pendant le tour suivant garde sa place. |
| Approbation, refus, questions | Oui, avec la question et la réponse | Oui. Une question bloque l’envoi. Le chat ne l’affiche sous forme de [formulaire](agents.md#answer-questions-and-permission-requests-in-chat) que tant qu’elle est ouverte. |
| Plans | Plan complet sous l’appel | Liste de tâches et plan proposé |
| Requêtes en échec | Erreur du programme | Erreur du programme. Les nouvelles tentatives restent **En cours**. |
| Avertissements de Codex | — | Une ligne pour chacun de ceux que Codex ajoute à sa conversation après le début d’un tour, comme un refus de sa vérification automatique |
| Compaction | Oui | Oui |
| Sous-agents et tâches en arrière-plan | Une ligne par résultat. Arrêter un sous-agent met aussi fin à sa demande. | Démarrage de chaque agent |
| Images | Petits aperçus des images que le programme a lues ou envoyées. Celles que vous avez collées, seulement si `claude` a été saisi dans un shell. | Nom de l’appel |
| Longues sorties | Nom de l’appel. La sortie reste dans le programme. | Idem |
| Retours à la ligne dans les messages et les réponses | Conservés, comme dans le programme | Idem |
| Conversation reprise | Nouveaux messages. Les précédents seulement si `claude` a été saisi dans un shell. | Nouveaux messages |
| `/compact`, `/init` et `/review` | Oui. Une commande comme `/context` n’affiche sa sortie que si `claude` a été saisi dans un shell. | Oui |
| Commandes shell `!` | Seulement si `claude` a été saisi dans un shell | Oui |
| Rotation du journal et entrées partielles | Oui | Oui |

Les [conversations longues](../native-ui/tests/long_agents.py) s’exécutent avec les vrais programmes et un modèle de test local. Claude Code 2.1.357 et Codex 0.179.0 ont chacun effectué 300 tours, dont un sur trois avec plus de 1 000 lignes de sortie. Le test défile jusqu’à la ligne la plus ancienne, copie, recherche, découpe un enregistrement de Claude Code en morceaux et redémarre la fenêtre pendant qu’une approbation est en attente.

Claude Code 2.1.353 ne dispose que des brouillons et de l’échantillon d’approbation ci-dessus. Claude Code n’exécute aucun point d’entrée pour un appel qu’il refuse avant de demander : une session gérée omet donc cet appel. Codex signale `sleep` et des appels entre agents que le chat omet également.

Les ordres d’arrivée laissent de côté OpenCode, dont le journal n’a qu’un seul rédacteur, et Antigravity, qui n’a pas de journal. Pour OpenCode, seul l’ordre enregistré est vérifié. Les enregistrements ne couvrent pas les touches qui répondent à un dialogue, un dialogue qui s’ouvre plus d’une seconde après son événement, ni un programme qui change de conversation à l’écran avant de signaler le changement. Quand `claude` a été saisi dans un shell, seule la transcription est rejouée. Des tests distincts vérifient les invites qui passent à la ligne, ou qu’un programme redimensionné n’a pas redessinées. L’envoi attend dans les deux cas.
