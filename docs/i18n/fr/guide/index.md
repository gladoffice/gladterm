# Indexer les noms et le contenu des fichiers

Ouvrez **Paramètres → Rechercher** (**Ctrl+0** dans les paramètres) pour choisir les dossiers à indexer. GladTerm répertorie les systèmes de fichiers locaux montés. Il ne parcourt que les dossiers que vous choisissez.

1. Sélectionnez un disque ou une partition, utilisez **Ajouter un dossier…** (**Alt+O**), ou copiez un chemin absolu et appuyez sur **Ctrl+V**. Utilisez **F5** pour actualiser la liste après avoir monté un lecteur.
2. Sélectionnez **Noms de fichiers** (**Alt+1**) ou **Contenu des fichiers** (**Alt+2**). Les index sont indépendants. Choisissez **Créer l’index** (**Alt+B**). Pour un index de contenu, vérifiez le dossier et l’avertissement de confidentialité. Cliquez sur **Créer l’index**, ou appuyez sur **Tab** puis **Entrée**. **Esc** refuse.
3. Pour couvrir tout l’ordinateur, répétez ces étapes pour chaque système de fichiers local que vous souhaitez parcourir. L’indexation de `/` ne s’étend pas à un montage séparé tel que `/home`. Parcourir tout un disque peut prendre longtemps.
4. Appuyez sur **Ctrl+Alt+F** pour ouvrir **Fichier**, puis choisissez **Tous les dossiers indexés** (**Alt+A**). Une seule recherche parcourt les noms dans toutes les racines sélectionnées et le texte des dossiers disposant d’un index de contenu. Choisissez **Rechercher uniquement par nom de fichier** (**Alt+1**) pour ignorer le texte. Un dossier que vous avez ajouté vous-même est parcouru même si les règles d’exclusion d’un dossier parent l’ignorent. Sélectionnez un résultat et appuyez sur **Entrée** pour l’ouvrir. **Ctrl+Shift+C** copie le chemin. Pour remplacer du texte, sélectionnez un seul dossier et désactivez **Rechercher uniquement par nom de fichier**.

Pour exclure un dossier dans les paramètres, choisissez **Exclure un dossier…** (**Alt+E**) ou collez son chemin absolu avec **Alt+V**. Changer une exclusion supprime les index concernés et reconstruit ceux des dossiers englobants. Si vous annulez cette reconstruction ou si un dossier ne peut pas être réindexé, reconstruisez les index manquants. Retirer une exclusion ne rajoute pas automatiquement une racine supprimée à la liste.

Les mises à jour automatiques sont facultatives. Appuyez sur **Alt+A** dans **Paramètres → Rechercher** pour les activer ou les désactiver. Pendant que l’application tourne, la première vérification à faible priorité commence au bout de 30 secondes. Les vérifications suivantes commencent cinq minutes après le dernier passage. Seuls les index existants sont actualisés. Vous pouvez aussi reconstruire un index manuellement.

## Rechercher dans un seul dossier

Cliquez sur le chemin dans **Fichier** ou appuyez sur **Ctrl+L** pour saisir un dossier ou [en choisir un dans le menu](workspace.md#search-a-project). La recherche directe est le mode par défaut. **Utiliser l’index de recherche** (**Alt+X**) utilise un index enregistré. **Créer l’index** (**Alt+B**) et **Supprimer l’index** (**Alt+D**) concernent l’index des noms lorsque **Rechercher uniquement par nom de fichier** est coché et l’index du contenu sinon. La création indexe le dossier sélectionné entier, indépendamment de la recherche ou du motif de noms de fichiers actuel.

Utilisez **Annuler** pour interrompre une création. Fermer la fenêtre de recherche ou changer de dossier annule la création en attente. L’annulation d’une reconstruction manuelle laisse l’index précédent intact. Les index survivent à un redémarrage de l’application.

## Contenu des fichiers

Recherchez du texte littéral comme `load_config` ou `窗口`. **Depuis l’index** signifie que GladTerm a utilisé l’index de contenu pour écarter les fichiers inchangés qui ne peuvent pas contenir le texte. Il parcourt quand même l’arborescence, vérifie les métadonnées et cherche les correspondances possibles dans les fichiers actuels. Les fichiers nouveaux ou modifiés et le texte non enregistré dans l’éditeur sont parcourus directement. Pour les fichiers ouverts en segments, la recherche Fichier lit le fichier enregistré sur disque. Enregistrez d’abord le segment actuel pour inclure ses modifications. Reconstruisez l’index pour accélérer les recherches après la modification de nombreux fichiers.

**Direct** indique que GladTerm a effectué la recherche sans l’index. Cela se produit pour les expressions régulières, les recherches incluant les fichiers masqués ou ignorés, et les termes trop courts pour filtrer sur trois octets UTF-8 adjacents, comme `ab`. Un seul caractère chinois peut suffire. Les fichiers qui ne peuvent pas profiter du filtre, y compris les fichiers UTF-16, sont parcourus directement. Un index absent ou illisible entraîne aussi une recherche directe. Rechercher ne crée jamais un index manquant.

## Noms de fichiers

Saisissez un nom de fichier, un motif comme `*.rs` ou une partie de chemin relatif comme `src/editor`. À chaque recherche indexée, GladTerm vérifie si la liste de dossiers enregistrée a subi des changements de répertoires ou de règles d’exclusion. Si vous renommez un fichier dans `src`, GladTerm parcourt de nouveau la branche modifiée et copie les autres noms enregistrés dans une liste de remplacement. Modifier seulement le texte d’un fichier laisse la liste inchangée. Un changement à la racine sélectionnée, dans une règle d’exclusion héritée ou dans une liste contenant des entrées ignorées peut nécessiter un parcours complet.

GladTerm tente une actualisation par recherche. Si la liste est absente, illisible, occupée ou change trop rapidement, la fenêtre de recherche indique **Direct** et parcourt les fichiers directement. Inclure les fichiers masqués ou ignorés entraîne également une recherche directe. Utilisez **Créer l’index** pour forcer un nouveau parcours. Les dossiers que vous ne pouvez pas ouvrir sont comptés parmi les éléments ignorés. Si certaines entrées sont ignorées, vérifiez les permissions des dossiers ou choisissez un dossier plus petit.

## Confidentialité et suppression

Les deux index enregistrent le dossier sélectionné et les métadonnées de validation dans des fichiers privés non chiffrés. L’index des noms enregistre aussi les chemins relatifs et des indicateurs de fichier ou de répertoire. L’index du contenu enregistre des empreintes calculées à partir des métadonnées des fichiers et de courtes séquences d’octets. Celles-ci peuvent révéler des indices sur du texte privé. Aucun des deux index n’enregistre le corps des fichiers, les termes de recherche ou les modifications non enregistrées. Choisissez un périmètre restreint si vos fichiers sont sensibles.

Les outils d’indexation ignorent les entrées masquées et exclues, les liens symboliques, les sous-arborescences montées, les systèmes de fichiers virtuels et les dossiers sensibles comme `.ssh`, `.gnupg`, `credentials` et `keyrings`. Ces exclusions s’appliquent à la création d’un index. Les recherches directes suivent toujours les options de recherche sélectionnées.

Utilisez **Supprimer l’index** (**Alt+D**) en sélectionnant le dossier et le type d’index d’origine pour le retirer. Cela laisse vos fichiers et l’autre index intacts. Le profil Linux standard conserve les deux répertoires sous `$XDG_STATE_HOME/gladterm/` (par défaut `~/.local/state/gladterm/`).

| Périmètre | Répertoire | Limite par dossier sélectionné |
|---|---|---|
| Noms de fichiers | `name-index/` | 256 MiB |
| Contenu des fichiers | `content-index/` | 1 GiB ou 4 194 304 empreintes, selon la première limite atteinte |

Les recherches de conversations enregistrées avec l’IA possèdent [leur propre index](../agents.md#the-local-index-of-conversations), qui contient du texte.

Une reconstruction nécessite temporairement assez de place pour une seconde copie. Si la limite est atteinte, choisissez un dossier plus petit ou recherchez directement. Pour effacer tous les index d’un type pour un profil, fermez GladTerm et retirez seulement le répertoire de ce type.
