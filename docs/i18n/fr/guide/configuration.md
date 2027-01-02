# Préférences

[Guide](README.md) · [Référence des actions](../actions.md) · [Guide des extensions](../extensions/README.md)

La configuration se trouve dans `~/.config/gladterm/`. Un chemin absolu dans `XDG_CONFIG_HOME` remplace ce chemin par `$XDG_CONFIG_HOME/gladterm/`. Sous Windows, le dossier est `%APPDATA%\gladterm\`. L’apparence, les raccourcis clavier, les profils d’hôtes et les adaptateurs de chat appartiennent à l’ordinateur sur lequel s’affiche GladTerm. Le script de démarrage appartient à la machine qui exécute le service de terminal.

| Page de paramètres | Stockage local |
| --- | --- |
| Apparence, Polices et disposition, Terminal, Langue, Outils et notifications, Autorisations de la ligne de commande, À propos et mises à jour | `settings.json` |
| Palettes de couleurs personnalisées | `themes/*.gladtheme.json`, `themes/custom-*.json` |
| Thèmes d’icônes de fichiers importés | `icons/*.gladicons` |
| Raccourcis clavier | `keys.json` |
| Hôtes | `hosts.json` |
| Agents, onglet TUI | `tui.json` |
| Agents, onglet ACP | `acp.json` |
| Extensions | `plugins/` |

Le bouton de code ouvre le JSON de la page actuelle. Dans Raccourcis clavier, Hôtes et Agents, **Ctrl+S** valide et enregistre ce fichier, puis revient au formulaire. **Esc** abandonne les modifications du JSON. Enregistrez-les ou annulez-les avant de changer de page ou de fermer les paramètres. Le bouton de dossier de la page Extensions ouvre les adaptateurs installés dans votre gestionnaire de fichiers. La page comporte aussi un interrupteur pour chaque [extension en dossier](../worker.md#plugins-in-folders-experimental). Une nouvelle extension est désactivée. `enabled_plugins` dans `settings.json` énumère les dossiers activés. `plugin_parts` contient votre choix d’extension pour une [partie de la fenêtre](../worker.md#replace-a-part-of-the-window).

La dernière disposition de fenêtre est conservée à part dans `~/.local/state/gladterm/last-window.json` ou sous `XDG_STATE_HOME`. Sous Windows, cherchez dans `%LOCALAPPDATA%\gladterm\`. Le [guide des espaces de travail](workspace.md) explique ce qui se rouvre. Les [dernières saisies de la fenêtre de recherche](terminal.md#what-search-remembers) se trouvent dans `search.json`, dans le même dossier.

### Modifications effectuées par d’autres programmes

Lorsqu’un éditeur, un agent ou un script modifie `settings.json`, `keys.json`, `tui.json`, `acp.json` ou un thème de couleurs que vous utilisez, toutes les fenêtres ouvertes appliquent aussitôt cette modification. GladTerm lit `hosts.json` chaque fois qu’il a besoin des hôtes. Les options de la section [Démarrage](#startup) ne prennent toujours effet qu’au prochain lancement. Le service lit les [règles relatives aux agents](#cli-permissions) dans le fichier à chaque commande.

Si le fichier contient une erreur, les fenêtres conservent les valeurs utilisées et l’une d’elles indique le fichier et l’emplacement de l’erreur. Lorsqu’un thème est absent ou défectueux, les couleurs ne changent pas. GladTerm n’écrase jamais un fichier `settings.json` ou `keys.json` qu’il ne parvient pas à lire. Seules les commandes **Tout réinitialiser** et **Réinitialiser tous les raccourcis** le remplacent. Si une version plus récente de GladTerm a écrit `settings.json`, une version plus ancienne s’ouvre quand même, à partir de la version 1.0.0-alpha.1. Elle utilise les valeurs par défaut pour les entrées inconnues, les signale à son démarrage et les conserve dans le fichier lors de l’enregistrement. Si elle n’arrive pas du tout à lire le fichier au démarrage, elle s’ouvre avec les valeurs par défaut et en indique la raison. Tant que vous n’avez pas corrigé le fichier, elle ne vérifie pas les mises à jour et ne relance pas les agents. La suppression d’un fichier n’a d’effet qu’au prochain démarrage.

Les fichiers peuvent être des liens. Sous Linux, une modification du fichier cible s’applique elle aussi immédiatement. Sous macOS et Windows, elle s’applique au prochain changement dans le dossier des paramètres.

Une fenêtre de paramètres ouverte prend en compte la modification et conserve vos autres modifications non enregistrées. Si vous avez modifié le même paramètre dans cette fenêtre, votre modification reste en place, un message signale le changement du fichier et **Enregistrer** ne l’écrase pas. Copiez ce dont vous avez besoin et rouvrez les paramètres. Sur les pages Agents et Hôtes, enregistrez ou abandonnez vos modifications avant d’enregistrer une autre page ou de fermer les paramètres. Si l’agent a changé sur le disque, copiez vos modifications et rouvrez le formulaire avant d’enregistrer.

## Laisser un agent modifier GladTerm

Demandez à Claude Code ou à Codex dans un terminal GladTerm, par exemple « agrandis la police du terminal » ou « écris-moi un script de démarrage ». [Apprenez à l’agent](../cli.md#teach-an-agent) les commandes une fois pour toutes, ou demandez-lui d’exécuter `gladterm guide`.

- `gladterm guide TOPIC` affiche le guide de la version installée, sans fenêtre ni réseau. Les sujets comprennent notamment `settings`, `shortcuts`, `themes`, `lua` et `plugins`.
- `gladterm settings set font_size=16` vérifie la valeur et l’enregistre. GladTerm [vous demande d’abord votre accord](#cli-permissions). Un agent qui modifie les fichiers avec ses propres outils suit en revanche ses propres autorisations.
- `gladterm settings export FILE` enregistre les paramètres actuels, [à quelques exceptions près](../cli.md#settings-shortcuts-and-themes). Revenez en arrière avec `gladterm settings import FILE` ou `gladterm settings reset font_size`.
- `gladterm settings schema` et `gladterm shortcut schema` affichent un schéma JSON Schema pour `settings.json` et `keys.json`. Si votre éditeur a besoin d’une entrée `"$schema"` dans ces fichiers, GladTerm la conserve.

Lorsqu’il crée le dossier des paramètres, GladTerm y ajoute deux petits fichiers `AGENTS.md` et `CLAUDE.md` qui indiquent ces commandes aux agents. Vous pouvez les modifier ou les supprimer. GladTerm ne les réécrit pas.

## Démarrage

Ouvrez **Paramètres → Terminal → Démarrage** (**Ctrl+,** puis **Ctrl+3**). Enregistrez vos modifications avec **Ctrl+S**.

| Option | Par défaut | Clé dans `settings.json` |
| --- | --- | --- |
| Restaurer la disposition précédente | Activé | `restore_layout` |
| Reprendre les conversations des agents | Activé | `resume_agents` |
| Restaurer les autres fenêtres | Désactivé | `restore_windows` |
| Mémoriser la taille et la position de la fenêtre | Activé | `remember_window` |
| Afficher Sessions et Fichiers par défaut | Désactivé | `default_sidebar` |

Par défaut, le premier lancement ouvre un terminal. Activez la barre latérale pour ajouter Fichiers et Sessions à gauche lors d’un nouveau démarrage, avec Fichiers sélectionné. Une [disposition restaurée](workspace.md#restore-a-window) est prioritaire. La position et les dimensions enregistrées de la fenêtre comprennent aussi son état maximisé. Sous Wayland, le compositeur choisit la position.

**Reprendre les conversations des agents** fonctionne lorsque **Restaurer la disposition précédente** est activé. Après le redémarrage du service ou de l’ordinateur, les volets d’agents enregistrés [reprennent leurs conversations](../agents.md#continuing-after-a-restart) lorsque vous les affichez.

Désactivez la restauration de la disposition pour repartir de zéro à chaque lancement. Vous pouvez tout de même mémoriser la taille de fenêtre. Avec les deux options de restauration désactivées, fermer la fenêtre principale supprime l’état enregistré. Avec **Restaurer la disposition précédente** et **Restaurer les autres fenêtres** activés, la fenêtre principale enregistre aussi les autres fenêtres locales encore ouvertes dans le même processus. Fermez une fenêtre supplémentaire avant la fenêtre principale pour ne pas l’inclure. Un processus distinct créé avec `gladterm open` ou **New terminal window** ne fait pas entrer ses fenêtres dans la disposition enregistrée.

**Réinitialiser la disposition** demande confirmation, puis rétablit immédiatement un terminal et, si elle est activée, la barre latérale dans la fenêtre actuelle. Si possible, le terminal actif est conservé. Les autres sessions continuent de s’exécuter et peuvent être rouvertes depuis **Sessions**. Enregistrez d’abord les modifications de l’éditeur et les brouillons des autres onglets. La réinitialisation de la disposition ne modifie pas vos préférences.

## Fermeture

Dans **Paramètres → Terminal → Fermeture**, choisissez séparément le comportement **À la fermeture d’un onglet ou d’un volet** et **À la fermeture d’une fenêtre**. Initialement, les deux options sont définies sur **Toujours demander**. Dans la boîte de dialogue, **Entrée** laisse les sessions actives et **Esc** annule. **Mémoriser mon choix** enregistre uniquement cette décision pour les prochaines fermetures du même type.

| Paramètre | Clé JSON | Valeurs |
| --- | --- | --- |
| À la fermeture d’un onglet ou d’un volet | `close_tab` | `"ask"`, `"keep"`, `"end"` |
| À la fermeture d’une fenêtre | `close_window` | `"ask"`, `"keep"`, `"end"` |
| Confirmer avant de terminer automatiquement les sessions | `confirm_running` | `true` (par défaut), `false` |

**Laisser les sessions actives** détache les vues concernées. Reconnectez-vous depuis le [volet Sessions](workspace.md#reattach-and-restore). **Terminer les sessions** arrête les programmes et efface pour tout le monde l’historique de leurs terminaux. Fermer un onglet ou un volet ne concerne que les sessions actives qu’il contrôle. Sélectionnez **Afficher les sessions** ou utilisez le raccourci de Sessions (normalement **Ctrl+Shift+O**) pour annuler la fermeture et examiner la liste.

Quand vous fermez le dernier espace de travail local, même si la fenêtre est vide, la boîte de dialogue répertorie aussi les sessions locales actives sans onglet. Si les deux groupes sont affichés, décochez **Terminer aussi les sessions sans onglet** pour ne terminer que celles de la fenêtre. Le nombre sur le bouton rouge se met à jour. Si vous avez mémorisé **Laisser les sessions actives**, aucune question n’est posée. Si vous avez mémorisé **Terminer les sessions**, une confirmation reste nécessaire avant de terminer les sessions sans onglet. Ce choix n’inclut jamais les sessions déjà terminées, les onglets en lecture seule, les sessions contrôlées ailleurs ni les sessions détachées sur un socket transféré.

Avec **Toujours demander**, la boîte de dialogue de fermeture répertorie les sessions dans lesquelles des programmes sont peut-être encore actifs. Le bouton rouge termine immédiatement toutes les sessions concernées. Par exemple, **Terminer 5 sessions** termine les cinq, même si l’avertissement n’en mentionne que deux. Enregistrez d’abord votre travail.

Le service vérifie si le shell interactif est inactif et recherche les processus enfants, y compris les tâches d’arrière-plan. La liste montre le programme de premier plan, qui peut être le shell dans le cas d’une tâche d’arrière-plan. **État inconnu** signifie que le service n’a pas pu identifier le programme.

Avec **Terminer les sessions** comme valeur par défaut, GladTerm demande une fois confirmation, avec **Annuler** sélectionné, si une des sessions concernées est peut-être encore occupée. Les shells dont l’inactivité a été confirmée se ferment sans question. Sans [marques de ses commandes](../startup.md#marks-of-prompts-and-commands), un shell sous Linux ou macOS compte aussi comme inactif pendant qu’il attend lui-même une saisie, par exemple avec `read`. Désactiver **Confirmer avant de terminer automatiquement les sessions** supprime cette protection pour les fermetures automatiques.

## Notifications

| Paramètre | Clé JSON | Valeurs |
| --- | --- | --- |
| Notifications contextuelles | `popup_notifications` | `true` (par défaut), `false` |
| Afficher les demandes des agents sur le bureau | `notification_request` | `false` (par défaut), `true` |
| Son | `notification_sound` | `"marimba"` (par défaut), `"chime"`, `"drop"`, `"glass"`, `"pluck"`, `"off"` ou le chemin absolu d’un fichier WAV, MP3, OGG, FLAC ou AIFF |
| Nombre sur l’icône de l’application | `notification_badge` | `true` (par défaut), `false`. N’a d’effet que sous Linux. |

Voir [Notifications de bureau et son](workspace.md#desktop-notifications-and-sound) pour leur description. La commande `python3 scripts/notification_sounds.py` crée les sons intégrés.

## Autorisations de la ligne de commande

**Paramètres → Autorisations de la ligne de commande** détermine ce que les agents reconnus ont le droit de faire avec la [ligne de commande](../cli.md#permissions-of-agents). Vos propres commandes ne sont pas concernées, si ce n’est que personne ne peut saisir de texte dans un terminal dont l’agent attend une autorisation.

| Paramètre | Clé JSON | Valeurs |
| --- | --- | --- |
| Organiser les onglets et les volets | `agent_layout` | `"allow"` (par défaut), `"ask"`, `"deny"` |
| Lire les autres terminaux | `agent_read` | `"ask"` (par défaut), `"allow"`, `"deny"` |
| Écrire dans les terminaux et lancer des programmes | `agent_input` | `"ask"` (par défaut), `"allow"`, `"deny"` |
| Modifier les paramètres et terminer des sessions | `agent_manage` | `"ask"` (par défaut), `"allow"`, `"deny"` |
| Toujours autorisé | `agent_permissions` | Une liste d’objets `{"agent": NAME, "level": LEVEL}` |

Si l’une de ces règles contient une valeur inconnue dans le fichier, le service refuse ce niveau et conserve les autres règles. S’il ne parvient pas à lire le fichier, il les refuse tous. **Toujours autorisé** répertorie les agents pour lesquels vous avez choisi **Toujours autoriser** dans une boîte de dialogue. **Retirer** supprime l’autorisation après enregistrement, y compris pour les agents en cours d’exécution. Un agent peut déjà lire son propre terminal sans demander confirmation. Les réponses qui ne valent que pour une session ne figurent pas dans cette liste. `gladterm permission list` les affiche avec leur session, et `gladterm permission revoke` les retire. Ces règles évitent les erreurs, mais un programme qui s’exécute sous votre compte peut les contourner. Le [guide de la ligne de commande](../cli.md#permissions-of-agents) explique la demande d’autorisation et les limites.

## Agents

Ouvrez **Paramètres → Agents** pour choisir les agents qui apparaissent dans le menu **+** et leur mode de démarrage. L’onglet **TUI** contient les programmes qui s’ouvrent dans un terminal. L’onglet **ACP** contient les commandes de [chat via ACP](../acp-agents.md#custom-acp-launchers). Voir [Choisir et modifier les agents](../agents.md#choose-and-change-agents).

`tui.json` et `acp.json` sont des listes possédant les mêmes champs. Une entrée pour un agent intégré ne nécessite que son `id` et les paramètres qui diffèrent : les autres suivront ainsi les versions ultérieures de GladTerm. Votre propre entrée doit aussi comporter `name` et `program`.

```json
[
  { "id": "claude", "args": ["--model", "opus"] },
  { "id": "gemini", "off": true },
  { "id": "my-agent", "name": "My Agent", "program": "my-agent", "args": ["--fast"], "svg": "" }
]
```

## Langue

Dans les paramètres, appuyez sur **Ctrl+6** pour ouvrir **Langue**. Choisissez une [langue d’interface](../languages.md) et utilisez **Forme des caractères CJK** pour prévisualiser ou remplacer les glyphes régionaux par défaut. Activez **Utiliser les guillemets et les points de suspension chinois** pour respecter l’espacement de la ponctuation chinoise dans les champs de saisie, quelle que soit la région. Enregistrez avec **Ctrl+S**. La langue change dans la fenêtre actuelle, sans redémarrage du shell.

## Apparence et défilement

Cliquez sur le logo ou appuyez sur **Ctrl+,** pour ouvrir les paramètres. Vous pouvez déplacer et redimensionner cette fenêtre indépendamment du terminal. **Ctrl+Tab** et **Ctrl+Shift+Tab** parcourent les pages. De **Ctrl+1** à **Ctrl+9**, accédez directement aux pages Apparence, Polices et disposition, Terminal, Mode chat, Agents, Langue, Hôtes, Extensions et Raccourcis clavier. **Ctrl+0** ouvre Rechercher. Outils et notifications, Autorisations de la ligne de commande et À propos et mises à jour n’ont pas de numéro. Changer de page conserve les modifications. Sur toutes les pages sauf Raccourcis clavier, **Tab** et **Shift+Tab** permettent de passer d’une commande à l’autre, **←/→** modifient une valeur et **Entrée** ou **Espace** actionne un bouton. Dans Agents, **Alt+1** et **Alt+2** ouvrent les onglets TUI et ACP. La liste constitue une seule étape du parcours au clavier, dans laquelle **↑/↓** sélectionnent un agent et **Entrée** l’ouvre. L’étape suivante est l’interrupteur de cet agent. Voir [Apparence](../theme.md) pour plus de détails.

- Dans [Apparence](../theme.md), choisissez indépendamment le **Mode de couleur** (Alt+4), la **Palette** (Alt+1), le **Thème du terminal** (Alt+7) et le **Thème de l’éditeur** (Alt+6). **Toujours utiliser l’arrière-plan de la palette** applique l’arrière-plan de la fenêtre aux deux volets. [Comparez les associations de couleurs hors ligne](../color-study.html). **Modifier les couleurs** (Alt+8) permet d’[importer et exporter](../theme.md#save-and-exchange-colors) les thèmes de VS Code, Zed, iTerm2, Ghostty et d’autres applications. **Thème d’icônes de fichiers** modifie les icônes de Fichiers et de l’éditeur et permet d’[importer des extensions d’icônes de VS Code](../theme.md#file-icon-themes). **Opacité de l’arrière-plan** et **Flou d’arrière-plan** (Alt+5) laissent transparaître le bureau.
- **Rechercher** (Ctrl+0) permet de [gérer les index de fichiers locaux](index.md), d’exclure des dossiers et d’activer les mises à jour automatiques. **Réinitialiser** (Alt+R) oublie les [dernières saisies et les derniers filtres](terminal.md#what-search-remembers) de la fenêtre de recherche. Les changements prennent effet immédiatement.
- **Outils et notifications** propose [les notifications contextuelles, un son et le nombre sur l’icône de l’application](workspace.md#desktop-notifications-and-sound). En dessous, choisissez le dossier des [captures d’écran](terminal.md#save-a-screenshot).
- **À propos et mises à jour** indique la version installée et contient des liens vers la page d’accueil, la documentation et le dépôt GitHub. Sélectionnez le numéro de version pour ouvrir la page des versions dans votre navigateur. **NOTICE.md** énumère les logiciels tiers inclus, et **FFmpeg** ouvre la licence du FFmpeg inclus. **Rechercher des mises à jour** contrôle la [recherche quotidienne d’une version plus récente](README.md#update-notices) et **Vérifier maintenant** lance immédiatement cette recherche. La clé JSON est `check_updates` (un booléen, activé par défaut). **Redémarrer la fenêtre** et **Redémarrer le service** [lancent la version installée](README.md#restart-after-an-update). Une note vous indique si le service en cours d’exécution n’est pas celui installé.
- Dans **Terminal** (Ctrl+3), réglez **Lignes par cran** et, si vous le souhaitez, activez **Clic droit pour copier ou coller**. **Shift+right-click** ouvre le menu.
- **Hauteur de la bande des extensions**, dans Terminal, définit la place réservée aux [extensions](../worker.md#plugins-in-folders-experimental) sous le terminal. La clé JSON est `plugin_strip_height` (de 24 à 96 pixels, 48 par défaut).
- Choisissez la **Forme du curseur** dans Terminal. **Bloc plein** utilise l’arrière-plan du terminal pour le caractère sous le curseur. **Bloc creux** et **Barre verticale** ne modifient pas le caractère. Les programmes peuvent imposer une autre forme ou masquer le curseur. **Toujours faire clignoter le curseur** est désactivé par défaut et ne concerne que le terminal qui a le focus. Les clés JSON sont `cursor_shape` (`solid_block`, `hollow_block` ou `vertical_bar`) et `always_blink` (un booléen).
- **Moteur du terminal**, dans Terminal, permet de choisir ce qui interprète la sortie des programmes : libghostty ou Alacritty. Les nouvelles sessions utilisent ce moteur et les sessions en cours gardent le leur. Essayez l’autre moteur si un programme s’affiche mal et comparez les [différences](../vt.md#protocol-and-platform-limits). `gladterm terminal get` affiche le moteur d’une session. Ce paramètre s’applique aussi aux sessions lancées par `gladterm open`, `gladterm run` et `gladterm terminal new`, ainsi qu’à celles qui reviennent après un redémarrage du service. La clé JSON est `terminal_engine` (`"libghostty"`, par défaut, ou `"alacritty"`).
- Dans **Apparence**, désactivez **Barres de défilement** pour les masquer dans toute la fenêtre. La molette fonctionne toujours.
- **Contraste du texte du terminal**, également dans Apparence, éclaircit ou assombrit le [texte difficile à lire dans le terminal](../theme.md#terminal-text-contrast). La clé JSON est `minimum_contrast` (`"off"`, `"3"`, `"4.5"` ou `"7"`, par défaut `"4.5"`).
- Dans [Polices et disposition](../theme.md#fonts--layout), sélectionnez un rôle avec **Alt+1** à **Alt+8** pour définir sa police, ses deux polices de secours, la **Taille de police (px)** et les **Ligatures**. Choisissez une famille à chasse fixe pour **Terminal**. L’interrupteur **Retour à la ligne dans l’éditeur de texte** commande le renvoi visuel à la ligne dans les fichiers texte et l’éditeur JSON des paramètres. Le chat utilise **Pleine largeur** par défaut. Choisissez **Largeur de lecture** pour une colonne plus étroite. Vos messages sont à droite et les réponses à gauche. **Messages d’un seul côté** place les deux à gauche. La clé JSON est `chat_one_side` (un booléen, désactivé par défaut).

**Réinitialiser** ne concerne que la page active. Dans Langue, il restaure la langue du système et la sélection automatique des glyphes. **Enregistrer** ou **Ctrl+S** applique à toutes les fenêtres les préférences partagées des pages Apparence, Polices et disposition, Terminal, Langue, Outils et notifications, Autorisations de la ligne de commande et À propos et mises à jour. **Annuler** abandonne aussitôt vos modifications. Si vous fermez les paramètres autrement, par exemple avec **Esc**, GladTerm vous demande que faire des modifications non enregistrées. **Enregistrer** ou **Entrée** les enregistre, **Abandonner** les supprime et **Annuler** ou **Esc** revient au formulaire. Changer la famille ou la taille de police du terminal réinitialise le zoom de la grille dans toute cette fenêtre.

Choisissez **Tout réinitialiser** en bas de la barre latérale des paramètres ou appuyez sur **Alt+Shift+R**. Après confirmation, toutes les préférences et tous les raccourcis clavier retrouvent leurs valeurs par défaut, les modifications non enregistrées sont abandonnées, mais les hôtes, les agents modifiés et personnalisés, les extensions installées et les sessions sont conservés. Les [extensions en dossier](../worker.md#plugins-in-folders-experimental) sont désactivées et vous pouvez les réactiver. La boîte de dialogue sélectionne d’abord **Annuler**. Appuyez sur **Esc** pour annuler, ou sur **Tab** puis **Entrée** pour confirmer.

Appuyez sur **Ctrl+F** et saisissez du texte dans la barre latérale pour filtrer toutes les pages par libellé, description ou mot-clé. Utilisez l’anglais ou la langue actuelle de l’interface. Appuyez sur **Entrée** ou cliquez sur la loupe pour atteindre le meilleur résultat. Effacez la recherche pour revenir à la disposition par groupes. Le bouton d’information (**Alt+I**) affiche les descriptions. Le bouton voisin (**Alt+S**) ouvre le fichier JSON de la page, ou le dossier dans **Extensions**. **Rechercher** n’a pas ce bouton.

### Modifier settings.json

Dans Apparence, Polices et disposition, Terminal, Langue, Outils et notifications, Autorisations de la ligne de commande ou À propos et mises à jour, cliquez sur le bouton de code pour modifier le même brouillon en JSON brut. Cliquez à nouveau dessus pour prévisualiser vos modifications dans le formulaire. **Ctrl+S** valide le brouillon et l’enregistre. **Esc** dans l’éditeur de texte abandonne les modifications du texte et revient au formulaire.

Pour agrandir le texte des brouillons et afficher le chat en pleine largeur, définissez ces champs dans `settings.json`.

```json
{
  "chat_size": 16,
  "composer_size": 18,
  "full_width": true
}
```

Les champs omis prennent leur valeur par défaut. Voir l’[exemple de fichier de paramètres](../theme.md#edit-the-file-by-hand) pour les familles, les tailles de police et la palette de couleurs.

## Raccourcis clavier

Utilisez **Ctrl+Alt+K** et cherchez une action, par exemple `pane.balance`. Sélectionnez-la avec **↑** ou **↓**, appuyez sur **Entrée**, puis tapez une combinaison avec **Ctrl** ou **Alt**. Les modifications s’enregistrent immédiatement. Une action peut avoir plusieurs raccourcis. La boîte de dialogue affiche chacun d’eux, puis un signe plus pour en ajouter un. Une combinaison remplace le raccourci sélectionné. Sélectionnez un autre raccourci ou le plus avec **←**, **→** ou un clic. **Suppr** efface le raccourci sélectionné, **Backspace** rétablit sa valeur par défaut et **Annuler** ou **Esc** arrête la saisie. Les menus et boutons affichent le premier raccourci. Faites glisser le bord supérieur de la boîte de dialogue pour voir la liste des raccourcis dessous. Supprimez d’abord le raccourci en conflit sur l’autre action. Si votre raccourci a pris celui attribué par défaut à une autre action, la ligne de cette action indique celle qui le possède désormais. Évitez les raccourcis déjà utilisés par votre shell, votre éditeur ou votre environnement de bureau. Esc, F5, F6, Ctrl+Shift+E et les raccourcis Alt sans Maj avec les chiffres de 1 à 9 sont réservés.

**Ctrl+Alt+G** accède à la [demande d’autorisation d’un agent](../cli.md#permissions-of-agents) depuis toute la fenêtre principale et n’est jamais transmis à un programme, quelle que soit la combinaison que vous lui attribuez. Dans un chat via ACP, il accède à la demande d’autorisation de l’agent. Le focus clavier est d’abord placé sur **Refuser**. Les touches fléchées et **Tab** permettent de se déplacer, **PageUp** et **PageDown** font défiler la demande, **Entrée** ou **Espace** actionne le bouton sélectionné et **Esc** revient à la zone de rédaction.

Dans un terminal ou le chat, l’appui sur un raccourci indisponible affiche la raison pour laquelle il est indisponible en bas de la vue. Les raccourcis par défaut tels que **Ctrl+Shift+Z** ne parviennent pas au programme en cours. Les touches que les programmes utilisent aussi leur sont transmises à la place. Il s’agit des raccourcis de défilement, de police et de repli, des touches fléchées et de changement de page, et de la plupart des raccourcis personnalisés sans **Shift**.

Pour restaurer tous les raccourcis, cliquez sur **Réinitialiser tous les raccourcis** en bas à gauche ou appuyez sur **Alt+R**. La boîte de dialogue sélectionne d’abord **Annuler**. Appuyez sur **Tab** puis **Entrée** pour confirmer, ou sur **Esc** pour annuler. La confirmation efface toutes les personnalisations de raccourcis dans `keys.json`, y compris les entrées filtrées et invalides. Elle ne modifie ni l’apparence, ni les polices, ni les autres préférences.

Dans la fenêtre de recherche, **Ctrl+Tab** parcourt **Terminal**, **Fichier**, **Conversations avec l’IA**, **Commandes** et **Aide**. Utilisez **Ctrl+Shift+Tab** pour revenir en arrière.

Pour modifier les raccourcis de ces recherches, cherchez `terminal.search_window` pour la fenêtre entière, `terminal.find` pour le terminal ou le chat actuel, `file.search` pour les fichiers et `history.search` pour les conversations enregistrées avec l’IA. Appuyez sur **Ctrl+Shift+P** pour ouvrir directement Commandes. Sélectionnez une ligne grisée pour voir la condition manquante en bas de la vue. Par exemple, divisez un volet avant d’exécuter **Équilibrer les volets**.

Pour configurer manuellement, utilisez les [identifiants d’actions](../actions.md) dans `keys.json`. Un raccourci personnalisé remplace l’ensemble des raccourcis par défaut de l’action. Utilisez une liste pour attribuer plusieurs raccourcis. Une chaîne ou une liste vide efface ses raccourcis. L’omission de l’entrée rétablit ceux par défaut. Les fenêtres ouvertes appliquent aussitôt les modifications manuelles. Si une entrée est inutilisable, elles conservent les raccourcis actuels et indiquent l’entrée en cause.

Votre raccourci prime lorsqu’une autre action utilise la même touche par défaut. Cette action conserve ses autres raccourcis par défaut. GladTerm ignore les actions inconnues, les combinaisons invalides ou utilisées une seconde fois, les signale une fois en bas de la palette de commandes et laisse à l’action ses autres raccourcis ou ceux par défaut. L’entrée reste dans le fichier jusqu’à ce que vous modifiiez cette action. Si le fichier n’est pas un JSON valide, toutes les actions utilisent leurs valeurs par défaut. Vous pouvez réparer le fichier ou utiliser **Réinitialiser tous les raccourcis** avant d’enregistrer de nouveaux raccourcis.

```json
{
  "pane.balance": "ctrl-alt-b",
  "tab.new": ["ctrl-shift-t", "ctrl-alt-n"],
  "tab.move_left": "ctrl-alt-shift-left",
  "tab.move_right": "ctrl-alt-shift-right",
  "pane.zoom": ""
}
```

## Automatisation des fenêtres

Voir [Ligne de commande et Lua](../cli.md#trusted-lua-scripts) pour les scripts qui travaillent avec l’application de bureau ouverte. Le [point d’entrée au démarrage de la fenêtre](../cli.md#on-startup) permet de mettre en place une disposition initiale. Utilisez le point d’entrée par session décrit ci-dessous pour l’environnement et les paramètres de lancement.

## Ce qui s’exécute au démarrage d’une session

L’hôte lit un [script Lua de démarrage](../extensions/startup.md) de confiance dans `startup.lua` une fois pour chaque nouveau terminal, y compris les terminaux dans des volets divisés et les sessions détachées. Reconnecter une session ou changer de vue ne modifie pas le programme en cours. Par exemple, enregistrez cette ligne dans le fichier `startup.lua` de l’utilisateur du service.

```lua
env.EDITOR = "vim"
```

Ouvrez un nouveau shell et exécutez `printenv EDITOR`. Un fichier de démarrage du shell peut ensuite remplacer la valeur. Modifiez ou déplacez le fichier Lua pour modifier les futurs lancements sans redémarrer le service. Ce script s’exécute avec les autorisations de votre compte.

Pour un programme de démarrage compilé, définissez `GLADTERM_STARTUP_EXEC` avec son chemin absolu dans l’environnement du **service**. Il prime sur Lua. `GLADTERM_NO_STARTUP=1` désactive les deux au démarrage d’un service. Pour faire des essais alors que d’autres terminaux sont actifs, utilisez un [service isolé](README.md#isolate-a-development-build).
