# Chat et agents

## Ouvrir le chat depuis votre shell

Dans un nouveau shell local, lancez le programme normalement. Son interface d’origine apparaît d’abord. Terminez les étapes de connexion au compte et répondez aux demandes de confiance du projet dans cette interface.

- Saisissez `claude`, `codex` ou `opencode` dans un shell Bash ou Zsh par défaut. Cliquez sur **Chat** ou appuyez sur **F6** pour utiliser la même conversation gérée par GladTerm. Appuyez de nouveau sur **F6** pour revenir à l’interface en ligne de commande. Quitter le programme rend la main au shell.
- Sous Linux, exécutez `agy`. **Chat** affiche alors la [conversation de ce terminal](#antigravity-in-its-terminal).
- Exécutez `codebuddy`, `qodercli`, `dsh` ou un autre [programme ACP](acp-agents.md) reconnu. Faites un clic droit sur son onglet et choisissez **Nouvelle conversation ACP**, ou trouvez-le dans la palette de commandes, pour démarrer une conversation distincte dans un nouvel onglet en utilisant le répertoire de travail du programme au premier plan. L’historique, la saisie et les demandes d’approbation restent dans l’interface textuelle d’origine, qui continue de tourner dans son propre onglet.
- Pour démarrer une session ACP directement dans le shell actuel, exécutez `gladterm inline opencode --acp`. Utilisez `gladterm inline NAME --acp -- ARG ...` pour des arguments personnalisés. Quittez ACP lorsqu’il ne travaille pas pour revenir au shell.

Le bureau examine le processus local au premier plan et les scripts d’interpréteurs connus. Il peut ne pas avoir accès aux lanceurs intermédiaires arbitraires ou aux noms des processus distants. Si un processus natif Claude Code ou Codex est reconnu, changer de vue ne lance jamais un autre programme. **Chat** est à gauche et **Terminal** à droite. Les autres programmes ACP et les conversations ACP n’ont pas ce bouton de bascule.

Le chat s’ouvre aussi pour un `claude` déjà lancé sans cette intégration, par exemple après `command claude`. Il affiche les messages récents, suit `/clear` et `/resume` vers la nouvelle conversation et conserve votre brouillon. Si le chat se ferme, continuez dans le terminal. Utilisez **F6** pour prendre les décisions et vérifier la réception des messages.

- **Ce qui apparaît.** Vos messages et ceux de Claude, pris dans au maximum les 4 derniers Mio de la transcription. Tant que le chat est ouvert, il laisse de côté une entrée unique plus grande que cela, par exemple une entrée avec une grande image. Si plus de 32 Mio arrivent entre deux lectures, il laisse de côté tout ce qui précède les 4 derniers Mio. Une commande voisine d’une entrée laissée de côté peut sembler terminée jusqu’à l’arrivée de son résultat. Le chat affiche aussi les commandes que Claude Code exécute lui-même et ce qu’elles ont affiché, comme `/context`. `/skills`, `/cost` et les autres panneaux ne laissent rien dans la transcription : ils n’apparaissent donc que dans l’écran d’origine.
- **Images et fichiers.** Dans une conversation locale, les images que vous avez collées dans Claude Code, celles qu’il a lues avec son outil Read et celles qu’il vous envoie s’affichent en petits aperçus. Cliquez sur l’un d’eux pour l’ouvrir dans l’éditeur. Un clic droit, ou la touche **Menu** quand il est sélectionné, permet de l’ouvrir ailleurs, de le copier ou de l’enregistrer avec les mêmes entrées que [dans le terminal](guide/terminal.md#limits). **Ouvrir avec l’application par défaut** et **Copier le chemin** utilisent le fichier que Claude Code a envoyé. Une image contenue dans la conversation, comme une image collée, reçoit un fichier, comme dans le terminal. Sans aperçu, elle n’a pas ces entrées. Une image lue apparaît telle que Claude Code l’a vue si la conversation la contient. Sinon, le chat affiche et utilise le fichier tel qu’il est maintenant. Pour une image sans fichier propre, comme une image collée, **Enregistrer** demande où la conserver. Les fichiers que Claude Code envoie apparaissent comme son message, avec la légende et la taille de chaque fichier. Une vidéo qu’il envoie a aussi un petit aperçu, avec une image de la vidéo. Cliquez dessus pour [lire la vidéo](guide/workspace.md#play-a-video) dans l’éditeur. Dans son menu, **Ouvrir dans l’éditeur** affiche la vidéo sans la lire. Un fichier manquant n’affiche que son nom. Les constats d’une relecture apparaissent sous forme de liste. Les images présentes à l’écran du terminal mais absentes de la conversation apparaissent dans une rangée au-dessus du chat. Le chat ne charge jamais d’image depuis le web, et un lien d’image dans une réponse reste un lien.
- **Messages complémentaires.** Le chat et la recherche dans l’historique local incluent les messages complémentaires que Claude accepte entre les appels d’outils. Ils laissent de côté les entrées encore en attente dans la file, les notifications d’arrière-plan et les messages des autres agents.
- **Sessions en arrière-plan.** Si `/resume` ou la liste des agents ouvre dans ce terminal une session en arrière-plan, Claude Code n’indique pas laquelle il affiche. Le chat se ferme alors, au lieu d’envoyer votre message à une conversation que vous ne voyez pas. GladTerm ne le remarque que sur cet ordinateur, pas via SSH.
- **Sans événements.** Un serveur Codex partagé peut héberger des conversations sans rapport entre elles. Sans source d’événements vérifiée, le chat n’affiche que la partie actuellement visible du terminal et ne peut pas reconstituer l’historique hors écran ni afficher les événements structurés des outils.

**Fonctionnement.** L’ouverture du chat vérifie à nouveau le processus local au premier plan. GladTerm rapproche le PID et l’heure de démarrage du processus des métadonnées de la session de Claude Code et lit la transcription JSONL de cette session. Si son shell a défini un autre `CLAUDE_CONFIG_DIR`, GladTerm lit plutôt ce dossier. L’envoi exige toujours que le programme correspondant soit au premier plan et que son invite native soit vide. Le service de terminaux vérifie le groupe de processus au premier plan et la révision de l’écran avant d’écrire.

### Antigravity dans son terminal

Sous Linux, le chat et le terminal affichent la même conversation de la CLI Google Antigravity locale, que vous ayez lancé `agy` depuis le menu **+** ou que vous l’ayez saisi dans un shell. GladTerm n’installe aucun hook et ne modifie aucun de ses fichiers.

- **La conversation.** Le programme verrouille un fichier de la conversation qu’il affiche. GladTerm examine les verrous de ce processus précis et lit la transcription dans le même dossier de données. Le chat suit `/new`, `/resume` et `/rewind`. Un programme qui vient de démarrer n’a pas encore de conversation ; le chat est donc vide et accepte le premier message. GladTerm ne l’envoie que si l’écran n’affiche toujours que l’accueil et que le processus n’a ouvert aucune conversation. Si aucune conversation n’apparaît sous 15 secondes, GladTerm vous invite à vérifier le terminal. Il conserve votre texte et ne le renvoie jamais de lui-même. Dans les autres cas, le chat n’est pas disponible s’il n’y a pas exactement un verrou. Le terminal fonctionne normalement. Si un autre terminal a la conversation ouverte, GladTerm l’indique.
- **Contenu affiché.** Vos messages, réponses, appels d’outils avec leur commande ou fichier, erreurs et plans. Le raisonnement reste masqué. Les messages qui attendent la fin d’un tour dans le terminal figurent au-dessus de la zone de saisie avec la mention **En file d’attente**, si l’écran les affiche dans la disposition que GladTerm connaît. Antigravity enregistre une réponse lorsqu’elle est complète, si bien que le chat affiche la réponse entière plutôt que de l’afficher au fil de sa génération. Pour une modification, il indique le fichier. Cliquez dessus pour afficher les [changements](#follow-what-the-agent-is-doing). À l’ouverture, le chat lit au maximum les 4 derniers Mio et ignore toute entrée individuelle qui dépasse cette taille.
- **Envoi.** GladTerm saisit votre message dans l’invite vide d’un Antigravity qui attend, puis vérifie à nouveau l’écran juste avant l’envoi. Pendant un tour, ou si un brouillon se trouve dans l’invite d’origine, qu’une boîte de dialogue est ouverte ou que l’écran est inconnu, votre texte reste dans le chat. Les messages qui commencent par `/` ou `!` doivent être saisis dans le terminal.
- **Boîtes de dialogue.** L’approbation d’une commande ou d’un nouveau fichier et les questions à choix s’ouvrent sous forme de [formulaires](#answer-questions-and-permission-requests-in-chat) si la transcription contient exactement une demande correspondante. Pour une permission, tous les caractères doivent correspondre. Le formulaire précise aussi ce que la boîte de dialogue laisse de côté : le dossier de la commande et le fait qu’un nouveau fichier remplacera un fichier existant à ce moment-là. Une commande qui sort de l’environnement isolé ou reste en arrière-plan, ainsi qu’un appel comportant des arguments que GladTerm ne connaît pas, ouvrent l’invite d’origine, comme toutes les autres boîtes de dialogue. Lorsqu’un sous-agent attend une approbation, Antigravity garde sa propre invite. Le chat indique alors qu’une approbation est nécessaire et n’envoie aucun message tant que vous n’avez pas répondu à la demande dans l’invite d’origine ou dans le terminal.

L’état provient du [rapport OSC 7501](#status-of-agents-without-events) du programme lui-même. GladTerm a été développé à partir des écrans de la version 1.6.4. Sous macOS et Windows, il n’existe pas de moyen simple de savoir quelle conversation un processus détient ; `agy` n’a donc pas de chat associé à son terminal sur ces systèmes. Une conversation [via ACP](acp-agents.md) est une conversation distincte sur tous les systèmes.

### Raccourcis Bash et Zsh

Le [script auxiliaire](../shell/gladterm-chat.sh) se charge après les paramètres du shell et définit des fonctions pour Claude Code, Codex et OpenCode. Bash lit votre .bashrc. Zsh installe le script auxiliaire à la première invite. GladTerm ne modifie ni vos fichiers de configuration ni votre PATH.

- Les alias simples tels que `alias cc=claude` et `alias cx=codex` utilisent ces raccourcis. Les alias ou fonctions existants nommés `claude`, `codex` ou `opencode` ont la priorité. Un lanceur intermédiaire qui appelle le nom seul peut lui-même faire appel au raccourci.
- Codex utilise également le même flux d’événements privé que **Nouveau Codex** lorsque vous ne passez que des options interactives de modèle, d’environnement isolé, d’approbation ou de recherche. Les options prises en charge sont `-m`/`--model`, `-s`/`--sandbox`, `-a`/`--ask-for-approval`, `--search`, `--yolo` et `--dangerously-bypass-approvals-and-sandbox`. GladTerm transmet vos options à l’interface textuelle sans modification. Les deux dernières désactivent les protections de Codex et ne sont jamais ajoutées automatiquement. `codex resume` et `codex resume ID`, sans autre argument, fonctionnent de la même façon. Lorsque Codex se termine, le terminal affiche généralement la commande qui permet de poursuivre la conversation.
- OpenCode dispose du [chat](#opencode-in-chat) sans arguments et avec `--continue`, `--session`, `--prompt` et `--auto`. Ses sous-commandes et autres options fonctionnent comme d’habitude.
- Les autres arguments, les pipelines, les redirections et les scripts non interactifs conservent leur comportement d’origine. Utilisez `command claude`, `command codex` ou `command opencode` pour une exécution directe. Si le démarrage échoue, vérifiez l’erreur dans le terminal avant de réessayer.
- Définissez `GLADTERM_CHAT_SHORTCUTS=0` avant d’ouvrir le bureau pour désactiver cette intégration. Les commandes explicites, les lancements à distance, les lancements détachés et les programmes de démarrage de PTY personnalisés ignorent la configuration automatique. Après avoir connecté un shell local à un autre hôte, utilisez `command` pour contourner un raccourci dans ce shell existant.
- Utilisez un service et un shell de la même version. Il manque la variable d’environnement du socket à un shell créé avant la mise à jour du service. Lancez un nouveau shell sur le service mis à jour. Laissez vos travaux en cours ouverts jusqu’à ce que vous soyez prêt à terminer ces sessions.

### Lancer depuis le bureau

Exécutez `gladterm open`. Survolez **+** pour [choisir un nouvel onglet ou scinder un volet](guide/workspace.md#launch-a-tab-or-split). Choisissez **Nouvel onglet** (par défaut), une direction pour scinder le volet ou **Nouvelle fenêtre** en bas. GladTerm masque les programmes manquants. La première ligne commence par **Terminal**, suivi de **Claude Code**, **Codex**, **Antigravity** (`agy`) et **OpenCode**. Appuyez sur **Échap** pour annuler avant de lancer un programme.

Chaque agent possède une seule icône, même si son programme de terminal et son adaptateur ACP sont deux programmes distincts, comme `amp` et `amp-acp`. Une petite mention **ACP** sur l’icône signifie qu’un clic ouvre le chat via ACP.

| Installation | Clic | Clic droit |
|---|---|---|
| Le programme de terminal de l’un des [22 agents dotés de règles de reconnaissance de l’écran](#status-of-agents-without-events) | Le programme d’origine dans un terminal. Claude Code, Codex, OpenCode et, sous Linux, Antigravity permettent aussi d’utiliser le chat de la même session | Par exemple **Codex TUI** |
| Également une [commande ACP](acp-agents.md) de l’un d’entre eux | Même résultat | Par exemple **OpenCode TUI** ou **OpenCode ACP** |
| Uniquement une commande ACP, ou un agent sans règle de reconnaissance de l’écran | Une nouvelle conversation dans le chat via ACP | Par exemple **goose ACP** |

Le programme de terminal démarre avec les arguments que vous avez définis dans les [paramètres](#choose-and-change-agents), aucun par défaut. GladTerm ne modifie pas les fichiers de configuration de l’agent. Aucun shell ne tourne avant ou après lui. L’onglet affiche le nom et le logo de l’agent. Lorsque le programme se termine, le volet conserve son dernier écran. L’infobulle indique ce que lance un clic. La palette de commandes propose les mêmes choix, par exemple **OpenCode TUI**. **Nouvel OpenCode** y ouvre toujours le chat via ACP.

Les commandes gardent leur signification. `gladterm agent start NAME` et `--agent NAME` utilisent ACP pour un agent qui en dispose, car le chat peut recevoir des messages. Elles démarrent Hermes, Letta, Maki et d’autres agents sans commande ACP dans un terminal. Pour démarrer un autre programme de terminal, utilisez `gladterm tab new -- agy`.

#### Choisir et modifier les agents

**Paramètres → Agents** contient deux onglets. **TUI** répertorie les programmes qui démarrent dans un terminal et **ACP** les commandes permettant d’utiliser le [chat via ACP](acp-agents.md#custom-acp-launchers). Les agents installés viennent en premier avec leur commande. Les autres apparaissent sous **Non installés**. GladTerm se contente de rechercher les exécutables et n’en lance aucun.

- **Afficher ou masquer.** Chaque agent installé apparaît dans le menu **+** et dans la palette de commandes tant que vous n’avez pas désactivé son interrupteur. Lorsque TUI et ACP sont tous deux activés, ils partagent une seule icône. Un agent masqué fonctionne toujours si vous l’appelez par son nom, par exemple avec `gladterm agent start`. Ses sessions en cours, ses onglets enregistrés et ses raccourcis sont conservés, de même que le chat et l’état si vous saisissez sa commande dans un shell.
- **Modifier.** Sélectionnez un agent pour modifier son nom, son programme, ses arguments ou son logo. **Modifié** le signale dans la liste. GladTerm n’enregistre que les différences, le reste bénéficie donc des modifications des versions ultérieures. **Réinitialiser** rétablit l’entrée intégrée sans changer l’état de son interrupteur.
- **Ajouter le vôtre.** **Créer** ajoute une autre entrée, par exemple **Claude Opus** avec le programme `claude` et les arguments `--model opus`. GladTerm reconnaît un programme à son nom de fichier. S’il fait partie des [22 agents dotés de règles de reconnaissance de l’écran](#status-of-agents-without-events), l’entrée bénéficie du même chat et du même état. Tout autre programme n’est qu’un terminal. **Retirer** supprime votre entrée.
- **Arguments.** Ils s’appliquent lorsque vous démarrez l’agent depuis GladTerm. Les options de modèle, de permissions et autres paramètres similaires s’appliquent aussi lorsque l’agent [reprend cette conversation après un redémarrage](#continuing-after-a-restart). GladTerm définit lui-même `--settings` de Claude Code et `--remote` de Codex pour le chat, le formulaire les refuse donc. Il avertit lorsque des options permettent à cet agent d’exécuter des commandes sans confirmation, comme `--yolo` pour Codex ou `--always-approve` pour Grok. Seules comptent les options dont l’existence a été confirmée pour l’interface de terminal de l’agent ; un programme que GladTerm ne connaît pas ne déclenche donc aucun avertissement. Une entrée que vous avez ajoutée vous-même en déclenche un si son programme est connu, comme `claude`. OpenCode ne dispose du chat qu’avec `--auto`, `--continue`, `--session`, `--prompt` et un dossier.

**Ctrl+Shift+A** ouvre Claude Code dans un nouvel onglet et **Ctrl+Shift+D** ouvre Codex. Appuyez sur **Ctrl+PageUp** pour revenir à l’onglet d’origine. Ces raccourcis de lancement des agents nécessitent une session locale et ne sont pas disponibles avec un `--socket` explicite.

Ces raccourcis de bureau reprennent le [répertoire actuel](guide/workspace.md#launch-a-tab-or-split) du programme de la session sélectionnée, s’il est disponible. Exécutez `gladterm agent start claude` depuis un shell pour utiliser explicitement le répertoire de ce shell. Les processus existants, l’historique du chat et les brouillons restent dans l’onglet d’origine. Une nouvelle fenêtre peut se rattacher à une session gérée existante. Mettre à jour les fichiers du programme ne modifie ni le service en cours d’exécution ni ses sessions.

Si vous ajoutez des [hooks d’envoi et d’affichage de messages](worker.md#add-lua-hooks-to-built-in-chat), vous devez confirmer une seconde fois toute saisie réécrite.

### Lire et écrire dans le chat

Cliquez sur l’en-tête d’un message ou d’un outil pour en replier ou en rouvrir le contenu. Choisissez **Source** sur un message qui contient du Markdown pour l’examiner, dans une réponse après application des éventuels hooks d’affichage, puis **Aperçu** pour revenir au texte mis en forme. Les actions **Copier** et **Citer** d’un message utilisent le message complet sans modifier le Markdown. Pour sélectionner du texte, faites glisser le pointeur dessus, ou cliquez au début et faites un **Shift+click** à la fin. **Citer** apparaît alors sous la zone de saisie et y place le texte sélectionné. La sélection est conservée pendant qu’une réponse s’ajoute en dessous. La copie reprend le texte visible dans la vue actuelle. Si la sélection couvre plusieurs messages, chacun commence par **Vous :** ou le nom de l’agent. Le texte provenant d’un seul message est copié tel quel. **Copier le code** ne copie que le contenu d’un bloc de code délimité.

Dans les lignes d’état sous la zone de saisie des messages, faites glisser le pointeur pour sélectionner du texte, double-cliquez sur un mot ou triple-cliquez pour sélectionner une ligne entière, y compris le texte masqué par des points de suspension.

Les boutons des messages s’utilisent aussi sans la souris. Appuyez deux fois sur **Ctrl+Alt+J**, allez jusqu’aux messages avec **Tab**, puis appuyez sur **Enter**. **Ctrl+Shift+E** place aussi le focus du clavier sur les messages lorsqu’il replie la zone de saisie. Un trait à gauche marque le message actuel et un anneau le bouton actuel.

- **↑** et **↓** passent au message précédent ou suivant.
- **Tab**, **Shift+Tab**, **←** et **→** parcourent les boutons et les liens du message, de son en-tête à sa fin, puis recommencent. Le chat défile jusqu’à chacun d’eux. Tant qu’un bouton est actif, les nouvelles sorties ne déplacent ni le clavier ni le texte.
- **Enter** ou **Space** actionne le bouton. Si vous avez fait défiler l’affichage loin de lui, la première pression ne fait que le ramener à l’écran. **Citer** vous amène à la zone de saisie, d’où vous envoyez toujours le message vous-même.
- **Menu** ou **Shift+F10** ouvre le menu du lien actuel et du texte sélectionné.
- **Esc** revient d’un bouton à son message, puis à la zone de saisie si elle est ouverte. Le chat retourne à la fin s’il s’y trouvait avant le premier bouton et que vous n’avez pas fait défiler l’affichage ailleurs. Après un clic dans le texte, ou lorsqu’un formulaire, une demande ou l’invite d’origine se ferme pendant que vous l’utilisez, **Esc** ne fait rien tant que l’une de ces touches n’a pas marqué un message.
- Le texte saisi pendant que les messages ont le focus du clavier va dans la zone de saisie, par exemple après un clic dans une réponse. Ce n’est pas le cas après la fermeture d’un formulaire, d’une demande ou de l’invite d’origine. Des touches arrivées en retard ne doivent pas modifier votre brouillon : cliquez ou appuyez d’abord sur l’une des touches ci-dessus.

Ces touches n’envoient jamais de message et ne répondent jamais à une demande de permission ni à une question.

Claude Code enregistre également les résultats des tâches d’arrière-plan et le résumé d’une conversation compactée comme si vous les aviez envoyés. Le chat replie chacun sur une ligne telle que *L’agent « Review » a terminé*. Cliquez sur la ligne pour en lire le début. Une session Claude Code lancée par GladTerm n’affiche que cette ligne et *Contexte compacté* au lieu du résumé. Si vous y collez une notification de tâche entière comme votre propre message, elle est également repliée. Les lignes repliées ne sont pas copiées.

Codex peut recevoir un message pendant qu’il travaille, et peut travailler sans message, par exemple après `/compact` ou `/review`. Le chat n’affiche **Vous** que pour les messages saisis par une personne.

Cliquez sur l’état à côté du nom de l’agent pour voir comment GladTerm reçoit les événements et si l’agent peut accepter une saisie. Un badge **SSH** signale une session distante. Dans un volet étroit, le nom de l’hôte reste dans la barre d’état du bas.

### Suivre le travail de l’agent

Dans Claude Code, Codex, OpenCode et Antigravity, le chat présente une série d’appels d’outils sur une seule ligne, à peu près comme le programme d’origine.

- Pendant que l’agent travaille, la ligne indique son activité actuelle, par exemple *Lecture des résultats des tests…*. Il s’agit du compte rendu de progression de l’agent lui-même, ou de la description, de la commande ou du chemin de son dernier appel.
- Lorsqu’il passe à la suite, la ligne indique un total, par exemple *3 commandes exécutées, 2 fichiers lus, 1 agent lancé*. Les modifications indiquent en plus le nombre de lignes ajoutées et supprimées, s’il est connu. Un appel isolé conserve sa propre ligne.
- Cliquez sur la ligne pour afficher la liste des appels. Chacun porte son nom et sa description, sa commande ou son chemin. Les textes longs sont abrégés. La sortie reste dans le programme d’origine.
- Dans une session sur cet ordinateur, la liste d’une série d’appels contenant une modification de fichier est ouverte dès le départ, et les changements de 40 lignes au plus s’affichent sous leur modification. Cliquez sur celle-ci pour afficher des changements plus longs, jusqu’à 120 lignes, ou masquer des changements courts. Le chat conserve votre choix. Il lit les changements dans ce que le programme conserve lui-même. OpenCode et Antigravity ne conservent pas le contenu d’un fichier avant son écrasement : le chat ne peut donc pas afficher un tel changement.
- Un appel ayant échoué porte un avertissement, est comptabilisé dans le titre et apparaît en rouge dans la liste, avec la première ligne de l’erreur pour Claude Code. Un appel que vous n’avez pas autorisé porte la mention **Refusé** et est compté à part.
- Vos réponses aux questions d’un agent apparaissent sous la question.

La liste comprend chaque appel que le chat [conserve encore](#long-conversations-and-search). Une demande de permission d’un sous-agent figure sous **Agent** et n’est pas incluse dans le total. Les plans Codex apparaissent sous forme de liste à cocher. Un plan que Claude Code vous demande d’approuver apparaît sous son appel. *Interrompu*, *Échec* ou l’erreur de l’agent indique où le tour s’est terminé prématurément.

Pour une session Claude Code gérée sur un autre ordinateur, le chat affiche les noms et le nombre des appels, sans leurs descriptions. Codex y affiche aussi la plupart des détails. Les sessions ACP et les adaptateurs Lua conservent une carte pour chaque appel. Pour un agent ACP, la carte affiche la commande, les chemins ou le titre signalés par l’agent.

Après être remonté vers des réponses plus anciennes, cliquez sur **↓ Dernier message** en haut de la zone de messages pour revenir à la dernière réponse. Les volets étroits n’affichent que **↓**. Appuyez sur **Shift+Enter** pour insérer un saut de ligne. La zone de saisie s’agrandit à mesure que le texte revient à la ligne, et vous pouvez y faire défiler les longs brouillons pour les lire. Modifier un brouillon ne change pas le nombre de lignes et de colonnes du PTY d’origine. Si l’envoi est mis en pause, lisez la raison à côté de la zone de saisie puis appuyez sur **F6** pour voir le programme d’origine ou le diagnostic.

### État des agents sans événements

Sessions, les [notifications](guide/workspace.md#read-notifications) et `gladterm list --details` indiquent si un agent travaille, vous attend ou est prêt. La première source à fournir une réponse l’emporte.

1. Événements issus des hooks de Claude Code, de Codex, d’OpenCode, d’ACP ou d’un adaptateur Lua. Une session possédant cette source n’utilise jamais l’écran, même tant que son état reste inconnu.
2. Un état signalé par le programme lui-même avec OSC 7501.
3. Les règles qui reconnaissent ce que l’agent affiche à l’écran, dans le titre de sa fenêtre ou comme indication de progression.
4. Sinon, l’état est **Inconnu**.

Les règles couvrent Amp, Antigravity, Claude Code, Cline, Codex, Cursor, Devin, Droid, Gemini, GitHub Copilot, Grok, Hermes, Kilo, Kimi, Kiro, Letta, Maki, Muse, OpenCode, Pi, Qoder et Qwen Code. Elles proviennent de [herdr](https://github.com/herdrdev/herdr), avec quelques [ajouts](../src/rules). GladTerm lit les dernières lignes de sortie en direct du terminal, même quand vous remontez dans l’historique.

- L’état ne sert qu’à l’affichage et aux notifications. Il ne déclenche jamais d’envoi, d’approbation ou d’autorisation, et le chat l’ignore.
- L’état **Prêt** déduit de l’écran signifie qu’une invite est visible. Il ne prouve pas que le travail est terminé.
- Il arrive que les règles ne reconnaissent pas une nouvelle version d’un agent. Certains agents, notamment OpenCode, Pi, Qoder, Droid, Kimi, Cursor et GitHub Copilot, n’ont pas de règle pour reconnaître une invite en attente. Lorsque le programme ne signale pas lui-même son état, ils retournent à l’état **Inconnu** après un tour et n’émettent aucune notification de fin.
- Claude Code et Codex ont été testés sur des invites enregistrées des versions 2.1.353 et 0.179.0.
- Le 30 décembre 2026, seize autres agents ont été [lancés avec leurs vrais programmes](../.github/workflows/agents-trial.yml), chacun dans un nouveau répertoire personnel sans compte : Amp 0.0.1798632045, Cline 3.0.77, GitHub Copilot 1.0.129, Cursor 2026.12.29, Devin 3000.18.13, Droid 1.42.0, Gemini CLI 0.74.1, Hermes 1.1.2, Kilo 7.11.3, Kimi 2.12.0, Kiro 3.14.0, Letta 0.34.130, Maki 0.8.3, Muse 1.5.5, Pi 1.12.0 et Qwen Code 0.35.0. GladTerm les a tous reconnus. Cline, Copilot, Gemini CLI, Hermes, Kilo, Kimi, Letta, Maki, Muse, Pi et Qwen Code ont aussi effectué un tour avec un modèle de test sur le même ordinateur.
- Copilot, Hermes, Kimi, Maki, Muse, Pi et Qwen Code signalent eux-mêmes leur état. Copilot annonce qu’il est prêt même pendant qu’il demande si vous faites confiance au dossier.
- Amp, Cursor, Devin, Droid et Kiro vous demandent d’abord de vous connecter. Leur état reste **Inconnu** sur cet écran, et personne ne l’a testé après la connexion. Leurs règles, ainsi que celles d’Antigravity, Grok et Qoder, n’ont été testées qu’avec des écrans rédigés à partir des textes des règles.

**Agents dont seul le nom est reconnu.** Les autres agents du menu Nouveau s’ouvrent dans le chat via ACP. Leur nom et leur logo apparaissent dans Sessions lorsque vous démarrez vous-même leur programme de terminal. Comme il n’existe pas de règles de reconnaissance de leur écran, leur état reste **Inconnu** à moins que le programme ne le signale avec OSC 7501. Lorsqu’ils sont lancés via ACP, leur état complet provient des événements.

- D’après le nom du programme : Auggie (`auggie`), Autohand Code (`autohand`), CodeBuddy Code (`codebuddy`), crow-cli (`crow-cli`, `crow-agent`), DeepAgents (`deepagents-code`), DimCode (`dimcode`), fast-agent (`fast-agent`), Freehand (`freehand`), GitLab Duo (`duo-linux-x64`), Junie (`junie`), Kimchi (`kimchi`), Minion Code (`minion-code`), Poolside (`pool-linux-amd64`), siGit Code (`sigit`), Stakpak (`stakpak`) et VT Code (`vtcode`).
- Uniquement lorsque le chemin d’installation le prouve, car d’autres programmes portent le même nom : Bob (`bob`), Dirac (`dirac`), DeepSeek Harness (`dsh`), GitLab Duo (`duo`), Nova (`nova`), MiniMax Code et Minion Code (`mcode`), Mistral Vibe (`vibe`), les noms courts tels que `ah`, `cbc`, `dcode` et `dim`, Cortex Code (`cortex`) installé par son propre installateur, et goose (`goose`) installé via Homebrew.
- Non reconnus : `pool`, `duo` et `goose` provenant de leurs scripts d’installation, qui ne laissent qu’un nom partagé dans `~/.local/bin`. Harn est un langage de programmation, tandis que Corust Agent et GLM Agent ne proposent qu’un adaptateur ACP.

Les noms proviennent des paquets et de la documentation de chaque projet. Aucun de ces programmes n’a été lancé pour un test.

C’est le service qui lit les écrans. Un service démarré avant une mise à jour nécessite donc d’abord un [redémarrage](guide/README.md#restart-after-an-update).

**Connaître la raison.** Exécutez `gladterm explain ID` pour identifier l’agent, la source et la règle, avec son fichier. Ajoutez `--screen` pour afficher le texte que les règles ont lu. Il peut inclure votre conversation ; vérifiez-le avant de le partager.

**Utiliser vos propres règles.** Créez `~/.config/gladterm/agent-rules/NAME.toml` sur l’hôte qui exécute la session. `explain` affiche le chemin exact dans `user_file`. Le format est celui des [fichiers intégrés](../vendor/herdr). Une règle dont l’ID est celui d’une règle existante la remplace. Un nouvel ID ajoute une règle. La règle correspondante de priorité la plus élevée détermine le résultat.

```toml
id = "opencode"

[[rules]]
id = "my_idle_prompt"
state = "idle"
priority = 10
region = "bottom_non_empty_lines(5)"
contains = ["ask anything"]
```

Les états sont `working`, `blocked`, `idle` et `unknown`. L’enregistrement du fichier prend effet au prochain changement à l’écran. Un fichier invalide est ignoré dans son intégralité et `explain` affiche l’erreur dans `warning`. Un fichier peut contenir jusqu’à 128 règles, règles intégrées comprises.

**Mettre à jour les règles intégrées.** Un [workflow hebdomadaire](../.github/workflows/agent-rules.yml) exécute [update_agent_rules.py](../scripts/update_agent_rules.py), teste les nouveaux fichiers et les propose sous forme de pull request. Il échoue si les fichiers nécessitent un moteur plus récent.

### Lire et copier les tableaux

Le chat met en page les tableaux Markdown comportant au maximum huit colonnes. Des adresses web en clair, des liens intégrés, des références à des fichiers et du code en ligne peuvent apparaître sur une même ligne. La largeur disponible est répartie entre les colonnes d’après leur contenu. Un lien intégré affiche sa destination à côté de son libellé pour que vous puissiez vérifier où il mène.

Faites glisser le pointeur sur les cellules et copiez-les pour coller du texte séparé par des tabulations dans un tableur. Le bouton **Copier** du message conserve la source Markdown, y compris le séparateur de l’en-tête du tableau. Les lignes en cours de réception et un tableau utilisant une mise en forme non prise en charge, comme des images, affichent leur source Markdown. Dans une cellule, `<br>` insère un saut de ligne, qui devient une espace lors de la copie. Les autres balises HTML restent visibles sous forme de texte.

### Ouvrir les liens et les fichiers

Cliquez sur une adresse HTTP ou HTTPS visible dans le chat pour l’ouvrir dans votre navigateur par défaut. Pour copier l’adresse plutôt que l’ouvrir, faites un clic droit dessus et choisissez **Copier le lien**, ou **Copier le chemin** pour un fichier. L’icône de copie dans l’en-tête d’un bloc de code copie le code sans ses délimiteurs.

Cliquer sur un nom de fichier l’ouvre dans l’Éditeur. Une archive, comme `backup.zip`, est en revanche sélectionnée dans Fichiers.

Pour les sessions locales, cliquez sur un chemin comme `./src/main.rs:12:3` ou `~/notes.md#L7` pour afficher le fichier dans Fichiers et l’ouvrir dans l’Éditeur. Les répertoires s’ouvrent uniquement dans Fichiers. Les chemins relatifs sont résolus à partir du dossier du programme ou de la conversation. Les chemins sont détectés dans le texte, et certains noms ambigus peuvent ne pas être reconnus. Une adresse `file://` de cet ordinateur, comme `file:///tmp/report.html`, fonctionne comme le chemin correspondant. Une adresse qui désigne un autre ordinateur n’est pas un lien. GladTerm ne vérifie la destination qu’au moment du clic. Les chemins distants ne sont jamais ouverts comme des fichiers locaux.

### Répondre aux questions et aux demandes de permission dans le chat

Lorsque Claude Code ou Codex pose une question, souhaite faire approuver un plan ou demande une permission, le chat affiche sa boîte de dialogue sous forme de formulaire au-dessus du brouillon. Cela fonctionne pour les sessions locales ouvertes depuis le lanceur et pour les agents que vous avez démarrés dans un shell. Les questions d’[Antigravity](#antigravity-in-its-terminal) et les demandes d’approbation de commande ou de nouveau fichier apparaissent de la même façon. Cliquez sur un choix ou appuyez sur **Tab** dans la zone de rédaction pour accéder au formulaire. Le brouillon reste intact. Si une suggestion de complétion apparaît, **Tab** l’accepte d’abord.

| Touche | Dans le formulaire |
| --- | --- |
| Haut, Bas | Se déplacer entre les choix |
| Espace ou un chiffre | Choisir ou cocher une case |
| Entrée | Choisir la ligne mise en surbrillance, ou confirmer si elle est déjà choisie. Avec des cases à cocher, confirmer. |
| Gauche, Droite | Aller à la question précédente ou suivante |
| PageUp, PageDown | Faire défiler le plan ou la demande |
| Ctrl+Enter | Approuver le plan avec le texte que vous avez saisi, si le programme le permet |
| Échap | Quitter le champ de texte ou annuler la boîte de dialogue |
| Tab | Revenir à votre brouillon |

Une question, une demande d’autorisation ou une page ouverte par le programme n’accepte aucune touche pendant sa première demi-seconde, dans l’invite d’origine aussi. Une touche destinée à autre chose ne peut donc pas y répondre, et une touche maintenue ne compte qu’après son relâchement. Les clics comptent immédiatement. Dans l’invite d’origine, la demi-seconde commence quand le programme signale sa boîte de dialogue, ce qui peut arriver un instant après que vous la voyez.

Vos choix restent dans le formulaire jusqu’à ce que vous les confirmiez. GladTerm parcourt alors la boîte de dialogue d’origine touche par touche et vérifie après chaque touche que l’écran présente le changement attendu. Dans le cas contraire, GladTerm s’arrête, en explique la raison et affiche l’invite d’origine. Il ne répète jamais une touche. Vos choix restent aussi en place pendant que vous consultez le terminal, un autre onglet ou l’invite d’origine, jusqu’à la fin de la boîte de dialogue. S’il y a plusieurs questions, un clic sur un onglet fait passer la boîte de dialogue d’origine à cette question, et la dernière page récapitule vos réponses avant l’envoi. Si vous avez changé une réponse sans la confirmer, GladTerm indique la question au lieu d’envoyer les réponses. Lorsque Claude reprend son travail, une carte dans la conversation affiche chaque question avec votre réponse. Codex ne dispose pas d’une page récapitulant toutes les réponses. Le bouton **Envoyer** de sa dernière question les envoie.

Une demande de permission indique la commande, la modification, l’adresse ou l’appel d’outil en entier, avec le motif et les remarques du programme. Si GladTerm ne parvient pas à la faire correspondre exactement à l’écran, vous voyez l’invite d’origine à la place. Rien n’est présélectionné, et un avertissement signale chaque choix accordant une permission au-delà de cette seule fois. Les choix reprennent les termes du programme, notamment les raccourcis qui ne fonctionnent que dans sa propre boîte de dialogue.

- **No.** Dans Claude Code, le texte sous **No** indique à Claude ce qu’il doit faire à la place. Codex n’a pas de tel champ. Après **No**, il attend votre prochain message.
- **Plusieurs demandes.** Si Claude compte plusieurs demandes en attente, le formulaire indique le rang de celle-ci, par exemple **1/3**. De nouvelles demandes ne perturbent pas votre réponse.
- **Modifications.** Dans une modification de fichier de Claude Code, `...` indique des lignes que Claude Code n’affiche pas, entre les modifications ou à l’une des extrémités d’un fichier écrasé.
- **Répertoire de travail.** Pour Codex, le formulaire précise aussi le répertoire de travail, que sa boîte de dialogue n’indique pas.

GladTerm compare la boîte de dialogue à l’écran avec ce que le programme a enregistré au sujet de l’appel en attente, et tous les caractères doivent correspondre. L’invite d’origine apparaît aussi dans les cas suivants :

- La boîte de dialogue omet une partie requise de la modification.
- L’appel d’un outil possède des champs que la boîte de dialogue ne mentionne pas.
- Le texte contient des caractères masqués par le terminal.
- Une fenêtre étroite masque le rang de la demande d’un sous-agent. Le formulaire revient avec votre texte quand la fenêtre est de nouveau large.
- Deux appels en attente sont identiques et Claude n’affiche pas de rang. Un appel que Claude n’a jamais terminé n’est plus compté dès que vous envoyez votre message suivant.

Dans un formulaire d’Antigravity, les options qui autorisent davantage que cet appel précis apparaissent dans la couleur d’avertissement. Pour rédiger votre propre réponse à sa question ou modifier une commande, utilisez l’invite d’origine. Annuler une approbation revient à sélectionner sa dernière option, **No**.

Lors de la demande d’approbation d’un plan de Claude, le plan est affiché depuis `plans` dans le dossier de configuration de Claude, mais uniquement le fichier nommé par la boîte de dialogue. Si le nom du fichier se termine par un ID de session, celui-ci doit être l’ID de cette session. Si une fenêtre étroite tronque le chemin, seul un nom de fichier contenant l’ID de cette session est pris en compte. Sinon, la boîte de dialogue reste dans l’invite d’origine. Rien n’est présélectionné et le choix qui désactive toutes les demandes de permission ultérieures porte un avertissement. Le texte saisi sous le dernier choix est transmis à Claude comme retour et rejette le plan. Si vous avez saisi du texte, le bouton **Approve with this feedback** peut approuver le plan avec ce retour à la place. Il n’est pas proposé lorsque la boîte de dialogue comporte le choix de désactiver les demandes ultérieures. Un plan contenant du HTML, des métadonnées d’en-tête, des notes de bas de page, des définitions de liens, des annotations à côté du langage d’un bloc de code ou des cellules de tableau surnuméraires est affiché sous forme de texte source, car l’aperçu en omettrait des parties. GladTerm relit le fichier avant de transmettre une réponse et vous demande de vérifier le plan s’il a changé.

GladTerm lit le formulaire sur l’écran actuel et n’accepte que les dispositions qu’il connaît, d’après Claude Code 2.1.358, Codex 0.180.0 et Antigravity 1.6.4. Les cas suivants restent dans l’invite d’origine :

- Une boîte de dialogue qui ne tient pas dans le terminal, et du texte saisi avant que le chat ne voie la boîte de dialogue
- Les demandes de permission et les plans via SSH, et tous les formulaires de Codex via SSH
- Dans Claude Code, une modification à plusieurs endroits qui ne sont pas tous visibles, un outil MCP dont la description est abrégée, la même demande provenant de deux agents dans des dossiers différents ou avec un argument que la boîte de dialogue n’affiche pas, et une commande qui sort de l’environnement isolé
- Dans Antigravity, une commande qui sort de l’environnement isolé, un fichier contenant des tabulations, deux demandes identiques en même temps et des arguments inconnus de GladTerm
- Dans Codex, une commande contenant des tabulations ou utilisant un shell inhabituel non indiqué par sa boîte de dialogue, l’accès à un hôte unique, les modifications de plus de 500 lignes, un outil MCP avec plus de trois arguments, un formulaire de serveur MCP et la question de savoir s’il faut envoyer sans avoir répondu à toutes les questions. Sous Windows, les shells habituels sont Windows PowerShell et un PowerShell installé dans `C:\Program Files\PowerShell`, pas celui du Microsoft Store.
- Sous Windows, une demande de Claude Code concernant son outil PowerShell. Son outil Bash dispose d’un formulaire.

**Invite d’origine** dans l’en-tête ouvre la boîte de dialogue elle-même à tout moment.

### Utiliser l’invite d’origine dans le chat

Dans Claude Code et Codex, **Invite d’origine** apparaît dans l’en-tête du chat lorsque la zone de saisie native est visible. Choisissez-la pour saisir directement du texte dans la CLI en cours d’exécution. GladTerm affiche la portion de son terminal autour du curseur. Faites glisser la séparation pour en ajuster la hauteur ou double-cliquez dessus pour la rétablir. Choisissez **Afficher la zone de rédaction** pour revenir à votre brouillon local, ou appuyez sur **F6** pour afficher le terminal complet. Les deux vues conservent le même PTY et le même processus.

Lorsqu’un brouillon, une invite bloquée ou une demande de permission empêche l’envoi, l’invite d’origine peut apparaître en aperçu au-dessus de votre brouillon. Cliquez dans l’aperçu pour donner le focus à la CLI. Ouvrir l’aperçu n’envoie jamais de texte et n’accepte jamais une demande. Utilisez **F6** si l’aperçu tronque une partie d’une demande de décision.

### Lorsque le terminal et le chat ont tous deux des brouillons

Le chat met l’envoi en pause lorsque la zone de saisie d’origine de Claude Code ou Codex contient du texte. Si GladTerm reconnaît une seule ligne de saisie avec le curseur à la fin, la barre du haut affiche **Brouillon dans le terminal** et un aperçu apparaît au-dessus de la zone de saisie du chat.

1. Pour réunir les deux brouillons dans le chat, cliquez sur **Ajouter au chat**. GladTerm ajoute le texte visible sur une nouvelle ligne sans remplacer votre sélection ni utiliser le presse-papiers. Il vérifie la saisie d’origine et le programme au premier plan et envoie **Ctrl+U** une fois pour effacer cette ligne. Si la ligne est déjà présente dans le chat, GladTerm ne l’importe pas.
2. Choisissez **Modifier dans le terminal** pour continuer à modifier l’original. Si le terminal a changé ou que la CLI a ignoré **Ctrl+U**, la copie reste dans le chat. Appuyez sur **F6** pour vérifier et effacer l’original avant d’envoyer.
3. Vérifiez que le bouton d’envoi est actif, relisez le brouillon et appuyez sur **Entrée**. Changer de vue ou importer du texte n’envoie jamais de message. Enregistrez les brouillons du chat que vous souhaitez conserver avant de fermer la fenêtre.

Si le curseur se trouve ailleurs, si la saisie s’étend sur plusieurs lignes, si le texte comporte une mise en forme ou qu’un bloc collé est replié, GladTerm peut ne pas être en mesure de reconstituer la saisie complète. Appuyez sur F6 et traitez-la dans le programme d’origine. L’aperçu n’affiche que le texte visible. Il ne peut pas récupérer les pièces jointes ni les parties masquées d’un collage. Le thème, la version et le mode d’affichage du programme peuvent aussi influer sur la reconnaissance de son invite par GladTerm.

### Développer GladTerm dans GladTerm

Après l’installation avec `scripts/install.sh`, `~/.local/bin/gladterm` pointe vers une copie distincte sous `~/.local/lib/gladterm/`. Exécutez `./gladterm` dans le dépôt pour utiliser la version de développement. Une nouvelle compilation laisse les fichiers installés intacts. Les deux versions se connectent par défaut au même service, utilisez donc le socket distinct décrit ci-dessous lorsque vous testez une modification du service. Utilisez `./gladterm` à la fois pour le programme testé et le lanceur.

Choisissez **Laisser tourner** lors de la fermeture de la fenêtre pour laisser le PTY d’origine en cours d’exécution. Retrouvez-le avec `gladterm list` et reconnectez-vous avec `gladterm attach ID`. Pour reprendre une conversation enregistrée après la fin du processus Codex initial, exécutez `gladterm open -- codex resume` avec le même compte utilisateur dans le même répertoire de projet. Vous pouvez ajouter un ID de session précis. [Codex gère son propre historique de conversation](https://learn.chatgpt.com/docs/codex/cli). Cette commande ouvre un terminal ordinaire. Gérez séparément l’environnement, les brouillons non envoyés et l’état interne du processus. Laissez d’abord la session initiale terminer son travail pour éviter que deux clients ne modifient le même projet en même temps.

### Essayer une nouvelle version en gardant l’ancien service en cours d’exécution

Si `gladterm list` indique des sessions que vous devez conserver, ouvrez deux autres shells sur la même machine. Dans le premier, lancez un service temporaire distinct.

```bash
d=$(mktemp -d)
echo "$d/control"
gladterm --socket "$d/control" serve
```

Dans le second shell, remplacez le chemin ci-dessous par le chemin absolu affiché ci-dessus. Exécutez la commande depuis votre répertoire de projet et vérifiez que vous avez accès au programme local et au fichier d’événements.

```bash
gladterm --socket /tmp/your-directory/control codex --cd "$PWD"
```

Vous pouvez remplacer `codex` par `claude`. Après avoir enregistré tout votre travail dans la session temporaire, appuyez sur Ctrl+C dans le premier shell pour arrêter le service temporaire. Pour passer à la nouvelle version au quotidien, enregistrez votre travail et [redémarrez le service](guide/README.md#restart-after-an-update). Cela termine toutes les sessions du service initial. Les PTY existants ne peuvent pas passer d’un service à un autre.

### Laisser un agent utiliser GladTerm

Un agent peut ouvrir des onglets, lire d’autres terminaux et lancer d’autres agents avec la [ligne de commande](cli.md#agents). Exécutez une fois `gladterm skill --install claude` ou `gladterm skill --install codex` pour lui apprendre les commandes. GladTerm [vous demande confirmation](cli.md#permissions-of-agents) avant qu’un agent lise d’autres terminaux, y saisisse du texte, lance des programmes ou termine des sessions. Ces questions sont distinctes des demandes de permission de l’agent lui-même, auxquelles vous répondez dans son propre terminal ou chat.

## Reprendre après un redémarrage

Une session de terminal se termine quand son service s’arrête ou que l’ordinateur redémarre. GladTerm peut reprendre la conversation de l’agent qui s’y exécutait. Rouvrez la fenêtre principale. Chaque volet d’agent retrouve sa place dans la [disposition enregistrée](guide/workspace.md#restore-a-window). Lorsque vous affichez son onglet pour la première fois, GladTerm lance la commande de reprise propre à l’agent, dans le dossier mémorisé. Les onglets masqués ne lancent rien. Leur titre indique ce qu’ils vont reprendre, par exemple **Reprendre Codex · project**.

| Agent | Commande de reprise | Source de l’ID pour GladTerm |
|---|---|---|
| Claude Code | `claude --resume ID` | Hooks d’événements du lanceur GladTerm, ou liste de sessions que Claude Code maintient pour ses processus en cours. Une session dont le `CLAUDE_CONFIG_DIR` diffère de celui de la fenêtre ne revient pas |
| Codex | `codex resume ID` | Le serveur d’application utilisé par le lanceur GladTerm. Pour Codex démarré avec `--no-daemon` sous Linux ou macOS, la transcription qu’il a écrite en dernier. Sinon, uniquement l’ID dans `codex resume ID`, y compris après `/new` |
| OpenCode, s’il a démarré avec le [chat](#opencode-in-chat) | `opencode --session ID` | La connexion du chat |
| Antigravity, sous Linux | `agy --conversation ID` | Le verrou sur la conversation qu’il affiche |
| [Agents ACP](#continuing-a-saved-acp-conversation) | `gladterm run NAME --acp --resume ID` | La session ACP, si l’agent peut charger ou reprendre des sessions |
| Pi et autres agents connus qui la signalent | La commande signalée | [OSC 7577](#programs-that-report-how-to-resume-them) |

Une conversation peut être reprise après son premier message. GladTerm enregistre l’agent, l’ID de conversation, le dossier et le fait que son lanceur a été utilisé ou non. Il n’enregistre jamais les messages, les réponses ni les options que vous avez saisies. Les options que vous avez saisies, telles que `--yolo`, un modèle ou un profil, ne sont pas répétées. GladTerm n’envoie jamais de message et ne répond jamais à une demande de permission lorsqu’il reprend une conversation.

Une conversation que vous avez démarrée depuis le menu **+**, la palette de commandes ou `gladterm agent start` reçoit également les arguments de son entrée dans [Paramètres → Agents](#choose-and-change-agents), tels qu’ils sont définis maintenant. Cela ne vaut que si tous ces arguments font partie des options de la liste suivante :

| Agent | Options répétées |
|---|---|
| Claude Code | `--model`, `--fallback-model`, `--effort`, `--system-prompt`, `--append-system-prompt`, `--disable-slash-commands`, `--permission-mode`, `--dangerously-skip-permissions`, `--allow-dangerously-skip-permissions`, `--add-dir`, `--allowedTools`, `--disallowedTools`, `--tools`, `--mcp-config`, `--strict-mcp-config`, `--setting-sources`, `--plugin-dir`, `--restricted`, `--safe-mode`, `--ax-screen-reader`, `--chrome`, `--no-chrome`, `--ide`, `--verbose` |
| Codex | `--model`, `--profile`, `--config`, `--strict-config`, `--enable`, `--disable`, `--sandbox`, `--ask-for-approval`, `--approve-for-me`, `--yolo`, `--dangerously-bypass-approvals-and-sandbox`, `--add-dir`, `--oss`, `--local-provider`, `--search`, `--no-alt-screen`, `--no-daemon` |
| OpenCode | `--auto` |
| Antigravity, sous Linux | `--dangerously-skip-permissions` |

Si un autre argument est présent, comme un message, `--continue` ou `--worktree`, l’agent reprend sans aucun argument. Ainsi, un redémarrage ne répète jamais un message ni n’ouvre une autre conversation. Il en va de même si vous avez saisi la commande dans un shell, si l’entrée a été supprimée ou si elle lance maintenant un autre programme. Un agent que vous avez lancé avec `--detached`, ou qui n’avait pas encore reçu de message au moment du redémarrage, reprend aussi sans ses arguments. Si une conversation a démarré avec des demandes de permission et que son entrée les ignore désormais, elle reprend sans les arguments pour conserver les demandes.

Un agent ACP ne répète les arguments de son entrée que s’il a démarré depuis celle-ci. Sinon, un agent intégré reçoit ses arguments d’origine. Pour un agent que vous avez ajouté, GladTerm vous demande d’abord de choisir **Continuer ici**.

Pendant l’exécution des agents, la fenêtre principale enregistre la disposition environ toutes les 15 secondes. Redémarrer sans fermer la fenêtre perd au plus les dernières modifications. Les sessions que vous avez vous-même terminées et les agents que vous avez déjà quittés ne reviennent pas.

Si la session d’origine est toujours en cours, la fenêtre s’y rattache. GladTerm ne démarre pas un second processus pour une conversation qu’il trouve dans un autre onglet, une autre fenêtre ou un autre terminal local. S’il ne parvient pas à le déterminer, il ne lance rien automatiquement. Le volet l’indique et propose **Continuer ici**. Fermez d’abord la conversation partout ailleurs, car deux programmes peuvent l’endommager.

Un agent peut changer de conversation depuis sa propre liste ; sa ligne de commande ne suffit donc pas. GladTerm recherche les indices suivants :

- **Claude Code** répertorie la conversation actuelle de chaque processus en cours d’exécution. GladTerm ne demande confirmation que si un Claude Code qui tourne dans le même dossier manque à cette liste, par exemple s’il s’agit d’une version plus ancienne.
- **Codex** garde ouverts les fichiers de ses conversations ouvertes. Les terminaux Codex ordinaires peuvent partager un seul serveur d’arrière-plan, qui conserve les fichiers ouverts même après la fermeture d’un terminal ou un changement de conversation. GladTerm demande confirmation si ce serveur a la conversation ouverte alors qu’un terminal Codex ordinaire tourne, ou si le volet enregistré utilisait le lanceur GladTerm, qui démarre son propre serveur. Il demande aussi confirmation si un Codex dans le même dossier ne présente aucun indice de sa conversation.
- **Antigravity** verrouille, sous Linux, la conversation qu’il affiche. GladTerm demande confirmation seulement si un Antigravity sans verrou a les fichiers de cette conversation ouverts. Une conversation située dans un autre dossier de données que le dossier habituel ne revient pas.
- Les **agents ACP** sont connus si GladTerm les a démarrés. GladTerm demande confirmation si le programme d’origine de l’agent tourne dans le même dossier, car celui-ci n’indique pas quelle conversation il affiche.
- Les **programmes qui signalent comment les reprendre** indiquent au service leur conversation actuelle. GladTerm demande confirmation si le même programme tourne dans le même dossier sans avoir fourni de rapport, par exemple dans une autre application de terminal.

Si le dossier ou le programme manque, ou si l’agent signale une erreur, le volet en explique la raison. Corrigez la cause et choisissez **Réessayer** ou appuyez sur **Entrée**. **Ouvrir un shell** ouvre un onglet distinct. Le volet mémorisé reste jusqu’à ce que vous le fermiez.

L’agent repris tourne directement dans le volet, même si vous aviez saisi `claude`, `codex`, `opencode` ou `agy` dans un shell au départ. Le volet conserve le dernier écran lorsque l’agent se termine. OpenCode revient s’il avait démarré avec le [chat](#opencode-in-chat). Sous Linux, Antigravity revient dès que sa conversation contient un message, même si vous avez saisi `agy` vous-même. Les programmes en terminal qui ne signalent pas comment les reprendre, comme Gemini CLI, ne reviennent pas. Cela inclut ceux lancés depuis le menu **+**. GladTerm ne peut pas obtenir leur ID de conversation sans modifier leurs paramètres. Les sessions sur des hôtes SSH ne reviennent pas non plus.

Pour désactiver cette fonction, décochez **Paramètres → Terminal → Démarrage → Reprendre les conversations des agents**.

### Programmes qui signalent comment les reprendre

Un programme peut expliquer à son terminal comment le redémarrer à l’aide du [Program Resume Protocol](https://www.superlogical.com/rex/docs/build/program-resume), OSC 7577. Pi envoie ces rapports. GladTerm définit `OSC7577_TOKEN` dans un terminal qui lance directement un agent de ce type, par exemple depuis le menu **+**, et n’accepte un rapport que s’il est signé avec ce jeton, s’il date de moins d’une minute et s’il désigne un processus en cours appartenant au même utilisateur dans ce terminal. Un service exécuté en tant que root ne définit aucun jeton. La sortie d’un hôte distant, d’un journal ou d’un enregistrement rejoué ne peut pas créer de rapport. Le jeton n’est jamais enregistré. Un agent dont vous saisissez la commande dans un shell ne reçoit pas de jeton et ne revient pas. Codex masque son programme et son dossier à GladTerm s’il trouve un jeton, et le chat ne pourrait pas lui envoyer de message.

La disposition de fenêtre enregistre les arguments signalés et le dossier. Les mêmes règles s’appliquent qu’aux autres agents. GladTerm lance le programme directement avec ces arguments et jamais par l’intermédiaire d’un shell. Il recherche un nom de programme sans chemin dans le PATH du bureau, les fichiers de démarrage du shell ne sont donc pas exécutés au préalable. GladTerm utilise uniquement les rapports des agents qu’il connaît grâce à son lanceur, de Claude Code, de Codex et de Pi. Il ignore les rapports d’autres programmes tels que les éditeurs. Un rapport reprend sans clic s’il désigne l’agent par son nom seul ou par le chemin avec lequel son terminal a démarré, et ne comporte que des options qui choisissent la conversation, le modèle ou sa durée de réflexion, ou des arguments avec lesquels le terminal a démarré. Dans tout autre cas, le volet affiche la commande et attend que vous cliquiez sur **Continuer ici**.

## Lancer Codex en une étape

[Installez GladTerm](guide/README.md#build-and-install). Les commandes ci-dessous utilisent une copie du code source. Avec une version installée, écrivez `gladterm` au lieu de `./gladterm`. Vérifiez que le service peut trouver l’exécutable `codex` d’origine dans son PATH. Consultez `codex app-server --help` et `codex --help` pour vérifier la prise en charge des sockets Unix avec respectivement `--listen` et `--remote`. La version testée était 0.179.0. Exécutez `./gladterm serve` dans un terminal, sauf si un service de la même version tourne déjà. Dans un autre terminal, exécutez l’une de ces commandes.

```bash
./gladterm codex                  # Start in the caller's current working directory
./gladterm codex --cd ~/project   # Specify a project directory
```

1. Connectez-vous et confirmez la confiance dans le projet dans la CLI Codex d’origine. Le chat s’ouvre automatiquement lorsque GladTerm détecte une invite vide. Appuyez sur **Entrée** ou cliquez sur **Envoyer** pour envoyer un message ordinaire. Utilisez **Shift+Enter** pour un saut de ligne et **Citer** pour citer une réponse. Utilisez les [commandes natives](#native-commands-in-chat) pour le sélecteur de modèle et le mode shell. Répondez aux demandes d’approbation et aux questions dans le [formulaire](#answer-questions-and-permission-requests-in-chat). Appuyez sur **F6** pour une boîte de dialogue sans formulaire. Pour annuler, [arrêtez le tour](#stop-a-turn-or-change-the-mode-in-chat) dans le chat.
2. En fermant la fenêtre, choisissez **Laisser tourner**. Exécutez `./gladterm attach ID` pour rouvrir cette session. Vous pouvez aussi ajouter `--detach` à la commande de lancement pour n’afficher que l’ID. Lorsque vous vous rattachez en prenant le contrôle, F6 affiche toujours les réponses de cette session. Le texte non envoyé dans le programme d’origine y reste. Fermer la fenêtre supprime le brouillon local.
3. Pour supprimer le journal des événements de la session, enregistrez votre travail dans le programme, retrouvez l’ID avec `./gladterm list` et exécutez `./gladterm close ID`. Cela termine toute la session. Pour quitter seulement la vue de lecture, appuyez sur F6.

**Ce qui est enregistré**

Chaque PTY lancé de cette façon possède son propre serveur d’application local. Un répertoire privé (0700) à côté du socket de contrôle contient `app.sock` et un fichier `events.jsonl` en clair (0600). Le journal contient le texte de l’assistant, les états, les types et les ID associés. Pour chaque appel, il contient aussi la ligne que le chat affiche, tronquée à 160 caractères : la commande ou les noms des fichiers lus, les chemins des fichiers modifiés avec le nombre de lignes ajoutées et supprimées, une requête de recherche, un chemin d’image, le nom du serveur et de l’outil d’un appel MCP ou le chemin d’un nouvel agent. Pour une commande qui a échoué, il ajoute le code de sortie. Il conserve les étapes du plan en cours dans la même limite de longueur et jusqu’à 320 caractères d’une erreur finale ou d’un avertissement. Ces lignes peuvent contenir des informations sensibles, telles qu’un mot de passe présent dans une commande. Le journal laisse de côté le texte des messages, la sortie des commandes, le texte des modifications, les arguments et les erreurs MCP, les tâches des agents et les détails des approbations, même si les réponses peuvent répéter des informations sensibles. Dans une session locale, le chat lit le texte de vos messages dans l’historique que Codex conserve, y compris ceux saisis dans le terminal ou envoyés avant la réouverture de la fenêtre, et ne le garde qu’en mémoire. Il lit de la même façon la raison d’un appel MCP en échec, la tâche d’un nouvel agent, vos réponses aux questions et les changements des modifications. Les messages situés avant les 4 derniers Mio de cet historique et ceux d’une session sur un autre ordinateur affichent **Envoyé depuis le terminal**, sauf si cet onglet les a envoyés. Pendant que Codex attend une réponse, `requests.json` (0600) dans le même répertoire contient la demande avec sa commande ou ses modifications pour le [formulaire dans le chat](#answer-questions-and-permission-requests-in-chat). L’observateur supprime chaque demande après sa réponse et le plan au début du tour suivant. La journalisation continue lorsque vous fermez le chat ou détachez la fenêtre. GladTerm conserve les [tours récents](#long-conversations-and-search) dans un journal glissant. Vous pouvez toujours utiliser l’écran d’origine. Fermer la session ou arrêter le service supprime normalement le répertoire. Tuer le service de force peut laisser des fichiers. Sous Windows, fermer la session utilisateur le peut aussi, et le prochain démarrage du service les supprime. Codex gère son propre historique et ses paramètres.

**Quand vous pouvez envoyer un message**

L’envoi nécessite une invite vide sur l’écran d’origine et aucune approbation en attente. GladTerm vérifie également le programme au premier plan et que l’écran n’a pas changé entre-temps. Après l’envoi, attendez l’événement de tour du programme d’origine. S’il n’arrive jamais, appuyez d’abord sur F6 pour vérifier. Le client ne renvoie jamais automatiquement un message.

**Lorsque la saisie est mise en pause**

Appuyez sur F6 pour vérifier la zone de saisie d’origine. Traitez d’abord les éventuels brouillons ou approbations à cet endroit. Si la zone est vide et que GladTerm vous demande de vérifier `gladtermd`, un service plus ancien peut encore tourner après une mise à jour. [Redémarrez-le](guide/README.md#restart-after-an-update) quand vos sessions sont terminées ou [essayez la nouvelle version à côté](#trying-a-new-version-while-keeping-the-old-daemon-running). F5 recharge uniquement la vue.

**Limites**

L’application de bureau peut accéder aux événements des sessions gérées localement ou via le [sélecteur d’hôtes SSH](remote.md#pick-up-a-running-claude-code-or-codex-session). La commande ordinaire `./gladterm open -- codex` lance Codex sans observateur, et vous ne pouvez pas y ajouter les événements en direct par la suite. Les sessions en lecture seule n’ouvrent pas automatiquement le chat. Dans un onglet SSH géré, utilisez F6 pour lire la conversation. Chaque session suit une seule conversation à la fois et peut manquer des mises à jour émises avant l’abonnement.

**Changement de conversation**

Le chat suit la conversation affichée dans le terminal, y compris après `/new`, `/clear`, `/fork`, `/resume` ou un choix dans le Command Center de Codex. Un message en attente dans Codex reste dans sa propre conversation. Les anciens messages d’une conversation reprise ou dupliquée se trouvent dans le terminal et dans la [recherche](#long-conversations-and-search). Une conversation qui se poursuit en arrière-plan n’apparaît pas dans le chat. Lorsque l’objectif d’une telle conversation change, GladTerm ne peut pas toujours déterminer laquelle le terminal affiche. Le chat s’arrête alors avec **La conversation a changé**. Continuez dans le terminal. Après `/new`, F6 rouvre le chat.

Si un sous-agent de Codex attend votre réponse, le chat et l’onglet indiquent **À approuver**. Le [formulaire](#answer-questions-and-permission-requests-in-chat) nomme le fil qui pose la demande, comme le fait le terminal.

Le [lanceur Rust](../src/bin/gladterm-codex) utilise le [protocole du serveur d’application Codex](https://developers.openai.com/codex/app-server/) via une connexion locale distincte. L’observateur ne fait que vérifier la conversation, s’abonner aux événements et les filtrer. Il ne crée jamais de tour et ne répond jamais aux demandes d’approbation. La connexion elle-même possède des privilèges plus étendus. Les tests n’ont utilisé qu’un [modèle local isolé](../research/codex-live/README.md). Les comptes cloud, les approbations d’outils réels et les autres versions restent à tester.

## Lancer Claude Code en une étape

[Installez GladTerm](guide/README.md#build-and-install) et vérifiez que le service peut trouver `claude` dans son PATH. Dans un autre terminal, exécutez `./gladterm claude`. Le répertoire de travail de l’appelant est utilisé par défaut. Vous pouvez aussi préciser un projet ou démarrer une session détachée et vous y rattacher plus tard.

```bash
./gladterm claude --cd ~/project
# Or start detached
sid=$(./gladterm claude --cd ~/project --detach)
./gladterm attach "$sid"
```

1. Choisissez un thème, connectez-vous et confirmez la confiance dans le projet dans la CLI d’origine. La fenêtre locale qui contrôle la session ouvre automatiquement le chat lorsqu’elle détecte une ligne d’invite vide. **F6** fait basculer entre le chat et l’écran d’origine du même processus. Exécuter directement `command claude` ignore ces hooks.
2. Cliquez sur **Envoyer** ou appuyez sur **Entrée** pour envoyer un message ordinaire. Utilisez **Shift+Enter** pour un saut de ligne, **Citer** pour citer une réponse ou une sélection, et **Copier le code** pour copier du code. **Ctrl+Shift+E** replie ou déploie la zone de saisie. Tant qu’elle est repliée, le texte saisi n’est envoyé nulle part et la barre d’état indique comment la rouvrir. Utilisez les [commandes natives](#native-commands-in-chat) pour le sélecteur de modèle et le mode shell. Répondez aux demandes d’approbation et aux questions dans le [formulaire](#answer-questions-and-permission-requests-in-chat). Revenez à l’écran d’origine pour les boîtes de dialogue sans formulaire. Pour annuler, [arrêtez le tour](#stop-a-turn-or-change-the-mode-in-chat) dans le chat.
3. Choisissez **Laisser tourner** en fermant la fenêtre, puis rattachez-vous depuis la liste des sessions ou avec `./gladterm attach ID`. La fenêtre locale qui contrôle la session rouvre le chat lorsqu’elle détecte une ligne d’invite vide. Pour terminer la session et supprimer ses paramètres temporaires et son fichier d’événements, confirmez l’ID avec `./gladterm list` et exécutez `./gladterm close ID`. La commande ordinaire `./gladterm open -- claude` démarre sans les hooks GladTerm.

### Interrompre un tour ou changer de mode dans le chat

Pendant que Claude Code, Codex, OpenCode ou Antigravity travaille dans son terminal, cliquez sur **Arrêter** au-dessus de la conversation ou appuyez deux fois sur **Échap** en moins d’une seconde dans la zone de rédaction. GladTerm envoie une seule touche Échap au programme, ou demande au service d’OpenCode de s’arrêter. Votre brouillon reste intact. Un seul appui sur **Échap** ferme seulement une liste, telle que les suggestions de commandes.

Sauf avec OpenCode, appuyez sur **Shift+Tab** dans la zone de rédaction pour transmettre cette touche au programme. Claude Code l’utilise pour changer de mode de permission. La ligne du programme sous la zone de rédaction indique le mode actuel.

Les touches que GladTerm envoie nécessitent que l’invite d’origine soit à l’écran. Tant qu’une boîte de dialogue est ouverte, utilisez son formulaire ou l’invite d’origine. Pour d’autres touches, telles que **Ctrl+O**, appuyez sur **F6**.

### Commandes natives dans le chat

Dans le chat de Claude Code, saisissez `/` pour afficher les commandes courantes, les commandes personnalisées et les compétences directement au-dessus de la zone de saisie. Consultez les [suggestions du chat](guide/terminal.md#chat) pour les dossiers et pour les compétences de Codex. Affinez la liste avec `/mo` puis cliquez sur **/model**, ou appuyez sur **Tab** ou **Entrée** pour compléter la commande localement. Utilisez **↑** et **↓** pour changer de sélection, et **Échap** pour fermer la liste. Choisir une suggestion laisse la commande dans le chat afin que vous puissiez la vérifier.

Dans Claude Code et Codex, saisissez une ligne complète commençant par `/` ou `!`, puis appuyez sur **Entrée** ou cliquez sur **Envoyer**. Par exemple, `/model` ouvre le sélecteur de modèle de la CLI d’origine. Une commande comme `!pwd` peut s’exécuter immédiatement avec les permissions de votre shell. Vérifiez-la avant de l’envoyer. GladTerm affiche le terminal d’origine pour que vous puissiez choisir un modèle, annuler une boîte de dialogue ou examiner la sortie de la commande. GladTerm n’enregistre pas la sortie d’une commande `!` dans Codex et OpenCode : elle reste dans le terminal. Appuyez sur **F6** pour revenir au chat.

Pour consulter la liste complète de la CLI, y compris les commandes du projet, saisissez `/` ou un préfixe tel que `/mo` puis cliquez sur **Suggestions du terminal**. Vous pouvez aussi appuyer sur **Tab** lorsqu’aucune suggestion locale n’est visible. Le préfixe est transmis à la CLI sans la touche Entrée. La CLI d’origine contrôle les suggestions, le clavier, les permissions et les commandes disponibles.

L’envoi d’une commande et l’ouverture de la complétion native utilisent les mêmes vérifications de l’invite actuelle et les mêmes hooks que les messages. Un brouillon réécrit nécessite une nouvelle action explicite. Une commande disparaît de la zone de rédaction une fois l’écriture contrôlée dans le terminal réussie. Une écriture ne confirme pas que la CLI a exécuté la commande. Ces actions fonctionnent avec Claude Code et Codex. Dans le chat ACP, GladTerm conserve `/model` et les commandes shell dans le brouillon. Utilisez la CLI interactive d’origine pour les exécuter.

**Limites d’affichage et d’envoi**

Claude Code et Codex partagent la même liste de messages GPUI, le même éditeur et la même zone d’état. Chacun reçoit ses messages depuis les événements de sa propre session. Le chat prend en charge les titres, le gras, les listes, les citations, le code en ligne, la coloration syntaxique et les tableaux simples. Il conserve le texte source non reconnu et n’exécute jamais le HTML. La zone d’état utilise le motif d’invite de chaque programme pour extraire jusqu’à cinq lignes sous l’invite. Le contenu long est tronqué. Appuyez sur F6 pour afficher l’écran d’origine complet. La détection peut varier selon la version, le thème et le style de l’invite.

Lorsque Claude Code propose une suggestion grisée dans son invite vide, le chat affiche le texte dans la zone de rédaction vide. Appuyez sur **Tab** ou **Droite**, ou cliquez sur **Suggestions du terminal**, pour le copier dans un brouillon local. Vérifiez-le ou modifiez-le avant d’appuyer sur **Entrée**. Saisir votre propre message ignore la suggestion. Le chat n’envoie jamais la suggestion de lui-même. Si la saisie d’origine est ambiguë, vérifiez **Adaptateur → Envoi** ou appuyez sur **F6** pour examiner l’invite.

Pour envoyer un message complémentaire pendant que Claude travaille, appuyez sur **Entrée**. Claude décide quand il le lit. Le brouillon reste jusqu’à ce que Claude signale le message. Si aucun signalement n’arrive sous 15 secondes, par exemple parce que l’un de ses hooks a refusé le message, l’attente prend fin. Le brouillon reste aussi si vous appuyez sur **F6** avant le signalement. Regardez l’invite d’origine avant de renvoyer, sinon vous risquez un double envoi.

- **Pendant une demande de permission.** Claude remplace son invite par la boîte de dialogue ; le chat accepte donc à nouveau les messages peu après votre réponse, même si l’outil approuvé continue de tourner.
- **Texte dans l’invite d’origine.** Le chat n’envoie que lorsque cette invite est vide. Appuyez sur **F6** pour vérifier le texte qui s’y trouve. Une indication d’état sur la bordure supérieure de l’invite ne pose pas de problème.
- **Texte nettoyé.** Avant l’envoi, le chat transforme les tabulations et les espaces insécables en espaces ordinaires et retire les sauts de ligne finaux, les codes de couleur et les autres caractères invisibles. Les emojis et les symboles de polices d’icônes restent. Le brouillon affiche le texte nettoyé.
- **Longueur.** Les brouillons peuvent contenir jusqu’à 64 Kio.

**Fonctionnement.** GladTerm exige que le processus Claude soit au premier plan, que l’invite actuelle soit vide et que le mode de collage délimité (bracketed paste) soit actif.

- Juste avant d’écrire, GladTerm lit une nouvelle image de l’écran et vérifie de nouveau l’invite ; les animations et les changements de la ligne d’état ne posent donc pas de problème. Le service n’écrit que si cette image et le programme au premier plan sont toujours actuels. Il envoie un seul collage délimité suivi de la touche Entrée.
- Si le service refuse, rien n’a été envoyé et le chat vérifie à nouveau l’ensemble des conditions pendant trois secondes au maximum. Une écriture dont le résultat est inconnu n’est jamais répétée.
- Dans une session gérée, `UserPromptSubmit` confirme un message ordinaire. Dans une session locale, une correspondance exacte dans la file active de Claude le fait aussi, y compris pour les sessions directes telles que `claude --resume`. Le chat efface alors un brouillon resté inchangé. Les deux confirment que le programme a reçu le message. Le traitement par le modèle peut encore être en attente.

Dans une session locale, le chat indique comme **En file d’attente** les messages que Claude n’a pas encore lus, y compris ceux saisis dans le terminal d’origine. Les courtes indications de progression que Claude affiche pendant qu’il travaille intègrent [la ligne de ses appels d’outils](#follow-what-the-agent-is-doing). Le chat lit ces deux types d’information dans la transcription de la session. Le raisonnement privé n’est jamais affiché.

Codex accepte aussi un message pendant qu’il travaille. Il ajoute le message au tour en cours après le prochain appel d’outil, ou le garde pour le tour suivant si le tour en cours ne peut pas le prendre, par exemple pendant une relecture. Tant que Codex n’a pas signalé le message, le chat l’indique comme **En file d’attente** si l’écran d’origine le fait. Si vous le retirez ou le modifiez dans le terminal, le chat le retire aussi. Après l’arrêt d’un tour, Codex peut remettre les messages en attente dans sa propre invite.

Si le premier tour d’une nouvelle session Codex se termine avant que GladTerm puisse le suivre, le chat conserve votre brouillon et vous demande de vérifier le terminal.

Si vous retirez de la file un message complémentaire et le modifiez dans l’invite Claude Code d’origine, le chat indique **Non envoyé** pour le texte retiré. Le message de remplacement est un envoi distinct. Les messages annulés avec `/rewind` disparaissent du chat lorsque vous envoyez le suivant. Si vous revenez avant le tout premier message, Claude Code n’enregistre rien ; le chat conserve alors les anciens. Si l’état de la file est incertain, vérifiez dans le programme d’origine avec **F6** avant d’envoyer à nouveau.

Une nouvelle demande de permission met en pause la saisie dans le terminal. Répondez-y dans le [formulaire](#answer-questions-and-permission-requests-in-chat) ou cliquez sur l’invite d’origine pour la traiter à cet endroit. Si GladTerm ne peut pas identifier le programme au premier plan ou si une méthode de saisie est en train de composer du texte, il suspend la saisie en affichant plutôt le terminal complet. Claude Code ne fournit pas l’ID de l’appel dans une demande de permission, GladTerm attend donc [PostToolBatch](https://code.claude.com/docs/en/hooks#posttoolbatch) de l’agent demandeur. La fin d’un autre appel au même outil ne peut pas faire disparaître le badge. Sans événement de groupe d’appels, le badge peut rester jusqu’à la fin du tour ou du sous-agent. La seule disparition du badge n’autorise jamais l’envoi.

Claude Code peut aussi poser une question dans une boîte de dialogue que ses hooks ne signalent pas, par exemple à propos d’un accès au réseau ou pour une saisie demandée par un serveur MCP. Dans une session locale, le chat affiche alors **Vérifiez le terminal** et l’invite d’origine. Répondez à cet endroit.

Après `/resume`, `/clear` ou `/branch` dans Claude Code d’origine, le chat suit la nouvelle conversation. Il retire les messages précédents de la vue, conserve votre brouillon et affiche **Session ouverte**. Dans une session locale, les messages récents d’une conversation reprise ou dérivée apparaissent au-dessus de cette ligne. Le nom que vous donnez à la conversation avec `/rename` apparaît dans l’onglet, sauf si celui-ci a son propre nom. Un message qui n’a pas encore été écrit dans le terminal lorsque la conversation change n’est pas envoyé. Les messages antérieurs au changement sont dans l’[historique](#long-conversations-and-search). Une session qui a démarré avec une version plus ancienne de GladTerm nécessite un nouvel onglet pour cette fonction. Un autre programme qui écrit dans le même journal ne remplace jamais la conversation. Le chat s’arrête en affichant un message à la place, et la conversation dans le terminal continue. Le chat continue aussi quand `/tui` ou `/restart` redémarre Claude Code avec la même conversation. Sur cet ordinateur, il ignore la copie que `/fork` démarre en arrière-plan. Si cette copie a été arrêtée puis redémarre plus tard, ou si GladTerm ne trouve aucun fichier de session de Claude Code, le chat s’arrête. GladTerm ne reconnaît une copie qu’à partir de Claude Code 2.1.214. Une version plus ancienne la signale comme `/resume`, de sorte que le chat suit la copie tandis que le terminal affiche l’original. Utilisez le terminal après `/fork` avec une telle version. `/background` et `←` éloignent la conversation de ce terminal, et le chat se ferme. Via SSH, GladTerm ne peut pas les distinguer de `/fork` ; le chat s’arrête donc dans les trois cas. Continuez là-bas dans le terminal ou démarrez Claude Code dans un nouvel onglet.

Des fragments d’affichage manquants peuvent laisser des lacunes dans une réponse. Une fois que Claude signale la fin du tour, un résultat d’outil tardif met à jour la transcription sans remettre la saisie en pause. Si l’événement de fin n’arrive jamais, appuyez sur **F6** pour vérifier le programme d’origine avant de continuer.

**Données et permissions**

Pour le chat, GladTerm enregistre un fichier d’événements sur l’ordinateur qui exécute la session, jusqu’à la suppression de la session. Il laisse de côté vos messages et ce que les outils reçoivent et renvoient.

Enregistré dans le fichier d’événements :

- les marqueurs des messages envoyés avec une courte somme de contrôle, sans leur texte
- la taille de la transcription à chaque événement
- les réponses de l’assistant et les indications de progression de l’écran d’origine
- le résumé d’une ligne d’une tâche d’arrière-plan terminée
- le message d’erreur d’une demande ayant échoué
- les noms des outils, les ID d’appels, les phases, les groupes d’appels et les ID de sessions
- pour un sous-agent, seulement ses demandes de permission avec le nom de l’outil et l’ID du sous-agent, ainsi que l’événement de fin de groupe d’appels ou d’arrêt qui les clôt

Jamais enregistré à cet endroit :

- les champs des messages utilisateur
- les arguments des outils et les résultats d’exécution
- les détails des approbations
- les messages et les autres activités des outils des sous-agents

Le texte de l’assistant peut encore contenir ces informations.

Le chat conserve certaines données supplémentaires en mémoire uniquement :

- Dans une session locale, il utilise l’ID de l’appel pour lire la description, la commande ou le chemin d’un appel, le nombre de lignes modifiées et la première ligne d’une erreur dans la transcription que Claude Code conserve. Il abrège ces lignes et ne les écrit jamais dans le fichier d’événements.
- L’onglet actuel conserve les 32 derniers messages envoyés depuis le chat pour les afficher.
- Dans une session locale, il lit les autres messages dans la même transcription, par exemple ceux saisis dans le terminal ou envoyés avant la réouverture de la fenêtre. Cela comprend les messages en file d’attente, vos propres commandes slash, les commandes `!` et les commandes intégrées avec leur sortie, les appels refusés par Claude Code et les messages antérieurs d’une conversation reprise. Une sortie longue est tronquée. Les messages qu’il n’y trouve pas, comme ceux situés avant les 4 derniers Mio de la transcription ou ceux d’une session sur un autre ordinateur, affichent **Envoyé depuis le terminal**.

Seule la partie la plus récente des longues conversations apparaît dans le chat. Appuyez sur F6 pour afficher l’écran d’origine complet.

**Fonctionnement.** Le [lanceur Rust](../src/bin/gladterm-claude.rs) utilise [`--settings`](https://code.claude.com/docs/en/cli-reference) pour charger des hooks de commande pour cette session, sans toucher aux paramètres personnels ni à ceux du projet. Sous Windows, Claude Code démarre le programme du hook [directement, sans shell](https://code.claude.com/docs/en/hooks) ; son dossier peut donc porter n’importe quel nom et Git for Windows n’est pas nécessaire. Chaque invocation d’un hook écrit seulement du JSONL filtré et ne renvoie à Claude Code ni contenu ni décision d’approbation. Après une mise à jour, mettez à jour ensemble le service, le lanceur et l’application de bureau. Une application de bureau plus ancienne affiche les entrées des sous-agents dans le cadre de la conversation parente.

**Ce qui est enregistré**

Un répertoire privé (0700) à côté du socket de contrôle contient `settings.json` et un fichier `events.jsonl` en clair (0600). Un fichier `summaries` mémorise la portion de transcription lue pour les indications de progression. Un fichier vide `agent-*` marque chaque sous-agent ayant demandé une approbation. Les hooks du programme d’origine continuent de tourner lorsque vous fermez la fenêtre ou la vue de lecture, ou lorsque vous désactivez les extensions. GladTerm conserve les [tours récents](#long-conversations-and-search) et cesse de suivre les événements en cas d’entrée malformée ou trop volumineuse. L’écran d’origine reste utilisable. L’arrêt normal du service supprime également ces fichiers. Tuer le service de force peut laisser des fichiers. Sous Windows, fermer la session utilisateur le peut aussi, et le prochain démarrage du service les supprime. Un onglet SSH géré lit les entrées complètes via le service de l’hôte.

**Prérequis et tests**

Le chat nécessite le [hook MessageDisplay introduit dans la version 2.1.152](https://github.com/anthropics/claude-code/blob/main/CHANGELOG.md#21152) et la permission d’exécuter les hooks de session. Les [tests](../research/claude-live/README.md) ont utilisé le programme d’origine avec des réponses locales prédéfinies. Des conversations, des questions et des approbations de plans avec un compte connecté ont été essayées manuellement. Les demandes de permission n’ont été testées qu’avec des réponses locales.

## OpenCode dans le chat

Le chat et l’interface textuelle d’OpenCode 2 affichent la même conversation. Cliquez sur **OpenCode** dans le menu **+**, saisissez `opencode` dans un shell Bash ou Zsh par défaut, ou exécutez `gladterm run opencode --native`. Appuyez sur **F6** pour basculer.

- **Conversations.** Le chat suit `/new`, `/sessions` et les autres changements de conversation dans l’interface textuelle. Il affiche les 100 derniers messages d’une conversation préexistante, jusqu’à 512 Kio. La conversation d’un sous-agent est en lecture seule : vous l’arrêtez donc aussi dans le terminal. Le chat n’affiche pas le raisonnement.
- **Envoi.** Un message est transmis à la conversation qu’affiche l’interface textuelle. Si vous avez changé entre-temps, GladTerm conserve le brouillon et vous l’indique. Pendant un tour, le message attend dans la file d’OpenCode. Sur l’écran d’accueil, GladTerm saisit le premier message dans l’invite vide, car OpenCode crée la conversation depuis cet écran. Rien n’est envoyé deux fois. Si l’agent ou le modèle sélectionné dans l’interface textuelle n’est pas celui de la conversation, le chat n’envoie rien et conserve le brouillon. Envoyez un message depuis le terminal ou revenez au choix précédent.
- **Arrêt.** Cliquez sur **Arrêter** au-dessus de la conversation ou appuyez deux fois sur **Échap** en moins d’une seconde dans la zone de rédaction. Les messages en file d’attente y restent. OpenCode les traite avec votre prochain message.
- **Commandes.** Utilisez le terminal pour les commandes `/` et `!`.
- **Demandes.** Les demandes de permission et les questions, y compris celles des sous-agents, apparaissent dans les deux vues. La première réponse compte, et l’autre vue ferme la demande. **Autoriser** dans le chat autorise une demande une seule fois. Utilisez le terminal pour une règle permanente et pour les questions que le chat ne peut pas afficher intégralement.

**Fonctionnement.** OpenCode exécute un service sur cet ordinateur pour toutes ses fenêtres. GladTerm le trouve grâce au fichier privé `service.json` d’OpenCode, n’accepte qu’une adresse de bouclage et conserve le mot de passe en mémoire. Une petite [extension](../src/bin/gladterm-acp/opencode/plugin.js) indique à GladTerm la conversation affichée par l’interface textuelle. GladTerm ne la transmet qu’à ce processus dans `OPENCODE_CLI_CONFIG_CONTENT`, avec les extensions de votre `cli.json`, et n’écrit rien dans votre configuration.

**Sans le chat.** OpenCode démarre alors sans modification :

- avec `--standalone`, `--server`, une sous-commande ou une option inconnue de GladTerm
- si vous saisissez un dossier comme premier argument dans un shell, comme dans `opencode ~/project`. Un chemin absolu dans les arguments de [Paramètres → Agents](#choose-and-change-agents) conserve le chat.
- si GladTerm ne peut pas lire ou fusionner les extensions de `cli.json` ou de votre propre `OPENCODE_CLI_CONFIG_CONTENT`, par exemple un chemin avec `~` ou une substitution
- si vous disposez de paramètres d’OpenCode 1 mais pas encore de fichier `cli.json`. La version 2 le crée au démarrage.
- avec `command opencode`, dans Fish, PowerShell ou un autre shell, ou si `opencode` est votre propre alias ou fonction
- sur les hôtes SSH, et sous Windows si vous saisissez `opencode` dans un shell
- s’il a démarré avant la mise à jour de GladTerm

OpenCode démarre dès que son service répond. Si cela prend plus de 30 secondes, il démarre sans le chat. Si une conversation ne peut pas être lue, le chat réessaie pendant environ trois minutes en espaçant de plus en plus les tentatives. Appuyez sur **F5** pour recommencer. Si OpenCode n’est pas en version 2, le chat le signale sur une ligne et le terminal continue de fonctionner. OpenCode qualifie ses interfaces d’expérimentales ; une nouvelle version peut donc avoir le même effet.

**Ce qui est enregistré.** Le fichier privé `events.jsonl` (0600) de la session contient en clair le dossier de la conversation, vos messages, les réponses, les questions de l’agent avec vos réponses et une ligne par appel, par exemple une commande ou un chemin. Pour un appel qui a échoué, il contient aussi le début du message d’erreur. De courtes notes signalent les erreurs, les tâches en arrière-plan, le modèle et la consommation. Il omet le raisonnement, tous les autres résultats des outils et le contenu des demandes de permission. Il disparaît avec la session. OpenCode gère son propre historique.

## Longues conversations et recherche

Dans le chat, appuyez sur **Ctrl+Shift+F** ou cliquez sur **Rechercher dans la conversation**. La fenêtre de recherche s’ouvre à la section **Conversations avec l’IA**, avec cette conversation sélectionnée. Les résultats répertorient chaque ligne correspondante de vos messages et des réponses, les plus récentes en premier, avec l’heure locale à la seconde près. Effacez la requête pour parcourir toutes les lignes. **Alt+C** fait respecter la casse, **Alt+W** recherche les mots entiers et **Alt+R** active les expressions régulières.

Le chat lui-même affiche au maximum les 200 dernières lignes, sans compter les lignes vides. Remontez à l’aide de la molette, de la barre de défilement, de **Page Up** ou, après avoir cliqué dans les messages, de **Home** : des messages plus anciens sont chargés au-dessus, tandis que le texte que vous lisez reste en place. Vous pouvez ainsi remonter jusqu’à 2 000 lignes du contenu que le chat conserve encore en mémoire. Revenir à la fin retire les lignes supplémentaires, sauf si une sélection couvre certains des messages. Au-dessus de la ligne la plus ancienne, **Rechercher les messages précédents** ouvre la même recherche pour consulter le reste. Pour une conversation ACP avec un agent autre qu’OpenCode ou Antigravity, la recherche ne couvre que les messages encore en mémoire dans le chat. Les plus anciens ne sont pas trouvés.

- Utilisez **↑**, **↓**, **F3** et **Shift+F3** pour sélectionner une ligne et **Ctrl+Shift+C** pour la copier.
- Appuyez sur **Entrée** ou cliquez pour ouvrir la [page de la session](#search-saved-conversations) à ce message, avec les correspondances en surbrillance. **Ctrl+C** ou **Ctrl+Shift+C** y copie chaque message sélectionné.
- Appuyez sur **F5** pour inclure les messages plus récents et sur **Échap** pour revenir au brouillon.
- Pour rechercher plutôt dans un dossier ou dans tous les projets, ouvrez la liste sous la requête avec **Alt+Down**.

Pour une session sur cet ordinateur de Claude Code, Codex, OpenCode ou Antigravity, les résultats proviennent de la transcription enregistrée par la CLI. GladTerm la retrouve par l’ID exact de la session et ne fait jamais de supposition d’après le dossier ou la date. La recherche couvre toute la session et il se peut que du texte masqué ou modifié par un [hook d’affichage du chat](worker.md#add-lua-hooks-to-built-in-chat) y apparaisse encore.

Les autres agents ACP, Claude Code et Codex via ACP, ainsi que les sessions via SSH n’ont pas de transcription à cet endroit. Il en va de même si le fichier manque. La recherche lit alors les messages que le chat conserve, après l’exécution des hooks d’affichage. La page les affiche tous, sans heure pour les messages reçus avant l’ouverture de ce chat. Les messages envoyés hors de cet onglet n’ont pas de texte dans lequel rechercher. Le chat conserve jusqu’à 198 messages et 1 000 entrées au total, appels d’outils compris, et tronque les textes plus anciens pour respecter une limite de 1 Mio lorsque de nouveaux tours commencent. Une longue réponse en cours peut occuper davantage de place. Rouvrir le chat peut afficher une portion différente de l’historique.

Pour rechercher dans la sortie d’origine, cliquez sur la loupe ou appuyez sur [Ctrl+Alt+P](guide/terminal.md#choose-sessions). Cette vue peut également inclure du texte masqué par les hooks d’affichage du chat.

Les lanceurs intégrés de Claude Code, Codex, OpenCode et ACP conservent un journal temporaire en clair. Lorsqu’il dépasse 2 Mio, l’envoi suivant peut supprimer les tours les plus anciens. Jusqu’à 768 Kio de tours récents sont conservés, de sorte qu’un seul tour très long peut manquer dans le chat. Si une partie de la réponse de Claude Code n’arrive jamais, par exemple après avoir appuyé sur Échap, GladTerm conserve le texte qu’il possède. Reconstruire la vue n’envoie jamais de message et ne répond jamais à une demande de permission.

Un événement individuel ne peut dépasser 1 Mio et le journal complet 16 Mio. Si un tour dépasse une limite, vérifiez Claude Code ou Codex dans le terminal. Pour ACP, vérifiez le résultat de la dernière requête avant de démarrer une nouvelle session. Utilisez l’historique de l’application d’origine pour les travaux plus anciens. La fermeture de la session supprime le journal temporaire lors du nettoyage normal.

Les fichiers associés à l’aide de `--events` et les journaux d’événements des adaptateurs Lua personnalisés doivent être alimentés uniquement par ajout et ne pas dépasser 1 Mio.

### Rechercher les conversations enregistrées

La recherche couvre les historiques de Claude Code, Codex, OpenCode et Antigravity (`agy`), y compris les sessions ACP de ces quatre agents que l’agent enregistre au même endroit. Chaque agent choisit où se trouve son historique. Les autres agents ACP possèdent leurs propres formats et ne sont pas couverts par la recherche.

Appuyez sur **Ctrl+Alt+A** pour ouvrir **Conversations avec l’IA**. Saisissez une partie d’un message ou d’une réponse. La recherche trouve le texte littéral sans distinguer majuscules et minuscules, y compris au sein des mots, des chemins et des phrases en chinois, japonais et coréen. Activez ou désactivez **Respecter la casse** avec **Alt+C**, **Mot entier** avec **Alt+W** et **Regex** avec **Alt+R**.

- Cliquez sur le bouton sous la requête ou appuyez sur **Alt+Down** pour choisir où rechercher : **Tous** les projets locaux, la **Conversation actuelle** lorsque l’onglet actif en affiche une dans le chat, ou un dossier depuis le [même menu que dans Fichiers](guide/workspace.md#change-the-project-of-files-and-git). Les résultats incluent les conversations des sous-dossiers. Le dossier peut être un lien ou contenir `..`. GladTerm demande pendant une seconde à un dossier réseau où mènent ses liens. Sans réponse, il cherche le chemin tel qu’il est donné.
- Avec **Tous** ou la **Conversation actuelle**, le bouton prend la place du chemin. Choisissez à nouveau la ligne cochée pour revenir au dernier dossier, ou appuyez sur **Ctrl+L** pour saisir un chemin.
- **Alt+A** bascule entre **Tous** et le dernier dossier. La recherche suivante [mémorise](guide/terminal.md#what-search-remembers) votre choix et les filtres.
- Les messages les plus récents viennent en premier, tous agents et sessions confondus. Des résultats provenant de fichiers plus anciens peuvent encore arriver en dessous et entre eux. La ligne que vous avez sélectionnée reste sélectionnée. S’il y a plus de 2 000 résultats, la liste conserve les plus récents.
- Sous le dossier, choisissez un agent, un expéditeur et une période pour ne voir que les messages correspondants. Un filtre utilisé est en surbrillance et affiche son choix. **Tab** et **Shift+Tab** permettent de circuler entre les champs et les filtres, **Entrée** ou **Espace** ouvre un filtre.
- Saisissez un **ID de session** ou son début, tel que `2fe4e906`, pour rechercher uniquement dans cette session. Sans requête, cela répertorie chaque ligne de ses messages et réponses. Le dossier choisi continue de s’appliquer : appuyez donc sur **Alt+A** si la session appartient à un autre projet.
- Une recherche dans la **Conversation actuelle** comporte les filtres d’expéditeur et de période.
- Chaque résultat affiche le logo de son agent, son heure locale à la seconde près et la première partie de son ID de session. Survolez-le pour lire le nom de l’agent et l’ID complet. Une recherche dans tous les projets donne également le nom du projet.
- Utilisez **↑** et **↓** pour sélectionner un résultat et **Ctrl+C** pour copier son extrait. Appuyez sur **Entrée** ou cliquez pour ouvrir sa session à ce message.
- Une page de session indique le titre, le chemin du projet, l’ID de session complet, les dates et heures de première et dernière activité, la branche Git et le modèle lorsque la CLI les a enregistrés. Faites défiler vers le haut ou vers le bas pour charger le reste. **Home** et **End** permettent d’aller au premier et au dernier message, **↑** et **↓** sélectionnent un message. **Ctrl+click** ajoute ou retire un message, et **Shift+click** ou **Shift** avec **↑** ou **↓** sélectionne une plage de messages. **Copier**, **Ctrl+C** ou **Ctrl+Shift+C** copie dans l’ordre tous les messages sélectionnés, chacun avec son auteur et son heure. Pour copier seulement une partie du texte, faites glisser le pointeur dessus, dans les messages ou les informations en haut de la page. Un double-clic sélectionne un mot et un triple-clic un message entier. Les mêmes touches copient alors exactement ce texte. **Échap** ramène aux résultats.
- Appuyez sur **F5** pour relancer la recherche une fois que la CLI a écrit de nouveaux messages. Si un message sélectionné a changé, actualisez la recherche avant de l’ouvrir.

L’application de bureau lit ces fichiers à la demande.

| Agent | Fichiers | Variable |
|---|---|---|
| Claude Code | `~/.claude/projects` | `CLAUDE_CONFIG_DIR` |
| Codex, également compressé en `.jsonl.zst` | `~/.codex/sessions` et `~/.codex/archived_sessions` | `CODEX_HOME` |
| OpenCode 2 | `~/.local/share/opencode/opencode.db` | `XDG_DATA_HOME` |
| Antigravity | `~/.gemini/antigravity-cli/brain`, avec les titres et dossiers provenant de `conversation_summaries.db` | |

Les dossiers de ce tableau peuvent être des liens, par exemple vers un disque plus grand. Les liens à l’intérieur sont ignorés.

GladTerm ouvre les deux bases de données brièvement en lecture seule et ne crée jamais de fichiers à côté d’elles. Il ne lit aucun compte ni identifiant dans la base de données d’OpenCode. Si une autre version a modifié le format ou que la base de données est occupée, la recherche l’indique et affiche tout de même les résultats des autres agents.

Les recherches commencent par les fichiers modifiés récemment et lisent les messages les plus récents d’abord dans chaque fichier. Un message sans heure est considéré comme aussi ancien que le résultat immédiatement plus récent de sa session. Le filtre temporel ignore les fichiers qui n’ont pas changé depuis ce moment. GladTerm ignore les entrées illisibles, les entrées individuelles de plus de 8 Mio et les fichiers compressés qui contiennent plus de 512 Mio. Il recherche dans les messages et les réponses en excluant les sorties d’outils, le raisonnement privé et les sessions distinctes des sous-agents. Un message visible peut tout de même contenir des informations sensibles.

**Conversations associées** recherche un chemin de fichier dans les demandes de modification prises en charge, notamment les outils Edit et Write de Claude Code, apply_patch de Codex et les outils de modification et d’écriture d’OpenCode et d’Antigravity, puis affiche le message précédent de l’utilisateur. Une demande peut échouer ou être refusée. Les modifications réalisées avec des commandes shell ordinaires peuvent manquer.

Ces recherches ne contactent aucun service distant et ne démarrent jamais un agent, ne reprennent jamais une session ni n’exécutent une commande enregistrée.

#### L’index local des conversations

La première recherche lit directement les transcriptions. Ensuite, un fil d’exécution d’arrière-plan de faible priorité copie les messages et les réponses de chaque transcription lue dans un index privé, de sorte que les recherches suivantes n’ont guère plus à lire que cet index. Les résultats sont les mêmes avec ou sans l’index, car chacun provient toujours de la transcription. L’index répertorie aussi les chemins des modifications demandées pour **Conversations associées**. Seule une recherche contenant du texte lance ce travail. Fermer la fenêtre de recherche l’arrête après la transcription en cours. GladTerm indexe à nouveau les transcriptions nouvelles ou modifiées. Il ajoute la nouvelle partie d’une transcription qui s’est allongée après avoir vérifié que la partie indexée est la même. Chaque session OpenCode compte comme une transcription.

- **Il contient le texte des conversations.** La copie n’est pas chiffrée et ne quitte jamais cet ordinateur. Seul votre compte peut ouvrir le dossier. Sous Windows, le dossier dépend des protections de votre profil utilisateur.
- **Emplacement.** `$XDG_STATE_HOME/gladterm/conversation-index/`, par défaut `~/.local/state/gladterm/conversation-index/` sous Linux et macOS et `%LOCALAPPDATA%\gladterm\conversation-index\` sous Windows. Un second profil dispose de son propre dossier. Chaque version de GladTerm y utilise son propre sous-dossier ; les fenêtres d’une ancienne et d’une nouvelle version peuvent donc rester ouvertes côte à côte. Après une semaine sans changement, le dossier de l’autre version est supprimé.
- **Taille.** Lors d’un test avec 321 Mo de transcriptions générées, l’index occupait 6,7 Mo, soit environ 2 %. Les transcriptions contenant moins de résultats d’outils nécessitent une proportion plus élevée. La limite est d’environ 512 Mo. Les transcriptions les plus récentes sont prioritaires, et GladTerm effectue la recherche directement dans les autres.
- **Suppression.** Supprimez le dossier `conversation-index` quand vous le voulez. La recherche suivante le crée à nouveau. Après la suppression d’une transcription, sa copie reste jusqu’à la prochaine recherche dans tous les projets, un dossier ou un fichier associé. Supprimez le dossier pour la retirer immédiatement.
- **Après avoir expurgé une transcription, supprimez aussi le dossier.** L’index peut conserver l’ancien texte jusqu’aux prochaines recherches. Si la modification a laissé inchangée la longueur de l’ancienne partie et que moins de 256 Ko de nouveau texte suit, les recherches peuvent aussi manquer la modification tant que la transcription ne s’est pas davantage allongée.

Si GladTerm ne peut pas écrire dans l’index, il recherche directement dans les transcriptions. Il remplace pendant une recherche un index endommagé ou provenant d’une autre version.

## Cartes d’appels d’outils

Une session ACP ou un adaptateur Lua affiche une carte présentant le nom et l’état de chaque appel d’outil. Pour ACP, la carte contient également une ligne abrégée avec la commande, les chemins ou le titre de l’appel indiqué par l’agent. Si l’agent ne fournit aucun de ces éléments, la carte indique seulement le type et l’état de l’appel. Claude Code, Codex, OpenCode et Antigravity [regroupent une série d’appels](#follow-what-the-agent-is-doing). Revenez à la CLI d’origine pour les invites natives. Une demande de permission ACP nécessite un choix dans le chat en cours d’exécution. Rouvrir un journal d’événements ne permet ni d’approuver une demande ni d’envoyer une saisie.

## ACP bidirectionnel

Consultez le [catalogue des agents ACP](acp-agents.md) pour d’autres programmes et arguments.

Utilisez une fenêtre locale pour ouvrir une nouvelle session [ACP v1](https://agentclientprotocol.com/protocol/v1/overview). Avant de la lancer, connectez-vous comme l’exige l’agent choisi et vérifiez à quels répertoires et outils il a accès. Le lanceur ne télécharge jamais de logiciel et ne récupère jamais d’identifiants. Pour un essai rapide, exécutez `gladterm run opencode --acp` dans le répertoire de votre projet.

| Programme | Commande GladTerm | Exécutable requis |
|---|---|---|
| OpenCode | `gladterm run opencode --acp` | [opencode acp](https://opencode.ai/docs/cli/acp/) |
| Claude Agent | `gladterm run claude --acp` | [claude-agent-acp](https://github.com/agentclientprotocol/claude-agent-acp) via le Claude Agent SDK |
| Codex | `gladterm run codex --acp` | [codex-acp](https://github.com/agentclientprotocol/codex-acp) via Codex App Server |
| Un serveur ACP de confiance de votre choix | `gladterm run my-agent --acp -- --stdio` | `my-agent` dans le PATH. Définissez les arguments qui suivent selon les instructions du programme. |

Le Claude Agent SDK tourne dans la passerelle externe. Il n’est pas inclus dans GladTerm. Le démarrage d’une passerelle ACP crée un processus distinct. Pour continuer à travailler dans un terminal Claude Code ou Codex existant, utilisez **F6** dans ce terminal.

Le lanceur recherche le programme dans les répertoires absolus du PATH de l’appelant. Les processus enfants héritent de l’environnement du service, y compris du chemin de recherche des interpréteurs comme Node. Installez les passerelles selon vos besoins, par exemple avec npm en utilisant `@agentclientprotocol/claude-agent-acp` ou `@agentclientprotocol/codex-acp`. C’est le programme choisi qui détermine la connexion au compte, les modèles disponibles, les abonnements et les coûts. Être connecté dans une interface textuelle ne vous permet pas à lui seul de savoir quels paramètres s’appliquent. Pour utiliser l’interface de terminal d’origine, exécutez `gladterm run claude --native`, `gladterm run codex --native` ou `gladterm run opencode --native`.

### Reprendre une conversation ACP enregistrée

Demandez les conversations enregistrées à l’agent depuis le même répertoire que celui où il a travaillé. Par exemple, avec Antigravity installé et un compte connecté, exécutez la commande suivante.

```sh
gladterm run agy --acp --list-sessions
```

GladTerm demande à l’agent local chaque page de la [liste des sessions](https://agentclientprotocol.com/protocol/v1/session-list) dans ce répertoire. La sortie indique les ID des sessions, les dates de mise à jour et les titres si ceux-ci sont fournis. La commande démarre l’agent pour demander les métadonnées sans ouvrir de PTY ni charger de conversations. Utilisez `--cd DIR` pour choisir un autre dossier. Pour une commande personnalisée, utilisez les mêmes arguments après `--` tant pour afficher la liste que pour reprendre la conversation.

Pour rechercher une conversation, ajoutez un mot ou une expression après `--list-sessions`. Par exemple, `gladterm run agy --acp --list-sessions "release notes"` recherche dans les titres affichés et les ID de session de chaque page, sans distinguer la casse. GladTerm filtre les résultats localement. L’agent reçoit la même demande de liste qu’auparavant. Cette recherche ne charge pas le corps des messages et ne reprend aucune session.

Remplacez `SESSION_ID` par l’ID attribué par l’agent dans la première colonne. Choisissez comment ouvrir la conversation.

```sh
gladterm run agy --acp --resume 'SESSION_ID'
gladterm inline agy --acp --resume 'SESSION_ID'
```

La première commande ouvre une nouvelle fenêtre GladTerm. La seconde s’exécute dans le shell GladTerm actuel. Si une autre fenêtre exécute déjà la conversation, passez à cette fenêtre plutôt que d’en ouvrir une seconde. Pour un PTY GladTerm détaché, utilisez `gladterm attach` avec son ID numérique issu de `gladterm list`.

GladTerm vérifie les [fonctionnalités de session](https://agentclientprotocol.com/protocol/v1/session-setup) de l’agent. Il privilégie `session/load` et affiche jusqu’à 32 réponses récentes de l’assistant, chacune tronquée au-delà de 64 Kio. Les messages utilisateur antérieurs, le raisonnement privé, les résultats des outils et les approbations sont exclus de la relecture. Si l’agent ne prend en charge que `session/resume`, GladTerm restaure son contexte sans rejouer les messages antérieurs. Si la conversation demandée ne peut pas être restaurée, GladTerm s’arrête. Il ne lance jamais une nouvelle conversation sans vous le signaler et n’envoie jamais de message. Afficher la liste et reprendre une session sont deux fonctionnalités indépendantes. Certains agents n’en prennent en charge qu’une seule.

### Lire l’état ACP en direct

Pour ajouter OpenCode à une fenêtre ouverte, exécutez `gladterm run opencode --acp --cd "$PWD" --detach` dans un shell local du même hôte. Notez le numéro de session, appuyez sur **Ctrl+Shift+O** dans la fenêtre, sélectionnez cette session et appuyez sur **Entrée**. Depuis une copie du code source, utilisez `./gladterm` à la fois pour la fenêtre et la nouvelle session.

Cliquez sur la barre d’état du chat pour afficher toutes les valeurs, dont le répertoire de lancement. C’est le dossier transmis à l’agent au démarrage. Il ne suit pas les changements de répertoire au sein d’un outil. Les fenêtres étroites peuvent afficher moins de champs dans la barre. **Copier les détails** omet le répertoire et les mesures en direct.

- La [configuration de la session](https://agentclientprotocol.com/protocol/v1/session-config-options) peut permettre d’identifier le modèle, le mode et l’effort de raisonnement. Les agents peuvent omettre chacune de ces informations.
- Les [mises à jour d’utilisation d’OpenCode](https://opencode.ai/docs/cli/acp/#usage) peuvent fournir le nombre de jetons de contexte utilisés, la taille de la fenêtre et le coût. Le pourcentage indique la proportion du contexte utilisée. Les totaux de jetons du dernier tour peuvent couvrir plusieurs appels au modèle. Aucune de ces valeurs ne mesure un solde d’abonnement.
- **Appels d’outils** compte les appels en cours et en attente signalés par le serveur. **Sous-sessions observées** compte les sous-sessions distinctes observées pendant le tour actuel ou le dernier tour, y compris les travaux reportés d’un tour précédent. **Sous-sessions en cours** nécessite des rapports explicites de cycle de vie, tels que [l’extension optionnelle d’OpenCode](https://github.com/anomalyco/opencode/blob/v2.0.32/packages/cli/src/acp/child.ts). Une sous-session d’arrière-plan peut continuer après la fin du tour parent. Dans une barre étroite, l’activité des sous-sessions est prioritaire sur les compteurs d’outils et de plans. Cliquez sur la barre d’état du chat pour afficher les différents nombres.
- Le texte des réponses des sous-sessions ne fait pas partie de la réponse parente. Examinez leurs demandes durant un tour actif. Toute nouvelle demande de permission après l’arrêt du parent est annulée. Exécutez la tâche au premier plan pour examiner ce type de demande.
- Le [plan de l’agent](https://agentclientprotocol.com/protocol/v1/agent-plan) montre la progression des éléments de la liste à cocher qui ont été signalés. Une liste à cocher ne permet pas de déterminer combien de processus ou d’agents indépendants tournent réellement.

Le rattachement restaure les dernières valeurs signalées. Les données manquantes restent absentes. Ces indicateurs n’ont aucun effet sur l’envoi, l’interruption ou l’approbation.

### Envoyer, interrompre et approuver

- Appuyez sur **Entrée** pour envoyer et sur **Shift+Enter** pour un saut de ligne. Chaque message texte peut contenir jusqu’à 64 Kio. Les réponses s’affichent au fil de leur réception et les cartes d’outils sont mises à jour d’après leur ID. **Arrêter** demande une interruption. Attendez la fin du tour de l’agent avant d’envoyer de nouveau.
- Lorsqu’une [demande de permission](https://agentclientprotocol.com/protocol/v1/tool-calls) arrive, vérifiez la commande, le répertoire et la demande complète avant de choisir **Refuser** ou **Autoriser une fois**. L’approbation exige une description claire de l’action et exactement une option pour une autorisation unique. **Refuser** refuse pour cette fois s’il est disponible, sinon il annule la demande. L’interruption annule toutes les approbations en attente. Un agent peut agir sans demander à GladTerm s’il dispose déjà d’une permission. Certains agents continuent d’eux-mêmes après un tour, par exemple quand une commande d’arrière-plan se termine. Le chat affiche ces réponses et appels sous le tour, et vous pouvez envoyer un message à tout moment. Une demande de permission sans tour en cours est annulée, et le journal de connexion le signale.
- Cliquez sur la barre d’état du chat pour connaître la source d’événements, le programme au premier plan, la méthode d’envoi, les hooks et la raison d’une éventuelle pause en cours. **Copier les détails** omet les brouillons et le texte du chat. Appuyez sur **F6** ou choisissez **Journal de connexion** dans le menu de l’onglet pour un diagnostic en lecture seule. Appuyez à nouveau sur **F6** ou cliquez sur **Revenir au chat** pour retourner au chat. Les serveurs ACP communiquent via les flux standard et n’ont pas d’interface textuelle d’origine. Si la connexion au compte échoue, résolvez le problème dans un terminal ordinaire et rouvrez la session.
- Les [hooks du chat](worker.md#add-lua-hooks-to-built-in-chat) peuvent traiter les messages avant l’envoi et l’affichage. `event.harness` correspond à NAME dans la commande de lancement. Si un hook réécrit votre saisie, soumettez-la à nouveau pour confirmer. **F5** reconstruit la vue du chat et les hooks sans lancer un deuxième agent ni renvoyer les messages.
- Utilisez `--cd DIR` pour définir le répertoire de travail et `--detach` pour démarrer en arrière-plan. Choisissez **Laisser tourner** lors de la fermeture de la fenêtre, puis utilisez `gladterm attach ID` pour vous rattacher à la même session en cours. Les demandes d’approbation résolues ne réapparaissent jamais comme des demandes auxquelles vous pouvez répondre. Terminez la session avec `gladterm close ID`. Cette méthode de lancement ne prend pas en charge le transfert avec `--socket`.

### Cycle de vie et données

Le même service local gère chaque [processus auxiliaire ACP](../src/bin/gladterm-acp/main.rs) et son terminal de diagnostic. Chaque auxiliaire démarre un agent, ouvre une nouvelle session ou une session explicitement choisie, et traite au plus un tour à la fois. Il fournit un socket de contrôle dans le répertoire privé de la session. L’interface vérifie le processus correspondant. L’auxiliaire vérifie le tour et l’ID d’approbation actuel. L’interface récupère les détails des approbations à la demande auprès de l’auxiliaire en cours d’exécution. Rejouer un journal ne peut pas accorder une permission. Cette conception fait confiance aux programmes locaux qui s’exécutent sous le même compte système et ne peut pas isoler un processus malveillant qui tourne sous ce compte. Ne lancez que des programmes auxquels vous faites confiance.

Le fichier d’événements enregistre en clair les réponses de l’assistant, les marqueurs d’envoi, les ID, les types et les états des outils, les numéros de séquence des approbations, les identifiants de configuration signalés, les résumés d’utilisation et de plans, ainsi que les erreurs. Pour chaque appel d’outil, il enregistre aussi la ligne que le chat affiche, tronquée à 160 caractères : la commande, les chemins des fichiers ou le titre donné par l’agent. Une mise à jour ultérieure de l’appel peut ajouter une autre ligne. Ces lignes peuvent contenir des informations sensibles, telles qu’un mot de passe présent dans une commande. Le fichier omet la sortie des outils, le contenu des fichiers, les modifications, toutes les autres entrées des outils et le contenu des demandes d’approbation. Le répertoire de lancement est transmis séparément à la connexion. Seul l’onglet émetteur conserve les messages d’origine, dont les 32 derniers restent disponibles pour un nouvel affichage. Les réponses et les erreurs peuvent aussi contenir des informations sensibles. Si vous fermez la fenêtre et vous reconnectez, des indications de remplacement apparaissent pour les messages envoyés. L’auxiliaire [libère la place des anciens tours](#long-conversations-and-search) pendant que vous travaillez. S’il manque de place au cours d’un tour, vérifiez la dernière demande avant de démarrer une autre session. Fermer la session sur le service supprime le répertoire. L’agent gère son propre historique et ses identifiants.

Chaque message du protocole, sur une seule ligne, peut atteindre 8 Mio. Jusqu’à 16 demandes d’approbation peuvent être en attente simultanément. GladTerm désactive l’approbation lorsque la demande, telle que le chat l’affiche, compte plus de 44 000 caractères. La commande y figure deux fois : environ 20 000 de ses caractères y tiennent. Le démarrage expire après 90 secondes. Si l’agent n’accuse pas réception d’une demande d’arrêt sous 12 secondes, la connexion est fermée. Vérifiez l’état de votre projet avant de continuer.

GladTerm prend actuellement en charge ACP v1 via les flux standard, les conversations en texte brut, l’état des outils et les approbations uniques. La connexion interactive au compte via ACP, les images, le changement de modèle et les demandes de fichiers ou de terminaux au client ne sont pas disponibles. Le PTY est réservé au diagnostic et n’envoie jamais de messages. Si vous devez vous connecter ou résoudre un problème de dépendance locale manquante, utilisez le programme d’origine.

## ACP et le programme d’origine

Un [tour de conversation ACP](https://agentclientprotocol.com/protocol/v1/prompt-turn) appartient à une session explicite. Démarrer ACP depuis le bouton du chat crée une nouvelle session. Cela n’importe ni l’historique ni les demandes en attente de l’interface textuelle d’origine. Revenez à cet onglet pour tout message déjà en cours.

Pour un exécutable qui ne figure pas dans la liste intégrée, ajoutez son répertoire au PATH et passez les arguments du serveur après `--`. Par exemple, `gladterm run my-agent --acp -- serve --stdio` lance `my-agent serve --stdio`. Le processus doit communiquer via ACP sur l’entrée et la sortie standard.
