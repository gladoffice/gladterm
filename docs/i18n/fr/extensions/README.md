# Étendre GladTerm

Partez des données fournies par votre programme. Un PTY ordinaire donne à GladTerm l’état du terminal et les cellules affichées. Un programme qui publie aussi des événements structurés peut fournir le début et la fin des messages, les identifiants des outils et les signaux de fin. Une connexion active au protocole peut transmettre des demandes dans les deux sens. Chaque extension ci-dessous a sa propre durée de vie et ses propres droits.

| Objectif | Point d’entrée | Lieu d’exécution |
|---|---|---|
| Définir l’environnement, la commande ou le répertoire de travail de chaque nouveau PTY | [Démarrage global](startup.md#global-startup), `startup.lua` ou un exécutable | Hôte du service, une fois par nouveau PTY |
| Garder une liste de contrôle ou des extraits de commandes à côté du terminal | [Vue dans un panneau fixe](#dock-views), `views/NAME.lua` | Application de bureau, tant que la vue est ouverte |
| Dessiner un compagnon, un badge ou un panneau qui suit l’agent, ou remplacer une partie de la fenêtre | [Extension en dossier](../worker.md#plugins-in-folders-experimental), `plugins/ID/`, expérimentale | Application de bureau, tant qu’un de ses emplacements est visible |
| Afficher les messages structurés, les outils et les informations d’état avec un éditeur distinct | [Chat géré ou `NAME.chat.lua`](chat.md) | Lanceur local et application de bureau |
| Vérifier les messages sortants ou transformer le Markdown de l’assistant | [Hooks du chat](chat.md#chat-hooks), `chat-hooks/*.lua` | Application de bureau, pour chaque chat ouvert |
| Connecter directement un agent par son protocole | [ACP en direct](chat.md#live-acp) | Hôte ACP local et processus de l’agent |

Exécutez les commandes depuis la racine du dépôt après avoir [compilé le service et le client natif](../../native-ui/README.md). Démarrez au besoin le service correspondant avec `./gladterm serve`. Évitez de redémarrer un service avec des sessions actives. [Isolez un essai](startup.md#try-global-startup-in-isolation) en utilisant un socket dédié.

## Installation et récupération

La **racine de configuration** désigne `$XDG_CONFIG_HOME/gladterm` lorsque `XDG_CONFIG_HOME` est un chemin absolu, sinon `$HOME/.config/gladterm`, ou `%APPDATA%\gladterm` sous Windows. L’application de bureau et le service peuvent utiliser des environnements et des répertoires personnels différents. L’application de bureau utilise `plugins/` sous sa racine de configuration. Nommez les fichiers avec des lettres ou des chiffres ASCII, des points, des traits de soulignement ou des tirets, en commençant par une lettre ou un chiffre. Gardez le répertoire privé et n’installez que des fichiers ordinaires de sources fiables.

```sh
./gladterm plugin install plugins/length.chat.lua
./gladterm plugin list
```

Exécutez `./gladterm run length` pour lancer l’adaptateur de chat installé. Pour le désinstaller, exécutez `./gladterm plugin remove length.chat.lua`. Les hooks, les vues dans des panneaux fixes et les scripts de démarrage disposent de leurs propres répertoires.

## Vues dans des panneaux fixes

Une vue est une colonne locale qui peut défiler et conserve son propre état lorsque vous changez d’onglet. Pour essayer [l’exemple de liste de commandes](../../plugins/views/snippets.lua), définissez le chemin de configuration de l’application de bureau dans le shell actuel.

```sh
case "$XDG_CONFIG_HOME" in
  /*) config="$XDG_CONFIG_HOME/gladterm" ;;
  *)  config="$HOME/.config/gladterm" ;;
esac
mkdir -p "$config/views"
cp -i plugins/views/snippets.lua "$config/views/"
```

Appuyez sur **Ctrl+Shift+P**, recherchez **snippets**, appuyez sur **Entrée**, puis cliquez sur **Show Rust checks** et sur **Copier** dans une ligne. Collez le texte dans un endroit sûr pour l’examiner. Le bouton copie uniquement le texte affiché. Pour créer votre propre vue, enregistrez ceci sous `$config/views/review.lua` et recherchez **review** dans la palette de commandes.

```lua
local done = false
function view(event)
    if event.id == "check" then done = not done end
    return {
        {kind = "heading", text = "Before commit"},
        {kind = "text", text = event.root},
        {kind = "copy", text = "git diff --cached --check"},
        {kind = "button", id = "check", text = done and "Undo" or "Mark checked"},
    }
end
```

`view` reçoit une fois `kind = "open"`, puis, à chaque clic sur un bouton, `kind = "click"` et l’identifiant du bouton dans `id`. Chaque appel renvoie la disposition complète dans l’ordre. `event.root` est le chemin du projet sur l’application de bureau, même pour les onglets distants. La copie reste du côté de l’hôte. Ici, Lua n’a pas accès à l’écran, au clavier, à la lecture du presse-papiers ni aux commandes.

Faites glisser l’en-tête de la vue vers le bord d’un volet pour le scinder, ou vers son centre pour empiler la vue avec le volet de destination. Déplacer la vue conserve l’état Lua. Rouvrir une fenêtre enregistrée ne lance pas les vues personnalisées.

Renvoyez de 1 à 64 lignes des quatre types ci-dessus. Chaque champ `text` doit contenir une seule ligne non vide de 1 024 caractères imprimables au maximum. Attribuez à chaque bouton un ID unique de 1 à 32 lettres ASCII, chiffres, traits de soulignement ou tirets. Seuls les fichiers ordinaires sont proposés dans la liste. Sélectionner une vue démarre son processus de travail. **Recharger** réinitialise l’état et réessaie avec un fichier corrigé. Fermez la vue pour la libérer, puis supprimez la copie installée pour la désinstaller. Consultez le [programme hôte](../../native-ui/src/dock_plugin.rs) et le [test d’interaction](../../native-ui/tests/dock_plugin.py).

## Environnement Lua et confiance

L’[hôte de scripts restreint](../../shared/lua_script.rs) exécute le Lua des panneaux fixes, des hooks et des adaptateurs. Il accepte du code source Lua 5.4 en UTF-8 d’au plus 256 Kio. Chaque état possède un tas Lua de 8 Mio. Le chargement et chaque appel disposent d’environ deux millions d’instructions de la machine virtuelle ou de 100 ms de temps processeur, avec une vérification toutes les 1 000 instructions. Gardez les fonctions de rappel courtes. Un hook ne peut pas interrompre une fonction C en cours d’exécution. Les allocations de l’hôte sont effectuées en dehors du tas Lua. Des erreurs au sein du processus peuvent affecter l’application de bureau.

Les variables globales disponibles sont `assert`, `error`, `ipairs`, `next`, `pairs`, `select`, `tonumber`, `tostring`, `type`, `math`, `utf8`, ainsi que les versions restreintes de `string` et `table`. `string.find` recherche une suite d’octets exacte. Il n’existe pas de `string.match`, `gmatch`, `gsub`, `dump`, `table.move`, `pcall`, `xpcall`, ni de coroutine, de chargement de modules, de configuration de métatables par l’utilisateur, ni d’API de fichiers, de processus ou de réseau.

**Vérifiez chaque lanceur.** Même restreinte, une fonction `launch` peut choisir n’importe quel programme, qui s’exécute avec les permissions de l’utilisateur. Les scripts Lua de démarrage global disposent d’un environnement distinct, avec accès au système. Considérez le texte du terminal, les entrées distantes et les fichiers d’événements comme des données non fiables. Un filtre d’affichage ne peut pas effacer des secrets du PTY, des journaux d’origine ou du presse-papiers. Ne mettez pas de données d’authentification, de chemins privés ni de contenu de messages dans les fichiers de test ou les journaux.
