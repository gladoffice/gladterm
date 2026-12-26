# Modifier un brouillon

[Guide](README.md) · [Chat](terminal.md#chat)

Dans un brouillon de chat, appuyez sur **Ctrl+Z** pour annuler et sur **Ctrl+Shift+Z** ou **Ctrl+Y** pour rétablir. Ces raccourcis modifient le champ qui a le focus. Sur la grille d’origine du terminal, le programme en cours reçoit toujours ses touches habituelles.

- **Ctrl+Left** et **Ctrl+Right** permettent de se déplacer de mot en mot dans chaque champ de texte et dans l’éditeur. Maintenez Shift pour sélectionner. **Ctrl+Backspace** et **Ctrl+Delete** suppriment un mot à chaque curseur. Dans le texte chinois et japonais, le déplacement de mot en mot s’appuie sur un dictionnaire.
- Une série de frappes rapprochées compte comme une seule modification. Déplacer le curseur ou faire une pause d’une seconde en commence une autre. Un collage, une opération de coupe, un modèle ou une suggestion validée de la méthode de saisie se défait en une seule étape.
- Annuler restaure la sélection précédente. Saisissez par-dessus pour remplacer ce texte. Effectuer une nouvelle modification efface les étapes de rétablissement.
- **Ctrl+S** enregistre un brouillon dans cet onglet. **Ctrl+R** ouvre le champ de recherche. Utilisez **Esc** ou **×** pour revenir au brouillon d’origine. Après avoir choisi un résultat, appuyez sur **Ctrl+Z** pour retrouver le brouillon qu’il a remplacé.

Chaque champ conserve en mémoire jusqu’à 128 modifications et 1 MiB de texte modifié. Une modification plus volumineuse efface l’historique d’annulation. Lorsque le chat efface un message envoyé, son historique d’annulation disparaît aussi. Utilisez **Ctrl+R** pour rechercher les messages enregistrés. L’annulation ne rappelle jamais un message déjà envoyé au programme en cours.

## Sélections multiples dans l’éditeur de fichiers

- Appuyez sur **Ctrl+D** pour sélectionner le mot au niveau du curseur. Appuyez à nouveau pour ajouter l’occurrence exacte suivante. Vous pouvez aussi commencer par sélectionner un fragment. **Ctrl+Shift+L** sélectionne toutes les occurrences du mot actuel ou de la sélection d’une ligne, jusqu’à 10 000. Utilisez **Tout remplacer** pour davantage d’occurrences.
- Pour un motif, ouvrez **Rechercher** avec **Ctrl+F**, saisissez le texte à rechercher et appuyez sur **Alt+Enter**. Cette action sélectionne toutes les correspondances et rend le focus à l’éditeur. La recherche respecte la casse, les mots entiers, les expressions régulières et le périmètre actuel.
- **Alt+click** ajoute ou retire un curseur. Saisissez, collez, appuyez sur Entrée ou supprimez à chaque curseur. Copier et Couper réunissent les fragments sélectionnés dans l’ordre du document, séparés par un saut de ligne.
- **Esc** abandonne les sélections supplémentaires. **Ctrl+Z** annule un lot d’un seul coup.

## Replier le code dans l’éditeur de fichiers

Survolez l’éditeur pour voir les flèches à côté des numéros de ligne. Cliquez sur une flèche vers le bas pour masquer les lignes rattachées à cette ligne. Cliquez sur la flèche vers la droite ou les trois points après la ligne repliée pour les réafficher. L’infobulle des trois points indique combien de lignes sont masquées. Un bloc imbriqué reste replié à la réouverture de son parent.

| Action | Linux et Windows | macOS |
| --- | --- | --- |
| Replier le bloc autour du curseur. Répéter replie le bloc englobant. | Ctrl+Shift+[ | Cmd+Option+[ |
| Déplier le bloc au niveau du curseur | Ctrl+Shift+] | Cmd+Option+] |

**Tout replier**, **Tout déplier** et **Replier jusqu’au niveau 1** à **3** n’ont pas de raccourcis initialement. Retrouvez-les dans la palette de commandes ou sous **Repli des blocs** dans le menu contextuel du texte, ou [attribuez-leur des raccourcis](configuration.md#keyboard-shortcuts). Les touches ne fonctionnent que lorsque le texte a le focus. Dans un terminal, elles sont envoyées au programme. Si votre disposition de clavier n’a pas de touches de crochets, choisissez-en d’autres.

Le repli fonctionne sans serveur de langage :

- **Markdown** replie chaque titre jusqu’au titre suivant de niveau identique ou supérieur. Les blocs de code délimités, les métadonnées d’en-tête, les commentaires et les éléments de liste indentés se replient aussi. **Replier jusqu’au niveau 2** montre les titres des niveaux 1 et 2. Cela s’applique aussi lorsque vous choisissez Markdown comme langage d’un autre fichier.
- Les **autres fichiers** se replient selon l’indentation. Les lignes vides à l’intérieur d’un bloc se replient avec lui. Une accolade fermante alignée sur l’en-tête reste visible. Les régions allant de `#region` à `#endregion` et les commentaires `/* */` sur plusieurs lignes sont également repliables. Une ligne qui se termine par un crochet ouvrant se replie jusqu’à sa fermeture, même si certaines lignes intermédiaires sont moins indentées. **Replier jusqu’au niveau 2** replie les blocs à l’intérieur des blocs de premier niveau.

Up et Down sautent les lignes masquées. Sélectionner à travers un bloc replié inclut son contenu lors de la copie, du remplacement ou de la suppression de la sélection.

Rechercher et Aller à la ligne ouvrent un bloc lorsque le curseur se déplace à l’intérieur. Modifier un en-tête ou une ligne masquée ouvre son bloc. Les autres replis restent en place lors de la saisie, de l’annulation, du rétablissement, de l’enregistrement ou des modifications dans une autre vue, et lorsque le fichier change sur disque. **Abandonner** et recharger le fichier ouvrent tous les blocs. À la limite d’un repli, Delete ou Backspace révèle le saut de ligne masqué avant que vous puissiez le supprimer. Plusieurs modifications simultanées peuvent ouvrir les blocs situés entre elles. Le repli est local à cette vue, prend fin lorsque vous fermez le fichier et ne modifie jamais le texte enregistré.

Depuis la ligne de commande, utilisez `gladterm editor fold` et `gladterm editor unfold` avec un numéro de ligne ou `--all`, ou `gladterm editor fold --level 2`.
