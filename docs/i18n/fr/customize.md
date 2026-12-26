# Personnaliser GladTerm sous Linux

Ouvrez GladTerm et utilisez un shell local. Lancez chaque exemple dans le
répertoire du code source de GladTerm, où vous trouverez `examples/` et `plugins/`. Si
votre shell ne trouve pas `gladterm`, utilisez `~/.local/bin/gladterm` ou, dans une copie compilée du dépôt,
`./gladterm`. [GladTerm Daily](daily.md#what-stays-separate) possède sa propre
commande et ses propres dossiers. N’exécutez que des scripts de confiance.

## Ouvrir trois shells avec un seul script

```sh
gladterm lua examples/window.lua "$PWD"
```

Dans le nouvel onglet **Development**, un shell occupe la partie gauche et deux autres se partagent la
droite. Les trois démarrent dans votre répertoire actuel. Appuyez sur **Ctrl+Shift+Space**
pour passer de l’un à l’autre. Votre onglet d’origine reste ouvert.

Ouvrez [window.lua](../examples/window.lua) pour voir comment cela fonctionne. Le premier
argument devient `arg[1]`, le répertoire transmis à chaque shell. Pour créer votre propre
disposition à deux volets, enregistrez une copie sous `my-layout.lua`, remplacez `"Development"`
par le nom de votre projet et supprimez la ligne contenant `direction = "down"`.
Exécutez `gladterm lua my-layout.lua "$PWD"` pour l’essayer. Chaque exécution crée un
nouvel onglet. Consultez les [scripts de fenêtre](cli.md#trusted-lua-scripts) pour d’autres actions.

### Exécuter un script automatiquement

GladTerm cherche normalement dans `~/.config/gladterm/`. Si vous avez défini un chemin absolu pour
`XDG_CONFIG_HOME`, utilisez plutôt son sous-répertoire `gladterm`. Choisissez le
hook selon ce que vous souhaitez modifier.

- Placez `gladterm.set_tab_title("Work")` dans `window.lua` pour nommer le premier onglet
  d’une nouvelle fenêtre locale. Essayez `gladterm open`. Ce [hook de fenêtre](cli.md#on-startup) ne s’exécute pas quand vous restaurez une disposition enregistrée.
- Placez `env.MY_PROJECT = "demo"` dans `startup.lua` pour modifier l’environnement
  de chaque nouvelle session. Ouvrez un nouvel onglet de shell et exécutez `echo "$MY_PROJECT"`.
  Ce [hook de session](startup.md) ne s’exécute pas quand vous vous reconnectez à un shell en cours d’exécution.

Si le fichier existe déjà, modifiez-le sur place pour conserver vos autres paramètres. Supprimez les
lignes d’exemple pour annuler les modifications dans les futures fenêtres ou sessions.

## Garder vos propres commandes dans un panneau latéral

Une vue dans un panneau fixe reste visible lorsque vous changez d’onglet. Commencez par la
[vue snippets](../plugins/views/snippets.lua). Elle permet de copier une commande sans
l’exécuter.

```sh
case "$XDG_CONFIG_HOME" in
  /*) views="$XDG_CONFIG_HOME/gladterm/views" ;;
  *)  views="$HOME/.config/gladterm/views" ;;
esac
mkdir -p "$views"
cp -i plugins/views/snippets.lua "$views/"
```

S’il vous est demandé de remplacer un fichier existant, répondez **n** pour conserver vos modifications.
Appuyez sur **Ctrl+Shift+P**, recherchez **snippets** et appuyez sur **Entrée**.
Cliquez sur **Show Rust checks**, puis sur le bouton **Copier** de la première ligne. Collez le texte dans un
éditeur de texte pour voir `cargo check --workspace`.

Faites glisser l’en-tête **snippets** vers le bord droit d’un terminal pour scinder ce dernier.
Cliquez de nouveau sur **Copier**. La même liste Rust reste ouverte. Pour qu’elle soit de nouveau visible
dans tous les onglets, sélectionnez **snippets**, faites un clic droit sur l’onglet de premier niveau et
choisissez **Déplacer la vue vers le panneau de droite**. [Autres commandes des volets](guide/workspace.md#launch-a-tab-or-split)

Pour la personnaliser, exécutez `echo "$views/snippets.lua"` pour obtenir le chemin du fichier.
Ouvrez ce fichier dans votre éditeur et remplacez
`"git status --short --branch"` par `"pwd"`. Enregistrez puis cliquez sur **Recharger** dans
le panneau. La liste Git s’ouvre de nouveau, avec `pwd` en premier. Pour supprimer la vue,
fermez-la et supprimez cette copie. [Autres exemples de vues](worker.md#add-a-custom-docked-view)

## Lancer un adaptateur de chat

Examinez [l’exemple](../plugins/length.chat.lua) avant de l’installer.

```sh
gladterm plugin install plugins/length.chat.lua
gladterm run length
```

Envoyez un message et vérifiez la longueur renvoyée. Supprimez la copie installée avec `gladterm plugin remove length.chat.lua`. Consultez les [adaptateurs de chat](chat-adapters.md) pour connaître l’interface.
