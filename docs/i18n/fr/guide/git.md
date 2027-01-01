# Indexer et valider des modifications locales

[Guide](README.md) · [Consulter l’historique et comparer les différences](workspace.md#inspect-git-changes)

Ouvrez **Git** avec **Ctrl+Shift+G** et choisissez **Contrôle de version**. Vérifiez le dossier et la branche au-dessus de la liste. Git affiche normalement le [même projet que Fichiers](workspace.md#change-the-project-of-files-and-git). Pour [rester dans un autre dépôt](workspace.md#inspect-git-changes), appuyez sur **Ctrl+L**, saisissez son chemin et appuyez sur **Entrée**. Même si vous avez ouvert un sous-dossier, cette liste couvre tout l’arbre de travail, y compris les fichiers indexés par un autre client Git.

| Section | Sélectionner un fichier pour comparer ces versions | Action |
|---|---|---|
| Modifications indexées | Le dernier commit et l’index | **Retirer le fichier de l’index** conserve votre copie de travail. |
| Modifications | L’index et le fichier enregistré sur disque | **Indexer le fichier** indexe tout le fichier enregistré, y compris une suppression. |
| Fichiers non suivis | Un fichier vide et le nouveau fichier | **Indexer le fichier** ajoute seulement ce fichier à l’index. |

Un fichier peut apparaître à la fois dans **Modifications indexées** et **Modifications**. Sélectionnez chaque entrée pour voir quelles lignes seront incluses dans le commit et lesquelles resteront sur disque. **Indexer le fichier** remplace alors la version indexée par le fichier enregistré, et **Retirer le fichier de l’index** l’abandonne. Si elle contient des lignes absentes du fichier enregistré, copiez-les d’abord depuis le patch. Alternez entre la vue unifiée et la vue côte à côte en bas du patch. Choisissez **Retour** pour revenir à la liste. Si vous enregistrez un fichier pendant qu’un patch est ouvert, la liste se recharge à votre retour.

1. Enregistrez les modifications ouvertes que vous souhaitez inclure. Cliquez sur le plus à côté de chaque fichier pour l’indexer. Cliquez sur le moins pour le retirer de l’index.
2. Examinez **Modifications indexées**. Saisissez un message de commit et choisissez **Valider les modifications indexées**. Vérifiez de nouveau le dépôt et le message avant de confirmer. Le commit inclut l’index entier. La fermeture de Git demande confirmation avant d’abandonner un message. GladTerm laisse les modifications non indexées et les fichiers non suivis intacts et ne pousse jamais le commit vers un dépôt distant.
3. Sélectionnez **Historique** pour inspecter le nouveau commit. La liste suit les commits et les changements de branche effectués dans un terminal ou un autre client tant que ses premières lignes sont affichées.

Si un fichier ou l’index a changé depuis votre examen, vérifiez d’abord les nouvelles différences. Une opération échouée laisse le message modifiable. Utilisez Git dans le terminal pour les conflits de fusion, les rebasages en cours, les commits signés, les hooks Git personnalisés ou les filtres clean. GladTerm a ici besoin de Git 2.26 ou d’une version ultérieure. Le panneau refuse les dépôts qui définissent des hooks dans leur propre configuration Git, ainsi que les écritures lorsque Git ne peut pas renvoyer de liste complète et sans ambiguïté des modifications. Les dépôts imbriqués, les arbres de travail liés à l’intérieur du projet et les sous-modules modifiés sont grisés. Indexez-les dans le terminal.

## Utiliser Git au clavier

**Ctrl+Shift+G** donne le focus clavier à Git. Dans chaque liste, **↑** et **↓** sélectionnent une ligne, **Page Up**, **Page Down**, **Home** et **End** permettent de se déplacer plus loin, et **Entrée** fait la même chose qu’un clic sur la ligne.

| Liste | Touches |
|---|---|
| **Historique** | **Entrée** ouvre le commit. Les anciens commits sont chargés quand vous arrivez à la fin. |
| Un commit ou un autre patch | **Entrée** copie la ligne. **←** et **→** passent au bloc précédent ou suivant. **F** affiche **Modifications de fichiers** ou revient au patch. |
| **Modifications de fichiers** | **Entrée** accède au fichier dans le patch. **Alt+H** ouvre ses [conversations associées](workspace.md#find-related-conversations). |
| **Contrôle de version** | **Entrée** affiche le patch du fichier. **Espace** indexe le fichier ou le retire de l’index. **Tab** accède au message de commit et revient en arrière. |
| Un patch dans **Contrôle de version** | **Espace** indexe le bloc qui contient la ligne sélectionnée ou le retire de l’index. Un trait au bord gauche matérialise le bloc. |
| **Branches** | **Entrée** demande confirmation avant la bascule vers la branche. |
| **Commit par ligne** | **Entrée** ouvre le commit de la ligne. |

**Alt+Left** revient à la liste. **Esc** retourne au terminal. Un champ ayant le focus clavier conserve ses raccourcis.

La première ligne de chaque vue Git contient ses boutons et la branche. Le dossier et **Actualiser** se trouvent en dessous. Une actualisation recharge le contenu de la vue et conserve la présentation côte à côte. Jusqu’à la fin de l’actualisation, les boutons d’indexation et de retrait de l’index sont désactivés. Un patch ouvert le reste tant que son fichier présente des modifications dans cette section. Le commit, le fichier ou la branche sélectionnés restent sélectionnés. Si cet élément a disparu, rien n’est sélectionné et **Entrée** et **Espace** ne font rien jusqu’à ce que vous appuyiez sur une flèche.

Sans **Actualiser**, un volet Git visible suit ce que d’autres programmes indexent, valident ou changent de branche, ainsi que les fichiers enregistrés dans le dossier racine du projet et dans les dossiers qu’affiche un volet Fichiers visible. Votre message et le fichier sélectionné restent, et une liste de modifications que vous avez fait défiler garde sa position. Un patch ouvert, une liste de branches et un **Historique** ou un **Arbre de travail** que vous avez fait défiler restent tels quels. **Retour** charge la nouvelle liste, et **Actualiser** la charge entièrement. Choisissez **Actualiser** après qu’un programme a modifié des fichiers dans d’autres dossiers, après `git push` et pour mettre à jour **Commit par ligne**. Un volet masqué ne lit rien tant qu’il n’est pas de nouveau affiché.

## Indexer une partie d’un fichier

Sélectionnez un fichier texte modifié dans **Modifications**. Chaque bloc qui commence par `@@` est un bloc de modifications. Cliquez sur **Indexer le bloc** à côté du bloc souhaité. La liste se rouvre pour examiner cette partie sous **Modifications indexées** et le reste sous **Modifications**. Choisissez **Retirer le bloc de l’index** dans le patch indexé pour ne retirer que ce bloc. Aucune des deux actions ne modifie le fichier sur disque.

Les actions sur les blocs nécessitent un patch complet d’un fichier texte UTF-8 ordinaire dont les permissions n’ont pas changé. Pour les fichiers nouveaux, supprimés ou binaires, utilisez l’action portant sur le fichier entier. Si le patch a changé depuis que vous l’avez ouvert, actualisez et examinez-le à nouveau.

## Créer une branche ou en changer

Dans **Contrôle de version**, choisissez **Branches** pour répertorier les branches locales et leur dernier commit. La branche actuelle est mise en évidence.

- Choisissez **Créer une branche**, saisissez un nom et confirmez avec **Créer la branche et y basculer**. La nouvelle branche part du commit actuel. Les modifications indexées et non indexées vous suivent.
- Sélectionnez une branche existante et vérifiez son nom et son commit avant de confirmer avec **Changer de branche**. Enregistrez les modifications ouvertes et validez ou déplacez d’abord les modifications suivies. Git interrompt le changement de branche s’il risque d’écraser un fichier non suivi ou ignoré.
- Dans un clone partiel, par exemple créé avec `--filter=blob:none`, un changement de branche ne démarre que si le contenu de l’autre branche se trouve sur cet ordinateur. Sinon, GladTerm vous demande d’utiliser Git dans le terminal et laisse vos fichiers tels quels. Cela compte aussi les fichiers hors d’une extraction partielle (sparse checkout).

Ces commandes fonctionnent localement. Elles ne récupèrent ni ne poussent jamais de changements distants, ne forcent pas de changement de branche et ne mettent pas automatiquement les modifications de côté. Utilisez un terminal pour les branches distantes, les hooks Git ou les filtres.

## Trouver le commit à l’origine d’une ligne

Ouvrez un fichier suivi dans l’**Éditeur**. Dans le volet Git, choisissez **Commit par ligne** à côté de **Contrôle de version**. Chaque ligne affiche l’identifiant du commit, l’auteur, le numéro de ligne et le texte de `HEAD`. Survolez la ligne pour voir l’objet du commit et son identifiant complet. Cliquez sur une ligne pour consulter le patch de ce commit. Le texte validé peut être différent de votre copie de travail. Un aperçu partiel s’arrête à la dernière ligne complète renvoyée par Git.
