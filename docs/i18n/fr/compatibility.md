# Plateformes, mises à jour et compatibilité

Cette page indique les systèmes pris en charge par GladTerm, ce qu’une mise à jour modifie et les interfaces sur lesquelles les scripts et les extensions peuvent compter. Elle énumère aussi les [engagements à partir de la version 1.0.0](#promises-from-100-on), qui ne s’appliquent pas encore.

## Plateformes prises en charge

| Système | État |
|---|---|
| Linux x64 et ARM64, glibc 2.39 ou ultérieure, X11 ou Wayland | Plateforme principale. Voir les [paquets](linux-release.md#choose-a-package). |
| macOS 11 ou ultérieur, Intel et puces Apple | Préversion précoce, non notariée. Voir [macOS](macos.md). |
| Windows 11 x64 et ARM64 | Préversion précoce, non signée. Le programme d’installation accepte Windows 10 à partir de la version 1809, qui n’a pas été testée. Voir [Windows](windows.md). |

Une compilation depuis les sources sous Linux peut fonctionner avec une glibc plus ancienne ou en exiger une plus récente, selon la machine de compilation.

## Mises à jour

GladTerm n’installe jamais de mise à jour de lui-même. Une mise à jour remplace des fichiers. Les fenêtres ouvertes et le service qui héberge vos terminaux continuent d’exécuter l’ancienne version jusqu’à ce que vous les [redémarriez](guide/README.md#restart-after-an-update).

- **Service et fenêtre.** Utilisez la même version pour les deux, y compris sur les hôtes distants. Après une mise à jour, les versions peuvent différer quelque temps. Les programmes en cours continuent. Si le service est trop ancien pour vérifier les autorisations, la fenêtre refuse la plupart des commandes récentes. Les anciennes commandes `cli` et `lua` continuent de fonctionner. Une vérification nouvelle dans l’une d’elles ne s’applique qu’une fois les deux à jour. `gladterm update status` compare les versions.
- **Paramètres.** Une version plus récente lit les paramètres d’une version plus ancienne. Le retour en arrière n’est pas garanti. À partir de 1.0.0-alpha.1, une version plus ancienne ouvre quand même une fenêtre avec des paramètres plus récents, utilise ses valeurs par défaut pour ceux qu’elle ne connaît pas et les conserve dans le fichier. En revanche, une [règle pour les agents](guide/configuration.md#cli-permissions) dont la valeur est inconnue entraîne un refus. Les versions antérieures [ont besoin d’une copie de l’ancien fichier](linux-release.md#remove-or-roll-back).
- **Correctifs.** Il n’y a pas encore de branche pour les anciennes versions : un correctif arrive donc avec la version suivante.

## Ce qui a une version

| Interface | Version | Noms inconnus |
|---|---|---|
| Ligne de commande, `gladterm GROUP COMMAND` | Aucune. `gladterm --version` affiche la version publiée. | Une commande ou une option inconnue échoue avec le code 6. |
| `--json` | Aucune | De nouveaux champs peuvent apparaître à tout moment. Ignorez ceux que vous ne connaissez pas. |
| `settings.json` | Aucune. `gladterm settings schema` affiche le schéma de la version installée. | Signalés au démarrage, remplacés par les valeurs par défaut et conservés dans le fichier. Les valeurs inconnues des règles pour les agents entraînent un refus. |
| `keys.json` | Aucune | Une action inconnue est signalée, ignorée et conservée. |
| `tui.json`, `acp.json`, `hosts.json` | Aucune | Erreur |
| Thèmes de couleurs, `.gladtheme.json` | `version` 1 | Une autre version ou un champ inconnu est une erreur. |
| Dispositions enregistrées | Aucune | Non destinées à d’autres programmes |
| Extensions en dossier, `plugin.toml` | `api = 0`, [expérimental](worker.md#plugins-in-folders-experimental) | Une autre version ou un champ inconnu est une erreur. |
| Points d’entrée du Chat, adaptateurs de Chat, vues de panneau fixe, `startup.lua`, `window.lua` | Aucune | Voir le [guide des extensions](extensions/README.md). |
| [MCP](mcp.md) | Les versions datées de la norme MCP | `initialize` répond à une version inconnue par 2025-11-25. Une requête qui indique sa propre version est refusée, sauf si c’est 2026-07-28. |
| Protocole entre la fenêtre, la ligne de commande et le service | Aucune | Les requêtes inconnues sont refusées. Le service ignore les champs inconnus, sauf dans `command` et `authorize`, où il les refuse. Une fenêtre les refuse, sauf dans `list`. |

Le protocole du socket est interne. Utilisez la ligne de commande, Lua ou MCP au lieu de communiquer avec le socket.

## Pour les scripts

- Utilisez `--json` et vérifiez le [code de sortie](cli.md#exit-codes). Le texte destiné aux personnes peut changer à chaque version, tout comme le texte des erreurs. Le `code` d’une erreur JSON est conçu pour les scripts.
- Le code de sortie 4 signifie que la commande a peut-être été exécutée. Vérifiez avant de la répéter.
- `gladterm wait`, `cli`, `lua` et `actions` sont antérieures aux autres commandes et ont [leurs propres codes de sortie](cli.md#exit-codes).
- Les commandes ne s’emparent pas du clavier, sauf si vous ajoutez `--focus` ou si c’est leur but, comme pour `tab focus`.

## Pendant l’alpha et la bêta

Les commandes, les options, les champs JSON, les paramètres et les interfaces d’extension peuvent encore changer. Des tests évitent que cela arrive par accident. Ils comparent le code source aux [noms de la version 1.0.0-alpha.1](../control/src/commands/published.txt) et échouent si l’un des éléments suivants disparaît :

- une commande, une option, un choix que la [référence des commandes](commands.md) énumère après « One of », un champ JSON de ses tableaux ou un code de sortie
- un paramètre, son type ou l’un de ses choix
- un [identifiant d’action](actions.md), sauf si l’ancien fonctionne toujours dans `keys.json` et les scripts

Les tests ne détectent pas un changement de sens et ne couvrent ni les fonctions Lua, ni les extensions, ni les anciennes commandes `wait`, `cli` et `lua`. Les champs à l’intérieur d’une liste JSON et les valeurs des champs JSON ne sont pas couverts non plus.

## Engagements à partir de la version 1.0.0

Ces engagements commencent avec la première version stable. D’ici là, la section précédente s’applique.

1. **Stable :** les commandes de la [référence des commandes](commands.md) avec leurs options, codes de sortie et champs JSON, les identifiants d’action, `settings.json`, `keys.json`, `tui.json`, `acp.json`, `hosts.json`, les thèmes en `version` 1 et les fonctions documentées pour `startup.lua`, `window.lua` et les adaptateurs de Chat. Au sein de la série 1.x, les versions y ajoutent des éléments. Elles n’en suppriment ni n’en modifient aucun.
2. **Non stable :** le texte destiné aux personnes, les dispositions enregistrées, le protocole du socket et tout ce qui est marqué expérimental, comme les extensions avec `api = 0`.
3. **Remplacement d’un nom :** l’ancien nom fonctionne pendant le reste de la série 1.x, et les notes de version indiquent le nouveau.
4. **Paramètres :** chaque version 1.x lit les fichiers de toutes les versions 1.x précédentes.
5. **Service et fenêtre :** la fenêtre d’une version 1.x fonctionne avec le service d’une autre pour tout ce que les deux connaissent.
6. **Correctifs :** la dernière version 1.x reçoit les correctifs, y compris de sécurité.
