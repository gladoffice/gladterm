# Remplacer du texte dans plusieurs fichiers

Appuyez sur **Ctrl+Alt+F** pour ouvrir **Fichier**. Cliquez sur le chemin ou appuyez sur **Ctrl+L** pour saisir un dossier ou [en choisir un dans le menu](workspace.md#search-a-project). Saisissez le texte à rechercher et, si nécessaire, restreignez le **Motif de nom de fichier** à un chemin tel que `src/**/*.rs`.

**Remplacer** est disponible pour un seul dossier si **Rechercher uniquement par nom de fichier** est désactivé. Si nécessaire, désactivez **Tous les dossiers indexés** avec **Alt+A** et **Rechercher uniquement par nom de fichier** avec **Alt+1**. Le remplacement modifie le texte correspondant à l’intérieur des fichiers. Les noms des fichiers et des dossiers restent inchangés.

1. Choisissez **Remplacer** (**Alt+E**). Saisissez le texte de remplacement ou laissez le champ vide pour supprimer les correspondances.
2. Choisissez **Aperçu des modifications** (**Ctrl+Enter**). Vérifiez chaque nom de fichier et numéro de ligne. L’ancien texte apparaît en rouge, avec le nouveau texte en dessous. Un extrait est affiché pour les longues lignes. Chaque ligne de la liste regroupe toutes les occurrences trouvées sur la ligne correspondante du fichier. Appuyez sur **Ctrl+Shift+C** pour copier cet aperçu ou sur **Échap** pour revenir en arrière sans écrire dans les fichiers.
3. Choisissez **Tout remplacer** (**Ctrl+Shift+Enter**) pour enregistrer. Laissez le rapport ouvert jusqu’à la fin de l’opération. Chaque fichier est enregistré séparément. Si l’enregistrement d’un fichier échoue, celui des autres reste possible.
4. Vérifiez les fichiers enregistrés et ceux qui ont été ignorés. Pour revenir sur les enregistrements réussis, choisissez **Annuler** (**Ctrl+Z**) avant de quitter le rapport. Une fois le rapport fermé, le texte d’origine n’est plus disponible pour l’annulation. L’annulation ignore les fichiers modifiés depuis l’enregistrement.

Par exemple, activez **Regex** (**Alt+R**), recherchez `item_(\d+)` et remplacez-le par `row_$1`. L’aperçu transforme `item_17` en `row_17`. Utilisez `$0` pour toute la correspondance, `${name}` pour un groupe nommé et `$$` pour un signe dollar littéral. Si une lettre, un chiffre ou un trait de soulignement suit un groupe, placez le numéro entre accolades : `${1}_item`, car `$1_item` désigne un groupe appelé `1_item`. GladTerm refuse les références à des groupes absents du motif. Lorsque Regex est désactivé, le texte de remplacement est interprété au sens littéral.

## Quels fichiers peuvent être modifiés ?

Seuls les fichiers locaux examinés peuvent être modifiés. Si la recherche atteint sa limite de 2 000 résultats, choisissez d’abord un dossier plus précis, affinez le motif de nom de fichier ou précisez votre recherche. La vérification utilise jusqu’à 64 Mio pour les copies du texte source et les lignes modifiées. Restreignez la recherche si un fichier dépasse cette limite.

Enregistrez ou abandonnez d’abord les modifications non enregistrées de l’éditeur. GladTerm ignore les documents dont les modifications n’ont pas été enregistrées, les données binaires, les fichiers hors du dossier de recherche, les liens symboliques, les liens physiques et le texte qui n’est pas en UTF-8. Les marques d’ordre des octets UTF-8 et les fins de ligne sont conservées. Les sauts de ligne dans le texte de remplacement utilisent les fins de ligne propres à chaque fichier. Les fichiers qui ne vous appartiennent pas ou que vous ne pouvez pas remplacer en toute sécurité gardent leur contenu d’origine.

GladTerm vérifie de nouveau les modifications non enregistrées et compare chaque fichier sur disque à la copie réalisée pour l’aperçu avant d’enregistrer ou d’annuler. Un conflit laisse le fichier intact. Examinez l’erreur, actualisez la recherche avec **F5** et prévisualisez les modifications restantes.
