# Lancer d’autres agents ACP

Pour le [volet de terminal actuel](agents.md#bash-and-zsh-shortcuts), utilisez `gladterm inline` à la place de `gladterm run` dans ces exemples. Exécuter une CLI ACP d’origine dans le terminal laisse sa TUI ouverte. Faites un clic droit sur son onglet et choisissez **Nouvelle conversation ACP** pour démarrer une conversation distincte dans un nouvel onglet.

Survolez **+** dans une fenêtre locale de l’application de bureau. À chaque ouverture, le lanceur vérifie les programmes installés, dont Claude Code, Codex et OpenCode. Seuls les fichiers exécutables apparaissent. Sélectionnez une destination, puis cliquez sur l’agent. Un agent dont [GladTerm reconnaît le programme de terminal](agents.md#launch-from-the-desktop) y démarre. Faites un clic droit dessus et choisissez l’entrée qui se termine par **ACP** pour le chat via ACP. Les agents qui possèdent seulement une commande ACP ouvrent immédiatement le chat. Survolez l’agent pour vérifier ce que lance un clic. Le menu vérifie les chemins des exécutables sans lancer les agents ni vous connecter. Il ignore le programme intermédiaire d’installation de Copilot dans VS Code. Le seul nom d’un exécutable ne suffit pas à établir la compatibilité.

GladTerm vérifie les répertoires absolus du PATH de l’application de bureau, puis `~/.local/bin`, puis l’installation Node.js par défaut de NVM sous `$NVM_DIR` ou `~/.nvm`. Les valeurs par défaut numériques comme `24`, `24.21` et `v24.21.0` sélectionnent l’installation correspondante la plus récente. Les alias `node` et `stable` sélectionnent la version installée la plus récente. Pour les autres alias, démarrez GladTerm depuis un shell dont le PATH contient la version souhaitée. La recherche se poursuit dans `~/.cargo/bin`, `~/.bun/bin`, `~/.local/share/pnpm` et `~/.npm-global/bin`. OpenCode, Kimi Code et Grok vérifient également leurs répertoires respectifs `~/.opencode/bin`, `~/.kimi-code/bin` et `~/.grok/bin`. Un lancement depuis le menu passe le chemin absolu du programme au service, de sorte qu’un lanceur npm comme `codebuddy --acp` puisse utiliser sa propre installation Node.js.

Les [préréglages de bureau](../native-ui/src/tabs/launcher/acp.rs) couvrent 46 noms d’exécutables distincts, en regroupant les entrées en double du registre pour Kimi et OpenCode. Google Antigravity utilise la [commande officielle `agy acp`](https://antigravity.google/docs/cli/acp/). Antigravity et OpenCode apparaissent dans cet ordre en fin de première ligne lorsqu’ils sont installés. Survolez OpenCode pour voir `OpenCode TUI    opencode`. Un clic démarre ce programme de terminal. **OpenCode ACP** dans le menu contextuel exécute `opencode acp`. Claude Agent et Codex ACP nécessitent leurs adaptateurs distincts. Si Claude Code ou Codex est aussi installé, retrouvez-les dans le menu contextuel de son icône. Les raccourcis habituels de Claude Code et Codex continuent à exécuter les TUI natives. Si vous installez un programme dans un répertoire déjà présent dans PATH, rouvrez le lanceur. Si vous changez PATH, redémarrez l’application de bureau depuis cet environnement. Les alias et fonctions du shell sont propres au shell. Utilisez la ligne de commande pour un exécutable personnalisé ou des arguments différents.

Installez d’abord un agent de confiance et connectez-vous en suivant ses propres instructions. Dans un répertoire de projet, démarrez une nouvelle conversation avec l’exécutable installé. Placez ses arguments ACP après le deuxième séparateur `--`.

```sh
gladterm run freehand --acp -- acp
gladterm run kimi --acp -- acp
gladterm run qodercli --acp -- --acp
gladterm run gemini --acp -- --acp
gladterm run qwen --acp -- --acp --experimental-skills
```

Pour OpenCode, Claude Agent et Codex, utilisez les [commandes intégrées](agents.md#two-way-acp). Ces trois agents disposent de tests d’intégration. On ne peut pas transférer une TUI active dans une nouvelle session ACP en lançant un autre programme.

[Freehand 0.1.4 ou ultérieur](https://github.com/microsoft/FreeHand/blob/main/docs/acp.md) utilise `freehand acp`. Connectez-vous d’abord avec `freehand login`. Freehand peut exécuter des commandes locales sans demander d’autorisation via ACP. Utilisez-le uniquement dans un environnement de confiance. Pour isoler un projet, utilisez un conteneur ou une machine virtuelle.

## Lanceurs ACP personnalisés

Ouvrez **Paramètres → Agents** et choisissez **ACP**, ou appuyez sur **Ctrl+,**, **Ctrl+4** puis **Alt+2**. La liste commence par les agents installés. Les préréglages des autres programmes figurent sous **Non installés**. L’interrupteur d’un agent [le masque dans le menu **+**](agents.md#choose-and-change-agents). Utilisez **Créer** pour une autre commande ou sélectionnez un préréglage pour remplacer sa commande et son identité visuelle. Ne configurez que des programmes de confiance. Vérifier un adaptateur exécute l’exécutable sélectionné avec les permissions de votre compte.

| Champ | Exemple | Comportement |
|---|---|---|
| ID | `my-agent` | Utilisez le nom de commande de la CLI au premier plan pour obtenir l’action Chat dans Terminal. Un nouvel ID vide utilise le nom de fichier de l’exécutable, sans l’extension sous Windows. L’ID d’un préréglage ne peut pas être modifié. |
| Nom | `My Agent` | Apparaît dans le menu Nouveau, l’onglet et le chat. |
| Chemin du fichier | `/opt/My Agent/bin/my-agent` | Saisissez le nom de l’exécutable ou son chemin absolu sans guillemets. |
| argv | `serve --stdio --profile 'Local work'` | Utilisez des guillemets pour les arguments qui contiennent des espaces. Sous Windows, une barre oblique inverse est un caractère ordinaire, sauf juste avant un guillemet double. Aucun shell n’est invoqué. Les variables, motifs glob et tubes sont littéraux. Utilisez la configuration d’authentification de l’agent. Les arguments apparaissent dans les infobulles et s’enregistrent en texte clair. |
| SVG | `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><circle cx="8" cy="8" r="7" fill="teal"/></svg>` | Collez éventuellement un dessin vectoriel de 256 KiB au maximum. Vérifiez l’aperçu. Les fichiers externes et les images matricielles intégrées sont désactivés. |

**Vérifier l’adaptateur** ou **Ctrl+Enter** demande seulement l’initialisation ACP v1, avec un délai de 90 secondes. Cette action ne crée pas de session et n’envoie pas de message. Une réponse positive ne vérifie ni que vous êtes connecté à votre compte ni que vous avez accès au modèle. **Enregistrer** ou **Ctrl+S** rend le lanceur disponible dans toutes les fenêtres. **Abandonner** rejette les modifications non enregistrées du formulaire. **Esc** ferme les paramètres une fois que vous avez enregistré ou abandonné vos modifications. Survolez **+** et cliquez sur le logo pour démarrer une nouvelle conversation. Si l’agent possède aussi un programme de terminal, faites un clic droit sur le logo et sélectionnez l’entrée qui se termine par **ACP**. Une substitution ne modifie que la commande ACP. L’onglet **TUI** contient le programme de terminal.

Sélectionnez une entrée enregistrée et utilisez **Réinitialiser** pour restaurer un lanceur intégré, qui reste activé ou désactivé, ou **Retirer** pour supprimer un lanceur personnalisé. Confirmez la modification. Les processus existants gardent leurs arguments de lancement. Seuls les champs qui diffèrent du préréglage sont enregistrés dans `acp.json` dans le [répertoire de configuration du profil](guide/configuration.md). Les lancements explicites en ligne de commande utilisent leurs propres arguments.

## Trouver un point d’entrée

Ces candidats proviennent du [registre ACP](https://github.com/agentclientprotocol/registry) et de ses [métadonnées de distribution](https://cdn.agentclientprotocol.com/registry/v1/latest/registry.json) au 16 décembre 2026. Les entrées comprennent des adaptateurs communautaires et des identifiants historiques. La présence dans cette liste n’établit ni la compatibilité, ni l’approbation par l’éditeur, ni les droits de redistribution d’un logo.

Les noms d’agents mènent aux illustrations du registre pour faciliter leur identification. Le [registre exige des icônes monochromes](https://github.com/agentclientprotocol/registry/blob/main/CONTRIBUTING.md). Toutes les versions utilisent les mêmes [marques en couleur fournies](../NOTICE.md#product-names-trademarks-and-fair-use) lorsqu’elles sont disponibles, dans le menu Nouveau, les onglets et le chat. Certaines entrées utilisent un logo de famille de produits, notamment Kimi pour Kimi Code, Snowflake pour Cortex Code et LangChain pour DeepAgents. Le tableau montre les noms des exécutables Linux x86-64 lorsqu’ils sont disponibles, sinon les noms de paquets. Pour un paquet, recherchez la commande installée dans sa documentation. Les noms de paquets et identifiants de registre ne sont pas nécessairement des commandes. Vérifiez l’aide de votre version avant d’utiliser ces arguments. Si aucun argument n’est indiqué, omettez le séparateur. GladTerm attend un serveur ACP v1 sur l’entrée et la sortie standard. Un serveur peut omettre les données de modèle, d’usage ou de tâches.

| Agent | ID dans le registre | Exécutable ou paquet | Arguments |
|---|---|---|---|
| [Amp](https://cdn.agentclientprotocol.com/registry/v1/latest/amp-acp.svg) | `amp-acp` | `amp-acp` | — |
| [Antigravity](https://cdn.agentclientprotocol.com/registry/v1/latest/antigravity-acp.svg) | `antigravity-acp` | `agy` | `acp --process-per-session` |
| [DeepSeek Harness](https://github.com/deepseek-ai/deepseek-harness/blob/master/docs/cli-help.md) | Préréglage local | `dsh` | `--profile acp` |
| [Auggie CLI](https://cdn.agentclientprotocol.com/registry/v1/latest/auggie.svg) | `auggie` | `@augmentcode/auggie` (paquet) | `--acp` |
| [Autohand Code](https://cdn.agentclientprotocol.com/registry/v1/latest/autohand.svg) | `autohand` | `autohand` | `--acp` |
| [Bob](https://cdn.agentclientprotocol.com/registry/v1/latest/bob.svg) | `bob` | `@ibm/bob` (paquet) | `acp` |
| [Claude Agent](https://cdn.agentclientprotocol.com/registry/v1/latest/claude-acp.svg) | `claude-acp` | `claude-agent-acp` | — |
| [Cline](https://cdn.agentclientprotocol.com/registry/v1/latest/cline.svg) | `cline` | `cline` (paquet) | `--acp` |
| [CodeBuddy Code](https://cdn.agentclientprotocol.com/registry/v1/latest/codebuddy-code.svg) | `codebuddy-code` | `@tencent-ai/codebuddy-code` (paquet) | `--acp` |
| [Codex](https://cdn.agentclientprotocol.com/registry/v1/latest/codex-acp.svg) | `codex-acp` | `@agentclientprotocol/codex-acp` (paquet) | — |
| [Cortex Code](https://cdn.agentclientprotocol.com/registry/v1/latest/cortex-code.svg) | `cortex-code` | `cortex` | `acp serve` |
| [Corust Agent](https://cdn.agentclientprotocol.com/registry/v1/latest/corust-agent.svg) | `corust-agent` | `corust-agent-acp` | — |
| [crow-cli](https://cdn.agentclientprotocol.com/registry/v1/latest/crow-cli.svg) | `crow-cli` | `crow-cli` | `acp` |
| [Cursor](https://cdn.agentclientprotocol.com/registry/v1/latest/cursor.svg) | `cursor` | `cursor-agent` | `acp` |
| [DeepAgents](https://cdn.agentclientprotocol.com/registry/v1/latest/deepagents.svg) | `deepagents` | `deepagents-acp` (paquet) | — |
| [Devin](https://cdn.agentclientprotocol.com/registry/v1/latest/devin.svg) | `devin` | `devin` | `acp` |
| [DimCode](https://cdn.agentclientprotocol.com/registry/v1/latest/dimcode.svg) | `dimcode` | `dimcode` (paquet) | `acp` |
| [Dirac](https://cdn.agentclientprotocol.com/registry/v1/latest/dirac.svg) | `dirac` | `dirac-cli` (paquet) | `--acp` |
| [Factory Droid](https://cdn.agentclientprotocol.com/registry/v1/latest/factory-droid.svg) | `factory-droid` | `droid` (paquet) | `exec --output-format acp-daemon` |
| [fast-agent](https://cdn.agentclientprotocol.com/registry/v1/latest/fast-agent.svg) | `fast-agent` | `fast-agent-acp` (paquet) | `-x` |
| [Freehand](https://github.com/microsoft/FreeHand/blob/main/docs/acp.md) | Préréglage local | `freehand` | `acp` |
| [Gemini CLI](https://cdn.agentclientprotocol.com/registry/v1/latest/gemini.svg) | `gemini` | `@google/gemini-cli` (paquet) | `--acp` |
| [GitHub Copilot](https://cdn.agentclientprotocol.com/registry/v1/latest/github-copilot-cli.svg) | `github-copilot-cli` | `@github/copilot` (paquet) | `--acp` |
| [GitLab Duo](https://cdn.agentclientprotocol.com/registry/v1/latest/gitlab-duo.svg) | `gitlab-duo` | `duo-linux-x64` | `acp` |
| [GLM Agent](https://cdn.agentclientprotocol.com/registry/v1/latest/glm-acp-agent.svg) | `glm-acp-agent` | `glm-acp-agent` (paquet) | — |
| [goose](https://cdn.agentclientprotocol.com/registry/v1/latest/goose.svg) | `goose` | `goose` | `acp` |
| [Grok Build](https://cdn.agentclientprotocol.com/registry/v1/latest/grok-build.svg) | `grok-build` | `@xai-official/grok` (paquet) | `agent stdio` |
| [Harn](https://cdn.agentclientprotocol.com/registry/v1/latest/harn.svg) | `harn` | `harn` | `serve acp` |
| [Junie](https://cdn.agentclientprotocol.com/registry/v1/latest/junie.svg) | `junie` | `junie` | `--acp=true` |
| [Kilo](https://cdn.agentclientprotocol.com/registry/v1/latest/kilo.svg) | `kilo` | `kilo` | `acp` |
| [Kimchi](https://cdn.agentclientprotocol.com/registry/v1/latest/kimchi.svg) | `kimchi` | `kimchi` | `--mode acp` |
| [Kimi CLI (ancienne version)](https://cdn.agentclientprotocol.com/registry/v1/latest/kimi.svg) | `kimi` | `kimi` | `acp` |
| [Kimi Code](https://cdn.agentclientprotocol.com/registry/v1/latest/kimi-code.svg) | `kimi-code` | `@moonshot-ai/kimi-code` (paquet) | `acp` |
| [Kiro CLI](https://cdn.agentclientprotocol.com/registry/v1/latest/kiro.svg) | `kiro` | `kiro-cli` | `acp` |
| [MiniMax Code](https://cdn.agentclientprotocol.com/registry/v1/latest/minimax-code.svg) | `minimax-code` | `@minimax-ai/code-acp` (paquet) | `acp` |
| [Minion Code](https://cdn.agentclientprotocol.com/registry/v1/latest/minion-code.svg) | `minion-code` | `minion-code` (paquet) | `acp` |
| [Mistral Vibe](https://cdn.agentclientprotocol.com/registry/v1/latest/mistral-vibe.svg) | `mistral-vibe` | `vibe-acp` | — |
| [Muse Code](https://cdn.agentclientprotocol.com/registry/v1/latest/muse-code.svg) | `muse-code` | `muse` | `acp` |
| [Nova](https://cdn.agentclientprotocol.com/registry/v1/latest/nova.svg) | `nova` | `@compass-ai/nova` (paquet) | `acp` |
| [OpenCode](https://cdn.agentclientprotocol.com/registry/v1/latest/opencode.svg) | `opencode` | `opencode` | `acp` |
| [OpenCode (ancien ID)](https://cdn.agentclientprotocol.com/registry/v1/latest/opencode-v2.svg) | `opencode-v2` | `opencode` | `acp` |
| [pi ACP](https://cdn.agentclientprotocol.com/registry/v1/latest/pi-acp.svg) | `pi-acp` | `pi-acp` (paquet) | — |
| [Poolside](https://cdn.agentclientprotocol.com/registry/v1/latest/poolside.svg) | `poolside` | `pool-linux-amd64` | `acp` |
| [Qoder CLI](https://cdn.agentclientprotocol.com/registry/v1/latest/qoder.svg) | `qoder` | `@qoder-ai/qodercli` (paquet) | `--acp` |
| [Qwen Code](https://cdn.agentclientprotocol.com/registry/v1/latest/qwen-code.svg) | `qwen-code` | `@qwen-code/qwen-code` (paquet) | `--acp --experimental-skills` |
| [siGit Code](https://cdn.agentclientprotocol.com/registry/v1/latest/sigit.svg) | `sigit` | `sigit-linux-amd64` | — |
| [Stakpak](https://cdn.agentclientprotocol.com/registry/v1/latest/stakpak.svg) | `stakpak` | `stakpak` | `acp` |
| [VT Code](https://cdn.agentclientprotocol.com/registry/v1/latest/vtcode.svg) | `vtcode` | `vtcode` | `acp` |
