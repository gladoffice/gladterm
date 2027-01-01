# Ligne de commande et Lua dans GladTerm

L’objectif est que chaque opération réalisable dans la fenêtre ait sa commande. Vous, vos scripts et les agents IA utilisez les mêmes commandes. Après installation de l’application, utilisez `gladterm`, ou `./gladterm` depuis une [copie du dépôt où vous avez compilé l’application](guide/README.md). Dans un terminal GladTerm, `GLADTERM_CLI` contient le chemin du programme associé à ce terminal.

```sh
gladterm window list
gladterm tab new --title Tests -- cargo test
gladterm pane split right --size 40%
gladterm terminal read --session 3 --lines 50
```

`gladterm --help` liste les groupes, `gladterm GROUP --help` les commandes d’un groupe, et `gladterm GROUP COMMAND --help` toutes les options d’une commande. La [référence des commandes](commands.md) regroupe ces informations sur une page, avec les champs JSON. Ce guide apporte des précisions qui ne figurent pas dans la référence.

- **Fenêtre.** Depuis un terminal GladTerm, une commande utilise la fenêtre qui contrôle ce terminal. Ailleurs, ainsi que dans un terminal qu’aucune fenêtre n’affiche, elle utilise l’unique fenêtre ouverte. S’il y en a plusieurs, ajoutez `--window N` en indiquant un numéro donné par `window list`. S’il n’y en a pas, ouvrez-en une avec `gladterm open`. Les commandes `status`, `permission`, `agent wait` et la plupart des commandes `terminal` s’adressent au service d’arrière-plan. Avec `--session N`, elles n’ont pas besoin de fenêtre.
- **Cible.** Sans cible explicite, une commande s’applique au terminal depuis lequel vous la lancez, ou au volet actif si vous la lancez en dehors de GladTerm. Dans un terminal que la fenêtre n’affiche pas, les commandes `pane` et `tab`, ainsi que `notification mute` et `unmute`, ont besoin d’une cible. Vous pouvez choisir une autre cible avec `--pane N`, `--session N` ou `--tab N`.
- **Numéros.** Une **session** est un programme accompagné de son terminal. Elle reste dans le service même sans fenêtre, et son numéro n’est jamais réattribué avant le redémarrage du service. Un **volet** affiche une session ou un outil. Il conserve son numéro tant qu’il reste dans la même fenêtre. Le numéro d’un **onglet** correspond à sa position à partir de 1 et change lorsque les onglets se déplacent. Dans vos scripts, retenez plutôt le numéro du volet ou de la session.
- **Focus du clavier.** Les commandes ne changent ni la destination des frappes au clavier ni l’onglet visible. Ajoutez `--focus` pour passer au résultat. Les commandes qui servent précisément à cela, comme `tab focus`, n’ont pas besoin de cette option.
- **Sortie.** Par défaut, la sortie est du texte destiné à être lu. Pour les commandes du [catalogue](commands.md), `--json` affiche une valeur JSON sur la sortie standard, ou une valeur par ligne dans le cas d’un flux. Une commande sans résultat affiche `null`. Avec `--json`, une erreur s’écrit `{"error":TEXT,"code":NAME}` sur la sortie d’erreur standard.

## Codes de sortie

| Code de sortie | Code d’erreur JSON | Signification |
|---|---|---|
| 0 |  | Opération terminée |
| 1 | `failed` | Échec |
| 2 | `timeout` | Délai dépassé |
| 3 | `missing` | Cible inexistante ou fermée |
| 4 | `unknown` | Résultat inconnu. La commande a peut-être été exécutée : vérifiez avant de la relancer. |
| 5 | `denied` | Opération non autorisée, ou terminal en attente d’une intervention humaine |
| 6 | `usage` | Arguments incorrects |
| 77 |  | Uniquement sous Windows : GladTerm [ne s’exécute pas en tant qu’administrateur](windows.md#administrator-rights). |

Si une fenêtre ou le service ne répond pas, le code dépend du moment où la communication s’est interrompue. Si la commande n’avait pas encore été envoyée, rien ne s’est passé et le code vaut 1. Après l’envoi, il vaut 4. Exception : avec `agent start --message`, l’agent peut être en cours d’exécution même si son message n’a pas été envoyé. Le texte le précise. Les commandes `gladterm wait`, `cli`, `lua` et `actions` sont plus anciennes. `wait` utilise [ses propres codes](#wait-for-a-status) ; les autres renvoient 1 pour chaque erreur, sauf `cli` qui renvoie 4 si sa réponse est perdue. Consultez la [compatibilité](compatibility.md) pour savoir ce qui peut changer d’une version à l’autre.

Protégez par des guillemets les espaces et les textes que le shell interpréterait. Pour un argument positionnel commençant par un tiret, placez d’abord les options puis `--`, comme dans `gladterm window rename --window 2 -- "--计划 甲"`. Pour la valeur d’une option, vous pouvez utiliser `--title=--json`. Avec les commandes qui lancent des programmes, tout ce qui suit `--` appartient au programme. Placez avant les options de GladTerm, comme `--json`. Une commande accepte une seule cible. Deux numéros différents pour la même option constituent une erreur.

Les arguments doivent être en UTF-8. N’y mettez pas de secrets : d’autres programmes et l’historique du shell peuvent les révéler. Les commandes qui modifient les onglets ou les vues ne vous attendent pas : si un dialogue ouvert, un glissement en cours ou une saisie inachevée empêchent l’opération, elles échouent et vous l’indiquent.

Après une mise à jour, les commandes nouvelles sont inconnues des fenêtres ou du service qui étaient déjà en cours d’exécution. [Redémarrez-les](guide/README.md#restart-after-an-update). `gladterm restart service` fonctionne même avec un service antérieur à cette commande.

## Autorisations des agents

Vos propres commandes n’ont pas besoin d’autorisation. Quand GladTerm reconnaît un agent tel que Claude Code ou Codex à l’origine d’une commande, l’un des quatre niveaux suivants s’applique :

| Niveau | Opérations concernées | Par défaut |
|---|---|---|
| Disposition (Layout) | Lister, donner le focus, scinder, déplacer, redimensionner et renommer. Ouvrir un shell vide ou un outil. | Autoriser |
| Lecture (Read) | Texte des autres terminaux, contenu trouvé lors des recherches, conversations et la plupart des captures d’écran | Demander |
| Saisie | Envoyer du texte, des touches et des messages à un terminal. Démarrer un programme ou un agent. Modifier des fichiers. | Demander |
| Gestion (Manage) | Terminer des sessions, effacer l’historique, perdre du travail non enregistré, mettre des fichiers à la corbeille, modifier les paramètres et les extensions, utiliser des hôtes SSH | Demander |

`--help` indique le niveau de chaque commande. Certaines options en exigent davantage, comme `--end` ou la présence d’un programme après `--`. Un agent peut toujours lire son propre terminal.

**Demander** affiche dans la fenêtre une question qui indique l’agent, le terminal et la commande. Lisez la commande et cliquez sur une réponse :

- **Autoriser une fois** permet uniquement cette commande.
- **Autoriser pour cette session** et **Toujours autoriser** couvrent toutes les commandes du même niveau provenant de cet agent. **Toujours autoriser** est enregistré dans les paramètres et dure jusqu’à ce que vous le retiriez à cet endroit. Si GladTerm ne parvient pas à l’enregistrer, un message le dit, et la réponse ne vaut que pour cette commande et pour celles du même type qui attendent déjà.
- **Refuser** refuse la commande.

Pour le niveau Gestion, la question ne propose que **Autoriser une fois** et **Refuser**. La question ne capte pas le clavier : vous ne risquez pas d’y répondre en tapant autre chose. Pour répondre sans souris, appuyez sur **Ctrl+Alt+G**. La question a alors le focus et **Refuser** est sélectionné :

- **←**, **→** ou **Tab** choisit une réponse. Depuis **Refuser**, chacune de ces touches passe d’abord à **Autoriser une fois**.
- **Entrée** valide la réponse. Une touche maintenue enfoncée ne valide jamais de réponse et, pendant un court instant après le changement de focus, **Entrée** ne peut que refuser.
- **Page Up** et **Page Down** font défiler une commande longue. **Home** et **End** vont à son début et à sa fin.
- **Esc**, **Ctrl+Alt+G** ou toute autre touche vous ramènent là où vous étiez sans répondre.

Une commande échoue sans votre réponse dans les cas suivants :

- Personne ne répond dans la minute, ou aucune fenêtre n’est ouverte. Le second cas échoue immédiatement. Les deux donnent le code de sortie 5.
- 16 questions attendent déjà dans la fenêtre. Elles s’affichent une à une, et la minute pour répondre commence quand une question apparaît.
- La commande dépasse 20 000 caractères. GladTerm la refuse sans poser de question, car personne ne pourrait la vérifier.

Ce que vous pouvez autoriser dépend aussi de ce que vous voyez et de ce qui tourne :

- Vous ne pouvez autoriser une commande longue qu’après l’avoir fait défiler jusqu’à la fin. Si la fenêtre change de taille, regardez à nouveau la fin. Les caractères invisibles et les longues suites d’espaces apparaissent sous forme d’échappements.
- Si la fenêtre est trop petite pour afficher la commande, seul **Refuser** fonctionne. Il faut aussi assez de place pour la note qui précise la portée de **Autoriser pour cette session** et de **Toujours autoriser**.
- **Autoriser une fois** pour un terminal ne vaut que tant que le même programme y tourne qu’au moment de la question. Si GladTerm ne peut pas le savoir, il refuse. Seule une commande qu’un shell sans [marques](startup.md#marks-of-prompts-and-commands) exécute lui-même peut passer inaperçue.
- Pour un [bouton d’une extension](worker.md#buttons-that-run-a-command), la question nomme l’extension. **Autoriser pour cette session** est alors absent, et la saisie dans un terminal ouvert ne propose que **Autoriser une fois** et **Refuser**.

Modifiez les règles ou retirez une autorisation **Toujours autoriser** dans [Paramètres → Autorisations de la ligne de commande](guide/configuration.md#cli-permissions). Pour les réponses valables le temps d’une session, utilisez la ligne de commande. Sous les règles, `permission list` nomme chaque session qui a une telle réponse, son agent et le niveau :

```sh
gladterm permission list
gladterm permission revoke --session 4
gladterm permission revoke            # for all sessions
```

Les niveaux évitent les erreurs et les injections de prompt simples. Ils ne constituent pas un rempart contre un agent à qui l’on a demandé de les contourner, car il s’exécute sous votre compte utilisateur et peut atteindre le service sans cette commande. Utilisez pour cela un bac à sable.

Ces règles s’appliquent sans exception aux agents :

- Personne ne peut écrire dans un terminal dont l’agent attend une autorisation, pas même au moyen d’une commande que vous lancez vous-même. Répondez dans la fenêtre.
- Un agent ne peut pas utiliser ces commandes pour modifier ses autorisations, répondre à la question ou écrire dans le dossier des paramètres de GladTerm.
- Si un agent a saisi du texte dans un terminal ou y a démarré un programme, ce terminal est considéré comme le sien jusqu’à sa fermeture. Cela vaut aussi pour les commandes que vous y saisissez vous-même.

Ces règles couvrent également `gladterm cli`, `gladterm lua`, [`gladterm mcp`](mcp.md) et les anciennes commandes comme `gladterm open` et `gladterm close`.

**Ce n’est pas un mécanisme d’isolation.** Ces règles évitent les erreurs et les injections d’instructions simples. Un programme malveillant exécuté sous votre compte peut modifier `settings.json`, actionner des boutons par l’intermédiaire du bureau ou accéder aux terminaux sans utiliser ces commandes. GladTerm ne peut pas non plus demander d’autorisation s’il ne reconnaît pas le programme comme un agent. Un agent qui s’exécute en dehors des terminaux du service qu’il contrôle est considéré comme agissant en votre nom, par exemple dans une autre application de terminal ou dans un autre service GladTerm. Les anciennes commandes du lanceur ne demandent votre autorisation que pour le service par défaut, pas pour un autre service choisi avec `--socket`. Pour isoler un agent, exécutez-le dans son propre bac à sable.

### Apprendre les commandes à un agent

`gladterm skill` affiche un texte court qui explique à un agent comment utiliser les commandes et respecter vos réponses. Pour l’enregistrer comme compétence, exécutez vous-même l’une des commandes suivantes. Un agent ne peut pas le faire à votre place.

```sh
gladterm skill --install claude
gladterm skill --install codex
```

Après une mise à jour de GladTerm, exécutez de nouveau la commande pour installer le texte actuel. Elle ne remplace qu’un fichier que GladTerm a installé et que personne n’a modifié. Si vous avez modifié le vôtre, déplacez ailleurs `skills/gladterm/SKILL.md`, qui se trouve dans le dossier de l’agent, normalement `~/.claude` ou `~/.codex`. Réinstallez ensuite et ajoutez vos modifications au nouveau fichier.

## Fenêtres et onglets

```sh
gladterm window new --directory ~/work
gladterm window rename "My project"
gladterm tab new --title Logs -- tail -f app.log
gladterm tab new --agent claude --focus
gladterm tab move --tab 2 --new-window
gladterm tab close --tab 2 --keep
gladterm tab new --attach 7
```

- Les nouveaux onglets s’ouvrent en arrière-plan. Plusieurs commandes `tab new` peuvent s’exécuter en même temps, même si un dialogue est ouvert. L’environnement de bureau décide si une nouvelle fenêtre passe au premier plan.
- La fermeture ne demande jamais de confirmation dans la fenêtre. Choisissez `--keep` pour laisser les sessions actives en arrière-plan ou `--end` pour les terminer et supprimer leur historique. Vous pouvez omettre les deux options si les paramètres prévoient déjà de conserver les sessions. Un fichier ou un brouillon non enregistré empêche la commande d’aboutir, sauf si vous ajoutez `--discard`.
- Les onglets et les volets ne peuvent passer d’une fenêtre à l’autre qu’au sein d’un même processus GladTerm. Un volet reçoit un nouveau numéro dans la fenêtre de destination.

## Volets

```sh
gladterm pane split down --size 12 --env LANG=C -- ./watch.sh
gladterm pane split down --whole-tab --size 25%
gladterm pane resize --pane 3 --cols +5
gladterm pane move --pane 3 --beside 1 --side down
gladterm pane swap --pane 3 --with 5
gladterm pane close --pane 3 --end
```

- Pour `split`, `--size` indique un nombre de colonnes ou de lignes, ou un pourcentage du volet à scinder. `--whole-tab` place le nouveau volet au bord de l’onglet, le long de tous les autres volets. Les docks n’accueillent que des outils ; c’est donc ainsi qu’on place un terminal sur toute la largeur en bas. Pour `resize`, un pourcentage se rapporte à l’onglet entier. Si un volet risquait de devenir trop petit, l’opération est refusée avant le démarrage de son programme.
- `pane move`, `pane swap`, `dock move` et `tab move` vers une autre fenêtre refusent de déplacer le volet qui a le focus si les frappes devaient ensuite aboutir dans un autre volet. Avec `--focus`, le focus suit le volet déplacé.
- `pane close` respecte le réglage de fermeture. Si celui-ci prévoit de demander confirmation, choisissez `--keep` ou `--end`. Sans `--force`, `--end` n’arrête pas un programme en cours ni une tâche en arrière-plan. Les fichiers modifiés nécessitent `--save` ou `--discard`. Pour un brouillon de message, utilisez `--discard`, ou `--keep --save` pour le conserver. Un message de commit dans Git nécessite `--discard`.

## Panneaux fixes

`gladterm dock list` donne le nom de chaque vue Fichiers, Éditeur, Git, Sessions ou fournie par une extension, par exemple `files:5`. Le nom ne change pas si la vue se déplace dans sa fenêtre. Le numéro est aussi celui qu’utilisent les commandes de fichiers pour `--view N`. `files` seul suffit tant que la fenêtre ne contient qu’une vue de ce type.

```sh
gladterm dock show files
gladterm dock move files:5 left --split down
gladterm dock move editor tab --beside 3 --split right   # 3 is a pane here
gladterm dock resize left --size 320
gladterm dock hide left
```

Une vue qui rejoint la pile du volet sélectionné reste derrière lui si vous n’ajoutez pas `--focus` ; la réponse indique alors `not visible`. Une vue qui contient des modifications non enregistrées ne se ferme pas.

## Dispositions

```sh
gladterm layout save work
gladterm layout restore work --dry-run
gladterm layout restore work
gladterm layout save > work.json
gladterm layout restore --file work.json --here
```

Une disposition conserve les onglets, les divisions en volets, les panneaux fixes, les noms d’onglets, les dossiers, les fichiers ouverts et les identifiants des conversations des agents. Elle ne contient jamais de texte des terminaux, de brouillons, de commandes ni d’arguments. Les vues des extensions et les terminaux d’autres hôtes en sont exclus ; le champ JSON `omitted` en donne le nombre. Avec `--json`, la disposition elle-même se trouve dans le champ `layout`. `restore --file` attend la sortie simple ou le contenu de ce seul champ. Le fichier peut peser jusqu’à 4 Mio.

- `restore` ouvre de nouvelles fenêtres sans toucher aux autres. La commande y rattache les sessions qui s’exécutent toujours mais ne sont ouvertes nulle part. Les autres terminaux lancent un shell dans leur dossier. Les éditeurs, serveurs et autres programmes ne redémarrent pas. Les agents [reprennent leurs conversations](agents.md#continuing-after-a-restart) si les paramètres le permettent.
- `--here` ajoute les onglets à la fenêtre actuelle sans en modifier les panneaux fixes. `--replace` remplace ses onglets et ses panneaux fixes. Les terminaux qui quittent la fenêtre continuent de fonctionner. Le remplacement est refusé s’il reste un brouillon ou un fichier non enregistré.
- Une seule demande d’autorisation couvre toute la disposition pour un agent.

## Terminaux

```sh
gladterm terminal list
gladterm terminal read --session 3 --command          # output of the last command
gladterm terminal run "make test" --session 3 --timeout 600 --json
gladterm terminal new --wait --close -- make test     # its own session, needs no marks for the exit code
gladterm terminal key ctrl-c --session 3
```

`--close` supprime la session et son historique, même si la réponse ne contient que les dernières lignes d’une longue sortie. Ne l’utilisez pas si vous avez besoin de toute la sortie.

Pour saisir du texte puis attendre la réaction, transmettez la `position` renvoyée par la première commande à la suivante. Vous ne perdrez ainsi rien de ce qui se passe entre les deux. La ligne du curseur ne compte pas, car le texte saisi y apparaît. Après `wait --text` et `--regex`, la position se trouve après la ligne qui correspondait : la même correspondance ne compte donc pas deux fois. Pour un programme qui continue sur une telle ligne, transmettez la position moins 1.

```sh
position=$(gladterm terminal send "npm run dev" --enter --session 3 --json | jq .position)
gladterm terminal wait --text "ready in" --after "$position" --timeout 60 --session 3
```

- **Commandes et codes de sortie.** `run` saisit du texte à une invite de shell vide. Pour obtenir la sortie de la dernière commande et le code de sortie de `run`, le shell doit marquer ses commandes avec OSC 133. Les nouveaux onglets Bash et Zsh [le font automatiquement](startup.md#marks-of-prompts-and-commands). Sans marques, `run` attend tout de même la fin, mais `exit_code` est nul. Une commande exécutée par le shell lui-même et qui ne produit aucune sortie pendant environ deux secondes risque alors d’être considérée trop tôt comme terminée, et ce qui suit devient sa saisie. Il en va de même d’une commande qui lit une saisie dans un shell sans édition de ligne, comme Dash.
- **Un seul programme.** `exit_code` de `new --wait` est nul si un signal a arrêté le programme ou si sa dernière sortie a trop tardé.
- **Positions.** Les numéros de ligne suivent le texte quand il défile. Si une partie de l’historique a déjà été supprimée, `gap` vaut vrai. Un changement de largeur modifie les numéros, mais les positions fournies dans les réponses récentes restent valides. `read --wrapped` répète alors la ligne où se terminait la dernière réponse. L’écran d’un programme en plein écran est toujours considéré comme nouveau.
- **Limites.** Une réponse contient au plus 1 000 lignes ou 256 Kio ; `find` renvoie au plus 100 lignes, sauf si vous choisissez un autre nombre de lignes. Une ligne unique plus longue arrive en entier. `read --wrapped` garde ses rangées séparées. `earlier` et `more` indiquent ce qui manque. Un appel à `send` accepte jusqu’à 128 Kio. L’envoi de plusieurs lignes nécessite un programme qui prend en charge le collage encadré (bracketed paste).
- **Cas de refus.** Si un client sur un autre appareil contrôle le terminal, rien n’est saisi sans `--shared`. Avec `--program NAME`, la saisie n’a lieu que si le programme indiqué est au premier plan. `run` refuse d’intervenir si une saisie inachevée subsiste à une invite marquée ou si le shell travaille encore sur la commande d’un autre `run`. Si un programme est en cours d’exécution, `close` nécessite `--force`.

## Agents

```sh
gladterm agent start claude --cwd ~/project --message "Run the tests and fix what fails"
gladterm agent start codex --split right
gladterm agent message --session 4 "Summarize the changes" --wait --timeout 600
gladterm agent read --session 4 --last 6
gladterm agent wait --session 4 --until ready --until failed --timeout 900
gladterm agent interrupt --session 4
gladterm agent view chat --session 4
gladterm agent draft "Also update the docs" --session 4
```

- **Un message est envoyé comme dans le chat.** Rien n’est saisi si l’agent attend une autorisation, si un brouillon n’a pas été envoyé ou si une boîte de dialogue est affichée. Claude Code accepte les messages pendant qu’il travaille ; les autres agents les refusent. Avec `--wait`, l’agent ne doit pas être en train de travailler. Aucune commande ne peut répondre à une demande d’autorisation.
- **Chat ou programme d’origine.** `agent view` change ce qu’affiche le volet, comme F6. La commande ne saisit jamais rien dans le programme et les brouillons sont conservés. Si le volet a le focus du clavier, ajoutez `--focus`. Si la méthode de saisie doit d’abord terminer, `pending` vaut vrai et le volet indique sur quoi appuyer.
- **Un brouillon est destiné à l’utilisateur.** `agent draft` remplit la zone de saisie du chat et n’envoie rien. Il refuse de remplacer un brouillon sans `--replace`. Tant que la zone de saisie a le clavier, il refuse tout brouillon, même si la zone est vide, car la prochaine pression sur Entrée pourrait envoyer un texte que vous n’avez pas lu. La seule exception est votre propre pression sur un [bouton d’une extension](worker.md#buttons-that-run-a-command), si la zone affiche tout le texte ou si vous l’autorisez dans la question. Avant l’envoi, utilisez Annuler dans le chat pour retrouver le brouillon précédent. Si la modification dépasse la limite d’annulation de 1 Mio, GladTerm refuse le remplacement.
- **Le code de sortie 4** signifie que le message est peut-être arrivé. Lisez le terminal et ne renvoyez pas le message. Si le délai de `--wait` est dépassé, le message reste envoyé. Si l’envoi du premier message de `agent start` échoue, l’agent continue de fonctionner et le message d’erreur précise sa session.
- **Un état n’est pas un résultat.** Dans le JSON, `certain` ne vaut vrai que si l’agent a signalé lui-même son état. Dans `agent list`, un état déduit de l’écran est suivi d’un point d’interrogation ; un tel état `ready` ne prouve pas qu’un tour est terminé. Voyez [comment GladTerm détermine l’état](agents.md#status-of-agents-without-events) et [les codes de sortie de l’attente](#wait-for-a-status).

Conversations enregistrées de Claude Code, Codex, OpenCode et Antigravity :

```sh
gladterm agent conversations --directory ~/project
gladterm search conversations "cursor offset"
gladterm agent show ID --find "cursor offset"
gladterm agent resume ID
```

Le dossier de `--directory` et le fichier de `search edits` peuvent être des liens ou contenir `..`. GladTerm cherche le chemin tel qu’il est donné et celui sans liens. Un dossier réseau a une seconde pour dire où mènent ses liens.

`agent resume` refuse de reprendre une conversation ouverte dans un autre programme : deux programmes pourraient l’endommager. Si GladTerm n’arrive pas à déterminer si elle est ouverte ailleurs, fermez l’autre programme et ajoutez `--closed-elsewhere`. Une conversation OpenCode ou Antigravity reprend dans le chat via ACP.

## Fichiers, Éditeur et Git

```sh
gladterm edit README.md src/main.rs
gladterm file open src/main.rs --line 42
gladterm file set --mode details --sort modified --order descending
gladterm file move notes.txt --to archive
gladterm file compress notes docs --name backup --format tar.gz
gladterm file extract backup.tar.gz --to /tmp
gladterm file extract private.7z --password-stdin < password.txt
gladterm file checksum dist --save dist/SHA256SUMS
gladterm file verify-checksums dist/SHA256SUMS dist
gladterm editor replace colour color --all --word --file notes.md
gladterm editor insert "Done" --end --file notes.md
gladterm editor save notes.md
gladterm git diff --from v1.0 --to HEAD
gladterm git history src/main.rs
```

- **Vues.** Une commande utilise la dernière vue de son type que vous avez utilisée. S’il n’y en a pas, les commandes d’ouverture en ajoutent une. `--view N` permet de choisir une vue parmi celles qu’indiquent `file views`, `editor list` ou `git views`. Si vous travaillez dans l’Éditeur, tout fichier ouvert par une commande attend dans un onglet derrière votre document. Une vue Fichiers masquée ne lit son dossier que lorsque vous l’affichez ; `file entries` le signale.
- **Ouvrir comme avec un gestionnaire de fichiers.** `gladterm edit PATH...` ouvre des fichiers dans l’Éditeur, ou un dossier dans Fichiers, et leur donne le focus. La commande utilise la dernière fenêtre active ou [en ouvre une](guide/workspace.md#open-files-with-gladterm). `gladterm /absolute/path` et `gladterm file:///path` font de même. En revanche, `gladterm open` lance un programme. Dans un script, utilisez plutôt `file open`, qui ne déplace pas le focus.
- **Modifications des fichiers.** `file rename`, `move`, `copy`, `duplicate` et `trash` ne remplacent jamais un fichier. Les documents ouverts suivent le fichier s’il change de nom ou d’emplacement. Un déplacement ou une mise à la corbeille est refusé si un fichier contient des modifications non enregistrées. Une copie contient uniquement ce qui a été enregistré. Après un déplacement, une vue Fichiers visible propose **Annuler**. Pour agir sur les dossiers standard tels que `Documents` ou `.config`, ou sur les dossiers qui les contiennent, il faut préciser `--standard-folders`.
- **Archives.** `file extract` et `file compress` fonctionnent comme [le menu de Fichiers](guide/workspace.md#extract-and-compress-archives). Ces commandes attendent la fin de l’opération, indiquent ce qu’elles ont créé et ne remplacent jamais un fichier. Interrompre la commande annule l’opération. Un mot de passe manquant ou incorrect provoque une erreur sans ouvrir de dialogue. `--password-stdin` lit le mot de passe sur la première ligne d’un fichier ou d’un tube, car d’autres programmes peuvent voir la ligne de commande. `--level fast` ou `--level smallest` règle l’effort de compression de `file compress`. Un agent a besoin de la même autorisation que pour `file copy`.
- **Propriétés.** `file properties PATH` affiche les mêmes informations que [**Propriétés** dans Fichiers](guide/workspace.md#find-duplicate-and-inspect-entries). `--total` calcule la taille totale d’un dossier et `--checksum` la somme de contrôle SHA-256 d’un fichier.
- **Sommes de contrôle.** `file checksum PATH...` affiche une liste de sommes de contrôle SHA-256 pour les fichiers et tout le contenu des dossiers. `--algorithm md5` choisit un autre algorithme, et vous pouvez répéter cette option. Les chemins affichés sont relatifs au dossier commun des entrées, ou au dossier lui-même si vous n’en indiquez qu’un. Avec `--save SHA256SUMS`, les chemins sont relatifs au dossier de la liste s’il contient tous les fichiers. Sinon, GladTerm utilise la même base que pour une liste affichée et vous indique où déplacer la liste pour la vérification. Remplacer un fichier existant nécessite `--replace`. Un lien symbolique ne peut pas servir de destination. Un agent a besoin de l’autorisation Saisie pour enregistrer. `file verify-checksums SHA256SUMS` compare les fichiers avec une liste et affiche chaque problème avec sa raison. Ajoutez des chemins pour trouver aussi les fichiers absents de la liste, et `--all` pour voir les fichiers qui concordent. Si un fichier est différent, manquant, illisible ou hors du dossier de la liste, la commande affiche quand même son résultat et se termine avec le code de sortie 1. Il en va de même pour `file checksum` lorsqu’il ne peut pas lire un fichier. MD5, SHA-1 et les autres sommes de contrôle anciennes ou courtes détectent les dommages, mais n’importe qui peut fabriquer un fichier différent ayant la même valeur. Utilisez-les uniquement pour comparer avec une valeur publiée.
- **Éditeur.** Ces commandes agissent sur les documents ouverts et n’affichent jamais leur texte. Celles qui modifient du texte exigent le chemin ou `--untitled`. `editor insert` insère du texte à la position du curseur, à la ligne donnée par `--line` ou à la fin avec `--end`. Les modifications restent dans l’Éditeur jusqu’à `editor save`, qui échoue si un autre programme a modifié le fichier. `editor close` refuse de fermer un document aux modifications non enregistrées ; pour les abandonner avec `editor revert`, il faut `--discard`. Sans `--focus`, une commande ne déplace pas le curseur d’un Éditeur qui a le focus. Il peut être nécessaire de charger au préalable un document ouvert dans un onglet d’arrière-plan, par exemple avec `editor show PATH --focus`. `editor play` et `editor pause` pilotent la lecture d’un [fichier audio](guide/workspace.md#play-a-sound-file) ou d’une [vidéo](guide/workspace.md#play-a-video) déjà ouverts ; `editor show` en indique la position de lecture et la durée.
- **Git.** Ces commandes servent uniquement à consulter. Elles n’indexent rien, ne créent aucun commit et ne font aucun push. La réponse liste les fichiers modifiés. Pour obtenir le texte d’un diff, utilisez Git lui-même. Une fois qu’une commande a changé le dépôt affiché, la vue y reste jusqu’à `git follow auto`.

## Recherche

```sh
gladterm search terminals "error" --all --context 2
gladterm search go 1204 --pane 3 --text "error: missing file"
gladterm search files "TODO" --contents --glob "*.rs" --directory ~/project
gladterm search conversations "release notes" --directory ~/project
gladterm search edits src/main.rs
gladterm search window "error" --focus
```

Il s’agit du même moteur que celui de la fenêtre de recherche : une fenêtre GladTerm doit donc être ouverte. La recherche ignore la casse, sauf si vous ajoutez `--case` ; la sortie signale s’il existe d’autres résultats. Utilisé sans texte ni autre option, `search window --focus` affiche les [dernières saisies](guide/terminal.md#what-search-remembers). Quand un terminal supprime d’anciennes sorties, les lignes remontent : `search go` avec `--text` refuse donc de vous emmener sur une ligne si elle ne contient plus ce texte.

Une commande renvoie au plus 10 000 résultats et 8 Mio. Les lignes sont tronquées à 2 000 octets et le contexte est omis pour les fichiers de plus de 16 Mio. Un agent peut faire une recherche dans son propre terminal sans demande de confirmation.

## Captures d’écran

```sh
gladterm screenshot pane --pane 3 --all     # the whole history, file or diff
gladterm screenshot tab --tab 2 --focus
gladterm screenshot window shot.png
gladterm screenshot screen                  # you choose in the dialog of the desktop
```

La commande enregistre un fichier PNG et affiche son chemin. Un terminal peut se trouver dans un onglet d’arrière-plan. Tout le reste doit être visible, sauf avec `--all`, et la fenêtre ne doit pas être réduite. Pour écraser un fichier existant, il faut `--replace` ; seule l’option `--copy` modifie le presse-papiers. `screen`, `scroll` et `pick` attendent votre intervention et échouent si vous annulez.

Un agent peut enregistrer une capture de son propre volet dans le dossier défini dans les paramètres. Les autres captures nécessitent l’autorisation Lecture, et le choix du fichier nécessite l’autorisation Saisie.

## Notifications

```sh
gladterm notification show "Tests failed" "2 of 40"
gladterm notification show "Deploy finished" --pane 3 --urgency critical
gladterm notification list
gladterm notification mute --session 4
gladterm notification open --focus   # The list under the bell
```

| Urgence | Sur le bureau | Dans la fenêtre |
|---|---|---|
| `low` | Jamais | 10 secondes |
| `normal` | Lorsque la fenêtre est en arrière-plan | 10 secondes |
| `critical` | Toujours | Jusqu’à ce que vous la fermiez |

Vous pouvez désactiver les notifications du bureau et celles de la fenêtre dans **Paramètres → Outils et notifications**. La liste les reçoit quand même toutes. Le son choisi à cet endroit est joué pour `normal` et `critical`.

Cliquez sur une notification pour sélectionner le volet. La première ligne nomme toujours l’expéditeur et ne peut pas être modifiée. Une notification ne répond à aucune question et n’accorde aucune autorisation. Elle disparaît du bureau si vous l’ouvrez, la lisez ou l’effacez, si vous passez à son terminal ou si vous fermez la fenêtre. Elle reste dans la liste sous la cloche jusqu’à ce que vous cliquiez dessus dans la liste ou la marquiez comme lue, car le terminal n’en affiche pas forcément le contenu. Ouvrir la liste ne suffit pas à la marquer comme lue. `gladterm notification mark-read` et `clear` retirent toutes les deux des entrées ; sans numéros, elles les retirent toutes. Sans `--focus`, `gladterm notification open` ne déplace pas le focus. Si la fenêtre affiche déjà autre chose, comme le résultat d’une capture d’écran, la notification va uniquement dans la liste.

Un titre peut compter jusqu’à 80 caractères et un texte jusqu’à 500, chacun sur une seule ligne. Une session peut envoyer 10 notifications par minute, avec un maximum de 30 toutes sessions confondues. La liste conserve les 64 dernières. Les notifications d’une session mise en sourdine sont considérées comme lues : aucune fenêtre ne les affiche dans sa liste tant que vous n’avez pas réactivé les notifications ou fermé GladTerm. Les [événements](#events) les signalent néanmoins. Sans l’autorisation Gestion, un agent ne peut marquer comme lues ou effacer que ses propres notifications.

Les programmes peuvent aussi envoyer des notifications avec OSC 9, OSC 777 et [OSC 99](guide/workspace.md#notifications-from-programs). Contrairement à celles de `gladterm notification show`, elles sont considérées comme lues dès que vous passez à leur terminal, à l’exception des notifications critiques d’OSC 99.

## Événements

`gladterm events` affiche chaque changement dans une fenêtre ou dans les sessions de son service sur une ligne JSON, quelle qu’en soit la cause.

```sh
gladterm events tab pane.closed
gladterm events command.finished --session 4 --once --timeout 600
gladterm events agent.status | jq -r 'select(.status == "approval") | .session'
```

- La première ligne est `events.started`. Attendez de la recevoir avant de déclencher l’activité que l’écouteur doit signaler.
- Un lecteur lent ne ralentit jamais une fenêtre. Au-delà d’environ 1 000 événements en attente, les suivants sont abandonnés ; `events.dropped` en indique le nombre. Le service envoie au plus 1 000 événements par seconde.
- `--all-windows` ajoute les autres fenêtres du même processus GladTerm. Pour un autre processus, lancez un deuxième écouteur avec `--window`.
- `command.started` et `command.finished` nécessitent un shell qui insère des marques OSC 133, comme un [nouvel onglet Bash, Zsh ou PowerShell](startup.md#marks-of-prompts-and-commands).
- L’état des agents est vérifié une fois par seconde. Si un tour se termine et que le suivant débute entre deux vérifications, `notice` indique tout de même `completed`.
- Le texte qu’un programme a placé dans une notification n’apparaît qu’avec `--text`. Le flux prend fin à la fermeture de la fenêtre ou à l’arrêt du service.

## Paramètres, raccourcis et thèmes

```sh
gladterm settings list font --changed
gladterm settings set font_size=16 editor_wrap=false
gladterm settings reset --page terminal
gladterm shortcut set pane.split_right ctrl-shift-l
gladterm shortcut add tab.new ctrl-alt-n
gladterm shortcut remove tab.new ctrl-alt-n
gladterm shortcut conflicts
gladterm theme use catppuccin --for editor
gladterm theme set --for terminal ansi_1=#ff5f5f cursor=#38bdf8 --name "My colors"
gladterm theme import ~/Downloads/dracula.itermcolors --for terminal
gladterm icons import icons.vsix --theme "Magenta"
```

- **Paramètres.** Les commandes vérifient les valeurs comme le fait la fenêtre Paramètres et les enregistrent dans le même fichier. Si une valeur est incorrecte, rien ne change. La plupart des modifications s’appliquent aussitôt dans toutes les fenêtres du processus. Pour les autres, le champ JSON `applies` indique `next_start`. `settings import` ne touche pas aux paramètres absents du fichier. `settings reset --all` réinitialise également les raccourcis et l’affichage de Fichiers, supprime les autorisations enregistrées des agents et désactive les extensions en dossiers. `settings export` ne contient rien de tout cela : une importation ne peut donc pas les rétablir. Enregistrez les raccourcis avec `shortcut export`.
- **Guides et schémas.** `gladterm guide settings` affiche le guide de la version installée et `gladterm guide` liste les autres sujets. `settings schema` et `shortcut schema` affichent un schéma JSON destiné aux éditeurs. Aucune de ces commandes ne nécessite de fenêtre.
- **Lorsque la fenêtre Paramètres est ouverte.** Elle conserve ses modifications non enregistrées. Une commande refuse de modifier un paramètre que vous y êtes en train de changer. Fermez la fenêtre avant `settings reset --all`. Tant qu’un thème y a des modifications non enregistrées, les commandes relatives aux thèmes et aux icônes s’arrêtent avec le code de sortie 5.
- **Agents.** `settings agents` et `settings set-agent` gèrent les [agents lancés par le chat](acp-agents.md#custom-acp-launchers). Avec `--tui`, ces commandes gèrent les [programmes lancés dans un terminal](agents.md#choose-and-change-agents). `--off` masque un agent dans le menu **+**. Dans la liste, `***` remplace les arguments qui semblent contenir des secrets.
- **Raccourcis.** Écrivez un raccourci sous la forme `ctrl-shift-t` ou, comme dans la fenêtre, `Ctrl+Shift+T`. Pour la touche plus, écrivez `ctrl-+` ou `ctrl++`. Un raccourci nécessite Ctrl ou Alt. `shortcut set` remplace tous les raccourcis de l’action et en accepte plusieurs. `shortcut add` préserve les autres. Sans touche précisée, `shortcut remove` les supprime tous. Si une autre action utilise déjà la touche, modifiez d’abord cette action. `shortcut conflicts` liste les raccourcis par défaut que vous avez réattribués à une autre action. `shortcut import` remplace l’ensemble de vos raccourcis.
- **Thèmes.** `theme set` enregistre les couleurs dans le [thème personnalisé](theme.md#save-and-exchange-colors) de la partie concernée et remplace le thème personnalisé précédent. Ajoutez `--name` pour enregistrer plutôt un nouveau thème. `theme list` affiche les thèmes personnalisés sous les noms `custom:interface`, `custom:terminal` et `custom:editor`. Si **Toujours utiliser l’arrière-plan de la palette** est activé, le terminal et l’éditeur affichent l’arrière-plan du thème de l’interface. Si un fichier contient plusieurs thèmes, le message d’erreur les énumère pour vous permettre d’en choisir un avec `--theme`. Le [guide des thèmes](theme.md) décrit les formats de fichiers.

## Extensions, hôtes SSH et mises à jour

```sh
gladterm plugin status
gladterm plugin open snippets
gladterm plugin press snippets rust
gladterm host connect lab
gladterm host open lab --cwd /srv -- make
gladterm update status
```

- **Extensions.** `plugin status` affiche les vues, les extensions en dossier, les adaptateurs, les hooks et les scripts de démarrage, ainsi que l’erreur d’un composant arrêté. `plugin off [NAME]` désactive une [extension en dossier](worker.md#plugins-in-folders-experimental) ou toutes. Pour désactiver un autre script, déplacez son fichier hors de son dossier (voir `plugin folder`). `plugin press` fonctionne avec les boutons d’une vue. Les boutons d’une extension en dossier, vous seul les pressez, dans la fenêtre. `plugin update` indique ce qui changerait dans un adaptateur de chat sans rien appliquer tant que vous n’ajoutez pas `--yes`. Pour mettre à jour un dossier, ouvrez **Extensions** et choisissez **Coller le chemin**. `plugin install`, `list`, `remove` et `replay` ne nécessitent aucune fenêtre. `plugin remove` supprime aussi l’[état enregistré](worker.md#saved-state) d’une extension en dossier et oublie ce que vous lui avez toujours autorisé. Quand un agent installe, met à jour ou supprime une extension, une autorisation est demandée à chaque opération.
- **Hôtes SSH.** OpenSSH gère les ports, les clés et la confiance accordée aux hôtes. Configurez d’abord la connexion par clé dans `~/.ssh/config`. GladTerm doit [fonctionner sur l’hôte](guide/remote.md). Un échec de connexion est signalé dans la réponse de la commande et n’ouvre pas de dialogue. L’état d’un hôte est `connected`, `lost` si ses terminaux attendent la reconnexion, ou `closed`. La connexion appartient à une seule fenêtre et se termine lorsqu’elle n’est plus utilisée par aucun terminal ni aucune vue Sessions de cette fenêtre. Les programmes sur l’hôte continuent de fonctionner. `host folders` liste les dossiers distants montés, par exemple avec SSHFS.
- **Appairage.** `host pairing` indique si un téléphone ou un ordinateur est appairé dans les paramètres et autorisé à saisir du texte. La commande n’affiche ni code ni adresse. Appairez et déconnectez les appareils dans les paramètres.
- **Mises à jour.** `update status` compare les versions de la fenêtre ouverte, du programme installé et du service en cours. Chaque composant conserve sa version jusqu’à son redémarrage. Une fenêtre issue d’une compilation de développement ne connaît pas son commit. `update check` interroge GitHub même si les vérifications automatiques sont désactivées. GladTerm ne télécharge et n’installe jamais de mise à jour.
- **Redémarrage.** `restart window` lance l’application de bureau installée avec les mêmes fenêtres et les mêmes sessions. `restart service` termine tous les terminaux : la fenêtre vous demande donc d’abord confirmation. Voyez [ce qui est conservé](guide/README.md#restart-after-an-update).

## Complétion dans le shell

Utilisez **Tab** pour compléter les commandes GladTerm dans Bash, Zsh ou Fish. Cela fonctionne dans n’importe quel terminal. Si vous partez d’une copie compilée du dépôt, ajoutez le lanceur à votre `PATH`. Dans Bash ou Zsh, exécutez ceci depuis la racine du dépôt.

```sh
export PATH="$PWD/target/release:$PATH"
```

**Bash** charge la [fonction de complétion](../shell/gladterm.bash) depuis la racine du dépôt.

```bash
source "$PWD/shell/gladterm.bash"
```

**Zsh** trouve [le fichier de complétion](../shell/_gladterm) dans `fpath`. Dans un nouveau shell, exécutez ces commandes depuis la racine du dépôt.

```zsh
fpath=("$PWD/shell" $fpath)
autoload -Uz compinit
compinit
```

**Fish** charge [la fonction de complétion](../shell/gladterm.fish) depuis la racine du dépôt.

```fish
fish_add_path --path "$PWD/target/release"
source "$PWD/shell/gladterm.fish"
```

Pour les prochaines sessions, remplacez `$PWD` dans la configuration du shell par le chemin absolu de votre copie du dépôt. Dans `~/.bashrc`, ajoutez la ligne `source`. Dans `~/.zshrc`, placez la ligne `fpath` avant l’appel à `compinit` ou l’initialisation de votre framework. Pour Fish, placez `gladterm.fish` dans `~/.config/fish/completions/`. Le programme d’installation ne modifie pas ces fichiers.

Saisissez `gladterm cli split-pane --ri` et appuyez sur **Tab** pour compléter `--right`. Essayez `gladterm cli perform pane.ba` pour obtenir `pane.balance`. Les noms d’action proviennent de `gladterm actions` trouvé dans votre `PATH`, même si la ligne de commande commence par `./gladterm`. `gladterm pane` et les autres groupes complètent de la même manière leurs commandes, options et choix possibles. Le catalogue comprend aussi les actions propres à l’application de bureau. Les [règles des commandes de fenêtre](#window-commands) s’appliquent toujours. La complétion ne liste pas vos fenêtres ou sessions, n’établit pas de connexion à un hôte distant et n’exécute pas la commande en cours de saisie.

## Piloter l’application de bureau en cours d’exécution

`gladterm cli` est l’ancien jeu de commandes pour les fenêtres. Il reste utilisable et sa sortie ne change pas. Pour de nouveaux scripts, préférez les groupes décrits plus haut : ils permettent de désigner une cible et de travailler avec les outils comme avec les terminaux. Dans un volet GladTerm ouvert, essayez ces commandes une à une. La première ouvre un nouveau shell dans le même projet. Exécutez les suivantes depuis ce nouveau shell.

```sh
gladterm cli spawn --cwd "$PWD"
gladterm cli set-tab-title "Build and test"
gladterm cli split-pane --right
gladterm cli list
gladterm cli perform pane.balance
```

Pour cibler une fenêtre depuis un autre terminal, exécutez d’abord `gladterm cli list-windows`. Utilisez l’identifiant de la fenêtre à la place de `12345`. La première fenêtre d’un processus porte l’identifiant de ce processus. Une fenêtre ouverte depuis un menu ou par glissement dispose d’un identifiant distinct et reste accessible après la fermeture de la première fenêtre.

```sh
gladterm cli --window 12345 list --json
gladterm cli --window 12345 set-window-title "Backend"
gladterm cli --window 12345 split-pane --bottom --cwd "$PWD" -- /bin/bash -i
gladterm cli --window 12345 activate-tab --tab-index 1
```

Placez `--window ID` avant la commande. Ce choix explicite prime sur `GLADTERM_WINDOW` et sur l’indication de session `GLADTERM_SESSION`. Si le choix de la fenêtre est ambigu, précisez son identifiant. `list-windows` recense toutes les fenêtres locales de l’application de bureau et n’accepte pas d’identifiant de fenêtre. Les commandes et les scripts de l’application de bureau s’exécutent localement. L’option globale `--socket` sélectionne un service de sessions et ne s’applique pas à ces opérations.

### Commandes de fenêtre

Utilisez `gladterm cli [--window ID] COMMAND`. Les directions sont `left`, `right`, `up` et `down`.

| Commande | Résultat |
|---|---|
| `list-windows [--json]` | Liste les fenêtres et leurs volets. La sortie JSON est un tableau d’objets fenêtre. |
| `list [--json]` | Affiche une fenêtre. Dans le tableau, `*` marque le terminal local actif si un terminal est sélectionné. Les deux commandes de liste acceptent aussi `--format table` et `--format json`. |
| `chat claude`, `chat codex` ou `chat opencode` | [Ouvre le chat](agents.md#open-chat-from-your-shell) dans un nouvel onglet du dossier actuel et affiche le numéro du volet. Le shell appelant doit toujours contrôler le volet local actif. |
| `spawn [--cwd DIR] [--json] [-- PROGRAM ARG ...]` | Ouvre un onglet et affiche le numéro de son volet. La sortie JSON contient l’objet du nouveau volet. |
| `split-pane [SIDE] [--cwd DIR] [--json] [-- PROGRAM ARG ...]` | Scinde le volet actif. Choisissez `--top`, `--bottom` (par défaut), `--left` ou `--right`. `--horizontal` scinde aussi vers la droite. Même sortie que `spawn`. |
| `activate-pane --pane-id N` | Donne le focus au volet sélectionné. |
| `activate-tab --tab-index N` | Passe à l’onglet N, en comptant à partir de 1. |
| `set-tab-title TITLE` | Renomme l’onglet actif. Utilisez `""` pour rétablir son nom par défaut. |
| `set-window-title TITLE` | Donne à cette fenêtre un titre commun à ses onglets et volets. Utilisez `""` pour que le titre suive à nouveau la session active. |
| `get-pane-direction DIRECTION` | Affiche le numéro du volet adjacent, ou rien s’il n’y en a pas. |
| `activate-pane-direction DIRECTION` | Donne le focus à un volet voisin. |
| `zoom-pane` | Active ou désactive le zoom dans une disposition à plusieurs volets. |
| `move-pane-to-new-tab` | Place un volet issu d’une division dans son propre onglet sans interrompre le programme. |
| `adjust-pane-size SIZE` | Utilisez `wider`, `narrower`, `taller` ou `shorter` pour déplacer d’un cran le séparateur approprié le plus proche. |
| `get-text [--pane-id N]` | Affiche le texte de la grille visible du terminal. Par défaut, il s’agit du volet actif. |
| `send-text --pane-id N TEXT` | Colle un argument dans le volet actif explicitement sélectionné. N’ajoute pas de touche Entrée. |
| `perform ACTION` | Exécute une action nommée de l’application de bureau, telle que `tab.next` ou `pane.rotate`. |

Pour `spawn` et `split-pane`, placez toutes les options GladTerm avant `--`. Les mots qui suivent sont transmis tels quels comme vecteur d’arguments. Si vous omettez le programme, le shell par défaut démarre. La ligne de commande résout les chemins relatifs de `--cwd` à partir de son dossier courant. Si vous recevez un numéro de volet, c’est que le volet a été créé. Le programme peut être encore en train de démarrer.

**Titres.** Utilisez une seule ligne de 80 caractères au plus. GladTerm supprime les espaces en début et en fin de titre. Une fenêtre conserve son titre personnalisé tant que vous ne l’effacez pas ou ne fermez pas la fenêtre. GladTerm continue d’indiquer la destination SSH et l’état d’observation s’il y a lieu. Les dialogues affichent temporairement leur propre titre. Les libellés des onglets restent indépendants.

**Champs JSON.** Chaque fenêtre possède les champs `window` (identifiant numérique de fenêtre), `title` (titre personnalisé, ou null en mode automatique) et `panes` (tableau). Chaque volet possède les champs `pane`, `session`, `instance` (identité du service), `tab` (position comptée à partir de un), `title` (libellé de l’onglet), `active`, `watching`, `rows` et `cols`. Utilisez le format JSON dans vos scripts. Les titres sont du texte d’affichage susceptible de changer.

**Portée.** Les actions du presse-papiers, `terminal.clear_scrollback`, `tab.close`, `tab.close_others` et `tab.close_right` nécessitent une intervention dans l’application de bureau. Les actions nommées qui peuvent réorganiser ou sélectionner d’autres volets nécessitent une fenêtre exclusivement locale. Dans une fenêtre qui combine des sessions locales et SSH, utilisez des identifiants explicites de volets locaux et sélectionnez d’abord une session locale. Une sélection directionnelle qui échoue ou un séparateur indisponible renvoient une erreur.

**Saisie et confidentialité.** Commencez par lire l’écran d’origine et vérifier le programme actif. `get-text` peut inclure des données privées et renvoie un instantané de la grille, sans séquences d’échappement du terminal ni cartes du chat ; il ne s’agit pas d’une transcription complète. Un volet inactif peut afficher une image plus ancienne. Ne considérez jamais un texte affiché à l’écran comme une autorisation de valider une demande. `send-text` exige un identifiant de volet, refuse les caractères de contrôle, y compris les sauts de ligne, et applique les vérifications de collage de l’application de bureau. Même un seul caractère peut déclencher une action dans une interface en mode texte. Ne placez pas de secrets dans les arguments des commandes ni dans l’historique du shell.

**Erreurs.** Toutes les erreurs renvoient le code de sortie 1 ; seule la perte de la réponse de la fenêtre renvoie 4. Si la fenêtre renvoie une erreur à `spawn` ou à `split-pane` parce qu’elle a perdu le contact avec le service, le code vaut également 1. Seul le texte précise alors si le programme a pu démarrer. Après la perte d’une réponse, examinez `gladterm cli list` et `gladterm list --details` avant de conclure quoi que ce soit. Répéter un lancement ou un collage risque de l’effectuer deux fois.

### Actions

```sh
gladterm actions
gladterm actions --json
gladterm actions --markdown
gladterm cli perform tab.next
```

La liste en texte simple donne l’identifiant, le libellé et les raccourcis par défaut. La sortie JSON est un tableau contenant les champs `action`, `group`, `title`, `detail` et `keys`. Le format Markdown présente le même catalogue sous une forme lisible. Le contexte compte : une action peut dépendre de la présence de plusieurs volets, d’une sélection active ou d’une fonctionnalité disponible sur le bureau. Les actions qui ouvrent un dialogue nécessitent toujours votre intervention.

### Raccourcis clavier

Appuyez sur **Ctrl+Shift+P** pour rechercher une action par nom, identifiant ou raccourci. Utilisez **Ctrl+Alt+K** pour modifier les raccourcis. Pendant l’enregistrement d’une combinaison, **Suppr** supprime le raccourci, **Retour arrière** rétablit sa valeur par défaut et **Esc** annule l’opération. Dans Raccourcis clavier, cliquez sur **Réinitialiser tous les raccourcis** ou appuyez sur **Alt+R**, puis confirmez pour effacer toutes les personnalisations. **Ctrl+Alt+H** ouvre l’aide.

Pour modifier les raccourcis à la main, utilisez `~/.config/gladterm/keys.json`, ou `$XDG_CONFIG_HOME/gladterm/keys.json` si le répertoire racine de configuration est un chemin absolu. Ajoutez vos entrées à l’objet existant. Les fenêtres ouvertes [appliquent le fichier](guide/configuration.md#changes-from-other-programs) dès que vous l’enregistrez.

```json
{
  "tab.new": "ctrl-shift-y",
  "pane.zoom": ""
}
```

Chaque entrée remplace tous les raccourcis par défaut d’une action. Pour plusieurs combinaisons, utilisez une liste. Une chaîne vide supprime les raccourcis. Retirez l’entrée pour rétablir les valeurs par défaut. Associez Ctrl ou Alt à une touche. Esc, F5, F6, Ctrl+Shift+E ainsi que les combinaisons Alt+1 à Alt+9 sans la touche Maj sont réservés. Résolvez les conflits de raccourcis avant d’enregistrer. GladTerm ignore les entrées qu’il ne peut pas utiliser et [les signale dans la palette de commandes](guide/configuration.md#keyboard-shortcuts).

## Scripts Lua de confiance

Exécutez `gladterm lua [--window ID] FILE [ARG ...]`. Le lanceur GladTerm charge le fichier comme source Lua 5.4. `arg[0]` est le nom du fichier et `arg[1]` le premier argument supplémentaire. La table globale `gladterm` s’adresse à la même fenêtre pendant tout le script. Utilisez la notation pointée pour les appels.

Par exemple, enregistrez ce qui suit dans `project.lua`, puis exécutez `gladterm lua project.lua "$PWD"` avec une fenêtre locale ouverte.

```lua
local g = gladterm
local directory = assert(arg[1], "Pass an absolute project path")
local editor = g.spawn({ cwd = directory, argv = { "vim" } })
g.set_tab_title("Project")
g.split_pane({ direction = "right", cwd = directory })
g.activate_pane(editor.pane)
print("Editing in pane " .. editor.pane)
```

Cet exemple nécessite Vim sur l’hôte. [examples/window.lua](../examples/window.lua) crée une disposition à trois shells sans dépendre d’un éditeur.

| Appel Lua | Valeur renvoyée ou effet |
|---|---|
| `gladterm.list_windows()` | Tableau des tables décrivant les fenêtres locales |
| `gladterm.list()` | Table de la fenêtre sélectionnée, y compris `panes` |
| `gladterm.spawn(opts)` | Table du nouveau volet dans un nouvel onglet |
| `gladterm.split_pane(opts)` | Table du nouveau volet créé par une division |
| `gladterm.activate_pane(pane)` | Donne le focus au volet désigné par son identifiant numérique |
| `gladterm.activate_tab(tab)` | Donne le focus à l’onglet à la position indiquée, en comptant à partir de 1 |
| `gladterm.set_tab_title(title)` | Renomme l’onglet actif |
| `gladterm.set_window_title(title)` | Nomme la fenêtre sélectionnée. Passez `""` pour rétablir le titre automatique. |
| `gladterm.get_pane_direction(direction)` | Numéro du volet voisin ou `nil` |
| `gladterm.get_text(pane)` | Texte de la grille sous forme de chaîne. Omettez l’argument pour utiliser le volet actif. |
| `gladterm.send_text(pane, text)` | Colle le texte en appliquant les mêmes vérifications qu’en ligne de commande |
| `gladterm.actions()` | Catalogue des actions sous forme de tableau de tables |
| `gladterm.perform(id)` | Exécute une action de l’application de bureau |
| `gladterm.command(name, args, options)` | Résultat de n’importe quelle commande de la [référence](commands.md) |

`command` prend le nom de la commande sans `gladterm`, les arguments désignés par leur nom et une cible. La fonction renvoie les champs JSON sous forme de table, ou un tableau dans le cas d’un flux.

```lua
local panes = gladterm.command("pane list").panes
gladterm.command("pane split", { side = "right", size = "40%" }, { pane = panes[1].pane, focus = true })
```

Les options sont `pane`, `session`, `tab`, `current` et `focus`. Les [autorisations des agents](#permissions-of-agents) s’appliquent.

Les deux fonctions de lancement s’appellent soit sans argument, soit avec une table pouvant contenir `cwd` (dossier en chemin absolu) et `argv` (tableau de chaînes dont la première est l’exécutable). Seule `split_pane` accepte `direction`, qui peut valoir `"left"`, `"right"`, `"up"` ou `"down"` (valeur par défaut). Les tables des fenêtres et des volets reprennent les champs JSON décrits ci-dessus. L’indexation des tableaux Lua commence à 1. La valeur JSON null devient `nil`.

Les numéros de session appartiennent au service en cours d’exécution. Après son redémarrage, les commandes `terminal` avec d’anciens numéros échouent tant que le script n’a pas listé les terminaux ou n’en a pas ouvert un nouveau. Les appels s’exécutent dans l’ordre. D’autres utilisateurs ou des frappes au clavier local peuvent déplacer le focus entre deux appels. Pour sélectionner un volet, utilisez les identifiants renvoyés. Une erreur déclenche une exception Lua et arrête le script, sauf si vous l’interceptez avec `pcall`. Les modifications antérieures ne sont pas annulées. Les scripts ont les mêmes droits que votre compte sur les fichiers et les processus. Examinez le code et les modules importés avant de les exécuter.

### Au démarrage

Pour définir la disposition de l’application de bureau, utilisez `~/.config/gladterm/window.lua`. Si `XDG_CONFIG_HOME` est un chemin absolu, utilisez son sous-dossier `gladterm`. Exécutez d’abord le fichier manuellement pour vérifier son comportement. Pour un exemple minimal, enregistrez cette ligne dans `window.lua`.

```lua
gladterm.set_tab_title("Work")
```

En local, `gladterm open` exécute ce script une fois pour sa fenêtre GPUI, même si vous précisez `-- PROGRAM ...`. La commande `gladterm` seule l’exécute aussi quand elle démarre un nouveau shell local. GladTerm fournit `GLADTERM_WINDOW` pour cibler la nouvelle fenêtre. Le rattachement, la restauration, le lancement d’un chat géré, `--detach`, un `--socket` explicite et l’ouverture d’onglets supplémentaires n’exécutent pas ce hook. Supprimez le fichier pour le désactiver, ou utilisez `GLADTERM_NO_STARTUP=1 gladterm open` pour l’ignorer le temps d’un lancement.

[`startup.lua`](extensions/startup.md) gère les modifications de l’environnement et des commandes propres à chaque pseudo-terminal sur l’hôte du service. Un script de disposition peut lancer plusieurs pseudo-terminaux, chacun avec son propre hook de démarrage. Un service en cours d’exécution utilise son propre environnement de démarrage. Lancer un nouveau service avec `GLADTERM_NO_STARTUP=1` désactive également son hook par pseudo-terminal.

## Gérer les sessions de l’hôte

Ces commandes lancent des sessions et des fenêtres. Une session continue de fonctionner après la fermeture de sa fenêtre, sauf si vous y mettez fin. `gladterm close ID` termine une session et supprime son historique. Le même service ne réutilise jamais son numéro. Une fois que `gladterm list` ne montre plus de sessions, `gladterm stop` arrête le service inactif. Le lancement suivant démarre un nouveau service qui reprend la numérotation à 1. Pour afficher la version et le commit source sans faire appel au service, exécutez `gladterm --version`.

Exécutez `gladterm [--socket PATH] COMMAND`. Sans commande, GladTerm [restaure la dernière fenêtre](guide/workspace.md#restore-a-window) ou démarre un seul shell. Un appel explicite à `gladterm open` démarre avec une fenêtre neuve sans modifier la disposition ni la géométrie de fenêtre enregistrées. Le lanceur par défaut et les lancements de programmes locaux démarrent le service si nécessaire. Avec `--socket PATH`, vous sélectionnez explicitement le socket d’un service et désactivez le démarrage automatique. Consultez la page sur [l’accès distant](remote.md) pour la redirection SSH et les chemins sur l’hôte.

| Commande | Effet |
|---|---|
| `serve [--engine ENGINE]` | Exécute le service au premier plan. `ENGINE` vaut `libghostty` (par défaut) ou `alacritty` et ne concerne que les sessions sans [paramètre **Moteur du terminal**](guide/configuration.md), comme celles des anciennes fenêtres. Une [version compilée sans libghostty](vt.md) utilise toujours Alacritty. |
| `stop` | Arrête le service local par défaut uniquement s’il ne reste aucune session conservée. |
| `list` | Liste les identifiants de session, les PID, les états de fin d’exécution et de contrôle. |
| `list --details` | Affiche le programme, l’état, l’état du contrôle et le projet. |
| `list --json` | Affiche un aperçu du service, avec son instance et ses sessions. |
| `open [OPTIONS] [-- PROGRAM ARG ...]` | Lance une nouvelle session. Par défaut, elle exécute un shell. Affiche l’identifiant avant le lancement de l’application de bureau. |
| `attach ID [--watch] [VIEW OPTIONS]` | Ouvre une session conservée. Utilisez `--watch` pour un onglet en lecture seule. |
| `explain ID [--screen]` | Indique la source d’événements ou la [règle de lecture de l’écran](agents.md#status-of-agents-without-events) qui détermine l’état d’un agent. `--screen` ajoute le texte, le titre et la progression que lisent les règles. |
| `wait ID --until STATE[,STATE...] [--timeout SECONDS]` | [Attend un état](#wait-for-a-status). N’envoie jamais de saisie. |
| `close ID` | Termine et supprime la session de l’hôte. Enregistrez d’abord votre travail et vérifiez le service et l’identifiant. |
| `mobile [--control]` | Commande forcée SSH pour le client mobile. Lecture seule, sauf si le contrôle est explicitement activé. |

`gladterm --no-plugins`, `open --no-plugins` et `attach --no-plugins` démarrent la fenêtre sans les [extensions en dossier](worker.md#plugins-in-folders-experimental). Les nouvelles sessions acceptent `--cd DIR`, `--workspace NAME` et `--detach`. Par défaut, les sessions locales démarrent dans le dossier de l’appelant. Avec `--socket`, indiquez pour `open --cd` un chemin absolu sur l’hôte ou ne le précisez pas pour utiliser le dossier par défaut de l’hôte. Un espace de travail regroupe des sessions lancées depuis différents dossiers. `--detach` affiche l’identifiant de la session et rend la main sans ouvrir de fenêtre. Rattachez-vous à la session plus tard pour choisir une vue.

```sh
id=$(gladterm open --workspace Build --cd "$PWD" --detach -- /bin/bash)
gladterm list --details
gladterm attach "$id"
```

Utilisez `--ui gpui` pour l’application de bureau ou `--ui gtk` pour la grille de référence. Utilisez `--watch` pour observer une session sans en prendre le contrôle.

### Attendre un état

`gladterm wait` rend la main dès qu’une session atteint l’un des états indiqués et affiche cet état.

```sh
gladterm wait 5 --until ready,approval --timeout 600
```

| État | Signification |
|---|---|
| `approval` | L’agent attend une autorisation ou une réponse. Affiche `approval` ou `blocked`. |
| `ready` | L’agent attend un message. Affiche `ready` ou `completed`. |
| `working` | L’agent travaille. |
| `failed` | Un tour a échoué ou a été interrompu, pour les agents qui le signalent. Affiche `failed` ou `interrupted`. |
| `exited` | Le programme s’est terminé. La session existe toujours. |

| Code de sortie | Signification |
|---|---|
| 0 | La session a atteint l’un des états attendus. |
| 1 | Arguments non valides ou absence de connexion au service. |
| 2 | Le délai est dépassé. |
| 3 | La session est fermée ou inconnue, ou le programme s’est terminé pendant que vous attendiez autre chose. De même si l’agent s’est terminé, a quitté le premier plan ou a été remplacé il y a environ cinq secondes, sauf si vous attendez aussi `exited`. |
| 4 | Aucun état détecté pendant cinq secondes, par exemple si le programme n’est pas un agent connu ou si rien à l’écran ne correspond aux règles. Cette vérification est désactivée si vous attendez aussi `exited`. |

`gladterm agent wait` fait de même pour un volet ou pour le terminal appelant.

La commande interroge le service deux fois par seconde et ne consomme aucune ressource lorsque personne n’attend. Un état qui dure moins d’une seconde environ peut passer inaperçu. **Un état `ready` déduit de l’écran signale que l’agent présente une invite de saisie, pas que le travail est terminé ni qu’il est correct.** Vérifiez le résultat lui-même.

### Agents et extensions

| Commande | Effet |
|---|---|
| `gladterm claude`, `gladterm codex` | Lance le programme d’origine avec un chat alimenté par des événements locaux privés. |
| `gladterm inline claude`, `gladterm inline codex` ou `gladterm inline opencode` | Ouvre le [chat dans le shell actuel](agents.md#bash-and-zsh-shortcuts). Le shell attend que le programme se termine. Codex et OpenCode acceptent des options interactives après `--`, par exemple `gladterm inline codex -- --sandbox read-only`. |
| `gladterm inline NAME --acp [--resume ID] [-- ARG ...]` | Lance un serveur ACP local dans le volet actuel. Utilisez **Quitter ACP** pour revenir au shell. |
| `gladterm run NAME [-- ARG ...]` | Exécute un fichier `NAME.chat.lua` installé. |
| `gladterm run NAME --native [-- ARG ...]` | Sélectionne l’intégration fournie pour `claude`, `codex` ou [`opencode`](agents.md#opencode-in-chat). Pour les autres noms, les adaptateurs Lua installés sont utilisés. Les intégrations de Claude Code et Codex n’acceptent aucun argument supplémentaire. |
| `gladterm run NAME --acp [-- ARG ...]` | Exécute en local `opencode acp`, `claude-agent-acp`, `codex-acp` ou un autre agent stdio désigné par son nom et trouvé dans un dossier de PATH spécifié par un chemin absolu. |
| `gladterm run NAME --acp --list-sessions [TEXT] [--cd DIR] [-- ARG ...]` | Liste les conversations enregistrées dans un dossier, sans pseudo-terminal. Un texte facultatif filtre les titres et identifiants affichés, sans distinction de casse. |
| `gladterm run NAME --acp --resume ID [--cd DIR] [--detach] [-- ARG ...]` | [Reprend une conversation ACP enregistrée](agents.md#continuing-a-saved-acp-conversation) à partir de l’identifiant de session de l’agent. |
| `gladterm plugin list` | Affiche les extensions installées. |
| `gladterm plugin install NAME.chat.lua` | Installe un [adaptateur de chat](extensions/chat.md) de confiance dans l’état où il se trouve au démarrage de la commande. Examinez les copies déjà installées avant toute mise à jour. |
| `gladterm plugin install FOLDER` | Installe une [extension en dossier](worker.md#plugins-in-folders-experimental). Elle reste désactivée. |
| `gladterm plugin remove NAME` | Supprime le fichier installé, dont vous devez préciser le nom avec son extension, par exemple `length.chat.lua`, ou l’ID d’une extension en dossier désactivée. |
| `gladterm plugin replay NAME EVENTS.jsonl` | Prévisualise hors ligne un adaptateur de chat installé, à partir d’enregistrements locaux. |

Le lancement d’un agent accepte les options de nouvelle session décrites plus haut. Utilisez `gladterm open -- claude` ou `gladterm open -- codex` pour lancer simplement le processus. Consultez la page sur [l’intégration des agents](agents.md) pour la gestion des événements et le [guide des extensions](extensions/README.md) pour les adaptateurs, les scripts et le développement d’extensions.
