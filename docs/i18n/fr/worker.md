# Étendre GladTerm

## Points d’extension

Utilisez un [adaptateur de chat](chat-adapters.md) pour démarrer un programme et afficher ses messages. Le [guide des extensions](extensions/README.md) couvre les points d’entrée de chat, les scripts de démarrage et les vues des panneaux fixes.

### Chat intégré et programmes d’origine

Les sessions gérées de Claude Code et Codex utilisent des adaptateurs Rust intégrés. Voir l’[intégration des agents](agents.md) pour le contrôle des sessions, les demandes d’autorisation et la gestion des événements. Ce qu’un agent peut faire avec la ligne de commande relève de [règles spécifiques](cli.md#permissions-of-agents).

### Ajouter des points d’entrée Lua au chat intégré

Exécutez ces commandes depuis la racine du dépôt pour essayer les exemples dans votre chat local. GladTerm laisse les exemples désactivés par défaut.

```sh
dir="${XDG_CONFIG_HOME:-$HOME/.config}/gladterm/chat-hooks"
mkdir -p "$dir"
cp -i plugins/chat-hooks/10-privacy.lua "$dir/"
cp -i plugins/chat-hooks/20-language.lua "$dir/"
```

Revenez à un chat géré et appuyez sur **F5**. Saisissez `你好`, une espace et `private@example.com`, puis appuyez sur Entrée. Le brouillon devrait maintenant indiquer `请用中文回答。` en première ligne et `你好 [email]` à la suivante. Vérifiez-le et renvoyez-le. Les points d’entrée bloquent les messages contenant `PRIVATE:`. Pour les désactiver, retirez les scripts du répertoire et appuyez sur F5 dans chaque chat ouvert. L’[exemple d’e-mail](../plugins/chat-hooks/10-privacy.lua) remplace une adresse précise. L’[exemple de langue](../plugins/chat-hooks/20-language.lua) vérifie une plage courante de caractères Han et peut confondre du texte japonais ou du code avec du chinois.

Les fichiers `.lua` ordinaires de ce répertoire s’exécutent dans l’ordre des noms de fichiers. Chaque script reçoit en entrée la sortie du précédent. Chacun possède un état Lua distinct sur le thread de travail du chat actuel. Le rechargement recrée les états, et quitter la vue les libère. Le point d’entrée est `function handle(event)`. La valeur de `event.harness` est `claude`, `codex` ou le nom de fichier d’un adaptateur de chat tiers sans le suffixe `.chat.lua`. Le [mode ACP](agents.md#two-way-acp) utilise NAME indiqué au lancement. Les deux modes utilisent les mêmes points d’entrée pour un nom donné. Le chat en mode brouillon uniquement ne comporte pas d’action d’envoi.

| event.kind | event.text | Moment d’exécution du point d’entrée |
| --- | --- | --- |
| `before_prompt_send` | Brouillon actuel | Lorsque vous cliquez sur Envoyer ou appuyez sur Entrée. Si un point d’entrée modifie le brouillon, le chat affiche le texte révisé et exécute de nouveau toute la chaîne à votre confirmation. Traiter le même contenu de nouveau devrait le laisser inchangé. |
| `before_message_display` | Texte complet du message de l’assistant accumulé jusqu’à présent | Une fois par message modifié dans chaque lot d’événements, avant la mise en page Markdown. Le rechargement traite aussi les enregistrements existants. |

`event.initial` indique si le chat lit les premiers enregistrements. `event.complete` indique si l’adaptateur a marqué le message comme terminé. Pour l’envoi d’un brouillon, ces valeurs sont respectivement `false` et `true`. Renvoyez `{}` pour conserver le texte d’origine, `{text = "…"}` pour le remplacer ou `{block = "reason"}` pour arrêter le traitement. Les points d’entrée peuvent renvoyer jusqu’à 64 KiB de texte. L’envoi nécessite toujours un brouillon de 64 KiB au maximum et un état approprié de l’écran d’origine. Si un script de saisie échoue, le chat conserve le brouillon. Si le traitement de la sortie échoue, appuyez sur F6 pour voir l’écran d’origine. Les scripts ne peuvent modifier ni les outils, ni les autorisations, ni les conditions d’envoi.

Les points d’entrée s’exécutent dans un [Lua restreint](../shared/lua_script.rs), avec 8 MiB par état. Chaque appel dispose d’un budget d’environ 2 millions d’instructions ou 100 ms de temps processeur, vérifié à intervalles d’instructions. Les scripts n’ont accès ni aux fichiers ni au réseau. Chargez uniquement des scripts de confiance, puisqu’ils peuvent lire les messages et les réponses. L’écran d’origine et le fichier d’événements peuvent toujours contenir des réponses non filtrées, et du texte sensible peut apparaître dans les fragments transmis avant le filtrage. Les filtres d’affichage ne constituent pas une frontière de sécurité.

### Ajouter la traduction ou le masquage de données sensibles

Si vous étendez les points d’entrée, laissez d’abord les utilisateurs choisir leur langue préférée. Pour la détection automatique, ne comptez que le langage naturel, en excluant le code, les chemins et les citations. Privilégiez la préférence de la session lorsque les messages sont courts ou multilingues. Pour que le modèle d’origine réponde dans une langue donnée, ajoutez la préférence par le point d’entrée d’envoi du programme d’origine. Pour préserver la conversation originale, traduisez les passages de prose terminés de façon asynchrone, paragraphe par paragraphe. Conservez le texte d’origine, le code, les destinations des liens et le libellé exact des demandes d’autorisation. Relire l’historique ne doit jamais envoyer un nouveau message au modèle d’origine.

Examinez les modifications du texte sortant avant l’envoi.

## Ajouter une vue personnalisée dans un panneau fixe

Une vue dans un panneau fixe peut afficher une liste de vérification ou de commandes courantes. Elle possède son propre état Lua.

```sh
views="${XDG_CONFIG_HOME:-$HOME/.config}/gladterm/views"
mkdir -p "$views"
cp -i plugins/views/snippets.lua "$views/"
```

Appuyez sur **Ctrl+Shift+P**, recherchez **snippets** et appuyez sur **Entrée**. Cliquez sur **Show Rust checks** pour changer de liste de commandes, puis cliquez sur **Copier** sur une ligne pour copier cette commande. Copier une commande ne modifie pas le terminal. Après avoir édité la copie installée, cliquez sur **Recharger** pour la recharger et réinitialiser l’état temporaire de la vue. Cliquez sur le bouton de fermeture de la barre de titre de la vue pour libérer l’instance. Pour désinstaller la vue, fermez-la et supprimez la copie installée.

Utilisez la palette de commandes ou `gladterm plugin open snippets` pour ouvrir une vue. `gladterm plugin reload snippets` affiche une erreur dans le fichier, le cas échéant. Voir les [commandes d’extensions](cli.md#plugins-ssh-hosts-and-updates).

Par exemple, enregistrez ce fichier sous `review.lua` dans le même répertoire, rouvrez la palette de commandes et sélectionnez **review**.

```lua
local checked = false
function view(event)
    if event.id == "check" then checked = not checked end
    return {
        {kind = "heading", text = "Pre-commit checks"},
        {kind = "text", text = event.root},
        {kind = "copy", text = "git diff --cached --check"},
        {kind = "button", id = "check", text = checked and "Checked, click to undo" or "Mark as checked"},
    }
end
```

Le premier appel à `view(event)` reçoit `kind = "open"`. Cliquer sur un bouton ordinaire déclenche un appel avec `kind = "click"` et l’`id` du bouton. Renvoyez la nouvelle disposition complète à chaque fois. Les lignes apparaissent de haut en bas dans l’ordre du tableau et vous pouvez les faire défiler si elles débordent. L’hôte dessine et gère directement les boutons Copier, sans fonction de rappel Lua ni valeur masquée à copier.

- Renvoyez 1 à 64 lignes. Définissez le `kind` de chaque ligne à `heading`, `text`, `copy` ou `button`. Le champ `text` doit être une ligne unique non vide de 1 024 caractères imprimables au maximum. Chaque bouton nécessite aussi un `id` unique dans la disposition, de 1 à 32 lettres ASCII, chiffres, tirets ou traits de soulignement.
- `event.root` est le chemin du projet sur le contrôleur local.
- Chaque vue ouverte a son propre thread de travail Lua. Les scripts peuvent atteindre 256 KiB et le tas Lua est limité à 8 MiB. Le chargement et chaque fonction de rappel disposent de budgets séparés d’environ 2 millions d’instructions ou 100 ms de temps processeur, selon la première limite atteinte. Si une limite est atteinte ou si une autre erreur survient, la vue en affiche la cause. Corrigez le problème et cliquez sur **Recharger**. Le shell reste utilisable. N’installez que des scripts de confiance. Les points d’entrée Lua ne peuvent pas interrompre une fonction C en cours d’exécution, et un plantage de la machine virtuelle peut affecter le processus entier.

Après la compilation, exécutez `native-ui/tests/run.sh native-ui/tests/dock_plugin.py` pour tester l’installation, les changements de listes de commandes, la copie, les délais d’expiration, le rechargement après correction et la fermeture de la vue sous Xvfb avec un HOME isolé.
