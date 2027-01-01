# Dépannage

[Guide](README.md) · [Récupération des sessions](workspace.md#reattach-and-restore) · [SSH](remote.md)

Commencez par vérifier l’hôte et le numéro de la session, puis assurez-vous que vous en avez le contrôle. Avant de renvoyer une commande ou un message, regardez ce qu’affiche le programme lui-même. L’absence de réponse peut signifier que l’hôte a accepté votre saisie juste avant la coupure de la connexion.

## Sur quel écran suis-je ?

| Écran | Effet de F5 |
|---|---|
| Sessions | Actualise la liste des sessions de l’hôte |
| Recherche dans les terminaux | Actualise les terminaux sélectionnés et relance la recherche |
| Recherche de fichiers | Relance la recherche de fichiers avec le dossier et les filtres actuels |
| Conversations avec l’IA | Relit les messages enregistrés pour inclure les nouveaux messages de l’utilisateur et les réponses |
| Écran de déconnexion | Rétablit la connexion à l’instance du service et à la session d’origine |

Dans une session Claude Code, Codex ou OpenCode gérée par GladTerm, utilisez **F6** pour passer de l’interface d’origine du programme au chat et inversement. Sous Linux, cela fonctionne aussi pour [Antigravity](../agents.md#antigravity-in-its-terminal). Dans une session ACP, cette touche affiche le journal de connexion à la place de l’interface d’origine. Un simple shell n’a pas de vue chat.

## Une nouvelle fonctionnalité manque après une mise à jour

Vérifiez d’abord le lanceur. La commande `gladterm --version` affiche la version installée, et `gladterm update service` affiche la version du service en cours d’exécution. **Redémarrer la fenêtre**, dans **Paramètres → À propos et mises à jour**, charge le client mis à jour. Un service déjà lancé conserve son ancien code et ses pseudo-terminaux. Par exemple, la nouvelle application de bureau peut [enregistrer une zone sélectionnée](terminal.md#save-a-screenshot) alors que l’ancien service ne sait pas encore exporter l’historique.

Utilisez le même profil pour lister les sessions et vérifier si un travail est en cours dans les shells détachés. Pour remplacer le service, utilisez [Redémarrer le service](README.md#restart-after-an-update), qui demande confirmation avant tout arrêt. Pour SSH, vérifiez le service sur l’hôte distant. Ne terminez jamais une session dans le seul but de diagnostiquer un écart de version.

## Du texte reste affiché dans Bash après un redimensionnement

Si une invite colorée passe à la ligne à côté de Fichiers et de l’Éditeur, et que le curseur se retrouve dans l’invite quand vous élargissez la fenêtre, vérifiez `bash --version` sur l’hôte de la session. Le [correctif 20 de Bash 5.3](https://ftp.gnu.org/gnu/bash/bash-5.3-patches/bash53-020) et le [correctif 6 de Readline 8.3](https://ftp.gnu.org/gnu/readline/readline-8.3-patches/readline83-006) du projet GNU corrigent le calcul de la largeur de l’invite. Utilisez un paquet qui intègre le correctif, puis lancez un nouveau shell. Si vous vous rattachez à une session, vous retrouvez le même processus de shell.

Avec Bash 5.1 et les versions antérieures, une invite d’une seule ligne plus large que la fenêtre laisse aussi des copies après un redimensionnement. Bash 5.2 et Zsh 5.8 ou plus récent redessinent proprement ce type d’invite.

Si l’hôte ne peut pas encore être mis à jour, une invite courte évite le retour à la ligne. À une invite Bash vide, exécutez `PS1='\$ '` pour l’essayer dans ce shell. Pour garder le chemin sur sa propre ligne, essayez plutôt `PS1='\w\n\$ '`. Aucune de ces commandes ne modifie les fichiers de démarrage du shell. Sur les versions concernées, lorsque vous appuyez sur Retour arrière, Readline peut envoyer une instruction de déplacement du curseur sans instruction d’effacement. GladTerm doit conserver le texte d’origine pour les programmes qui déplacent volontairement le curseur dessus.

## Sessions et démarrage

- **Une demande d’ouverture a expiré.** Exécutez `gladterm list --details` sur le même hôte, avec le même préfixe `--socket` le cas échéant. Si une nouvelle session existe, rattachez-vous à celle-ci. Une nouvelle tentative de lancement risque d’exécuter la commande deux fois.
- **L’hôte est occupé.** Pour libérer des connexions, choisissez **Détacher le volet** dans la palette de commandes pour les volets inutilisés. Si vous utilisez beaucoup de sessions, vérifiez les limites de processus du bureau, du service et de SSH.
- **La fenêtre est en lecture seule.** Demandez à la personne qui contrôle la session de la libérer. Même après une déconnexion, elle peut en garder le contrôle tant que l’hôte n’a pas détecté la fermeture de la connexion. Il n’est pas non plus possible de saisir quoi que ce soit si vous recevez le dernier écran d’un programme qui s’est arrêté. Dans ce cas, lancez un nouveau shell.
- **La connexion est perdue.** Rétablissez le tunnel ou la connexion au service, puis cliquez sur **Reconnecter**. Si l’ancien processus SSH est encore en train de s’arrêter, attendez qu’il se termine. Si le service a redémarré, copiez tout brouillon restant et ouvrez une nouvelle liste de sessions. Un identifiant réattribué peut désigner un programme complètement différent.
- **La dernière fenêtre ne s’est pas rouverte.** Activez **Restaurer la disposition précédente** dans [Démarrage](configuration.md#startup) et exécutez `gladterm` sans `open`. Seule la fenêtre principale enregistre sa disposition. Une fenêtre créée avec **Nouvelle fenêtre** ou `gladterm open` ne modifie pas la disposition enregistrée, même si vous la fermez en dernier. Si les outils se rouvrent mais que les terminaux manquent, vérifiez que le même service est en cours d’exécution. Si vous aviez fermé tous les onglets avant de fermer la fenêtre, il est normal que l’espace de travail soit vide. Utilisez **Ctrl+Shift+O** pour vous reconnecter à une session détachée. Si la connexion échoue ou que [last-window.json](workspace.md#restore-a-window) est endommagé, choisissez **Recharger la liste** pour vous rattacher manuellement. Si l’enregistrement échoue, appuyez sur **Esc** pour poursuivre votre travail et vérifiez que vous avez accès en écriture au dossier d’état.
- **La conversation d’un agent n’a pas repris.** Lisez la raison indiquée dans le volet, corrigez le problème et choisissez **Réessayer**. Si le volet propose **Continuer ici**, fermez d’abord toutes les autres instances de cette conversation. Certains programmes et certaines sessions [ne peuvent pas reprendre](../agents.md#continuing-after-a-restart).
- **L’état d’un agent est incorrect ou indiqué comme Inconnu.** Exécutez `gladterm explain ID` pour savoir [quelle source ou quelle règle a déterminé cet état](../agents.md#status-of-agents-without-events). Vous pouvez ajouter vos propres règles.
- **Ce n’est pas le bon shell qui démarre.** Vérifiez l’environnement de lancement du service et son [script de démarrage](configuration.md#what-runs-when-a-session-starts). Pour essayer un shell en particulier, exécutez `gladterm open -- /bin/bash`. Modifier une variable d’environnement dans un shell existant n’a d’effet que sur ses processus descendants.

## Saisie et affichage

- **La saisie est suspendue.** Terminez ou annulez toute [composition de votre méthode de saisie](terminal.md#input-methods), puis suivez les indications en bas de l’écran. Après une connexion lente ou un refus de saisie, regardez si une commande a été saisie en partie dans le programme avant d’appuyer sur Entrée.
- **L’envoi est suspendu.** Ouvrez **Adaptateur**, copiez le brouillon local et utilisez **F6** pour examiner l’invite. Traitez les demandes d’autorisation en attente ou le texte déjà saisi dans le programme lui-même. La présence du bon programme au premier plan ne suffit pas à établir que l’agent est prêt.
- **Les raccourcis ne correspondent pas à vos attentes.** Vérifiez-les avec **Ctrl+Alt+K**. GladTerm ignore les entrées de `keys.json` qu’il ne peut pas utiliser et les indique lorsque vous ouvrez la palette. Si le fichier n’est pas un JSON valide, tous les raccourcis gardent leur valeur par défaut. Corrigez le fichier : les fenêtres ouvertes appliquent aussitôt la correction.
- **GladTerm s’ouvre avec les paramètres par défaut et affiche une erreur.** Il n’a pas pu lire [settings.json](configuration.md#edit-settingsjson) et n’a pas touché au fichier. Le message indique le fichier et l’emplacement de l’erreur. Corrigez-la dans un autre éditeur : toutes les fenêtres appliquent aussitôt la correction. Pour repartir de zéro, utilisez **Tout réinitialiser** dans les paramètres.
- **Un programme a laissé le terminal avec des couleurs, des caractères ou des modes incorrects.** Exécutez `gladterm terminal reset --session N`. Le programme continue de tourner, mais l’écran et l’historique de défilement sont supprimés. Appuyez sur **Ctrl+L** pour redessiner une invite.
- **Il manque des symboles ou le bureau reste vide.** Vérifiez que la famille de polices configurée est installée et comporte les glyphes nécessaires. Vérifiez la session graphique, le pilote graphique et les [prérequis de compilation](README.md#build-and-install). Pour un hôte sans affichage, vous pouvez utiliser `gladterm open --detach` avec un bureau séparé.
- **De nouvelles commandes apparaissent, mais une fonctionnalité est indisponible.** Un ancien service peut encore fonctionner après l’installation. Laissez votre travail en cours intact et [essayez la nouvelle version séparément](README.md#isolate-a-development-build). [Passez au nouveau service](README.md#update-or-uninstall) une fois les anciennes sessions terminées.
