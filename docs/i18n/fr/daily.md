# GladTerm Daily sous Linux

Utilisez **GladTerm Daily** pour vos sessions de travail pendant que vous recompilez et testez
`./gladterm` sous le même compte. Daily est une copie locale d’une version de votre choix.
Il n’est mis à jour que lorsque vous le réinstallez.

## Installer et démarrer

À partir d’une [archive de préversion Linux](linux-release.md#install-a-preview-archive) vérifiée, exécutez `./scripts/install.sh --daily` depuis son répertoire extrait, puis `~/.local/bin/gladterm-daily`. Cela installe la préversion dans le profil Daily.

Pour une installation depuis le code source, compilez les deux composants à partir de la même copie de travail. Voir le
[guide de l’application de bureau](../native-ui/README.md) pour la chaîne d’outils et les dépendances.

```bash
cargo build --release --locked
./native-ui/build.sh
./scripts/install.sh --daily
~/.local/bin/gladterm-daily
```

Ouvrez **GladTerm Daily** pour retrouver votre dernière fenêtre.
Le premier lancement ouvre un terminal. Choisissez les [paramètres de démarrage](guide/configuration.md#startup) séparément pour chaque installation. Faites un clic droit sur le
lanceur et choisissez **New terminal window** pour un nouveau shell sans modifier la disposition enregistrée. Vous pouvez aussi
utiliser ces commandes si `~/.local/bin` figure dans votre `PATH`.

| Objectif | Daily | Copie de travail de développement |
|---|---|---|
| Retrouver la dernière fenêtre | `gladterm-daily` | `./gladterm` |
| Démarrer un shell | `gladterm-daily open` | `./gladterm open` |
| Vérifier les sessions | `gladterm-daily list` | `./gladterm list` |
| Ouvrir des fichiers dans l’éditeur | `gladterm-daily edit FILE...` | `./gladterm edit FILE...` |
| Se reconnecter à la session 1 | `gladterm-daily attach 1` | `./gladterm attach 1` |
| Trouver les fenêtres du bureau | `gladterm-daily cli list-windows` | `./gladterm cli list-windows` |

Le gestionnaire de fichiers répertorie **GladTerm Daily** comme programme distinct sous **Ouvrir avec**. Les fichiers que vous ouvrez avec lui apparaissent dans une fenêtre Daily.

Les numéros de session appartiennent à un service unique. Vérifiez la commande et la liste des sessions
avant de terminer une session. L’installation habituelle de `gladterm` partage le
profil de développement avec `./gladterm`. Dans les exemples d’aide, remplacez
`gladterm` par `gladterm-daily` lorsque vous voulez cibler Daily.

Pour distinguer une fenêtre Daily dans le sélecteur du bureau, exécutez
`gladterm-daily cli set-window-title "Daily"` dans son shell.

Pour connaître la version compilée utilisée par chaque profil, comparez `gladterm-daily --version` à
`./gladterm --version`. Les compilations issues d’une copie de travail Git incluent le commit. Les modifications
non validées ne sont pas signalées. Un service actif peut être plus ancien que les fichiers installés.

Dans un nouveau shell Bash ou Zsh local de Daily utilisant la configuration par défaut, saisissez `claude` ou `codex` sans argument. L’interface d’origine apparaît d’abord. Appuyez sur **F6** pour passer au chat dans le même volet. Appuyez de nouveau sur **F6** pour revenir à Terminal puis quittez l’agent normalement pour retrouver le même shell. Si l’agent se termine pendant que le chat est ouvert, la saisie est suspendue et votre brouillon reste dans l’onglet. Cliquez sur le terminal pour continuer.

Si **Nouveau Codex** affiche des réponses mises en forme mais que saisir `codex` affiche une copie du terminal dans le chat, exécutez `type codex` dans un nouveau shell par défaut. Le [raccourci du shell](agents.md#bash-and-zsh-shortcuts) devrait être une fonction. Après une mise à niveau, un ancien service peut encore lancer des shells sans raccourci. [Mettez le service à jour](#update-or-remove) lorsque vous êtes prêt à terminer vos sessions. Entre-temps, **Nouveau Codex** démarre une conversation gérée distincte.

Saisir `opencode` ouvre [sa TUI avec le chat](agents.md#opencode-in-chat). Pour les autres programmes ACP reconnus, faites un clic droit sur l’onglet et choisissez **Nouvelle conversation ACP** pour ouvrir une conversation distincte dans un nouvel onglet. Pour lancer ACP directement dans le shell courant, exécutez `gladterm-daily inline opencode --acp`. Choisissez **Quitter ACP** avec un brouillon vide lorsque l’agent est inactif.

Les alias et fonctions existants sont prioritaires pour Claude Code et Codex. Les options Codex prises en charge conservent le chat structuré. Les sous-commandes, les autres arguments, les tubes, les redirections et les commandes de lancement explicites ignorent l’intégration automatique. Daily laisse vos fichiers de démarrage personnels intacts. Les shells existants conservent leurs définitions actuelles. Pour les alias, l’usage direct de la CLI, la configuration manuelle et la désactivation, voir les [raccourcis Bash et Zsh](agents.md#bash-and-zsh-shortcuts).

## Ce qui reste séparé

| Fichiers Daily | Emplacement par défaut |
|---|---|
| Binaires et utilitaires auxiliaires | `~/.local/lib/gladterm-daily/` |
| Entrée de menu | `~/.local/share/applications/gladterm-daily.desktop` |
| Paramètres, raccourcis, hôtes, extensions, `startup.lua`, `window.lua` | `~/.config/gladterm-daily/` |
| Dernière disposition de fenêtre | `~/.local/state/gladterm-daily/last-window.json` |
| Dernières saisies de recherche | `~/.local/state/gladterm-daily/search.json` |
| Sockets de contrôle des sessions et du bureau | `$XDG_RUNTIME_DIR/gladterm-daily-<uid>/` |

L’entrée de menu et l’icône respectent `XDG_DATA_HOME`. La configuration et l’état respectent
les chemins absolus `XDG_CONFIG_HOME` et `XDG_STATE_HOME`. La racine d’exécution est par défaut
`/tmp` si `XDG_RUNTIME_DIR` n’est pas défini.

GladTerm choisit son profil à partir du répertoire de l’exécutable réel.
Ne modifiez pas le nom du répertoire installé. Daily démarre avec ses propres valeurs par défaut.
Pour réutiliser une personnalisation, copiez uniquement les fichiers de confiance dans son répertoire de configuration.
Utilisez `gladterm-daily` pour les [extensions](worker.md) et l’[automatisation](automation.md),
y compris Lua et MCP. Même dans un shell Daily, `./gladterm` dans la copie de travail
cible toujours le profil de développement. Pour l’automatisation entre profils, sélectionnez explicitement une
fenêtre avec `--window ID` issu de la liste des fenêtres du profil cible.

Les shells et programmes conservent votre répertoire personnel et votre environnement XDG habituels. Les deux profils
s’exécutent sous votre compte et peuvent accéder aux mêmes projets, à la configuration du shell et aux connexions de la CLI.
Les [substitutions de démarrage](startup.md) explicites s’appliquent toujours au service qui en hérite.
Un `--socket` explicite permet de choisir le service indépendamment du profil
de bureau. Pour l’[accès distant](remote.md), utilisez le socket réel sur l’hôte.
Pour trouver le chemin du socket de Daily, exécutez cette commande sur cet hôte dans l’environnement du service.

```bash
printf '%s/gladterm-daily-%s/control\n' "${XDG_RUNTIME_DIR:-/tmp}" "$(id -u)"
```

Pour un partage temporaire sur le réseau local, appuyez sur **Ctrl+Shift+H** dans Daily et suivez [Associer sans SSH](remote.md#pair-without-ssh). Pour un accès SSH répété, l’[application mobile complémentaire](../mobile/README.md) génère par défaut une commande restreinte
pour le profil standard. Pour associer un téléphone à Daily, remplacez seulement
l’exécutable dans cette commande par `~/.local/bin/gladterm-daily` sur l’hôte.
Conservez les restrictions, l’argument `mobile` et l’autorisation choisie. Vérifiez que
la connexion SSH utilise le même répertoire d’exécution que Daily.

## Mettre à jour ou retirer

Pour mettre à jour, répétez l’installation de Daily avec la nouvelle version. Conservez l’ancien répertoire extrait ou la copie de travail compilée pour un retour en arrière. Les fenêtres et sessions existantes
continuent d’exécuter leurs versions actuelles. Pour changer aussi de service, terminez votre travail,
fermez les sessions Daily dont vous n’avez plus besoin et quittez ses fenêtres. Vérifiez avec
`gladterm-daily list`, puis exécutez `gladterm-daily stop`. Le service refuse de s’arrêter
tant que des sessions existent. Le prochain lancement de `gladterm-daily` démarre la version installée.

Pour retirer la copie, arrêtez d’abord le service inactif, puis exécutez
`./scripts/install.sh --daily --uninstall`. Ceci retire les fichiers installés,
la commande, l’entrée de menu et l’icône. Les paramètres, les extensions, les dispositions et les processus actifs
restent intacts.

Pour revenir en arrière après le retrait, exécutez `./scripts/install.sh --daily` depuis le répertoire précédent conservé. Utilisez les chemins de configuration et d’état de Daily ci-dessus lorsque vous faites ou restaurez des sauvegardes.

Pour tester les deux versions ensemble sans toucher à vos propres sessions, exécutez
`native-ui/tests/run.sh native-ui/tests/daily_install.py` après compilation.
Le test utilise un répertoire personnel temporaire et un écran X privé.
