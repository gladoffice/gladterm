# Onglets, volets et espaces de travail

[Guide](README.md) · [Référence des actions](../actions.md) · [Accès à distance](remote.md)

Une **session** réunit un programme et son terminal sur un hôte. Un **onglet** contient un ou plusieurs **volets**. Chaque volet peut afficher une session de terminal, un outil ou plusieurs vues empilées au même endroit. Un onglet peut ne contenir que des outils. Un **espace de travail** nommé regroupe des sessions sur un même hôte, même si elles s’ouvrent dans des fenêtres différentes ou démarrent dans des répertoires différents. La dernière disposition de fenêtre enregistrée est indépendante de ces groupes.

## Disposer les onglets et les volets

| Action | Commande par défaut |
|---|---|
| Ouvrir un shell sur l’hôte actuel | **Ctrl+Shift+T** ou **+** |
| Ouvrir une nouvelle fenêtre avec un shell | **Ctrl+Shift+N**, sauf dans Fichiers où ce raccourci crée un dossier |
| Passer à l’onglet suivant ou précédent | **Ctrl+Tab** / **Ctrl+Shift+Tab** ou **Ctrl+PageDown** / **Ctrl+PageUp** |
| Accéder à un onglet d’après sa position | De **Ctrl+Alt+1** à **Ctrl+Alt+9** |
| Réorganiser les onglets | **Ctrl+Shift+Page Up** ou **Ctrl+Shift+Page Down** déplace l’onglet actif vers la gauche ou la droite. Vous pouvez aussi faire glisser un onglet et le relâcher sur le trait en surbrillance. Maintenez-le près d’un bord de la barre d’onglets pour la faire défiler. **Échap** annule le déplacement. |
| Rechercher des onglets et des volets par libellé, numéro de session ou destination SSH, ou chercher dans leur sortie | **Ctrl+Alt+P** ou la loupe à côté de **Nouveau volet**, puis **Alt+A** pour inclure toutes les sessions, **↑** ou **↓** et **Entrée** |
| Renommer un onglet et l’ensemble de ses volets | **Ctrl+Shift+R**, ou clic droit sur l’onglet puis **Renommer l’onglet**. Effacez le nom pour rétablir celui par défaut. |
| Attribuer une couleur à un onglet | Clic droit sur l’onglet puis **Couleur de l’onglet** |
| Ouvrir une copie d’un onglet | Clic droit sur l’onglet puis [**Dupliquer l’onglet**](#duplicate-a-tab) |
| Rouvrir le dernier onglet, volet ou vue fermé | [**Ctrl+Alt+Shift+T**](#reopen-a-closed-tab) |
| Scinder le volet qui a le focus | Survolez **+** ou **Nouveau volet**, [choisissez une direction](#launch-a-tab-or-split), puis cliquez sur un programme ou un outil |
| Placer un volet dans son propre onglet | Faites glisser son en-tête ou la poignée du terminal sur **Nouvel onglet** dans la barre de titre |
| Déplacer un onglet ou un volet dans une fenêtre distincte | Faites-le glisser sur [**Nouvelle fenêtre**](#move-work-to-another-window) dans la barre de titre |
| Changer le volet qui a le focus | **Ctrl+Alt+arrow** dans la direction voulue ou **Ctrl+Shift+Space** pour parcourir les volets |
| [Actionner les boutons au clavier](#press-buttons-with-the-keyboard) | **Ctrl+Alt+J** |
| Agrandir temporairement un volet | **Ctrl+Shift+Z**. Répétez le raccourci ou passez à un autre volet ou onglet pour rétablir les proportions. |
| Fermer la vue sélectionnée | **Ctrl+Shift+W** ferme la vue du terminal ou l’outil qui a le focus. Choisissez **Laisser tourner** pour détacher la vue sans arrêter la session. Vous pouvez aussi cliquer sur **×** dans l’onglet d’un volet. |
| Fermer un onglet entier | Clic du milieu sur l’onglet ou clic sur sa croix **×** |

Faites glisser une zone vide de la barre de titre pour déplacer la fenêtre. Si la fenêtre est agrandie, ce geste lui rend sa taille normale. Double-cliquez sur une zone vide pour agrandir la fenêtre ou lui rendre sa taille initiale.

Faire glisser un onglet déplace son nom et tous ses volets ensemble. Vous pouvez déplacer un onglet d’arrière-plan sans retirer le focus au volet actuel. Dans une fenêtre étroite, les onglets masquent leur bouton de fermeture, puis leur titre, à mesure que la place diminue. Survolez un onglet pour lire son nom complet ou appuyez sur **Ctrl+Alt+P** pour le rechercher.

La couleur d’un onglet apparaît sous la forme d’une teinte légère et d’un trait sur son bord inférieur. Elle convient aux thèmes clairs et sombres, suit l’onglet d’une fenêtre à l’autre et se rétablit avec la disposition enregistrée. Choisissez **Aucun** pour la retirer. Dans un script, utilisez `gladterm tab color blue`.

### Actionner les boutons au clavier

**Ctrl+Alt+J** donne le focus à la barre en haut de la fenêtre : logo, onglets, **+**, **Nouveau volet**, recherche, outils, notifications et bouton de bascule entre le chat et le terminal. Un contour désigne le bouton actif au clavier. Répétez le raccourci pour atteindre les boutons du volet que vous venez de quitter, par exemple Fichiers, Git, Éditeur, Chat ou Sessions. Appuyez une nouvelle fois pour revenir en haut. Les volets sans bouton sont ignorés.

- **Tab**, **Shift+Tab** et les touches fléchées permettent de passer d’un bouton à l’autre.
- **Entrée** ou **Espace** actionne le bouton. Maintenir la touche enfoncée ne l’actionne qu’une fois.
- Les listes de fichiers, de commits et de sessions conservent leurs propres commandes de déplacement par flèches. Les boutons à l’intérieur de leurs lignes ne font pas partie du parcours. Les messages d’un chat forment une seule étape. **Entrée** donne accès aux [boutons qu’ils contiennent](../agents.md#read-and-write-in-chat).
- **Échap** vous ramène là où vous étiez. Les raccourcis de la fenêtre fonctionnent aussi.

Tant qu’un bouton porte ce contour, le terminal ne reçoit aucune de vos frappes. Le raccourci est sans effet si une composition est en cours avec une méthode de saisie. Si le terminal que vous avez quitté se termine, le focus reste en haut jusqu’à ce que vous choisissiez un onglet. Pour changer le raccourci, modifiez **Aller aux boutons** dans les [raccourcis clavier](configuration.md#keyboard-shortcuts).

### Dupliquer un onglet

**Dupliquer l’onglet** ouvre à côté de l’original un onglet dont les volets, le nom, la couleur et la taille de texte sont identiques. Chaque terminal y ouvre un nouveau shell dans le dossier courant de l’original. Si vous aviez lancé un agent depuis GladTerm, le même lanceur démarre une nouvelle conversation. Un programme ou un agent que vous aviez lancé dans un shell ne redémarre pas : GladTerm ne rejoue jamais une commande. Fichiers, Éditeur, Git et Sessions affichent le même dossier ou les mêmes fichiers. Le texte non enregistré reste dans l’original. Les vues Lua ne sont pas dupliquées. En ligne de commande, utilisez `gladterm tab duplicate`.

### Ouvrir un onglet ou scinder un volet

Cliquez sur **+** pour ouvrir un shell dans un nouvel onglet. Survolez **+** pour ouvrir le lanceur.

Cliquez sur **Nouveau volet** à côté de **+** pour ajouter **Fichiers**, **Git** et **Sessions** sous forme d’onglets dans le panneau fixe de gauche, avec Fichiers sélectionné. GladTerm ajoute seulement les outils absents de cette fenêtre. Si les trois sont déjà ouverts, rien ne change. Lorsque vous l’ouvrez ainsi, Fichiers [suit le terminal actif de cette fenêtre](#follow-a-terminal).

Pour choisir vous-même l’emplacement, survolez **+** pour les programmes ou **Nouveau volet** pour les outils.

1. **Choisissez une destination.** Par défaut, le menu **+** propose **Nouvel onglet**. Pour **Nouveau volet**, la destination par défaut est **Panneau fixe à gauche** ; les panneaux fixes de droite et du bas sont également proposés. Ces panneaux restent visibles d’un onglet à l’autre. Les deux menus proposent **Scinder à gauche**, **Scinder à droite**, **Scinder en dessous**, **Scinder au-dessus**, **Nouvel onglet** et **Nouvelle fenêtre**. Si vous ne pouvez pas scinder le volet, agrandissez-le ou fermez une autre vue.
2. **Cliquez sur un programme ou un outil.** Dans le menu **+**, **Terminal** lance un shell. Dans une fenêtre locale, les agents installés figurent à la suite. Un clic démarre le programme d’origine de l’agent dans un terminal ou, [pour certains agents](../agents.md#launch-from-the-desktop), ouvre le chat via ACP. L’infobulle indique le mode utilisé et la commande. Faites un clic droit sur l’agent pour choisir, par exemple, **OpenCode TUI** ou **OpenCode ACP**. Dans les deux cas, la destination choisie est conservée. Dans le menu **Nouveau volet**, choisissez **Sessions**, **Fichiers**, **Éditeur** ou **Git**.

Sélectionner la destination ne lance rien. Appuyez sur **Échap** pour annuler.

Au clavier, ouvrez le menu **+** avec **Ctrl+Alt+Shift+N** et le menu **Nouveau volet** avec **Ctrl+Alt+Shift+P**. Utilisez **↑** et **↓** pour changer de ligne, **←**, **→** et **Tab** pour changer d’icône. Le nom de l’icône sélectionnée apparaît sous les icônes. **Entrée** sélectionne une destination ou lance le programme ou l’outil. **Échap** vous ramène là où vous étiez. Pour ouvrir un agent dans un nouvel onglet à partir de son nom, appuyez sur **Ctrl+Shift+P** et saisissez son nom accompagné de `terminal` ou de `acp`.

Pour ouvrir **Éditeur** dans un onglet à lui sans lancer de shell, sélectionnez **Nouvel onglet** dans **Nouveau volet** et cliquez sur **Éditeur**. Chaque choix explicite crée une nouvelle instance, même dans un panneau fixe qui contient déjà cet outil. Vous pouvez par exemple ouvrir deux volets Fichiers pour suivre des sessions différentes ou filtrer deux listes de sessions indépendamment. Un raccourci vous ramène à la dernière instance utilisée dans cette fenêtre. Pour déplacer un éditeur avec son texte non enregistré, [faites glisser son en-tête](#move-work-to-another-window).

Les nouveaux onglets, les nouveaux volets et les fenêtres de programme héritent de l’espace de travail et du répertoire courant du terminal sélectionné. Par exemple, exécutez `cd src`, puis appuyez sur **Ctrl+Shift+T** pour ouvrir un second shell dans `src`. Si le focus est sur un onglet d’outil, GladTerm peut utiliser le dernier terminal ouvert sur l’hôte d’origine de la fenêtre.

Le service lit le répertoire courant du shell ou du programme lancé par la session. Un processus enfant, par exemple un outil de compilation, peut changer de répertoire indépendamment. Si le programme s’est terminé ou que son répertoire n’est pas accessible, GladTerm reprend le répertoire de lancement de la session s’il existe encore, sinon le répertoire par défaut du service. Un répertoire de départ spécifié explicitement reste prioritaire.

Un nouveau shell s’ouvre dans Terminal. Les sessions et les brouillons des onglets masqués sont conservés. Les adaptateurs de chat peuvent redémarrer lorsque vous revenez à ces onglets.

### Réorganiser les vues

Pour garder une compilation à l’écran tout en alternant entre l’arborescence des fichiers et les modifications Git, partez du terminal où vous avez lancé la compilation.

1. Survolez **Nouveau volet**, choisissez **Scinder à droite**, puis cliquez sur **Fichiers**. Une nouvelle arborescence s’ouvre à côté du terminal. Les arborescences déjà ouvertes restent en place.
2. Avec le focus sur **Fichiers**, survolez **Nouveau volet**, choisissez **Scinder en dessous**, puis cliquez sur **Git**. Les deux outils se partagent maintenant le côté droit.
3. Faites glisser l’en-tête **Git** au **centre** de **Fichiers**. Les deux outils occupent désormais le même volet. Cliquez sur leur en-tête pour passer de l’un à l’autre. La compilation reste visible à gauche.
4. Pour revoir les deux outils en même temps, faites glisser l’en-tête **Git** jusqu’au bord inférieur de ce volet, puis relâchez-le.

Si un terminal à côté d’un outil dans un volet scindé n’a pas d’en-tête, faites glisser la poignée à six points située à gauche du numéro de session, en bas du terminal. Les en-têtes de volet et les outils déplacés depuis un panneau fixe acceptent les mêmes destinations. Déposez une vue au centre pour l’empiler, ou sur l’un des quatre bords pour scinder le volet de destination. Déplacer un terminal ne met pas fin à sa session. Pendant une seconde après un redimensionnement, le terminal affiche son nombre de colonnes et de lignes. Lorsque vous remontez dans l’historique, la position reste affichée jusqu’à votre retour en bas.

Cliquez sur un volet pour lui donner le focus, ou utilisez le clavier pour éviter d’envoyer un clic à une interface en mode texte. Le volet qui a le focus est entouré de couleur. Pour un terminal, vérifiez le numéro de session en bas du volet. Faites glisser une séparation pour redimensionner les volets adjacents ou double-cliquez dessus pour les répartir à parts égales. **Ctrl+Shift+P** donne accès à d’autres commandes.

- **Scinder à gauche**, **Scinder à droite**, **Scinder en dessous** et **Scinder au-dessus** démarrent un nouveau shell dans la direction choisie. **Passer au volet suivant** et **Volet précédent** parcourent les volets de la disposition. Utilisez **Ctrl+Alt+K** pour associer des raccourcis à ces commandes.
- **Équilibrer les volets** partage l’espace en deux parts égales à chaque séparation. **Permuter les volets** permute les volets en déplaçant chaque pile d’un seul bloc. **Déplacer le volet vers un nouvel onglet** place uniquement la vue sélectionnée dans son propre onglet.
- **Élargir le volet**, **Rétrécir le volet**, **Augmenter la hauteur du volet** et **Réduire la hauteur du volet** déplacent la séparation appropriée la plus proche par pas de cinq points de pourcentage.
- **Dernier onglet utilisé** vous ramène à l’onglet précédent. **Déplacer l’onglet vers la gauche** et **Déplacer l’onglet vers la droite** réorganisent la barre d’onglets.

### Déplacer des vues vers une autre fenêtre

Faites glisser un en-tête de volet, un onglet de panneau fixe ou la poignée à six points près du numéro de session. La surbrillance indique où la vue sera déposée.

- Pendant le déplacement, **Nouvel onglet** et **Nouvelle fenêtre** remplacent les boutons situés après les onglets de la barre de titre. **Nouvel onglet** place la vue dans son propre onglet dans cette fenêtre. **Nouvelle fenêtre** la place dans une fenêtre distincte que vous pouvez déplacer sur un autre écran. Déposez un onglet de premier niveau sur **Nouvel onglet** pour le déplacer en entier à la fin de la barre d’onglets.
- Déposez la vue sur la barre d’onglets pour insérer un onglet, sur le bord d’un volet pour le scinder ou dans un espace de travail vide pour l’occuper. Une vue seule déposée au centre d’un volet s’empile avec lui. Un groupe de volets scindés déposé au même endroit obtient son propre onglet. Cela fonctionne aussi entre fenêtres d’un même processus. Les fenêtres lancées dans des processus distincts ne peuvent pas échanger de vues.
- Les panneaux fixes acceptent des outils individuels, y compris ceux d’un autre panneau fixe.

| Élément déplacé | Ce qui se déplace |
|---|---|
| Un onglet de la barre de titre | L’onglet entier, avec ses volets, ses piles et sa vue sélectionnée. Les panneaux fixes restent dans la fenêtre d’origine. |
| Un en-tête de volet ou la poignée du terminal | La vue seulement. Le shell continue de fonctionner dans la même session. L’éditeur conserve le texte non enregistré. |
| Un onglet d’outil dans un panneau fixe | L’outil seulement. Il quitte le panneau fixe pour s’ouvrir dans la zone principale. |

Avant de déplacer une vue, terminez toute composition de texte en cours ou toute vérification de collage. Après l’envoi d’un message dans le chat, son volet peut passer dans une autre fenêtre une fois que l’agent a reçu le message, ou au bout de 15 secondes. Si une opération sur fichier est en cours, laissez-la se terminer avant de réessayer. Déplacer la dernière vue hors d’une fenêtre [ferme la fenêtre d’origine](#close-panes-and-tabs). La nouvelle fenêtre peut accueillir ses propres onglets, volets et panneaux fixes. Fermer une fenêtre laisse les autres fonctionner.

Par défaut, seule la [disposition de la fenêtre principale](#restore-a-window) est rétablie automatiquement. Enregistrez vos modifications avant de fermer une fenêtre secondaire. Pour retrouver un shell plus tard, choisissez **Laisser tourner** à la fermeture de sa fenêtre, puis reconnectez-vous depuis **Sessions**. Pour automatiser cette opération, utilisez `gladterm cli list-windows` afin de connaître l’identifiant de chaque fenêtre, même si plusieurs fenêtres partagent un processus.

## Fermer des volets et des onglets

Faites un clic droit sur un onglet pour agir dessus, même si un autre onglet est actif. **Fermer l’onglet**, **Fermer les autres onglets** et **Fermer les onglets à droite** respectent vos [paramètres de fermeture](configuration.md#closing). Choisissez **Laisser tourner** pour vous reconnecter plus tard depuis [Sessions](#reattach-and-restore), ou **Terminer les sessions** pour arrêter les programmes et supprimer leur historique de terminal. Appuyez sur **Échap** pour annuler. GladTerm demande confirmation avant d’abandonner un brouillon.

La demande de confirmation signale les sessions éventuellement encore occupées et indique le raccourci actuel du volet Sessions. Vérifiez le nombre indiqué sur le bouton rouge avant de cliquer : il n’y aura pas de seconde confirmation.

La commande **Détacher le volet** (`pane.detach`) laisse toujours la session tourner. Associez un raccourci à `tab.close`, `tab.close_others` ou `tab.close_right` pour agir sur l’onglet actif.

**Fermer l’onglet et terminer la session** arrête les programmes de l’onglet et supprime leur historique de terminal pour tout le monde. Cela concerne tous les terminaux de l’onglet, même ceux cachés dans une pile. Reconnectez d’abord les volets hors ligne et prenez le contrôle de chaque session. Enregistrez votre travail et copiez vos brouillons. Vérifiez les sessions indiquées, puis cliquez sur **Terminer la session** ou **Terminer les sessions**, ou appuyez sur **Y** pour confirmer. **Échap** annule l’opération. Si la connexion échoue, consultez **Sessions** pour savoir quels programmes tournent encore.

À la fermeture d’un onglet de chat local géré par GladTerm qui contient un message non envoyé, choisissez **Garder le brouillon, détacher** ou appuyez sur **K**. La fenêtre conserve uniquement le texte en mémoire. Pour reprendre la rédaction, rattachez-vous à la même session encore active **en en prenant le contrôle depuis cette fenêtre**. Ni une autre fenêtre ni un observateur en lecture seule ne peuvent récupérer le brouillon. Le rattachement n’envoie rien. Si l’agent s’est arrêté, lancez-en un dans ce shell pour retrouver le brouillon. S’il s’agit d’un autre agent, le pied du volet indique à quel agent le brouillon était destiné. Cette option n’est proposée que si tous les brouillons concernés peuvent être conservés et qu’aucun envoi n’est en attente. Fermer la fenêtre ou terminer la session efface le texte conservé.

Fermer le dernier onglet conserve les panneaux fixes épinglés. Une fenêtre se ferme d’elle-même une fois que son dernier onglet et son dernier panneau fixe ont été fermés ou déplacés vers une autre fenêtre. Si elle contient un brouillon conservé ou un fichier non enregistré, elle reste ouverte. La toute dernière fenêtre reste ouverte également. Dans celle-ci, choisissez **Nouveau terminal** pour ouvrir un shell ou **Afficher la barre latérale** pour ouvrir **Fichiers**, **Git** et **Sessions** sur la gauche. En présence de panneaux fixes, la zone centrale vide propose également **Nouveau terminal** s’il y a suffisamment de place. Appuyez sur **Ctrl+Shift+O** pour ouvrir **Sessions**. Sélectionnez une session et appuyez sur **Entrée** pour vous y rattacher, ou utilisez **Ctrl+Shift+T** pour ouvrir un nouveau shell. Pour [retrouver plus tard une disposition de volets](#restore-a-window), fermez la fenêtre entière en laissant les volets ouverts.

### Se déconnecter de Linux avec un travail non enregistré

Sous GNOME, un travail non enregistré retient une déconnexion, un redémarrage ou une extinction que vous lancez depuis le menu système. Cela concerne les documents modifiés, les messages de commit, les brouillons du chat, les modifications dans les Paramètres et les opérations sur des fichiers en cours. La question de GNOME cite GladTerm avec la raison, par exemple **Modifications non enregistrées**. Choisissez **Annuler**, enregistrez ou abandonnez votre travail, puis déconnectez-vous à nouveau. GNOME affiche un compte à rebours dans sa question, en général à partir de 60 secondes, puis continue. **Le texte est perdu si vous n’annulez pas à temps.** Le travail de la dernière seconde peut ne pas encore être pris en compte. GladTerm n’empêche jamais l’ordinateur de se mettre en veille.

| Bureau | Ce qui se passe |
|---|---|
| GNOME | Il pose la question décrite ci-dessus, si GladTerm a une entrée dans le menu des applications. Une AppImage sans entrée n’est pas citée. |
| KDE Plasma sous Wayland | Il ferme d’abord toutes les fenêtres, GladTerm pose donc ses questions habituelles. KDE propose d’annuler la déconnexion après 10 secondes. Les versions récentes déconnectent après deux minutes supplémentaires. |
| Les autres, et KDE Plasma sous X11 | Ne comptez pas sur une question. Enregistrez d’abord. |

Ces règles viennent du code source des bureaux. Personne ne les a encore essayées dans une vraie session. Rien ne protège contre un plantage, une extinction forcée ou une coupure de courant. Une déconnexion n’enregistre pas la disposition. La fermeture de la fenêtre le fait, et les [agents en cours d’exécution](../agents.md#continuing-after-a-restart) l’enregistrent environ toutes les 15 secondes.

### Rouvrir un onglet fermé

Appuyez sur **Ctrl+Alt+Shift+T** ou faites un clic droit sur un onglet et choisissez **Rouvrir le dernier élément fermé**. Ce que vous avez fermé en dernier revient : un onglet, un volet d’un onglet ou une vue d’un panneau fixe. Répétez l’opération pour remonter plus loin. Chaque fenêtre conserve les 10 derniers de ces éléments, tous types confondus, uniquement en mémoire.

Un onglet retrouve sa place, ses volets, son nom et sa couleur. Un volet ou une vue retrouve sa pile ou sa division, et un panneau fixe sa taille. Si cet emplacement n’existe plus, un terminal reçoit son propre onglet et une vue son panneau fixe habituel.

| Situation à la fermeture | Ce que vous retrouvez |
|---|---|
| Vous avez laissé la session tourner | La même session. Si une autre fenêtre la contrôle désormais, vous l’observez. |
| Vous avez terminé la session, ou elle s’est terminée plus tard | Un nouveau shell dans son dernier dossier. Les commandes ne sont pas rejouées. |
| L’onglet contenait un agent avec une conversation | La dernière conversation, ou un nouveau shell si vous aviez quitté l’agent. Cela ne fonctionne que si [**Reprendre les conversations des agents**](../agents.md) est activé. |
| Il affichait Fichiers, Éditeur, Git ou Sessions | Le même dossier et ce que Fichiers suivait, ainsi que tous les fichiers de l’éditeur. Le texte abandonné est perdu. |
| Il affichait une extension | La vue d’une extension installée. Une vue issue d’un seul fichier Lua ne revient pas, car cela exécuterait à nouveau son script. |

Un onglet SSH fermé se reconnecte à son hôte. Si un onglet ne peut pas se rouvrir, par exemple parce que son hôte est inaccessible, il passe à la fin de la liste. Une session à laquelle vous vous rattachez par un autre moyen disparaît de la liste. Il en va de même d’une vue que vous rouvrez vous-même. Déplacer une vue, lancer `gladterm dock hide` et les vues Sessions d’un autre hôte n’ajoutent rien à la liste. Pour un seul fichier fermé dans l’éditeur, appuyez sur **Ctrl+Shift+F4** dans celui-ci. Si la fermeture du dernier onglet entraîne celle de sa fenêtre, une autre fenêtre ouverte sur le même hôte peut rouvrir l’onglet, mais pas les volets et les vues fermés avant lui. La fermeture d’une fenêtre entière efface sa liste. Retrouvez les sessions encore actives dans [Sessions](#reattach-and-restore). En ligne de commande, `gladterm tab reopen` ignore les volets, les vues et les onglets qui contiennent un terminal sur un autre hôte et rouvre le dernier onglet fermé entièrement situé sur cet ordinateur. Le raccourci et le menu permettent de retrouver ce qu’elle a ignoré.

## Panneaux fixes et outils du projet

Le [menu **Nouveau volet**](#launch-a-tab-or-split) permet de placer un outil dans un onglet ou un volet particulier. Pour retrouver un outil là où vous l’avez laissé, utilisez son raccourci ou sa commande. Si l’outil est fermé, la commande l’ouvre dans un panneau fixe. Un outil placé dans un volet appartient à son onglet. Un panneau fixe épinglé reste visible lorsque vous changez d’onglet.

| Vue | Raccourci |
|---|---|
| [Sessions](#sessions-and-notifications) | **Ctrl+Shift+O** |
| [Fichiers](#browse-local-folders) | **Ctrl+Shift+B** |
| [Éditeur](#edit-a-local-file) | **Ctrl+Shift+K** |
| [Git](#inspect-git-changes) | **Ctrl+Shift+G** |

Ces raccourcis donnent le focus à la vue. Dans Fichiers ou Git, **Échap** rend le focus au terminal. Les notifications ne sont pas une vue : leur [liste](#read-notifications) s’ouvre sous la cloche de la barre de titre.

Les raccourcis de la fenêtre fonctionnent depuis toutes les vues. Une vue garde la priorité pour ses propres raccourcis, par exemple **Ctrl+Shift+N** pour créer un dossier dans Fichiers. Pour que ce type de raccourci agisse sur la fenêtre, cliquez d’abord sur le terminal.

### Scinder un panneau fixe épinglé

Pour garder un projet visible en passant d’un shell à un autre, partez d’un seul terminal.

1. Cliquez sur **Nouveau volet**. Fichiers s’ouvre à gauche, suivi des onglets Git et Sessions.
2. Cliquez sur un fichier texte. **Éditeur** s’ouvre entre Fichiers et le terminal, dans le même panneau fixe. Fichiers garde sa largeur si la fenêtre peut accueillir les deux. Lorsque vous fermez le dernier éditeur du panneau, celui-ci reprend sa largeur précédente. L’éditeur suivant ouvert à cet endroit prend la même largeur que le dernier.
3. Donnez le focus au terminal et appuyez sur **Ctrl+Shift+T**. Le panneau fixe reste en place. Faites glisser sa séparation intérieure pour donner plus de place à l’éditeur.
4. Pour placer l’éditeur sous Fichiers, faites glisser son en-tête sur le bord inférieur de Fichiers. Pour les regrouper sous forme d’onglets, déposez-le au centre. Faites un clic droit sur l’en-tête pour déplacer l’éditeur vers le panneau fixe de droite ou du bas. GladTerm mémorise cet emplacement avec la disposition.

- Un outil seul porte un simple titre. Les outils empilés partagent une barre d’onglets, dans les panneaux fixes comme dans les volets scindés. Les onglets de Fichiers, Éditeur, Git et Sessions n’affichent qu’une icône. Survolez l’onglet pour lire son nom. Si plusieurs vues Fichiers, Éditeur ou Git sont ouvertes, un numéro figure à côté de l’icône. Les terminaux, les agents et les vues d’extensions gardent leur nom. Un terminal seul à côté d’outils garde toute sa hauteur.
- Vous pouvez scinder le volet d’un panneau fixe en déposant un outil sur l’un des quatre bords. Vous pouvez aussi y faire glisser un onglet de premier niveau contenant un seul outil. Pour en sortir un outil, faites glisser son onglet sur un volet scindé, sur l’espace de travail vide ou sur la partie vide de la barre d’onglets. Les autres outils restent épinglés.
- Les panneaux fixes n’acceptent que des outils. Pour regrouper un outil avec Terminal ou Chat, cliquez sur l’épingle dans l’en-tête de l’outil : sa pile est désépinglée et rejoint l’onglet actif. Les autres volets du panneau fixe restent épinglés. Cliquez à nouveau sur l’épingle pour rendre une pile d’outils accessible depuis tous les onglets.
- Pour choisir sur quel bord placer la pile, sélectionnez l’outil, faites un clic droit sur l’onglet de premier niveau et choisissez **Déplacer la vue vers le panneau de gauche**, **Déplacer la vue vers le panneau de droite** ou **Déplacer la vue vers le panneau du bas**.
- Faites glisser le bord intérieur du panneau fixe pour le redimensionner. Double-cliquez sur la poignée pour rétablir sa taille par défaut.
- Faites un clic droit sur l’en-tête du panneau fixe pour déplacer son outil actif vers un autre bord.
- Cliquez sur **Fermer la vue** pour retirer seulement la vue sélectionnée. Un clic du milieu sur l’onglet d’une vue la ferme directement. Fermer la dernière vue retire le panneau fixe.
- Pour ouvrir une [vue Lua personnalisée](../extensions/README.md#dock-views), appuyez sur **Ctrl+Shift+P** et recherchez la vue par son nom.

### Parcourir les dossiers locaux

Ouvrez **Fichiers** avec **Ctrl+Shift+B**. Choisissez un répertoire de départ avec `gladterm open --cd "$PWD"`. Fichiers, Éditeur et Git utilisent le système de fichiers de l’ordinateur sur lequel tourne l’application de bureau, même lorsqu’un terminal d’un autre hôte est au premier plan. Pour un [dossier distant monté](remote.md#open-a-mounted-remote-folder), le nom de l’hôte précède le chemin ou s’affiche au-dessus si le volet est étroit. Survolez le chemin pour le lire en entier.

Le pied du volet affiche les permissions Unix de l’entrée sélectionnée, sous forme symbolique et octale. Pour un fichier, il indique aussi sa taille. Survolez-la pour voir le nombre exact d’octets. La sélection d’un dossier ne calcule jamais la taille cumulée de son contenu. Une icône de lien signale les liens symboliques. Cliquez sur l’entrée pour ouvrir sa cible.

Dans les grands dossiers, Fichiers affiche un premier lot d’entrées pendant qu’il termine le tri de la liste complète en arrière-plan. Tant que la vue est visible, elle surveille les dossiers dépliés. Si votre système de fichiers ne peut pas signaler les changements, cliquez sur **Actualiser** pour recharger l’arborescence.

#### Accéder à un dossier

- Cliquez sur le chemin ou appuyez sur **Ctrl+L** dans Fichiers. Cela ouvre également le [menu du dossier](#change-the-project-of-files-and-git), qui se referme dès que vous commencez à saisir du texte. Saisissez un chemin absolu, un chemin relatif au dossier affiché, `~` ou `~/src`. Les espaces et retours à la ligne autour d’un chemin collé sont ignorés, y compris dans l’éditeur. Appuyez sur **Entrée** pour l’ouvrir. Un chemin de fichier ouvre son dossier parent dans Fichiers et le fichier dans l’éditeur. **Échap** rétablit l’adresse actuelle. Lorsque le terminal a le focus, **Ctrl+L** reste réservé au programme en cours d’exécution.
- Les flèches en haut à gauche de l’adresse correspondent à **Retour**, **Suivant** et **Dossier parent**. Le champ d’adresse accepte également **Alt+Left**, **Alt+Right** et **Alt+Up**. Chaque volet Fichiers mémorise ses 128 derniers emplacements. Cliquez sur la flèche circulaire à côté de **Dossier parent** pour actualiser l’arborescence.
- Si l’ouverture du dossier échoue, l’arborescence actuelle reste en place. Corrigez l’adresse et appuyez à nouveau sur **Entrée**, ou cliquez ailleurs pour rétablir l’adresse.
- Changer d’adresse n’exécute pas de commande dans le shell. Celui-ci reste dans son répertoire courant. Pour l’y amener également, [changez le répertoire du terminal](#change-the-terminal-directory).

#### Ouvrir et sélectionner

- Cliquez sur un fichier pour l’afficher dans l’éditeur. Le focus reste sur Fichiers : **Suppr**, **F2** et **Ctrl+C** agissent sur le fichier sélectionné, et le texte que vous saisissez n’arrive jamais dans le document. Double-cliquez sur le fichier, appuyez sur **Entrée** ou choisissez **Ouvrir dans l’éditeur** pour passer dans l’éditeur. Si son onglet se trouve derrière ce volet Fichiers ou dans un autre onglet de la fenêtre, un clic y prépare le document en laissant Fichiers au premier plan.
- Cliquez sur un dossier pour le déplier. Faites un clic droit dessus et choisissez **Définir comme dossier racine**, ou appuyez sur **Entrée**, pour en faire la racine de l’arborescence. Si Fichiers suivait un terminal, il cesse de le suivre.
- Faites un clic droit sur un fichier ou un dossier pour copier son chemin, son chemin relatif ou son nom. **Copier l’arborescence des fichiers**, dans le menu d’un dossier, [copie sa structure sous forme de texte](#copy-a-file-tree).
- Choisissez **Ouvrir le dossier parent** pour voir le dossier parent dans le gestionnaire de fichiers du bureau, ou **Ouvrir avec l’application par défaut** pour ouvrir l’entrée elle-même.

#### Utiliser le menu du dossier racine

- Cliquez sur **Actions du dossier**, le bouton à trois traits au bout de l’adresse, ou faites un clic droit sur ce bouton ou sur une zone vide. Le menu propose les mêmes commandes que pour tout autre dossier, à l’exception de **Définir comme dossier racine** et de **Copier le chemin relatif**.
- **Couper**, **Copier**, **Renommer…**, **Dupliquer**, **Déplacer vers…** et **Mettre à la corbeille…** n’ont pas de raccourci pour le dossier racine. Ces commandes ainsi que **Copier le nom** sont désactivées à la racine d’un système de fichiers, par exemple `/`.
- Après un changement de nom ou un déplacement, Fichiers affiche le dossier à son nouvel emplacement. Après **Mettre à la corbeille…**, il affiche le dossier parent et ne suit plus de terminal. **Dupliquer** place la copie à côté du dossier racine et indique son emplacement.

#### Créer, renommer, copier et coller

- Choisissez **Nouveau fichier** ou **Nouveau dossier** dans le menu contextuel. Sur un dossier, la nouvelle entrée est créée à l’intérieur ; sur un fichier, elle est créée à côté de lui. Choisissez ces commandes depuis **Actions du dossier** pour agir sur le dossier racine, même si l’arborescence est vide ou qu’un sous-dossier est sélectionné. Saisissez un nom simple et appuyez sur **Entrée** pour créer l’entrée, ou sur **Échap** pour annuler.
- Faites un clic droit sur une entrée et choisissez **Renommer…**, ou appuyez sur **F2** lorsque la sélection est dans Fichiers. Saisissez le nouveau nom et appuyez sur **Entrée**. Pour un fichier, seule la partie qui précède l’extension est sélectionnée ; l’extension est donc conservée. Appuyez sur **Ctrl+A** pour remplacer le nom complet ou sur **Échap** pour annuler. Si le document est ouvert dans l’éditeur, il reste ouvert au nouveau chemin.
- Choisissez **Copier** ou **Couper**, puis faites un clic droit sur le dossier de destination et choisissez **Coller**. Sur un fichier, la commande colle dans le dossier qui le contient. Dans une zone vide, elle colle à la racine actuelle. Les volets Fichiers d’un même processus GladTerm partagent un presse-papiers, même d’une fenêtre à l’autre. Avec Couper, l’original reste en place tant que le collage n’a pas réussi. Pour des dossiers coupés, une confirmation est demandée avant le collage.
- Une entrée existante n’est jamais écrasée.
- Les copies de dossiers incluent les fichiers cachés et conservent les liens symboliques qu’ils contiennent en tant que liens. La présence d’un fichier spécial, comme un socket, empêche la copie. Les dates de modification sont conservées. Si GladTerm détecte un changement pendant l’opération, il vous invite à vérifier la copie. Copier de nombreux petits fichiers vers un lecteur réseau prend plus de temps : GladTerm attend que le lecteur ait enregistré chaque fichier.
- Cliquez sur **Annuler** à côté de **Mise à jour des fichiers…** pour arrêter la copie et retirer les fichiers partiellement copiés. Fermer la fenêtre annule également une copie en cours.

#### Déposer des fichiers dans GladTerm

Déposez un fichier du gestionnaire de fichiers de votre bureau sur une fenêtre GladTerm pour l’ouvrir dans l’éditeur. Une surbrillance indique où il s’ouvrira, comme lorsque vous [déplacez une vue](#move-work-to-another-window) :

- Le bord d’un volet, même dans un panneau fixe, scinde le volet et affiche le fichier dans un nouvel éditeur. Si le volet est trop petit pour être scindé, ses bords ne s’allument pas.
- Le centre d’un éditeur ouvre le fichier dans celui-ci. Le centre de tout autre volet y empile un nouvel éditeur.
- Entre deux onglets de la barre de titre, sur **Nouvel onglet** ou sur un espace de travail vide, le fichier s’ouvre dans son propre onglet. Sur **Nouvelle fenêtre**, il s’ouvre dans sa propre fenêtre.

Déposez plusieurs fichiers pour les ouvrir ensemble, jusqu’à 20 à la fois. Un dossier déposé aux mêmes emplacements s’ouvre dans Fichiers plutôt que dans l’éditeur. Si vous déposez à la fois des fichiers et un dossier, les fichiers s’ouvrent à l’endroit indiqué et le dossier dans le volet Fichiers habituel. Un même fichier peut être ouvert dans plusieurs éditeurs ; ils partagent ses modifications non enregistrées.

Le fichier d’origine ne bouge pas et les terminaux ne reçoivent rien. Le chemin désigne toujours un fichier de cet ordinateur, même si un onglet affiche un hôte distant. L’éditeur reçoit le focus. Sous Wayland, certains bureaux laissent le focus au gestionnaire de fichiers jusqu’à ce que vous cliquiez sur GladTerm.

Vous pouvez faire glisser des fichiers et des dossiers depuis un volet Fichiers vers les mêmes emplacements. Toutefois, si vous les déposez sur un volet Fichiers de la même fenêtre, ils sont [déplacés](#move-entries).

#### Faire glisser des fichiers vers un autre programme

- Faites glisser une entrée ou une sélection hors de la fenêtre pour la transmettre à un autre programme : champ de téléversement d’un navigateur, chat, gestionnaire de fichiers ou autre éditeur. Le pointeur doit d’abord sortir de la fenêtre GladTerm ; si elle est agrandie, vous ne pouvez donc pas atteindre un programme situé derrière. **Échap** annule l’opération.
- Le programme reçoit toujours une copie ; l’original reste à sa place. Un programme qui sait uniquement déplacer des fichiers ne reçoit rien. Si vous déposez les fichiers dans une autre fenêtre GladTerm, ils s’ouvrent comme s’ils provenaient du gestionnaire de fichiers.
- Certaines entrées ne peuvent pas sortir de GladTerm : les fichiers qui n’existent plus, les fichiers spéciaux comme les sockets, et tout ce qui se trouve dans un dossier réseau ou dans un dossier fourni par un programme via FUSE, par exemple SSHFS. Cette restriction s’applique aussi aux liens qui y mènent.
- Un programme exécuté dans un bac à sable, par exemple une application Flatpak, peut ouvrir uniquement les fichiers des dossiers qu’il a le droit de lire.

#### Déplacer des entrées

- Faites glisser une entrée ou une sélection sur un dossier en surbrillance pour l’y déplacer. Vous pouvez faire glisser des entrées d’un volet Fichiers à un autre dans la même fenêtre. Déposez-les sur un fichier pour les déplacer dans le dossier qui le contient. Déposez-les sur la barre d’adresse ou sur une zone vide pour les déplacer à la racine de l’arborescence actuelle. S’il n’y a pas de zone vide dans la liste, une bande portant le nom du dossier racine apparaît sous la liste pendant le déplacement. Maintenez le pointeur près du bord supérieur ou inférieur pour faire défiler la liste. Un glissement très court reste sans effet et **Échap** annule le déplacement.
- Avant l’opération, une demande de confirmation affiche les noms, l’ancien dossier et le nouveau. **Annuler** est sélectionné au départ. Cliquez sur **Déplacer** ou appuyez sur **Tab**, puis sur **Entrée**, pour confirmer.
- Si la destination est en dehors de l’arborescence, choisissez **Déplacer vers…**, saisissez le chemin d’un dossier et appuyez sur **Entrée**.
- Après un déplacement par glisser-déposer, **Coller** ou **Déplacer vers…**, un message au-dessus du pied du volet indique les entrées déplacées et leur destination. **Annuler** les remet à leur place. Si une ancienne place a été prise ou qu’une entrée a été remplacée ou de nouveau déplacée, rien ne bouge et Fichiers en indique la raison. Enregistrer un fichier dans l’éditeur le remplace également. Le message reste visible jusqu’au prochain déplacement ou jusqu’à ce que vous le fermiez.
- Un déplacement exige que la source et la destination se trouvent sur le même système de fichiers. Pour passer de l’un à l’autre, commencez par copier les fichiers et vérifiez la copie. Un déplacement en cours ne peut pas être interrompu.
- Déplacer, renommer et copier nécessitent un système de fichiers de destination qui accepte le renommage atomique sans écraser d’entrée existante. Si ce n’est pas le cas, GladTerm laisse l’original en place. Utilisez plutôt votre gestionnaire de fichiers.

#### Dossiers protégés et corbeille

- Votre dossier personnel, les dossiers déclarés dans `~/.config/user-dirs.dirs` comme le bureau et les documents, ainsi que `~/.config`, `~/.local` et `~/.ssh` bénéficient d’une protection supplémentaire. Avant de déplacer, de renommer ou de mettre à la corbeille l’un de ces dossiers ou un dossier qui en contient un, même indirectement, Fichiers affiche toujours un avertissement et demande confirmation.
- Choisissez **Mettre à la corbeille…** et vérifiez le chemin. La boîte de dialogue sélectionne d’abord **Annuler**. Cliquez sur **Mettre à la corbeille** ou appuyez sur **Tab**, puis sur **Entrée**, pour confirmer. Enregistrez ou abandonnez les modifications dans tout éditeur ouvert avant de déplacer le fichier ou son dossier parent vers un autre dossier ou vers la corbeille. Si la corbeille est indisponible, l’opération échoue sans supprimer l’original. Pour restaurer une entrée, utilisez le gestionnaire de fichiers de votre bureau.

#### Changer de répertoire dans le terminal

Lorsque le shell local affiche son invite, faites un clic droit sur un dossier, ou ouvrez **Actions du dossier** pour le dossier racine, et choisissez **Changer de dossier dans le terminal**. Sans [script de démarrage](../startup.md#marks-of-prompts-and-commands), les nouveaux onglets Bash et Zsh créés avec la configuration par défaut changent immédiatement de répertoire à l’aide d’un raccourci du shell. Le texte présent à l’invite n’est pas envoyé. Les deux shells actualisent aussitôt leur invite. Le répertoire affiché dépend des réglages de l’invite de votre shell.

Si un ancien shell ou un shell personnalisé vous demande de vérifier le collage, partez d’une invite vide, vérifiez la destination, confirmez le collage et appuyez sur **Entrée**. Pour changer de répertoire en un clic, vous pouvez aussi ouvrir un nouvel onglet avec les réglages par défaut.

#### Icônes, liste et détails

Cliquez sur le bouton d’affichage au-dessus de l’adresse, ou appuyez sur **Alt+V** dans l’arborescence pour parcourir son menu à l’aide des touches fléchées, d’**Entrée** et d’**Échap**. Le bouton affiche l’icône du mode actuel. Dans la palette de commandes, ces modes se trouvent sous **Fichiers en icônes**, **Fichiers en liste** et **Fichiers en tableau**.

- **Vue en liste** présente l’arborescence. Seuls les noms sont lus, sauf si vous choisissez un autre critère de tri.
- **Vue détaillée** ajoute des colonnes à l’arborescence. Cliquez sur un titre pour trier selon cette colonne, puis à nouveau pour inverser l’ordre. Un petit triangle signale la colonne de tri. Faites glisser le bord droit d’un titre pour modifier la largeur. Faites glisser un titre sur un autre pour déplacer la colonne. Maintenez **Shift** et tournez la molette pour faire défiler horizontalement. Faites un clic droit sur les titres pour choisir les colonnes de propriétés générales, de documents, d’images, d’audio et de vidéo. **Colonnes par défaut** rétablit **Taille** et **Modifié**.
- **Vue en icônes** affiche un dossier à la fois avec de grandes icônes. Les images, PDF, vidéos et polices ont un petit aperçu, parfois généré avec les [outils pour d’autres formats](#preview-other-formats). Cliquez pour sélectionner, double-cliquez pour ouvrir. Les flèches déplacent la sélection dans les quatre directions. Maintenez **Ctrl** et tournez la molette pour changer la taille des icônes.

La taille d’un dossier correspond au nombre d’entrées directement à l’intérieur de celui-ci, par exemple **12 éléments**. Les nombres dans les noms sont triés selon leur valeur : `file2` précède donc `file10`. **Trier par** gère le tri dans les trois modes et garde **Dossiers en premier** activé à moins que vous ne le désactiviez. **Ctrl+H** masque ou affiche les noms commençant par un point, et **Alt+I** les fichiers que Git ignore. Chaque volet garde son propre mode d’affichage. Les nouveaux volets reprennent le dernier choix.

Lorsque **Afficher les fichiers ignorés** est désactivé, Fichiers laisse de côté ce que les règles de Git excluent, comme `target/` ou `node_modules/`. Les fichiers `.gitignore`, `.git/info/exclude` et votre fichier d’exclusion global sont pris en compte. Un fichier suivi reste visible même si une règle lui correspond. La liste suit les changements de règles dans le projet. Après une modification de votre fichier global, actualisez l’arborescence. Si vous ouvrez un dossier ignoré comme racine, ses fichiers apparaissent. Un dossier dont le propre `.gitignore` exclut tout son contenu, comme `.venv/` ou `.ruff_cache/`, est masqué lui aussi, sauf s’il contient un fichier suivi ou constitue lui-même un dépôt. Si Git ne peut pas lire un dépôt, ses fichiers restent visibles. En dehors d’un dépôt, cette option ne change rien.

#### Rechercher, dupliquer et examiner des entrées

- Saisissez le début d’un nom pour y accéder. Répétez une lettre pour passer au nom suivant qui commence par cette lettre. Les méthodes de saisie fonctionnent ici aussi.
- Appuyez sur **Ctrl+F** pour **Filtrer les noms**. Seuls restent les noms qui contiennent le texte et les dossiers qui y mènent. Le filtre porte sur les dossiers dépliés. **Entrée** ou **↓** ramène à l’arborescence ; **Échap** retire le filtre. Ouvrir un autre dossier racine le retire aussi. Une entrée sélectionnée que le filtre masque ne fait plus partie de la sélection tant que son nom n’est pas à nouveau visible.
- **Dupliquer** ou **Ctrl+D** copie les entrées sélectionnées à côté des originales sous les noms `name copy.ext`, puis `name copy 2.ext`. Aucun fichier n’est écrasé.
- **Propriétés** ou **Alt+Enter** affiche le type, le chemin complet, la cible du lien, la taille, les dates, le propriétaire, le groupe, les permissions, les autres liens physiques, l’inode, les étiquettes, l’adresse de téléchargement et l’état Git de l’entrée. Viennent ensuite les informations tirées du contenu. Les valeurs absentes du fichier ne sont pas affichées. Faites défiler avec la molette, les flèches, **Page Up**, **Page Down**, **Home** ou **End**. Cliquez sur une valeur pour la copier, ou atteignez-la avec **Tab** et appuyez sur **Entrée**. Pour un dossier, cliquez sur **Calculer** pour calculer la taille totale de son contenu. **Annuler** ou la fermeture de la boîte de dialogue interrompt le calcul. Dans un terminal, `gladterm file properties` affiche les mêmes valeurs, avec `--total` pour un dossier et `--checksum` pour un fichier.
  - Images, y compris les photos HEIC : dimensions, orientation, couleurs et profil colorimétrique ; pour les données Exif d’une photo, date, appareil, objectif, exposition, flash, logiciel, artiste, droits d’auteur, description et position GPS. GladTerm ne fait jamais de recherche à partir de cette position.
  - Audio et vidéo : métadonnées, durée, dimensions de l’image, conteneur, codecs, fréquence d’échantillonnage, canaux et langues des sous-titres. La plupart de ces informations nécessitent FFmpeg.
  - Documents PDF : titre, auteur, sujet, mots-clés, logiciels, dates, nombre de pages et version. Ces informations nécessitent Poppler.
  - Documents bureautiques (`.docx`, `.xlsx`, `.pptx`, `.odt`, `.ods`, `.odp` et leurs modèles) : titre, auteur, dernière personne à avoir modifié le document, sujet, mots-clés, description, logiciel, dates et nombre de pages, de mots, de feuilles ou de diapositives, dans la mesure où le logiciel a enregistré ces informations. Cette section n’apparaît pas pour les documents de plus de 128 Mo ni pour les anciens fichiers `.doc`, `.xls` et `.ppt`.
  - Textes : encodage, fins de ligne et nombre de lignes, de mots et de caractères. Au-delà de 4 Mo, seul l’encodage est indiqué.
  - Archives : format, nombre de fichiers et de dossiers, taille décompressée, compression et présence ou non d’un chiffrement. L’énumération s’arrête au bout de 5 secondes ; pour une grosse archive tar compressée, il se peut que seul le format apparaisse.
  - Polices : famille, style, version, créateur, droits d’auteur, licence, graisse, axes d’une police variable, nombre de polices dans le fichier, systèmes d’écriture, nombre de caractères et de glyphes. Vous pouvez aussi voir si la police est à chasse fixe ou en couleurs. Les fichiers WOFF et WOFF2 compressés peuvent aller jusqu’à 32 Mo.
  - Programmes et bibliothèques pour Linux, macOS et Windows : format, système, processeurs et architecture 32 ou 64 bits.
  - Sur un lecteur réseau, seules les propriétés générales apparaissent, car la lecture du contenu peut être longue.
- Cliquez dans une zone vide pour tout désélectionner. Le pied du volet indique alors l’espace libre du système de fichiers. En mode icônes, faites glisser le pointeur depuis une zone vide pour tracer un rectangle de sélection. Maintenez **Ctrl** pour ajouter des entrées à la sélection.

#### Sommes de contrôle des fichiers

Une somme de contrôle indique si un téléchargement est complet et n’a pas été modifié. Choisissez **Sommes de contrôle…** dans le menu d’un fichier ou dans le menu de l’éditeur.

- **Un seul fichier.** La fenêtre calcule immédiatement les sommes de contrôle. Sélectionnez-en d’autres et cliquez sur **Calculer**. GladTerm mémorise la sélection, séparément pour un fichier et pour plusieurs. **Réinitialiser** rétablit la sélection par défaut et relance le calcul. Cliquez sur le bouton de copie à côté d’une valeur pour la copier.
- **Comparer.** Collez la somme de contrôle indiquée sur le site web, ou un lien `ed2k://`, dans le champ en haut. Si vous collez une liste, gardez une entrée par ligne pour que GladTerm puisse retrouver le nom de fichier complet, espaces comprises. GladTerm reconnaît l’algorithme à la longueur et le calcule même s’il n’est pas sélectionné.
- **Plusieurs fichiers ou un dossier.** **Créer** établit la liste de tous les fichiers, y compris ceux des dossiers. **Copier la liste** ou **Enregistrer la liste…** fournit le format que lisent `sha256sum` et les programmes similaires. CRC32 donne un fichier `.sfv` et ED2K des liens eMule. Plusieurs algorithmes partagent une même liste.
- **Vérifier.** Choisissez **Vérifier les sommes de contrôle…** dans le menu d’une liste telle que `SHA256SUMS`, `app.iso.sha256` ou `files.sfv`. La fenêtre affiche les fichiers différents, manquants ou illisibles. Cochez **Afficher tous les fichiers** pour voir aussi les autres. Les noms qui mènent hors du dossier de la liste ne sont jamais lus.

Utilisez SHA-256 si vous avez le choix. Un bouclier barré signale les algorithmes qui ne sont pas sûrs. MD5 et SHA-1 restent utiles pour comparer un fichier avec une ancienne liste, mais quelqu’un peut fabriquer un fichier différent ayant la même valeur. CRC32, CRC32C, CRC64, Adler-32 et XXH64 ne détectent que les dommages accidentels.

#### Extraire et compresser des archives

Faites un clic droit sur une archive et choisissez **Extraire**. L’éditeur présente les mêmes trois boutons au-dessus de la liste des entrées d’une archive ouverte.

- **Extraire dans le dossier « NOM »** crée à côté de l’archive un dossier portant son nom. Si tout le contenu se trouve déjà dans un seul dossier de ce nom, vous obtenez ce dossier, sans second dossier autour de lui.
- **Extraire ici** place les entrées à côté de l’archive.
- **Extraire vers…** vous invite à choisir un dossier à l’aide du sélecteur de dossiers de votre bureau.

Une archive chiffrée vous demande son mot de passe, et vous le redemande s’il est incorrect.

Un fichier ZIP provenant d’un ancien programme, ou d’un Windows chinois ou japonais, n’indique souvent pas comment ses noms sont écrits. Sous Linux et macOS, GladTerm déduit alors l’encodage de l’ensemble de ces noms, par exemple GBK ou Shift_JIS, puis affiche et extrait des noms lisibles. Quelques noms courts peuvent mener à une mauvaise déduction. Les fichiers sont tout de même complets, seuls leurs noms ne sont pas lisibles. Un nom qui n’a pas de sens dans l’encodage reste tel quel. Sous Windows, 7-Zip utilise l’encodage du système.

Pour créer une archive, sélectionnez des fichiers et des dossiers, faites un clic droit dessus et choisissez **Compresser…**. Saisissez un nom et choisissez **ZIP**, **7z**, **tar.gz**, **tar.xz** ou **tar.zst**. La nouvelle archive est placée à côté des entrées, ou dans le dossier qui les contient toutes. Les archives ZIP et 7z peuvent être protégées par mot de passe. Les deux utilisent AES-256 ; l’Explorateur Windows ne sait pas ouvrir les archives ZIP ainsi chiffrées. Une archive ZIP laisse toujours visibles les noms de ses entrées. Pour le format 7z, **Masquer les noms de fichiers** les chiffre également. Le mot de passe d’une archive ZIP peut comporter jusqu’à 99 lettres, chiffres et symboles d’un clavier américain. **tar.zst** apparaît si `zstd` est installé.

**Rapide**, **Normale** et **Minimale** permettent de privilégier la rapidité ou la petite taille du résultat, quel que soit le format. Le réglage **Minimale**, qui vise le fichier le plus petit, peut prendre plusieurs fois plus de temps que **Normale**. En 7z et tar.xz, **Minimale** peut nécessiter jusqu’à environ 700 Mo de mémoire. **Normale** peut utiliser jusqu’à 60 % de la mémoire sur un ordinateur doté de nombreux processeurs.

Rien n’est jamais écrasé. Si le nom est déjà pris, la nouvelle entrée reçoit un numéro, par exemple `name 2.ext`. Si deux fichiers d’une archive ZIP, 7z ou RAR ont le même nom, les deux arrivent, le second sous le nom `name_1.ext`. Sous macOS et Windows, cela inclut les noms qui ne diffèrent que par les majuscules et minuscules, comme `README` et `readme`. Dans une archive tar, un fichier plus tardif remplace un fichier antérieur de même nom, sous macOS et Windows aussi si seule la casse diffère, car c’est ainsi que tar enregistre les mises à jour. La bande au-dessus de l’arborescence affiche l’opération en cours et propose **Annuler**. Le résultat apparaît seulement une fois terminé. Après un clic sur **Annuler** ou une erreur pendant l’extraction, il ne reste rien. Si **Extraire ici** ou **Extraire vers…** échoue plus tard, au moment de mettre en place plusieurs entrées terminées, celles qui sont déjà en place restent et le message en nomme jusqu’à trois. Supprimez-les avant de réessayer, sinon elles arrivent en double. Si c’est le processus GladTerm lui-même qui est arrêté de force, il peut rester un dossier caché dont le nom commence par `.gladterm-archive-` et se termine par quelques caractères supplémentaires. Vous pouvez le supprimer.

GladTerm traite toute archive comme une source non fiable :

- Une entrée ne peut pas sortir du dossier d’extraction.
- Les liens symboliques qui pointent hors du dossier sont ignorés. Il en va de même des liens vers d’autres liens dont la cible n’existe pas, des liens vers un nom que le dossier contient déjà, des liens portant un nom que deux entrées d’un fichier ZIP reçoivent quand GladTerm rend lisibles d’anciens noms et, sous Windows, des noms interdits par le système. Un message les énumère.
- Les programmes perdent leurs bits setuid et setgid.
- Une archive tar contenant des fichiers de périphérique, des noms comportant `..` ou des liens physiques vers des fichiers externes est refusée en bloc : rien n’est extrait. Sous Windows, les entrées comportant `..` dans leur nom restent dans le dossier ; les liens physiques vers des fichiers externes sont ignorés et signalés par un message, et les fichiers de périphérique deviennent des fichiers vides.
- L’archive est également refusée en bloc si le nom ou la cible d’un lien que 7-Zip refuse contient un saut de ligne ou ` : `, ou si 7-Zip refuse un très grand nombre de liens.
- Une archive peut occuper beaucoup plus d’espace une fois décompressée : avant d’extraire une archive d’origine inconnue, vérifiez l’espace disponible. Pour une archive tar compressée, il faut de la place à la fois pour le tar décompressé et pour les fichiers qu’il contient.
- Sous Windows, les liens d’une archive nécessitent le droit de créer des liens symboliques, par exemple celui accordé par le mode développeur.

Sous Windows et macOS, les fichiers extraits d’une archive téléchargée conservent sa marque de provenance ; le système continue ainsi à vérifier les programmes qu’elle contient avant de les lancer.

GladTerm transmet les mots de passe à 7-Zip par un tube, jamais sur une ligne de commande où d’autres programmes pourraient les lire. Les scripts peuvent utiliser [`gladterm file extract` et `gladterm file compress`](../cli.md#files-editor-and-git).

Les paquets GladTerm incluent la version officielle de 7-Zip ; GladTerm n’en utilise aucune autre. Sous Windows, elle lit également les formats basés sur tar. Linux et macOS utilisent pour ceux-ci le `tar` du système. Sous Linux, selon le format, il lui faut `gzip`, `bzip2`, `xz` ou `zstd`.

#### Copier une arborescence de fichiers

Cliquez sur **Actions du dossier** à la fin de l’adresse et choisissez **Copier l’arborescence des fichiers** pour copier l’arborescence du dossier racine. Pour un autre dossier, faites un clic droit dessus et choisissez la même commande. Le dernier bouton au-dessus de l’adresse, **Replier tous les dossiers**, replie tous les sous-dossiers ouverts.

Le texte ressemble à la sortie de `tree`, avec les dossiers en premier comme dans Fichiers. Il couvre les dossiers sur disque, même repliés. Il inclut les entrées cachées, même quand Fichiers les masque, mais exclut `.git` ainsi que tout ce que les règles d’exclusion de Git écartent, par exemple `target/` ou `node_modules/`. Les fichiers `.gitignore` s’appliquent même en dehors d’un dépôt. Le dossier que vous choisissez de copier figure dans le résultat même si une règle l’exclut. Un lien symbolique apparaît sous la forme `name -> target` et n’est pas suivi. Si un dossier est illisible, l’arborescence indique l’erreur correspondante.

La liste s’arrête à 20 000 entrées ou à 64 niveaux de dossiers ; sa dernière ligne le signale si cette limite est atteinte. Un message au-dessus de l’arborescence confirme la copie et indique le nombre d’entrées. Fermer le volet annule une copie en cours.

#### Indicateurs Git et sélections

**État Git.** Dans un arbre de travail, un **A** vert indique un fichier ajouté ou non suivi, un **M** ambre une modification ou un changement de nom, et un **U** rouge un conflit. Un dossier résume les changements dans ses descendants. Un **D** rouge suivi d’un nombre indique le nombre de fichiers supprimés. Les marques en bas du volet portent sur toute l’arborescence affichée. Par exemple, **D2** signifie que Git signale deux suppressions.

L’état se charge en arrière-plan. Les indicateurs peuvent être absents si Git est indisponible, si le dépôt utilise des filtres clean ou process ou définit des hooks dans sa configuration Git, ou encore si la requête d’état dépasse le délai imparti ou renvoie plus de 256 Kio. Consultez `git status` dans le terminal pour obtenir la liste complète.

**Sélectionner plusieurs entrées.** Faites un Ctrl-clic pour sélectionner ou désélectionner un fichier ou un dossier. Faites un Shift-clic ou maintenez Shift pendant que vous vous déplacez avec **↑**, **↓**, **Home** ou **End** pour sélectionner une plage. **Ctrl+A** sélectionne toutes les lignes affichées, y compris les descendants des dossiers dépliés. **Échap** revient à une seule sélection. Le pied du volet indique le nombre d’entrées sélectionnées, les permissions communes ou **Mixte**, ainsi que la taille totale des fichiers sélectionnés individuellement.

Faites un clic droit sur n’importe quelle ligne sélectionnée pour agir sur le groupe. Les noms ou chemins copiés apparaissent dans l’ordre de l’arborescence, un par ligne. Les commandes de copie et de coupe, le glisser-déposer, **Déplacer vers…** et **Mettre à la corbeille…** ne traitent qu’une fois un dossier sélectionné et ses descendants. Si un conflit de noms est détecté avant le transfert, le lot est arrêté. Si une erreur ou une annulation interrompt le lot par la suite, les entrées déjà transférées restent à destination. Vérifiez les deux dossiers avant de réessayer.

#### Raccourcis de Fichiers

Utilisez **↑** et **↓** pour sélectionner une entrée sans l’ouvrir. **→** ouvre un dossier dans l’arborescence. **←** le ferme ou sélectionne son parent. **Home** et **End** passent à la première et à la dernière entrée. **Page Up** et **Page Down** avancent ou reculent d’un écran. Les raccourcis ci-dessous fonctionnent dans l’arborescence et son menu contextuel. Lors de la modification d’un nom ou d’un chemin, les raccourcis du presse-papiers agissent sur le texte.

| Action | Raccourci |
|---|---|
| Ouvrir un fichier dans l’éditeur ou prendre un dossier comme racine | **Entrée** |
| Utiliser le dossier sélectionné comme répertoire du terminal | **Alt+T** |
| Ouvrir avec l’application par défaut | **Ctrl+Enter** |
| Afficher le dossier parent | **Alt+R** |
| Revenir en arrière, avancer ou remonter au dossier parent | **Alt+Left**, **Alt+Right** ou **Alt+Up** |
| Afficher ou masquer les fichiers cachés | **Ctrl+H** |
| Afficher ou masquer les fichiers que Git ignore | **Alt+I** |
| Filtrer les noms | **Ctrl+F** |
| Choisir le mode d’affichage ou le tri | **Alt+V** |
| Ouvrir le menu de l’entrée sélectionnée, ou du dossier racine si rien n’est sélectionné | **Menu** ou **Shift+F10** |
| Dupliquer | **Ctrl+D** |
| Afficher les propriétés | **Alt+Enter** |
| Trouver les conversations avec l’IA liées à un fichier | **Alt+H** |
| Copier le chemin complet, le chemin relatif ou le nom | **Ctrl+Shift+C**, **Ctrl+Alt+C** ou **Alt+C** |
| Créer un fichier ou un dossier | **Ctrl+N** ou **Ctrl+Shift+N** |
| Couper, copier ou coller une entrée | **Ctrl+X**, **Ctrl+C** ou **Ctrl+V** |
| Renommer ou déplacer vers un autre dossier | **F2** ou **Ctrl+M** |
| Vérifier les éléments avant leur mise à la corbeille | **Suppr** |

#### Trouver les conversations associées

Faites un clic droit sur un seul fichier dans **Fichiers** ou sur le texte dans **Éditeur** et choisissez **Conversations associées**. Vous pouvez aussi appuyer sur **Alt+H** dans l’une ou l’autre vue. Dans la liste **Modifications de fichiers** de Git, cliquez sur le robot à côté d’un chemin.

GladTerm parcourt les historiques locaux de Claude Code, Codex, OpenCode et Antigravity à la recherche des demandes de modification visant ce chemin. Sélectionnez un résultat pour lire le message d’origine. Un appel d’outil peut échouer ou être refusé : une correspondance seule ne suffit donc pas à établir qui a modifié un fichier ou créé un commit. Cette recherche ne lance pas d’agent.

#### Choisir un éditeur pour une arborescence

Dans **Fichiers**, cliquez sur l’icône d’éditeur au-dessus de l’adresse. **Dernier éditeur utilisé** ouvre les fichiers dans le dernier éditeur que vous avez utilisé, ou en crée un au besoin. Pour que deux arborescences restent indépendantes, choisissez un éditeur précis pour chacune. Si plusieurs éditeurs sont ouverts, repérez les numéros correspondants dans les en-têtes de volet ou d’onglet. La liste indique également les noms des fichiers actuellement affichés.

Vous pouvez choisir un éditeur dans une autre fenêtre du même processus. Le déplacer conserve le lien avec l’arborescence. Le fermer ramène l’arborescence à **Dernier éditeur utilisé**. Les processus distincts de l’application ont chacun leur liste d’éditeurs.

#### Suivre un terminal

Lorsque vous ouvrez Fichiers à côté d’un terminal local avec **Nouveau volet** ou **Ctrl+Shift+B**, l’arborescence suit le terminal actif de cette fenêtre. Elle vous accompagne quand vous passez dans un autre onglet ou volet de terminal. Dans un onglet sans terminal local, par exemple une session SSH, elle reste associée au dernier terminal local. Si Fichiers occupe un onglet ou une fenêtre à lui seul, il n’a pas de terminal à côté de lui et suit la session depuis laquelle vous l’avez ouvert. Sans terminal sélectionné, **Nouveau volet** et **Afficher la barre latérale** démarrent dans `/` (le lecteur système sous Windows). Si vous ouvrez Fichiers pour un fichier ou un dossier précis, par exemple avec **Afficher dans le volet Fichiers**, il reste dans ce dossier. Déplacer un volet Fichiers déjà ouvert ne change pas la cible qu’il suit. Si vous le déplacez dans une fenêtre sans terminal, il reste associé au dernier terminal suivi. **Ctrl+Shift+B** reprend également le choix effectué dans un volet que vous avez fermé. Dans une fenêtre restaurée, Fichiers s’ouvre dans son dernier dossier.

L’icône devant le chemin indique le mode choisi. Cliquez dessus pour ouvrir le [menu du dossier](#change-the-project-of-files-and-git) et changer de mode.

| Icône | Comportement |
|---|---|
| Épingle | Le dossier est fixe. Changer d’onglet ou exécuter `cd` ne le modifie pas. Accéder à un autre dossier dans Fichiers fixe également le dossier. |
| Terminal | **Terminal actif dans cette fenêtre.** Le dossier change lorsque vous donnez le focus à un autre onglet ou volet de terminal local de cette fenêtre. |
| Terminal avec un numéro | L’un des terminaux de **Session (PTY)**, identifié par son numéro. Il peut se trouver dans une autre fenêtre ou être détaché. Fichiers le suit jusqu’à ce que la session se termine ou que vous changiez de cible. Le dernier dossier affiché reste alors en place. |

Rouvrez le menu pour voir les sessions démarrées depuis. Suivre une session ne fait que lire son répertoire courant. Le shell reste détaché ou conserve le contrôleur qu’il avait déjà. **Changer de dossier dans le terminal** continue de viser le terminal sélectionné dans la fenêtre de Fichiers.

Tant que Fichiers est visible, il vérifie une fois par seconde le répertoire courant du programme au premier plan. Il suit Claude Code ou Codex lorsque l’agent lui-même change de répertoire, mais pas lorsqu’une commande de l’agent s’exécute dans un autre répertoire. La sortie du terminal ne définit jamais un chemin local. Ni SSH ni un socket personnalisé ne peuvent fournir de répertoire local. Pour un terminal SSH, utilisez [Fichiers sur l’hôte](remote.md#look-at-files-on-the-host). Ne suivez que des projets de confiance, surtout lorsque des vues Git sont ouvertes. Les documents ouverts dans l’éditeur conservent leur chemin lorsque Fichiers change de dossier.

### Rechercher dans un projet

Appuyez sur **Ctrl+Alt+F** pour ouvrir **Fichier**. Saisissez un nom ou du texte. GladTerm affiche d’abord les fichiers et dossiers dont le nom correspond, puis les lignes correspondantes dans les fichiers. Appuyez sur **Alt+1** pour activer ou désactiver **Rechercher uniquement par nom de fichier**. Essayez `src/main` comme chemin relatif ou `*.rs` comme motif de nom de fichier.

Cliquez sur le chemin ou appuyez sur **Ctrl+L** pour ouvrir [le même menu de dossier que dans Fichiers](#change-the-project-of-files-and-git), ou saisissez un chemin absolu ou commençant par `~/`. Ici, votre choix n’affecte que la recherche. La première recherche reprend le dossier ou le terminal suivi par le dernier volet Fichiers utilisé. Ensuite, **Fichier** et **Conversations avec l’IA** [mémorisent chacun leur propre choix](terminal.md#what-search-remembers). Pour rechercher dans [tous les dossiers indexés](index.md), appuyez sur **Alt+A**. Répétez le raccourci pour revenir à un seul dossier.

- Utilisez **Alt+C** pour respecter la casse, **Alt+W** pour rechercher des mots entiers et **Alt+R** pour utiliser des expressions régulières. Affinez les résultats avec **Motif de nom de fichier**, par exemple `*.md` ou `src/**/*.{js,ts}`.
- **Alt+H** inclut les fichiers cachés et **Alt+I** inclut les fichiers écartés par les règles d’exclusion. Pour un fichier à la fois caché et ignoré, vous aurez peut-être besoin des deux.
- Chaque ligne correspondante apparaît une seule fois. La recherche inclut le texte non enregistré des éditeurs ouverts dans ce processus de l’application. Pour les fichiers ouverts par segments, elle utilise la copie enregistrée.
- Pour [remplacer le texte correspondant](replace.md) dans un seul dossier, désactivez **Rechercher uniquement par nom de fichier** et **Tous les dossiers indexés**, puis choisissez **Remplacer**. L’aperçu n’inclut que les correspondances à l’intérieur des fichiers. Le texte de remplacement est mémorisé, mais la recherche suivante démarre toujours avec **Remplacer** désactivé.

Sélectionnez un résultat avec **↑** ou **↓**. Appuyez sur **Entrée** pour ouvrir un dossier dans Fichiers ou accéder à une correspondance dans l’éditeur. Dans les deux cas, le résultat s’ouvre dans la fenêtre principale et la [fenêtre de recherche](terminal.md#scroll-and-find) reste ouverte. **Ctrl+Shift+C** copie le chemin complet du fichier ou du dossier. Appuyez sur **F5** pour actualiser ou sur **Échap** pour revenir en arrière. Si vous atteignez 2 000 résultats, restreignez le dossier de recherche ou précisez votre requête.

Pour rechercher dans les [messages enregistrés de Claude Code, Codex, OpenCode et Antigravity](../agents.md#search-saved-conversations), appuyez sur **Ctrl+Alt+A** pour ouvrir **Conversations avec l’IA**. Dans cette section, **Alt+A** inclut tous les projets locaux.

La recherche de fichiers se limite au système de fichiers sélectionné. Choisissez directement un dossier monté pour y faire une recherche. GladTerm ignore les liens symboliques et les entrées `.git`. La recherche dans le contenu lit les fichiers UTF-8 ainsi que les fichiers UTF-16 avec marque d’ordre des octets (BOM). Elle ignore les données binaires et signale une recherche incomplète si un fichier est illisible ou qu’une seule ligne dépasse 32 Mio.

### Modifier un fichier local

Choisissez un fichier dans **Fichiers** ou ouvrez **Éditeur** avec **Ctrl+Shift+K**. Un nouvel éditeur s’ouvre dans le panneau fixe de gauche, à droite de Fichiers. [Faites-le glisser](#split-a-pinned-dock) pour le placer ailleurs. Dans l’éditeur, appuyez sur **Ctrl+L** pour saisir un chemin tel que `~/src/main.rs`. Les chemins relatifs partent du dossier de travail de l’éditeur. Au départ, celui-ci provient de Fichiers ou de l’espace de travail. **Entrée** ouvre le fichier et définit son dossier parent comme dossier de travail de l’éditeur. Fichiers garde son propre emplacement.

Cliquez sur l’adresse de l’éditeur ou appuyez sur **Ctrl+L** pour voir les 100 derniers fichiers ouverts dans toutes les fenêtres, du plus récent au plus ancien. La liste omet le fichier actuel. Faites défiler pour voir les fichiers plus anciens, ou saisissez une partie d’un nom de fichier ou de dossier pour filtrer la liste. La recherche ignore la casse. Cliquez sur un fichier, ou sélectionnez-le avec **Up** ou **Down** et appuyez sur **Entrée**. Sans sélection, **Entrée** ouvre le chemin que vous avez saisi. **Échap** ferme la liste, puis un second **Échap** rétablit l’adresse précédente. Choisissez **Effacer l’historique** en bas pour vider la liste pour toutes les fenêtres. La liste est conservée dans `~/.local/state/gladterm/recent-files.json`, que seul votre compte peut lire.

Les fichiers qui ont un [signet](#bookmark-folders-and-files) viennent en premier dans cette liste. **Effacer l’historique** les conserve.

Sans fichier ouvert, l’éditeur affiche un document vide dans lequel vous pouvez écrire immédiatement. **Enregistrer** vous demande un chemin et ne remplace jamais un fichier existant. Dès que le document contient du texte, sa fermeture vous demande si vous souhaitez l’enregistrer, comme pour tout fichier modifié.

L’éditeur affiche le texte sous forme de texte, les données binaires en hexadécimal et les images prises en charge sous forme d’images. Si un fichier admet deux vues, un bouton à côté du chemin permet de choisir : **Texte** ou **Image** pour le SVG, **Hexa** ou **Image** pour les autres images, **Hexa** ou **Lecteur** pour les [fichiers audio](#play-a-sound-file) et les [vidéos](#play-a-video), et **Hexa** ou **Aperçu** pour les [formats ci-dessous](#preview-other-formats). Cliquez une fois sur un fichier pour l’ouvrir en aperçu. Sélectionner un autre fichier remplace cet aperçu. Double-cliquez sur le fichier dans Fichiers ou commencez à le modifier pour le garder ouvert. Une barre d’onglets de documents apparaît lorsque vous ouvrez un deuxième fichier. Un titre en italique signale un aperçu ; un point signale des modifications non enregistrées. Chaque document conserve sa propre sélection, sa position de défilement et son historique d’annulation.

Cliquez sur un onglet de document pour y revenir. Faites un clic du milieu sur son onglet ou appuyez sur **Ctrl+F4** dans l’éditeur pour le fermer. **Ctrl+Shift+F4** rouvre le dernier fichier fermé depuis le disque. Appuyez sur **Ctrl+S** ou cliquez sur **Enregistrer** pour enregistrer le document actuel. **Abandonner** vous demande confirmation avant de recharger le fichier depuis le disque. Rien n’est enregistré automatiquement.

Ouvrez un autre **Éditeur** depuis **Nouveau volet** et saisissez le même chemin pour travailler sur deux sections côte à côte. Pour un même fichier, tous les éditeurs d’un processus GladTerm partagent le texte, les modifications hexadécimales, l’historique d’annulation, l’encodage et l’état d’enregistrement. Chaque vue conserve son propre curseur, sa sélection et sa position de défilement. Enregistrer ou abandonner les modifications agit sur les deux vues.

À la fermeture de la dernière vue d’un document non enregistré, GladTerm vous demande s’il faut l’enregistrer. Si vous fermez plusieurs éditeurs ou la fenêtre, la question est posée une fois par document non enregistré. Avant de décider, vérifiez le nom du fichier et son chemin complet. Faites glisser la boîte de dialogue par son en-tête pour voir le fichier en dessous. **Entrée** enregistre et continue, **Ne pas enregistrer** continue sans rien écrire sur le disque et **Échap** vous ramène à l’éditeur. Si quelque chose change derrière une question ouverte, GladTerm vous interroge aussi à ce sujet avant de fermer quoi que ce soit. En cas d’échec de l’enregistrement, la boîte de dialogue affiche l’erreur et conserve vos modifications. Si des sessions de terminal sont également en cours, GladTerm traite le fichier d’abord, puis applique vos [préférences de fermeture](configuration.md#closing).

Pour modifier un nom répété, appuyez sur **Ctrl+D** afin de sélectionner le mot, puis répétez le raccourci pour ajouter l’occurrence suivante. **Alt+click** ajoute un curseur. Pour les expressions régulières et l’annulation, voir [Sélections multiples](editing.md#multiple-selections-in-the-file-editor). L’éditeur met en évidence les délimiteurs appariés proches du curseur et affiche des guides d’indentation en fonction de la zone actuellement analysée pour la coloration syntaxique.

Pour les fichiers UTF-8 suivis par Git, les marques à côté des numéros de ligne indiquent les différences entre le texte actuel, modifications non enregistrées comprises, et l’index de Git. Le vert indique les ajouts, le jaune les remplacements et une courte barre rouge les lignes supprimées. Ces marques apparaissent après une brève pause. La comparaison ignore les fichiers de plus de 1 Mio ou de plus de 32 768 lignes et masque les marques si le calcul des différences prend trop de temps. Les fichiers plus grands restent modifiables.

#### Ouvrir des fichiers avec GladTerm

Votre gestionnaire de fichiers peut ouvrir des fichiers dans GladTerm. Faites un clic droit sur un ou plusieurs fichiers et cherchez **GladTerm** sous **Ouvrir avec**. Depuis un shell, utilisez `gladterm edit FILE...`.

- Les fichiers s’ouvrent dans l’éditeur et les dossiers dans Fichiers, dans la dernière fenêtre GladTerm que vous avez utilisée. Si un éditeur est visible, les fichiers s’y ouvrent ; sinon, ils s’ouvrent dans un nouvel onglet. Si un fichier y était déjà ouvert, il revient au premier plan avec ses modifications.
- Si aucune fenêtre n’est ouverte, GladTerm démarre avec ces seuls fichiers. Cette fenêtre ne remplace jamais votre [disposition enregistrée](#restore-a-window).
- Vous pouvez ouvrir jusqu’à 20 fichiers et un dossier en même temps.
- GladTerm affiche un fichier sans jamais l’exécuter, même s’il s’agit d’un script. Rien n’est saisi dans un terminal.

GladTerm ne se configure pas comme programme par défaut. Seul un environnement de bureau sans éditeur de texte défini peut le choisir de lui-même pour le texte. Pour toujours l’utiliser avec un type de fichier, choisissez-le vous-même :

| Système | Étapes |
|---|---|
| GNOME | Faites un clic droit sur un fichier, choisissez **Open With…**, sélectionnez **GladTerm** et activez **Always use for this file type**. |
| KDE Plasma | Faites un clic droit sur un fichier, choisissez **Open With → Other Application…**, sélectionnez **GladTerm** et activez l’option qui mémorise ce choix pour ce type de fichier. |
| macOS | Sélectionnez un fichier, appuyez sur **Command+I**, choisissez **GladTerm** dans **Ouvrir avec** et cliquez sur **Tout modifier…**. |
| Windows 11 | Faites un clic droit sur un fichier, choisissez **Ouvrir avec → Choisir une autre application**, sélectionnez **GladTerm** et cliquez sur **Toujours**. |

Sous Linux et macOS, GladTerm n’est proposé que pour le texte brut et les types qui en dérivent, tels que le code source. Pour les autres fichiers, les images par exemple, choisissez-le dans la liste de toutes les applications. Le programme d’installation Windows l’ajoute pour tous les types. Le ZIP portable n’enregistre aucune association et une AppImage n’apparaît que si elle dispose d’une entrée dans le menu.

Si un fichier ne peut pas s’ouvrir, les autres s’ouvrent tout de même. La fenêtre ou une notification du bureau vous en donne la raison.

#### Travailler sur du texte

Double-cliquez sur un identifiant pour le sélectionner, chiffres et traits de soulignement compris. Dans `src/main.rs`, un double-clic sur `main` sélectionne ce nom seulement. Les espaces, les barres obliques et les signes de ponctuation séparent les mots.

Sans sélection, **Ctrl+C** copie la ligne logique en cours et **Ctrl+X** la coupe. Les deux commandes s’appliquent à toute la ligne, même si elle occupe plusieurs lignes à l’écran. Utilisez **Ctrl+Z** pour annuler cette suppression et rétablir le texte coupé. Si du texte est sélectionné, ces commandes n’agissent que sur les caractères sélectionnés.

Appuyez sur **Ctrl+/** pour commenter ou décommenter la ligne en cours, ou toutes les lignes touchées par une sélection ou un curseur supplémentaire. L’éditeur se base sur le langage indiqué dans la barre d’état. Par exemple, il insère `//` en Rust, `#` en Python et des marqueurs appariés en CSS et HTML. Répétez le raccourci pour décommenter ou appuyez sur **Ctrl+Z** pour annuler toute l’opération. Le texte brut, le JSON strict et les langages inconnus restent inchangés.

Cliquez sur un numéro de ligne pour sélectionner la ligne source entière, fin de ligne comprise. Même si son texte occupe plusieurs lignes à l’écran, une ligne source ne porte qu’un seul numéro. Choisissez **Copier le chemin et le numéro de ligne** dans le menu du texte pour copier le chemin complet avec le numéro de la ligne sur laquelle vous avez fait un clic droit, par exemple `/project/main.rs#L2`. Si la sélection couvre plusieurs lignes source, la commande copie la plage sélectionnée, par exemple `/project/main.rs#L2-L18`. Une dernière ligne dont aucun caractère n’est sélectionné n’est pas incluse. Le menu préserve la sélection. Appuyez sur **Ctrl+Shift+C** dans l’éditeur de texte pour copier le même type de référence à partir du curseur ou des lignes sélectionnées.

La ligne courante est mise en évidence, même si elle est vide ou répartie sur plusieurs lignes à l’écran. Faites un clic droit sur le texte dans l’éditeur pour annuler, rétablir, couper, copier, coller, tout sélectionner, rechercher, atteindre une ligne ou enregistrer.

**Page Up** et **Page Down** déplacent le texte et le curseur d’un écran. Maintenez **Shift** pour sélectionner jusque-là. **Up** et **Down** conservent la colonne au travers des lignes plus courtes.

**Tab** applique un retrait et **Entrée** reprend le retrait courant sur la ligne suivante. La barre d’état sous le texte propose les commandes suivantes.

| Commande | Utilisation |
|---|---|
| Ligne et colonne | Cliquez sur la position ou appuyez sur **Ctrl+G**. Saisissez un numéro de ligne (la première porte le numéro 1), puis appuyez sur **Entrée** pour atteindre son début. |
| Rechercher | Cliquez sur la loupe ou appuyez sur **Ctrl+F**. Si vous avez sélectionné du texte sur une seule ligne, il remplit le champ de recherche. Toutes les correspondances sont mises en évidence pendant la saisie et la correspondance actuelle se distingue des autres. Par défaut, la recherche porte sur le texte exact, casse comprise. Activez ou désactivez **Respecter la casse** avec **Alt+C**, **Mot entier** avec **Alt+W**, ou **Regex** avec **Alt+R**. Sélectionnez du texte avant d’ouvrir la recherche et appuyez sur **Alt+L** pour limiter la recherche à cette sélection. **Entrée** ou **F3** sélectionne la correspondance suivante ; **Shift+Enter** ou **Shift+F3**, la précédente. La recherche reprend au début ou à la fin une fois l’autre extrémité atteinte. **Échap** revient à l’éditeur en laissant la correspondance sélectionnée. |
| Remplacer | Appuyez sur **Ctrl+H**. Saisissez un motif de recherche et appuyez sur **Tab** pour passer au champ de remplacement. Dans ce champ, **Entrée** remplace la correspondance actuelle ou la suivante. **Ctrl+Alt+Enter** remplace toutes les correspondances en une seule opération annulable. Les expressions régulières s’appliquent ligne par ligne et acceptent des références aux groupes capturés, par exemple `$1`. Appuyez sur **Échap** pour revenir à l’éditeur et sur **Ctrl+S** pour enregistrer. |
| Retour à la ligne automatique | Appuyez sur **Alt+Z**, cliquez sur l’icône de retour à la ligne à côté de la recherche, ou faites un clic droit sur le texte et choisissez **Retour à la ligne automatique**. Si l’icône est en surbrillance, le retour à la ligne automatique est activé (réglage par défaut). Désactivez-le pour faire défiler le texte horizontalement avec des numéros de ligne fixes. Les trois commandes enregistrent immédiatement la même préférence **Retour à la ligne dans l’éditeur de texte** que celle de **Polices et disposition**. Le retour à la ligne automatique n’ajoute jamais de saut de ligne dans le fichier. |
| Langage | Cliquez sur le langage ou appuyez sur **Ctrl+Shift+Y**. Recherchez un nom ou une extension, sélectionnez avec les flèches et appuyez sur **Entrée**. **Auto** utilise le nom du fichier ou l’interpréteur du script. **Texte** désactive la coloration syntaxique. Le choix ne s’applique qu’à l’éditeur actuel. |
| Encodage | Si le texte s’affiche mal, cliquez sur l’encodage avant toute modification, choisissez **Rouvrir** et sélectionnez le bon encodage. **Actualiser** rétablit la détection automatique. Pour changer l’encodage du fichier sur le disque, choisissez **Convertir**, sélectionnez un encodage et enregistrez. Si l’enregistrement risque de faire perdre des caractères, choisissez UTF-8. Avec certains encodages anciens, l’enregistrement pourrait changer des octets que vous n’avez pas modifiés. GladTerm refuse alors d’enregistrer. Choisissez **Convertir** puis UTF-8, ou sélectionnez à nouveau le même encodage dans ce menu pour enregistrer malgré tout. Annuler toutes les modifications annule ce choix. |

Le menu d’encodage propose UTF-8, UTF-16LE et UTF-16BE, avec ou sans marque d’ordre des octets, ainsi que GBK, GB18030, Big5, Shift_JIS, EUC-JP, EUC-KR, windows-1252 et windows-1251.

Survolez le bouton de menu à l’extrémité droite de la barre d’adresse, cliquez dessus ou appuyez sur **Alt+M** dans l’éditeur. Choisissez une commande avec les flèches et **Entrée**, ou appuyez sur **Échap** pour fermer le menu. Les commandes fonctionnent pour tous les fichiers de l’éditeur, y compris les images, les PDF et les fichiers sans aperçu.

- **Ouvrir avec l’application par défaut** ouvre le fichier en dehors de GladTerm. L’autre application lit le fichier sur le disque : enregistrez d’abord vos modifications.
- **Afficher dans le volet Fichiers** sélectionne le fichier dans le dernier volet Fichiers utilisé dans cette fenêtre, en privilégiant un volet visible. S’il n’y en a pas, la commande en ouvre un dans le panneau fixe de gauche. Si le fichier se trouve dans le dossier actuel, le volet conserve ce dossier et la cible qu’il suit. Sinon, il cesse de suivre le terminal et affiche la racine du dépôt Git du fichier ou, hors dépôt, son dossier parent. Les fichiers cachés et ignorés apparaissent comme les autres, sauf si vous les avez désactivés dans le menu d’affichage. Dans un projet, Fichiers ne liste pas le contenu de `.git` : le volet vous le signale et ne change pas de dossier. Pour un fichier ouvert via un lien symbolique, c’est la cible qui est sélectionnée.
- **Ouvrir le dossier parent** affiche le fichier dans le gestionnaire de fichiers du système. Les bureaux qui utilisent le portail du gestionnaire de fichiers sélectionnent le fichier. Les autres ouvrent son dossier.
- **Propriétés** affiche la même boîte de dialogue que [dans Fichiers](#find-duplicate-and-inspect-entries). Elle décrit le fichier sur le disque : enregistrez d’abord vos modifications.

Une ligne en bas de chaque visionneuse résume le fichier, par exemple `4032 × 3024 · HEIC · 2.1 MiB` pour une photo ou `ZIP · 128 files · 35.0 MiB unpacked` pour une archive. Le bouton **…** situé à côté ouvre aussi **Propriétés**. Pour un fichier texte, le bouton est à côté des numéros de ligne et de colonne. L’aperçu Markdown n’a ni ce résumé ni ce bouton.

#### Lire un document Markdown

Ouvrez un fichier `.md`, `.markdown`, `.mdown` ou `.mkd` et cliquez sur **Aperçu** dans la barre d’adresse pour le lire sous forme de document. Cliquez sur **Code** pour modifier la source. Chaque document s’ouvre en mode Code et conserve ensuite son propre réglage jusqu’à sa fermeture. L’aperçu reflète les modifications non enregistrées et les changements sur le disque. Une nouvelle image placée à côté du document apparaît d’elle-même. Toute autre image nouvelle ou modifiée apparaît tant que son dossier est ouvert dans Fichiers.

L’aperçu prend en charge GitHub Flavored Markdown : tableaux, listes de tâches, alertes, notes de bas de page, noms d’emoji, code avec coloration syntaxique et bouton de copie, ainsi que le HTML courant dans les fichiers README, notamment les images centrées et `<details>`. Il affiche `$…$`, `$$…$$` et les blocs `math` sous forme de formules, et les blocs `mermaid` sous forme de diagrammes. En cas d’erreur dans l’un d’eux, sa source apparaît avec la raison de l’erreur.

- Faites défiler avec les flèches, **Page Up**, **Page Down**, **Espace**, **Home** ou **End**.
- Faites glisser le pointeur pour sélectionner du texte sur plusieurs paragraphes et appuyez sur **Ctrl+C**. Un double-clic sélectionne un mot ; un triple clic sélectionne le bloc. **Ctrl+A** suivi de **Ctrl+C** copie le code source Markdown du fichier entier.
- **Ctrl+F** passe en mode Code et y ouvre la recherche.
- Cliquez sur la case d’une tâche pour la cocher ou la décocher. Cela modifie le fichier comme un changement dans Code : **Enregistrer** et **Abandonner** apparaissent, **Ctrl+S** enregistre et **Ctrl+Z** annule la dernière modification. Les cases à l’intérieur d’un tableau ne réagissent pas.
- Les liens web s’ouvrent dans le navigateur du système. Les liens vers des fichiers locaux s’ouvrent dans l’éditeur ; ceux vers des titres font défiler le document jusqu’au titre visé. Un lien vers un dossier ouvre son `README.md`. S’il n’y en a pas, le dossier est sélectionné dans Fichiers.

L’aperçu n’utilise jamais le réseau. Une image hébergée sur le Web apparaît sous forme de lien avec sa description. GladTerm dessine lui-même les diagrammes pris en charge : organigrammes, diagrammes de séquence, de classes, d’états, entité-association, de Gantt, circulaires, graphes Git, cartes mentales, chronologies, parcours utilisateur, diagrammes en quadrants et graphiques XY. Les fichiers de plus de 16 Mio s’ouvrent uniquement en mode Code.

#### Examiner des octets et des images

- **Hexa** conserve la longueur du fichier. Cliquez sur un octet ou déplacez-vous avec les flèches, **Page Up** et **Page Down**. Saisissez deux chiffres hexadécimaux pour l’écraser et passer au suivant. Par exemple, saisissez `41` pour la lettre ASCII `A`. Maintenez **Shift** avec ces touches pour étendre la sélection. **Ctrl+C** copie les valeurs hexadécimales. **Ctrl+Z** annule une modification et **Ctrl+Shift+Z** la rétablit.
- **Image** affiche dans le volet l’intégralité d’une image PNG, JPEG, GIF, WebP, BMP, ICO, TIFF ou SVG ou d’une [photo HEIC](#preview-other-formats). Utilisez **Ctrl+wheel** ou les boutons de zoom pour changer d’échelle. Faites glisser l’image agrandie pour la déplacer, ou utilisez la molette et **Shift+wheel**. **1:1** affiche l’image à sa taille d’origine : un pixel d’image pour un pixel d’écran. **Ajuster à la largeur** adapte l’image à la largeur du volet. L’affichage commence alors en haut de l’image, ce qui permet de parcourir une image haute en la faisant défiler. **Ajuster au volet** rétablit l’ajustement par défaut. Les animations GIF et WebP se lisent dans la fenêtre active lorsque la réduction des animations est désactivée. Choisissez **Texte** pour la source SVG ou **Hexa** pour les octets d’une image matricielle. Enregistrez ou abandonnez les modifications avant de revenir à l’aperçu. Le crayon ouvre l’[éditeur d’images](#edit-a-picture).
- Les aperçus d’images matricielles acceptent jusqu’à 32 Mio sur le disque, 8 192 pixels par côté, 2 048 images d’animation et 128 Mio au total pour les images décodées. Les aperçus SVG acceptent jusqu’à 4 Mio et ignorent les images intégrées ainsi que les images liées.

#### Modifier une image

Cliquez sur le crayon sous une image fixe PNG, JPEG, WebP ou BMP pour afficher les outils de modification. C’est aussi la marche à suivre pour annoter une nouvelle capture d’écran : cliquez sur **Ouvrir** dans sa notification, puis sur le crayon. Celui-ci est désactivé pour les animations (y compris les PNG et WebP animés), les JPEG stéréoscopiques ou panoramiques contenant plusieurs images, les SVG, ICO, TIFF, HEIC et AVIF, et les pages de documents.

| Outil | Utilisation |
|---|---|
| Déplacer l’image | Faites glisser l’image agrandie pour la déplacer. |
| Sélectionner | Cliquez sur un objet pour le sélectionner, faites-le glisser pour le déplacer ou tirez une poignée pour le redimensionner. **Suppr** le retire. Double-cliquez sur un texte pour le modifier. |
| Pinceau, rectangle, ellipse | Tracez sur l’image en faisant glisser le pointeur. **Pinceau** est sélectionné au départ. Un rectangle ou une ellipse que vous venez de créer reste sélectionné. |
| Texte | Cliquez à l’endroit où le texte doit commencer et saisissez-le sur l’image, avec votre méthode de saisie si vous en utilisez une. Cliquez sur du texte existant pour poursuivre la saisie à cet endroit. La souris, les touches fléchées et les raccourcis habituels permettent de sélectionner, copier et coller comme dans les autres champs de texte. **Entrée** crée une nouvelle ligne. **Échap** ou un clic à côté du texte termine la saisie. |
| Recadrer | Tracez une zone en faisant glisser le pointeur, ajustez-la avec les poignées et appuyez sur **Entrée**. |
| Redimensionner | Saisissez une largeur ou une hauteur en pixels, puis appuyez sur **Entrée**. Le bouton de liaison conserve les proportions. |
| Pivoter | Faites pivoter l’image et tout son contenu de 90 degrés vers la gauche ou la droite. |

Les couleurs et les boutons **−** et **+** s’appliquent à l’objet sélectionné ainsi qu’au prochain objet que vous dessinerez. Le dernier bouton de couleur ouvre un sélecteur. Pour le texte, le bouton qui porte le nom de la police ouvre la liste des polices installées ; celles de GladTerm viennent en premier. Saisissez une partie d’un nom pour trouver une police, puis appuyez sur **Entrée** ou cliquez dessus. Le zoom et le défilement fonctionnent comme dans l’aperçu. **Échap** quitte d’abord la saisie de texte, le recadrage ou la sélection en cours, puis ramène à **Déplacer l’image**.

**Ctrl+Z** annule et **Ctrl+Shift+Z** rétablit une modification. Les objets dessinés restent modifiables jusqu’à l’enregistrement. Enregistrer avec **Ctrl+S** ou **Enregistrer** les incorpore à l’image et ferme les outils. Si un recadrage ou un redimensionnement est en cours, appliquez-le ou annulez-le avant d’enregistrer. Une zone de recadrage ou une taille différente de l’image compte comme une modification non enregistrée avant même que vous l’appliquiez. **Abandonner**, les modifications non enregistrées lors de la fermeture et les modifications par un autre programme sont gérés comme pour [les fichiers texte](#edit-a-local-file). **Enregistrer sous…** dans le menu de l’éditeur écrit une copie sans jamais remplacer de fichier et laisse l’original intact. L’extension que vous saisissez détermine le format.

- Le texte utilise d’abord la police de l’interface. Si la police choisie ne possède pas de glyphe pour un caractère, par exemple un caractère chinois dans une police latine, ce caractère utilise la police de l’interface et ses polices de remplacement définies dans **Polices et disposition**. Un texte peut contenir jusqu’à 100 lignes et 2 000 caractères ; tout ce qui est saisi ou collé au-delà est ignoré.
- Lors d’une composition avec une méthode de saisie, le texte est souligné et ne fait pas partie de l’image. **Ctrl+S** enregistre une fois la composition confirmée ou annulée.
- Une image peut mesurer jusqu’à 8 192 pixels par côté et environ 33 millions de pixels au total, y compris après un redimensionnement.
- Le JPEG est écrit avec une qualité de 92 ; chaque enregistrement perd donc un peu de détail. Le WebP est toujours enregistré sans perte, ce qui peut considérablement augmenter la taille d’une photo. Les images sont enregistrées avec 8 bits par couleur. Les formats PNG, WebP et BMP conservent la transparence ; le JPEG reçoit un fond blanc.
- Une photo est enregistrée telle qu’elle s’affiche. Son profil colorimétrique est conservé, sauf en BMP. Toutes les autres données du fichier sont retirées, par exemple les informations sur l’appareil, la localisation, l’orientation d’origine, la miniature et la carte de gain HDR.
- Si la même image est ouverte dans deux éditeurs, tous deux affichent les dessins non enregistrés. Pour un fichier de plus de 256 Kio, l’autre éditeur ne s’actualise qu’après l’enregistrement.

#### Afficher d’autres formats en aperçu

GladTerm examine le contenu du fichier en Rust, sans nécessiter de commande système `file`. Sélectionnez un fichier pour lancer l’outil d’aperçu correspondant. GladTerm fournit 7-Zip et une version allégée de FFmpeg, mais n’installe pas les autres programmes. Si un outil manque, consultez le message sous la vue hexadécimale. Seule l’absence de LibreOffice, facultatif, ne donne lieu à aucun message. Les fichiers inconnus restent consultables sous forme d’octets.

| Format | Outil local | Possibilités |
|---|---|---|
| PDF | Poppler (`pdfinfo` et `pdftoppm`) | Le défilement s’arrête aux limites de chaque page. Utilisez les flèches au-dessus de la page ou cliquez sur son numéro, saisissez un numéro et appuyez sur **Entrée**. Appuyez sur **Échap** pour annuler. Le zoom fonctionne comme dans Image. Seule la page demandée est rendue. |
| Fichiers Word, Excel, PowerPoint et OpenDocument (docx, xlsx, pptx, doc, xls, ppt, odt, ods, odp), RTF | LibreOffice et Poppler | [Lisez les pages](#preview-an-office-document) comme celles d’un PDF. |
| Photos HEIC, HEIF et AVIF | FFmpeg, inclus. Le format AVIF nécessite le `ffmpeg` de votre système. | Consultez-les dans **Image**. Les couleurs d’une photo dotée d’un profil colorimétrique, par exemple Display P3 pour un iPhone, sont converties en sRGB. Une photo dépassant 8 192 pixels sur un côté ou environ 33 millions de pixels au total s’affiche en taille réduite. Les cartes de profondeur ou de gain et la transparence ne s’affichent pas. Pour une séquence, seule la première image s’affiche. Les photos HDR de certains appareils paraissent pâles. |
| Vidéo | FFmpeg, inclus | [Lire la vidéo](#play-a-video). |
| Audio Opus, M4A et AAC | FFmpeg, inclus | [Lire le fichier audio](#play-a-sound-file). Les autres formats audio ne nécessitent pas d’outil. |
| Polices TTF, OTF, TTC, WOFF et WOFF2 | Fonction intégrée | Affichez des lettres et des chiffres, des phrases en plusieurs tailles et une ligne pour chaque système d’écriture pris en charge par la police, dans les couleurs du thème. Pour une police de symboles ou d’icônes, les 200 premiers glyphes sont affichés. Les flèches au-dessus de la page permettent de parcourir les polices d’une collection. |
| ZIP, 7z, RAR | 7-Zip, inclus | Parcourez un tableau des noms et des tailles avec les icônes de votre thème de fichiers. Les dossiers n’ont pas de taille affichée. Un chemin trop long est tronqué au début pour que le nom de fichier reste visible. Survolez une ligne pour lire le chemin entier et cliquez dessus pour le copier. Les boutons au-dessus de la liste permettent d’[extraire les fichiers](#extract-and-compress-archives). |
| Fichier unique compressé avec gzip, bzip2, xz ou zstd | 7-Zip, inclus | Extrayez-le avec les mêmes boutons. |
| TAR, y compris les archives tar compressées avec gzip, bzip2, xz et zstd | Linux : GNU tar et le décompresseur correspondant. macOS : inclus. Windows : 7-Zip, inclus. | Consultez la liste des entrées sans les extraire, ou extrayez-les avec les mêmes boutons. |

Ces aperçus sont en lecture seule. Choisissez **Hexa** pour examiner les données brutes. Les aperçus sont exécutés avec votre compte utilisateur, avec des limites de durée et de volume de sortie. Manipulez les fichiers d’origine inconnue avec précaution et maintenez vos outils système à jour.

#### Afficher l’aperçu d’un document bureautique

Si LibreOffice est installé, il convertit le document en PDF en arrière-plan et **Aperçu** en affiche les pages. Un fichier RTF s’ouvre d’abord sous forme de texte. Sans LibreOffice, les documents s’ouvrent comme auparavant. Après son installation, redémarrez GladTerm.

- Sous Linux, GladTerm utilise `soffice` ou `libreoffice` dans le `PATH`. Les versions Snap et Flatpak ne sont pas utilisées, car elles ne peuvent pas lire le dossier temporaire privé où a lieu la conversion. Sous macOS, LibreOffice doit se trouver dans **Applications** et, sous Windows, à son emplacement habituel dans `Program Files`.
- LibreOffice travaille sur une copie avec un nouveau profil vide. Il ne touche ni à votre propre profil ni aux fenêtres LibreOffice déjà ouvertes. Les macros ne s’exécutent pas et les images et objets auxquels le document fait référence sur le Web ou sur votre disque ne sont pas chargés.
- L’aperçu montre ce que LibreOffice imprimerait. La disposition peut différer de celle de Microsoft Office ; une feuille large s’étale sur plusieurs pages.
- Un petit document prend environ une seconde. Pour une feuille d’un million de cellules, la conversion a pris environ une minute et utilisé 1,4 Gio de mémoire. Elle s’arrête au bout de deux minutes, si la mémoire nécessaire est trop importante (4 Gio d’espace d’adressage sous Linux, 2 Gio de mémoire utilisée sous macOS et Windows) ou si vous ouvrez un autre fichier. Le document peut peser jusqu’à 256 Mio et le PDF jusqu’à 512 Mio. La conversion nécessite de l’espace pour les fichiers temporaires. Les documents de plusieurs volets sont convertis l’un après l’autre. Le PDF est supprimé à la fermeture du document ou, après un plantage, lors de la conversion suivante.
- GladTerm ne demande pas le mot de passe d’un document protégé. Ouvrez-le plutôt dans LibreOffice.
- Fichiers n’affiche pas de miniatures des documents.

#### Lire un fichier audio

**Lecteur** lit les fichiers WAV, MP3, OGG Vorbis, FLAC, AIFF, Opus, M4A, M4B et AAC. La ligne du bas affiche le titre et l’artiste indiqués dans le fichier, ainsi que son format. **Propriétés** indique également la fréquence d’échantillonnage et les canaux. Cliquez sur le bouton pour lire ou mettre en pause. Cliquez sur le curseur de lecture ou faites-le glisser pour vous déplacer. **Espace** lit ou met en pause, **←** et **→** reculent ou avancent de cinq secondes, et **Home** revient au début.

La lecture ne démarre qu’à votre demande. Un seul fichier audio est lu à la fois. La lecture se poursuit pendant que vous utilisez un autre onglet et s’arrête lorsque l’éditeur affiche un autre fichier ou se ferme. Pour un MP3 à débit variable, le temps indiqué après un déplacement dans le fichier peut être décalé de quelques secondes. Les sons à plus de deux canaux sont lus en mono, ou en stéréo s’ils sont décodés par FFmpeg. Certains fichiers, par exemple un OGG tronqué ou un FLAC écrit dans un tube, n’indiquent pas leur durée. Dans ce cas, seul le temps écoulé s’affiche et le curseur ne permet pas de se déplacer.

Le FFmpeg fourni dans GladTerm décode les fichiers Opus, M4A, M4B et AAC ainsi que les vidéos sans images, par exemple un MP4 contenant uniquement du son. La pochette ne s’affiche pas. Pour un fichier M4A au format Apple Lossless (ALAC), GladTerm essaie le `ffmpeg` de votre système, [comme pour les vidéos](#play-a-video). Sans celui-ci, **Lecteur** s’ouvre mais indique qu’il ne peut pas lire ce son. Les fichiers protégés contre la copie ne peuvent pas être lus. Il en va de même des fichiers AAC qui commencent par une balise ID3.

`gladterm editor play --at 30` lit le fichier audio dans l’éditeur à partir de la seconde 30 et `gladterm editor pause` met la lecture en pause. Ces deux commandes acceptent le chemin d’un fichier ouvert. `gladterm editor show` affiche la position et la durée.

Sous Linux, le son passe par `pw-play`, `paplay` ou `aplay`, le premier à fonctionner étant retenu. Aucun autre programme n’est nécessaire sous macOS et Windows.

#### Lire une vidéo

Une vidéo s’ouvre dans **Lecteur** sur sa première image. Le bouton, le curseur et les touches fonctionnent comme pour [les fichiers audio](#play-a-sound-file). Un clic sur l’image lance également la lecture ou la met en pause. Les boutons de droite règlent le zoom comme dans **Image**, et la souris permet de déplacer l’image agrandie.

Rien ne démarre automatiquement. Un clic sur l’aperçu d’une vidéo [dans le chat](../agents.md) ouvre la vidéo ici et la lit. Si elle n’est pas prête dans les deux secondes, ou si vous faites autre chose entre-temps, elle attend le bouton de lecture. Lire un autre fichier audio ou vidéo met celui-ci en pause. Arrivée à la fin, une vidéo se replace au début. Pendant que vous utilisez un autre onglet, le son continue mais l’affichage des images est suspendu. Une vidéo sans son, ou dont la piste audio est terminée, se met plutôt en pause. Fermer l’éditeur ou ouvrir un autre fichier arrête la vidéo.

Le FFmpeg fourni avec GladTerm lit les fichiers MP4, MOV, MKV, WebM et AVI ainsi que les flux de transport MPEG avec des images H.264, H.265, VP8, VP9, MPEG-4 ou Motion JPEG et du son AAC, MP3, Opus, Vorbis, AC-3, FLAC ou non compressé. Pour le reste, par exemple AV1, MPEG-2, WMV ou FLV, GladTerm essaie le `ffmpeg` de votre système. Il doit être assez récent pour lire des fichiers via `fd:`. Si le son ne peut pas être décodé ou que votre ordinateur n’a pas de sortie audio opérationnelle, les images sont lues sans le son. Dans le second cas, un message au-dessus de l’image en indique la raison.

Les images sont décodées à leur taille d’affichage, dans la limite de 1920 × 1080 et de 30 images par seconde. Sur un ordinateur lent, certaines images sont sautées pour rester en synchronisation avec le son. Les vidéos HDR paraissent pâles parce que leurs couleurs ne sont pas converties. FFmpeg peut utiliser 2 Gio de mémoire ; si la vidéo en nécessite davantage, l’affichage des images s’arrête. Une vidéo 8K peut prendre jusqu’à environ 1,5 Gio. Si le fichier n’indique pas sa durée, seul le temps écoulé s’affiche et vous ne pouvez pas déplacer le curseur de lecture.

`gladterm editor play`, `pause` et `show` fonctionnent aussi pour les vidéos.

**Live Photos.** Un iPhone exporte une Live Photo sous forme de deux fichiers, par exemple `IMG_1234.HEIC` et `IMG_1234.MOV`. Gardez-les dans le même dossier et ouvrez la photo. **Live Photo**, sous la photo, ou la touche **Espace** lit la vidéo avec le son à la place de la photo, qui revient à la fin. En pause, le bouton d’image à côté des durées la rétablit. Cela fonctionne aussi avec une photo JPEG. La vidéo peut durer jusqu’à 10 secondes et son nom doit se terminer par `.MOV` ou `.mov`.

#### Enregistrer en toute sécurité

**Si le fichier change ailleurs.** Tant que l’éditeur est visible, il suit le fichier qu’il affiche, que Fichiers soit ouvert ou non. Il vérifie les autres documents lorsque vous y revenez. Si Linux n’a plus de surveillances de fichiers disponibles, l’éditeur ne vérifie le fichier que lorsque vous affichez de nouveau le volet. L’éditeur recharge le fichier s’il ne contient pas de modifications locales. Lorsque le texte change, la ligne, la colonne et la position de défilement sont conservées, mais l’historique d’annulation est effacé. Si un autre programme modifie un fichier pour lequel vous avez des modifications non enregistrées, copiez-les en lieu sûr avant de les abandonner. Comparez la version rechargée et réappliquez les changements voulus. Au moment d’enregistrer, GladTerm vérifie le fichier d’origine et son contenu avant de le remplacer ; un autre programme pourrait néanmoins y écrire entre la vérification et le remplacement. Évitez les écritures simultanées. Sur un lecteur réseau sans verrouillage de fichiers, deux fenêtres GladTerm d’un même ordinateur enregistrent toujours l’une après l’autre, mais rien ne coordonne deux ordinateurs.

**Si un autre programme a déplacé ou supprimé le fichier,** l’éditeur continue d’afficher son texte, mais l’enregistrement ne peut pas recréer le fichier. Appuyez sur **Ctrl+A**, puis sur **Ctrl+C** pour copier votre texte et collez-le dans un nouveau fichier. Pour un fichier en [pages modifiables](large-files.md), cela ne copie que la page actuelle. Récupérez le reste depuis une autre copie ou une sauvegarde. Si Fichiers affiche à la fois l’ancien et le nouveau dossier, le document suit le fichier. En revanche, **Mettre à la corbeille** dans Fichiers ferme le document. Si un programme déplace l’ancien fichier pour en faire une sauvegarde au moment de l’enregistrement, le document conserve son nom d’origine.

**Gros fichiers.** **Texte** ouvre les fichiers UTF-8 de plus de 64 Mio sous forme de [pages modifiables](large-files.md). Parcourez-les par plages d’octets ou accédez directement à un résultat de recherche dans les fichiers. Les commandes de recherche et de modification dans l’éditeur s’appliquent à la page actuelle. Lors de l’enregistrement, le reste du fichier est copié depuis le disque ; il faut donc de la place pour un fichier de remplacement. Les fichiers plus petits sont chargés en entier et acceptent d’autres encodages. Les lignes très longues peuvent se poursuivre sur une autre ligne à l’écran même si le retour automatique est désactivé. Le numéro de ligne et le texte sur disque ne changent pas. Les commentaires ou chaînes de caractères qui commencent loin de la zone visible peuvent être mal colorés.

**Caractères invisibles.** Certains caractères invisibles changent le sens de lecture et peuvent faire apparaître du code ou un nom de fichier dans un ordre qui ne correspond pas à son contenu réel. Fichiers, l’éditeur, les aperçus, les résultats de recherche et Git les représentent par `⇄`, et la marque de lettre arabe par `¤`. Les lettres arabes et hébraïques gardent leur apparence habituelle. La copie et l’enregistrement conservent les caractères d’origine. **Hexa** affiche leurs octets.

**Hexa** permet de modifier jusqu’à 256 Kio. Les fichiers binaires plus grands ont un aperçu hexadécimal partiel. Il en va de même des fichiers ne dépassant pas 64 Mio dont le début est du texte mais qui contiennent ensuite des caractères de contrôle ou des octets non valides. Les correctifs Git affichent jusqu’à 4 096 lignes et 4 096 octets par ligne. Fichiers ignore `.git` et les fichiers spéciaux tels que les tubes et les périphériques. Il affiche les liens symboliques comme des entrées distinctes, même vers des dossiers. Ouvrir un lien affiche l’aperçu du fichier cible ou mène au dossier cible, qui peut se trouver hors du projet actuel.

**Cas où l’enregistrement est refusé.** Il faut un répertoire de projet accessible en écriture et un fichier également accessible en écriture, dont vous êtes propriétaire, dont le groupe propriétaire correspond, sans liens physiques supplémentaires ni bits de permission spéciaux. Le remplacement préserve les permissions ordinaires. GladTerm refuse de remplacer un fichier si ses attributs étendus devaient changer, notamment ses métadonnées `user.*`, ses capacités ou ses listes de contrôle d’accès personnalisées. Une étiquette SELinux identique ne pose pas de problème. Utilisez un éditeur qui conserve ces métadonnées.

### Changer le projet de Fichiers et de Git

Le bouton devant le chemin indique si le dossier [suit un terminal ou non](#follow-a-terminal). Cliquez sur le bouton ou sur le chemin, ou appuyez sur **Ctrl+L** dans le volet, pour ouvrir le menu des dossiers. Depuis n’importe où ailleurs, lancez **Choisir un projet…** dans la palette de commandes (**Ctrl+Shift+P**). Si la fenêtre ne contient aucun des deux volets, cette commande ouvre Fichiers.

Pour modifier directement le chemin, commencez à le saisir. Le menu se ferme ; **Entrée** ouvre le dossier. Pour choisir dans le menu, appuyez sur **↓**, puis utilisez les touches fléchées et **Entrée**. **Échap** ferme le menu ; une deuxième pression sur **Échap** quitte le champ.

- Les **Signets** viennent en premier, si vous en avez. Voir [Mettre des signets sur des dossiers et des fichiers](#bookmark-folders-and-files).
- **Terminal actif dans cette fenêtre** suit le terminal local sélectionné lorsque vous changez d’onglet ou exécutez `cd`.
- **Choisir un dossier…** ouvre la boîte de dialogue de sélection de dossiers de votre bureau.
- **Session (PTY)** liste les sessions en cours sur cet ordinateur, par numéro, avec leur dossier. Choisissez une session pour la suivre. Survolez une ligne pour voir le nom de la session.
- La rubrique **Dossiers distants montés** n’apparaît que dans Fichiers.
- **Dossiers récents** affiche jusqu’à dix dossiers dans lesquels aucune session n’est en cours, du plus récent au plus ancien. Un dossier y figure dès que vous l’ouvrez dans Fichiers, Git ou Rechercher ; de même pour un dépôt que Fichiers ou Git affiche en suivant un terminal. Les dossiers qui n’existent plus sont ignorés. GladTerm conserve les 32 derniers avec la disposition de fenêtre, mais ils ne figurent pas dans une [disposition enregistrée](../cli.md).

Une coche indique le terminal que le dossier suit. Sélectionnez-le à nouveau pour rester dans le dossier actuel. Si un chemin est trop long pour tenir sur sa ligne, le début est masqué. Survolez-le pour le lire en entier.

Un choix dans ce menu change à la fois le dossier de Fichiers et celui de Git. C’est le dernier volet Fichiers utilisé qui détermine le projet, même si son onglet est derrière Git. S’il n’y a pas de volet Fichiers, le choix ne s’applique qu’à Git.

Un volet Git peut avoir [son propre dossier](#inspect-git-changes). Son bouton est alors orange. Pour revenir au projet, ouvrez le menu et choisissez **Rejoindre le projet** ; pour déplacer Fichiers et ce volet ensemble, choisissez un dossier dans le même menu. S’il y a plusieurs volets Fichiers, le bouton est orange dans ceux qui ne déterminent pas le projet. Cliquez dans l’un d’eux pour que son dossier devienne le projet.

Changer de projet ne touche pas aux fichiers non enregistrés. Un volet Git dont le message de commit est en cours de rédaction conserve son dépôt, son message et ses fichiers indexés ; il a désormais son propre dossier. Terminez ou effacez le message, puis choisissez **Rejoindre le projet**.

### Mettre des signets sur des dossiers et des fichiers

Cliquez sur le signet à la fin de l’adresse dans **Fichiers** ou **Éditeur** pour garder ce dossier ou ce fichier à portée de main. Un signet plein est actif. Cliquez de nouveau pour le retirer. Un volet trop étroit n’affiche le signet vide que lorsque vous pointez l’adresse. **Ajouter un signet** et **Retirer le signet** figurent aussi dans le menu contextuel d’un fichier ou d’un dossier, dans le menu **Actions du dossier** de Fichiers et dans le menu de l’éditeur. Depuis tout autre endroit, exécutez **Ajouter ou retirer un signet** dans la palette de commandes. La commande s’applique au volet Fichiers ou Éditeur que vous avez utilisé en dernier.

Les signets sont en haut de la liste qui s’ouvre sous une adresse. Fichiers, Git et Rechercher listent vos dossiers, et l’éditeur liste vos fichiers. Dans l’éditeur, saisissez du texte pour filtrer ensemble les signets et les fichiers récents.

Faites un clic droit sur un signet de la liste pour le renommer, le monter, le descendre ou le retirer. Au clavier, sélectionnez-le et appuyez sur **→** ou sur la touche **Menu**. Un nouveau nom ne change que la liste. Un nom vide rétablit celui du fichier ou du dossier.

Un signet suit un fichier ou un dossier que vous renommez ou déplacez dans GladTerm. Si la cible manque, son signet devient gris et reste jusqu’à ce que vous le retiriez. Toutes les fenêtres partagent jusqu’à 100 dossiers et 100 fichiers. Ils sont conservés dans `~/.local/state/gladterm/bookmarks.json`, que seul votre compte peut lire.

### Examiner les modifications Git

Appuyez sur **Ctrl+Shift+G** pour ouvrir **Git**. Il affiche le dossier du volet Fichiers que vous avez utilisé le plus récemment dans cette fenêtre. Si la fenêtre n’a pas de volet Fichiers, Git affiche le [projet que vous avez choisi](#change-the-project-of-files-and-git) ou suit le terminal local actif. La branche figure en fin de ligne au-dessus du chemin. Si son nom est long, survolez-le pour le lire en entier.

- Pour garder ce volet dans [un autre dépôt](#change-the-project-of-files-and-git), appuyez sur **Ctrl+L** dans Git, saisissez un dossier et appuyez sur **Entrée**. Fichiers reste où il est.
- Lorsque vous passez d’un sous-dossier à un autre dans le même arbre de travail, le commit sélectionné et la position de défilement sont conservés.

Avant d’[indexer des modifications ou de créer un commit](git.md), vérifiez le chemin et la branche. L’adresse désigne toujours le dépôt sur lequel agissent les boutons. Dans un dépôt imbriqué, un sous-module ou un arbre de travail lié, il s’agit du dépôt intérieur. Si un dossier perd son propre dépôt, **Actualiser** fait passer l’adresse au dépôt englobant. Si vous avez un brouillon de commit, si la liste des branches est ouverte ou si Git écrit dans le dépôt, une demande de changement de dépôt laisse Git rattaché au dossier actuel. Terminez l’opération ou effacez le brouillon, puis choisissez **Rejoindre le projet**.

1. Dans **Historique**, choisissez **Projet** pour le dossier affiché dans Fichiers ou **Fichier** pour le fichier sélectionné. Faites défiler vers le bas pour charger des commits plus anciens par lots de 200. Si un nouveau commit arrive entre-temps, la liste peut s’arrêter là et indiquer que le dépôt a changé. Choisissez **Actualiser** pour continuer. Le graphe suit les branches locales, les branches de suivi à distance, les étiquettes et HEAD. Les heures sont celles de votre fuseau horaire. Survolez un commit pour voir toutes ses étiquettes. Les nœuds creux indiquent les fusions. Quand le graphe nécessiterait plus de huit colonnes, la liste affiche de simples points.
2. Cliquez sur un commit pour lire son correctif. Son identifiant complet, ses parents, les personnes associées, les dates avec leur fuseau horaire et son message figurent au-dessus. Faites défiler ces informations si elles sont longues ; elles sont limitées à 200 lignes. Cliquez sur un champ ou sur une ligne du message pour le copier. Passez de **Projet** à **Fichier** ou inversement pour changer le périmètre en conservant la même révision. Les commits de fusion sont comparés à leur premier parent. Cliquez sur une ligne du correctif pour la copier, ou sur l’identifiant abrégé du commit dans la barre d’outils pour copier l’identifiant complet.
3. Choisissez **Modifications de fichiers** en bas du volet pour parcourir les fichiers du correctif sous ces mêmes informations. Cliquez sur un nom de fichier pour accéder à sa section. Le bouton à deux colonnes en bas du volet affiche côte à côte les anciennes et les nouvelles lignes ; le bouton à deux rangées rétablit le correctif unifié. **Historique** vous ramène à votre position dans la liste.
4. Choisissez **Arbre de travail** pour comparer les fichiers suivis à HEAD, en incluant les modifications indexées comme celles qui ne le sont pas. Les fichiers non suivis sont exclus. Pour un sous-module, seul un autre commit compte comme une modification, ici comme dans les patchs des commits. Pour un fichier texte stocké avec Git LFS, le patch le signale au lieu de comparer les lignes, car GladTerm n’exécute aucun filtre. L’éditeur n’affiche aucune marque de modification pour un tel fichier. Le volet [suit de lui-même la plupart des changements](git.md#use-git-with-the-keyboard).

Choisissez **Contrôle de version** pour [indexer un fichier ou un bloc de modifications, gérer les branches ou créer un commit à partir des modifications indexées](git.md). Choisissez **Commit par ligne** pour voir qui a modifié en dernier une ligne d’un fichier suivi. Cela fonctionne aussi pour le premier commit.

Toutes ces listes s’utilisent aussi [au clavier](git.md#use-git-with-the-keyboard).

Si un dépôt appartient à un autre compte, Git vous demande d’ajouter son dossier à `safe.directory` dans vos propres paramètres. Faites-le dans un terminal si vous lui faites confiance, puis choisissez **Actualiser**. GladTerm a besoin de Git 2.38 ou d’une version ultérieure pour cela. Le reste de vos paramètres Git, comme votre nom et les règles d’exclusion, ne s’applique qu’à **Contrôle de version**.

N’ouvrez que des projets de confiance. L’historique et l’arbre de travail nécessitent une installation locale de Git et un premier commit. GladTerm utilise le premier Git trouvé dans les dossiers absolus de son `PATH`. Les requêtes d’aperçu Git expirent au bout de cinq secondes. Les comparaisons de l’arbre de travail peuvent être refusées si le dépôt utilise des filtres clean ou process, ou si sa configuration Git définit des hooks.

## Sessions et notifications

Appuyez sur **Ctrl+Shift+O** pour ouvrir **Sessions** ou lui donner le focus. Pour placer la liste dans un onglet ou dans un volet scindé, survolez **Nouveau volet**, puis cliquez sur l’icône de liste **Sessions**. Ouvrir la liste ne démarre pas de shell. Cliquez sur l’icône d’écran (**Hôtes**) pour afficher les sessions d’un autre ordinateur. Pour le service local, son infobulle indique **Cet ordinateur**. Pour un autre hôte, la destination SSH figure à côté. Si le terminal au premier plan est sur un ordinateur différent de celui de la liste, une ligne vous en avertit ; **Afficher** permet de passer aux sessions de cet ordinateur. Chaque session en cours utilise un pseudo-terminal (PTY). La liste comprend aussi les sessions détachées et peut conserver la sortie de programmes terminés. Dans la liste, **Échap** ferme Sessions. **Ctrl+Shift+M** ouvre les [notifications](#read-notifications).

### Filtrer et trier

Au départ, Sessions affiche une liste sans groupes, triée par identifiant de session. Par exemple, pour trouver un agent détaché dans un projet, choisissez **Agents** dans le filtre de type, **Disponibles** dans le filtre d’état et le dossier du projet dans le filtre de répertoire. Appuyez sur **Entrée** sur une session correspondante pour vous y reconnecter.

| Touche dans la liste | Action |
|---|---|
| **Ctrl+F** | Recherchez des noms, des numéros de session, des programmes, des agents, des noms d’espaces de travail, des dossiers actuels, des projets ou des répertoires de lancement. **Échap** revient à la liste sans effacer la recherche. |
| **T** | Filtrez par type. **Terminaux** inclut les shells autres que Bash ainsi que les autres sessions sans agent reconnu. |
| **S** | Filtrez par état. **Disponibles** signifie que la session est en cours mais qu’aucun client ne la contrôle. **Toutes en cours** comprend toutes les sessions en cours, même les agents qui attendent une autorisation. |
| **D** | Filtrez par dossier actuel. |
| **O** | Triez par identifiant de session, nom, catégorie, catégorie et agent, répertoire, état ou espace de travail. |
| **I** | Inversez l’ordre de tri. |
| **G** | Choisissez un regroupement ou revenez à une liste sans groupes. |

Dans un menu de filtre, utilisez **↑** et **↓** pour vous déplacer. Cliquez sur une option ou appuyez sur **Espace** pour la sélectionner ou la désélectionner. **Entrée** valide la sélection et ferme le menu. Choisissez **Tous les types** pour inclure à la fois les agents et les terminaux. Vous pouvez sélectionner plusieurs états et répertoires. Par exemple, choisissez **À approuver** et **Échec** pour afficher les sessions dans l’un ou l’autre état, puis sélectionnez deux répertoires pour limiter les résultats à ces projets.

### Fonctionnement des groupes

Appuyez sur **G** et choisissez un champ. Cliquez sur un en-tête de groupe pour le replier ou le déplier. Dans la liste, **←** replie le groupe de la ligne sélectionnée et **→** déplie tous les groupes. Le tri s’applique à l’intérieur de chaque groupe. Choisissez **Sans regroupement** pour retrouver la liste sans groupes. GladTerm mémorise le dernier regroupement, même après un redémarrage.

- **Projet** utilise le dépôt Git du dossier actuel ou, en dehors de Git, le dossier lui-même. Un dépôt imbriqué ou un arbre de travail constitue un projet à part entière. Après un `cd` vers un autre projet, la session y passe à la prochaine actualisation. Tant que le pointeur ou le focus clavier est dans la liste, une actualisation en arrière-plan ne déplace pas les lignes ; elles changent de place quand vous quittez la liste. **F5** les déplace immédiatement.
- **Dossier** utilise le chemin complet du dossier actuel. Une fois le programme terminé, la session conserve le dernier dossier connu de la liste, même avec **F5**. Si la liste n’en a jamais connu, c’est le dossier de lancement de la session qui compte. **Dossier inconnu** signifie que le service n’a ni l’un ni l’autre.
- **Espace de travail** utilise le nom explicitement attribué au lancement. Par exemple, `gladterm open --workspace Web --cd "$PWD"` place la nouvelle session dans Web. Utilisez le même nom dans un autre répertoire pour regrouper les deux sessions. Celles sans nom d’espace de travail figurent sous **Sans espace de travail**.
- **Catégorie** sépare les agents reconnus des autres sessions de terminal.
- **Catégorie & Agent** crée un groupe pour les terminaux et un pour chaque agent. Les terminaux viennent en premier, suivis des agents dans l’ordre du menu **+** : Claude Code, Codex, Antigravity, OpenCode, etc. Un programme et son adaptateur ACP partagent le même groupe.
- **État** regroupe les sessions selon l’activité signalée, par exemple **En cours** ou **À approuver**. Une session peut changer de groupe à mesure que son état évolue.

### Démarrer ou trouver un agent

Appuyez sur **T** dans la liste et choisissez **Agents**. GladTerm vérifie quel programme est au premier plan et quel script est exécuté par Node.js, Bun, Python ou un shell. Pour [22 agents](../agents.md#status-of-agents-without-events) démarrés dans un shell ordinaire, il lit l’état à l’écran. La plupart des autres agents du menu Nouveau n’affichent que leur nom et leur logo. L’état est **Inconnu** si GladTerm ne reconnaît rien à l’écran. **Réponse requise** signifie que l’agent demande une autorisation ou une réponse. Les sources d’événements gérées fournissent l’état exact du tour.

Sessions et le chat ouvert partagent un indicateur d’activité, que suivent aussi les filtres et les groupes d’état. **Prêt** décrit l’agent ; cet état n’autorise jamais à lui seul l’envoi d’un message. Le chat indique séparément la raison pour laquelle l’envoi est impossible, par exemple **Videz la saisie du terminal pour envoyer**. Pour un onglet masqué, une session détachée ou un retour au terminal avec **F6**, Sessions utilise les rapports d’activité périodiques du service.

**À approuver** couvre aussi les demandes des sous-agents de Claude Code, même après l’arrêt de la conversation principale. L’indicateur peut rester affiché jusqu’à ce que l’agent demandeur ait terminé tous les outils qu’il a lancés ensemble, ou jusqu’à la fin du tour ou du sous-agent. Vous pouvez entre-temps ouvrir le chat et lire, mais l’envoi reste suspendu.

Pour démarrer un nouveau shell ou un chat dans le même espace de travail et le même répertoire courant, ouvrez d’abord la session voulue, puis utilisez le [lanceur de la barre de titre](#launch-a-tab-or-split). Le lancement d’un agent nécessite un onglet local.

### Lire les notifications

La cloche située après **Outils** dans la barre de titre indique le nombre de notifications non lues, jusqu’à **99+**. Survolez-la pour les afficher sous le bouton. La liste se referme lorsque vous éloignez le pointeur. Cliquez sur la cloche, appuyez sur **Ctrl+Shift+M** ou ouvrez la liste depuis la palette de commandes pour lui donner le focus clavier. Elle reste alors ouverte jusqu’à ce que vous appuyiez sur **Échap** ou à nouveau sur le raccourci, cliquiez ailleurs ou passiez dans une autre fenêtre.

Dans la liste, **↑**, **↓**, **Home** et **End** sélectionnent une ligne, et **Entrée** l’ouvre. **Tab** passe à **Tout effacer**, puis revient à la liste.

Chaque notification indique l’agent, le numéro de session, l’heure, l’événement et le dossier au moment de celui-ci. Un message provenant d’un programme ou d’un script indique son expéditeur, puis affiche en dessous son titre et son texte. Le plus récent apparaît en premier.

La liste ne contient que les notifications non lues. Cliquez sur une notification pour aller à sa session ; elle disparaît de la liste. Accéder à une session dans la fenêtre active retire également sa notification d’état et les messages envoyés par ses programmes, sauf les messages critiques. Ces derniers et les messages de `gladterm notification show` restent jusqu’à ce que vous cliquiez dessus, les effaciez ou les [marquiez comme lus](../cli.md#notifications), car leur contenu peut ne pas figurer dans le terminal. Ouvrir la liste ne marque rien comme lu. **Tout effacer** vide la liste. Ce que vous lisez ou effacez dans une fenêtre disparaît aussi des listes des autres fenêtres de l’application. Un [message](../cli.md#notifications) disparaît aussi du bureau lorsque vous le lisez, l’effacez ou accédez à son terminal. Avant d’agir, vérifiez chaque demande directement dans la session en cours.

Une notification apparaît lorsqu’un agent termine un tour, échoue, est interrompu ou attend une autorisation ou une réponse ; il en apparaît aussi lorsqu’un programme se termine. Pour les agents dont [l’état est lu à l’écran](../agents.md#status-of-agents-without-events), seuls **Réponse requise** et **Prêt** peuvent apparaître. La fin d’un agent au sein d’un shell qui continue de tourner ne produit aucune notification. Chaque session a une notification d’état : la nouvelle remplace l’ancienne et remonte en tête de liste. **À approuver** et **Réponse requise** restent affichés tant qu’un sous-agent attend, même après la fin du tour principal. Une fois que vous avez répondu, le résultat de ce tour prend le relais. Un simple message d’un programme ne remplace pas une notification **Terminé** ou **Échec** non lue. Les messages envoyés avec `gladterm notification show` sont tous conservés.

Chaque fenêtre recueille les notifications pour l’hôte de son onglet actuel, même lorsque la liste est fermée. Elles peuvent apparaître avec un retard allant jusqu’à cinq secondes. Quand une fenêtre s’ouvre, toute session déjà en attente de votre intervention y apparaît, mais pas les opérations terminées auparavant. Une fenêtre conserve les notifications d’au plus 64 sessions par hôte, même lorsque vous utilisez un onglet d’un autre hôte. Un hôte distant n’est surveillé que tant qu’un de ses onglets est actif. Une fois l’application fermée, aucune notification n’est recueillie.

#### Notifications de bureau et son

Lorsqu’un autre programme est au premier plan, toute nouvelle notification d’une session apparaît aussi sur votre bureau. Le titre indique l’agent ou le programme et la session, par exemple **Claude Code · 12** ; le texte explique ce qui s’est passé et dans quel dossier. Par défaut, il ne contient pas le texte de la demande. Un clic vous mène au terminal concerné. Sur le bureau, une nouvelle notification de la même session remplace la précédente. Elle disparaît lorsque vous la lisez, accédez au terminal ou fermez la fenêtre. Si plus de trois notifications arrivent en même temps, elles sont regroupées en une seule qui indique leur nombre ; un clic sur celle-ci ramène GladTerm au premier plan et ouvre la liste. Le bureau ne reçoit rien des sessions en sourdine ni de celles qui étaient déjà en attente à l’ouverture de la fenêtre. Un programme qui se termine ne déclenche de notification sur le bureau que s’il a échoué ou si un agent s’y est exécuté.

Quatre options figurent dans **Paramètres → Outils et notifications** :

- **Notifications contextuelles** permet de désactiver les notifications du bureau et celles qui apparaissent dans la fenêtre. Elles continuent à alimenter la liste et le compteur de la cloche. Une demande d’autorisation apparaît toujours dans la fenêtre, car un agent attend votre réponse.
- **Afficher les demandes des agents sur le bureau** est désactivé par défaut. Activez-le avec `gladterm settings set notification_request=true` ou dans les paramètres. Tant que l’onglet affiche le chat et que le chat montre lui-même la demande, la notification du bureau contient alors une commande telle que **Exécuter : npm test**, un nom de fichier ou la première ligne d’une question. Sinon, vous recevez l’état habituel. GladTerm masque les secrets probables, mais peut en manquer certains. Le texte peut apparaître sur l’écran de verrouillage et dans l’historique des notifications du système. La liste sous la cloche et `gladterm events` ne contiennent jamais ce texte.
- **Son** émet un son bref à l’arrivée d’une notification.
  - Par défaut, c’est **Marimba**. Choisissez **Désactivé**, l’un des cinq sons intégrés ou un de vos fichiers : WAV, MP3, OGG, FLAC ou AIFF, jusqu’à 20 Mo. GladTerm joue au plus les dix premières secondes. Il lit sa propre copie ; vous pouvez donc déplacer l’original. Si le fichier change, il est relu. Sélectionnez un son pour l’écouter et cliquez sur le bouton voisin pour le réécouter.
  - Le son retentit au plus une fois par seconde, et une seule fois pour des notifications simultanées. Contrairement aux notifications de bureau, il est également émis quand GladTerm est au premier plan, sauf si vous regardez déjà le terminal concerné. Il est indépendant de la première option.
  - Les sessions en sourdine et les messages peu urgents restent silencieux.
  - Sous Linux, la lecture nécessite `pw-play`, `paplay` ou `aplay`. Si aucune de ces commandes n’est disponible, aucun son n’est joué ; les paramètres le signalent lorsque vous y testez un son.
- **Nombre sur l’icône de l’application** n’existe que sous Linux. Les docks comme celui d’Ubuntu comptent les notifications figurant dans la liste du bureau. Sans cette option, GladTerm demande au bureau de ne pas y conserver les siennes. Une fois la notification contextuelle fermée, vous ne la retrouverez donc que dans la liste sous la cloche. Le dock peut tout de même la compter tant qu’elle s’affiche à l’écran.

#### Notifications de programmes

Un programme peut envoyer une notification via le [protocole Kitty](https://sw.kovidgoyal.net/kitty/desktop-notifications/) avec OSC 99 :

```sh
printf '\e]99;i=build:d=0;Build finished\e\\\e]99;i=build:p=body;2 warnings\e\\'
```

- **Où la notification apparaît.** Comme une notification de [`gladterm notification show`](../cli.md#notifications), elle apparaît dans la fenêtre, dans la liste et, si la fenêtre est en arrière-plan, sur votre [bureau](#desktop-notifications-and-sound). La première ligne nomme toujours le terminal : un programme ne peut donc pas se faire passer pour GladTerm. Une notification reçue pendant que vous regardez son terminal apparaît uniquement dans la fenêtre, ou dans la liste si la fenêtre ne peut pas l’afficher.
- **Quand elle disparaît.** Accéder au terminal la marque comme lue et la retire de la liste. Si elle est encore affichée dans la fenêtre, elle y reste jusqu’à la fin des 10 secondes prévues. Une notification critique (`u=2`) figure toujours dans la liste ; elle y reste jusqu’à ce que vous cliquiez dessus, l’effaciez ou que le programme la retire.
- **Limites.** Une session peut en envoyer 10 par minute. Toutes les sessions sur SSH se partagent le quota d’une seule session. `gladterm notification mute` fonctionne pour les terminaux de cet ordinateur.
- **Ce que le programme peut savoir.** Un clic se contente de sélectionner le volet. Si le programme le demande, il est informé que vous avez ouvert la notification ou qu’elle a quitté la liste, mais seulement s’il est encore au premier plan. Une commande saisie à l’invite d’un shell, comme ce `printf`, ne reçoit pas de réponse.

Ce mécanisme fonctionne pour les terminaux contrôlés par une fenêtre, y compris via SSH. Dans les autres cas, la session reçoit une notification sans le texte, comme avec OSC 9 et OSC 777. Si le service de sessions a été lancé avant une mise à niveau, il faut d’abord le [redémarrer](../linux-release.md#switch-the-daemon).

## Se rattacher à une session et restaurer une fenêtre

Ouvrez [Sessions](#sessions-and-notifications) avec **Ctrl+Shift+O**. Choisissez une ligne avec **↑** ou **↓** et appuyez sur **Entrée**.

- **Numéro et nom.** Le numéro correspond à celui de `gladterm list` sur cet hôte. Si la session a été renommée, son nom précède le numéro. Ailleurs, la session 42 est désignée par **Session (PTY) 42**.
- **Dossier et état.** Le dossier actuel figure à côté du numéro. Si le chemin est long, le début est masqué. En dessous figurent l’état et l’identifiant du processus, ou **Terminée** si le programme est terminé. Survolez la ligne pour voir le chemin complet, l’espace de travail et le dossier de lancement de la session.
- **Icône.** Un agent n’affiche que son logo ; tout autre programme est représenté par une icône de terminal. Survolez l’icône pour lire son nom. Les agents gérés conservent leur nom même après la fermeture d’un onglet. Un programme intermédiaire peut masquer le nom du programme réel.
- **F5** actualise la liste. Elle ne lit les dossiers et les programmes au premier plan des simples shells qu’à l’ouverture et à l’actualisation : appuyez donc sur **F5** après `cd`. Sur un hôte équipé d’une ancienne version du service, elle affiche le dossier de lancement de la session.

Si un onglet se retrouve hors connexion, rétablissez la connexion, puis appuyez sur **F5** ou cliquez sur **Reconnecter**. GladTerm ne rejoue aucune frappe et attend que vous repreniez la saisie. **Envoi incertain. Vérifiez le terminal avant de continuer.** signifie que la connexion a été interrompue au cours d’un envoi ou d’un collage. Le programme peut avoir reçu le texte ; vérifiez donc l’écran avant de l’envoyer à nouveau.

Lorsqu’un agent démarré dans un shell se termine alors que son chat est ouvert, le bas du volet affiche **L’agent s’est arrêté. Brouillon conservé dans cet onglet.** Suivez l’indication pour reprendre la saisie dans le shell. Relancez-y un agent pour retrouver le brouillon.

Les boutons au-dessus du champ de recherche et dans les lignes sont des icônes. Survolez-en une pour lire son nom. Dans un volet large, l’icône précédant le crayon indique l’action qui sera effectuée si vous choisissez la ligne ; une coche désigne la session actuelle :

| Ligne | Action |
|---|---|
| Activer | Donner le focus à un volet déjà ouvert |
| Rattacher | Se connecter à la session en cours |
| Observer | Voir une session contrôlée ailleurs. Appuyez sur **W** sur une ligne qui n’est pas encore ouverte pour choisir vous-même un accès en lecture seule. |
| Voir | Examiner le dernier écran d’un programme terminé |

Un seul client contrôle une session ; les autres peuvent l’observer. Pour [transférer le contrôle](../remote.md#hand-off-control-between-machines), choisissez **Libérer** dans Sessions sur le client qui en a le contrôle : il continuera à observer. Choisissez ensuite **Contrôler** sur l’autre client. Le raccourci **A** agit sur le volet actif. Son infobulle indique la session. Depuis un shell, `gladterm attach ID --watch` ouvre la session en lecture seule. Remplacez `ID` par un numéro fourni par `gladterm list` pour ce même service.

### Trouver et organiser les sessions

- Utilisez les [filtres et le tri](#filter-and-sort) pour trouver les sessions voulues. Lorsque la liste a le focus, **Tab** parcourt **Tous les états**, **Disponibles**, **Toutes en cours** et **Terminées**. **Shift+Tab** revient en arrière.
- **F2** renomme la session en surbrillance. Saisissez une seule ligne d’au plus 128 octets en UTF-8 ou laissez le nom vide pour le réinitialiser. Appuyez sur **Entrée** pour enregistrer. Le nom appartient à la session et est conservé après le détachement. Le titre d’onglet, lui, appartient à une fenêtre. Avant de renommer une session contrôlée par quelqu’un d’autre, prenez-en le contrôle.
- **Espace** marque une ligne ou enlève sa marque. Dans la liste, **Ctrl+A** inverse le marquage de toutes les lignes visibles. Lorsque des lignes sont marquées, les actions groupées ne s’appliquent qu’à celles qui correspondent encore au filtre. Si vous enlevez la dernière marque, les actions groupées s’appliquent de nouveau à toutes les correspondances. Si un autre client supprime la dernière session marquée, sélectionnez à nouveau des lignes pour réactiver les actions groupées. Les lignes des groupes repliés sont exclues de la sélection et des actions groupées. Vérifiez le nombre de sessions avant de confirmer. **F5** actualise la liste sans effacer votre recherche, vos filtres, votre ordre de tri ni vos marques. Renommer une session ne déplie pas les groupes repliés.

### Rattacher les sessions libres

Choisissez **Rattacher les sessions libres** ou appuyez sur **Alt+A** pour ouvrir chaque session détachée en cours qui correspond au filtre dans son propre onglet. Le décompte exclut les sessions terminées, celles déjà présentes dans cette fenêtre et celles contrôlées ailleurs. GladTerm demande confirmation avant d’ouvrir **cinq onglets ou plus**. Vérifiez le nombre de nouveaux onglets et le total, puis cliquez sur **Ouvrir les onglets** ou appuyez sur **Y**. Appuyez sur **Échap** pour annuler. GladTerm donne le focus au premier nouvel onglet et conserve les onglets et les brouillons existants.

### Terminer une session

Dans Sessions, cliquez sur la corbeille en fin de ligne. Elle s’appelle **Terminer la session** pour un programme en cours et **Retirer la session** pour un programme terminé. Vous pouvez aussi mettre une ligne en surbrillance avec les touches fléchées et appuyer sur **Suppr**. Ces actions sont disponibles pour les sessions que vous contrôlez et les sessions détachées. Si vous observez une session, prenez-en d’abord le contrôle.

**Ces deux actions suppriment l’historique du terminal pour tout le monde et effacent tout brouillon local de ce volet.** Vérifiez l’hôte et le numéro de session, puis appuyez sur **Y** pour confirmer ou sur **Échap** pour revenir à la liste.

**Tout terminer** ou **Alt+Delete** ouvre une demande de confirmation pour les sessions concernées sur l’hôte affiché. Vérifiez l’hôte et le nombre de sessions. Cette action arrête les programmes en cours et supprime les sessions terminées avec leur historique. Les sessions qui ont un brouillon dans cette fenêtre, les onglets en lecture seule et les sessions contrôlées ailleurs sont ignorés. Pour inclure une session avec un brouillon, copiez-le ou effacez-le d’abord. Pour arrêter uniquement cette session, utilisez **Terminer la session** sur sa ligne. Confirmez avec **Tout terminer** ou **Y**. **Entrée** ne confirme pas. Si l’opération ferme tous les onglets de la fenêtre et que l’éditeur en panneau fixe comporte des modifications non enregistrées, GladTerm propose d’abord de les enregistrer. L’éditeur et ses fichiers restent ouverts, même si vous choisissez **Ne pas enregistrer**.

Les boutons d’action groupée deviennent **Rattacher la sélection** et **Terminer la sélection** lorsque vous marquez des lignes. **Terminer les sessions filtrées** s’applique si vous filtrez sans marquer de ligne. Les deux actions groupées utilisent la liste affichée. Les sessions créées ensuite en sont exclues. Si quelqu’un d’autre prend le contrôle entre-temps, la session concernée reste sous son contrôle, mais les autres changements s’appliquent. Appuyez sur **F5** pour actualiser avant de choisir une autre action.

### Restaurer une fenêtre

Fermez la fenêtre principale alors que vos onglets sont encore ouverts et choisissez **Laisser tourner**. Cliquez sur l’icône de GladTerm ou lancez `gladterm` pour retrouver la disposition enregistrée, même si elle n’avait qu’un seul volet. Par défaut, les fenêtres créées avec **Nouvelle fenêtre** ne changent ni cette disposition ni la taille de fenêtre mémorisée. Par exemple, fermez d’abord une fenêtre principale à trois onglets, puis une fenêtre distincte à un onglet. Le prochain lancement normal rouvrira les trois onglets. Si la fenêtre principale se ferme parce qu’elle est vide, une autre fenêtre ouverte du même service prend le relais et enregistre sa propre disposition.

Pour restaurer plusieurs fenêtres, activez **Paramètres → Terminal → Démarrage → Restaurer les autres fenêtres** et laissez **Restaurer la disposition précédente** activé. Fermez la fenêtre principale en premier. À cet instant, GladTerm enregistre l’état des autres fenêtres non vides du même service local. Les changements apportés ensuite à ces fenêtres ne font pas partie de cette copie. Les fenêtres lancées séparément avec `gladterm open` ou **New terminal window** restent indépendantes.

Avec les [paramètres de démarrage](configuration.md#startup) par défaut, les règles suivantes s’appliquent.

- GladTerm restaure la taille de la fenêtre et son éventuel état agrandi. Sous X11, il demande aussi la position enregistrée. Sous Wayland, c’est le système qui choisit la position.
- GladTerm restaure l’ordre des onglets, leurs noms, les divisions en volets, les piles de vues et le volet qui a le focus. Les panneaux fixes intégrés retrouvent leurs positions, leurs tailles, leurs divisions internes, l’ordre de leurs onglets et leur sélection. Fichiers retrouve son dossier. Si l’éditeur était ouvert, seul le document actif est rouvert depuis le disque. Rouvrez les vues Lua personnalisées depuis la palette de commandes. Enregistrez vos brouillons avant de fermer une fenêtre.
- Si vous fermez tous les onglets avant de fermer la fenêtre et que le service fonctionne toujours, l’espace de travail vide et ses panneaux fixes se rouvrent sans démarrer de shell. Appuyez sur **Ctrl+Shift+T** pour en démarrer un.
- Si les sessions enregistrées ont disparu et qu’il ne reste aucun onglet d’outil intégré, un nouveau shell s’ouvre à côté de vos panneaux fixes enregistrés.
- Si un message signale des brouillons locaux, choisissez **Continuer à modifier** pour les copier avant la fermeture. Le fichier de disposition contient des chemins locaux et des références aux sessions. Pour un volet d’agent, il contient aussi l’identifiant de la conversation et le dossier. Pour un agent qui [indique comment reprendre sa conversation](../agents.md#programs-that-report-how-to-resume-them), il contient la commande fournie au lieu de l’identifiant. Il ne contient ni brouillons, ni sortie du terminal, ni arguments d’autres programmes, ni chemins d’extensions. Restaurer une session ne relance jamais sa commande.
- Si le service ou l’ordinateur a redémarré, les volets de Claude Code, de Codex, d’OpenCode avec chat et des agents ACP pris en charge [reprennent leurs conversations](../agents.md#continuing-after-a-restart). Chaque agent démarre à la première ouverture de son onglet. Les autres sessions ne peuvent pas être restaurées.

L’application de bureau écrit la dernière disposition dans `$XDG_STATE_HOME/gladterm/last-window.json`, normalement `~/.local/state/gladterm/last-window.json`. Un service de remplacement peut réutiliser les numéros de session. GladTerm vérifie donc l’instance du service avant de se rattacher à une session.
