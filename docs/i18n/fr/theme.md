# Apparence de GladTerm et paramètres du terminal

Cliquez sur le logo ou appuyez sur **Ctrl+,** pour ouvrir la fenêtre des paramètres. **Ctrl+1** ouvre **Apparence**, **Ctrl+2** ouvre **Polices et disposition** et **Ctrl+6** ouvre **Langue**. Si la fenêtre est petite, faites défiler la page à la molette ou avec **Page Up** et **Page Down**. **Réinitialiser**, **Annuler** et **Enregistrer** restent visibles.

Appuyez sur **Ctrl+F** pour rechercher dans toutes les pages en anglais ou dans la langue actuelle. Les résultats s’actualisent à mesure que vous tapez. Appuyez sur **Entrée** pour ouvrir le résultat le plus pertinent. **Esc** efface la recherche. Vous pouvez toujours utiliser **Ctrl+1** à **Ctrl+9** et **Ctrl+0** pour changer de page ou **Ctrl+S** pour enregistrer lorsque la zone de recherche a le focus. Le bouton d’information permet d’afficher ou de masquer les descriptions.

Dans les pages d’apparence et de polices, **Tab** commence dans le champ **Hexa** ou le nom de police, puis parcourt les commandes dans leur ordre. **Shift+Tab** revient en arrière. Un contour indique la commande sélectionnée. **←/→** ou **↑/↓** modifient un choix ou une valeur. **Entrée** ou **Espace** actionne un bouton, ouvre une liste ou passe au choix suivant. Dans un champ numérique ou textuel, **Entrée** enregistre les modifications.

## Apparence

Le réglage **Barres de défilement** est sur **Activé** par défaut. Lorsque le contenu déborde, faites glisser le curseur au bord droit pour défiler ou cliquez dans la piste pour accéder directement à un endroit. Une deuxième barre, en bas, permet de faire défiler horizontalement les images agrandies, les pages et le code sans retour automatique à la ligne. Le curseur s’élargit au survol. Désactiver ce réglage masque les barres superposées, sans supprimer le défilement à la molette ni les raccourcis clavier. Dans le terminal, **Shift+Home** et **Shift+End** accèdent respectivement aux sorties les plus anciennes et les plus récentes. Les touches fléchées restent transmises au programme en cours d’exécution.

Sous **Mode de couleur**, choisissez **Sombre** (par défaut) ou **Clair**. Appuyez sur **Alt+4** pour passer de l’un à l’autre.

Le changement de mode conserve la palette actuelle, y compris une sélection non enregistrée. Choisissez par exemple **Braise** en mode sombre, puis passez en mode clair pour prévisualiser la version claire de **Braise**. Modifier une couleur individuelle transforme la palette en [**Personnalisée**](#save-and-exchange-colors). Chaque mode conserve ses propres couleurs personnalisées. **Annuler** abandonne les modifications apportées aux deux modes.

1. Ouvrez **Palette** avec **Alt+1** et choisissez **Gris graphite**, **Ciel**, **Noir classique** (**Blanc classique** en mode clair), **Orchidée**, **Braise**, **Brun foncé**, **Vert forêt**, **Rouge rubis**, **Lagon** ou **Or miel**. Gris graphite est la valeur par défaut des deux modes. Ce réglage détermine les couleurs de la fenêtre et du chat. Choisissez séparément celles du terminal et de l’éditeur.
2. Cliquez sur le crayon à côté de la palette à modifier. Ouvrez **Élément** avec **Alt+2** et sélectionnez un élément ou une couleur dans la plage **ANSI 0** à **ANSI 15**. Dans les deux menus, utilisez **↑** et **↓** pour vous déplacer, **Entrée** pour choisir ou **Esc** pour fermer. Pour modifier directement une couleur ANSI, cliquez sur son échantillon dans l’aperçu du terminal. Survolez-le pour voir son indice et sa valeur hexadécimale.
3. Cliquez sur l’échantillon **Couleur** à côté du champ **Hexa** ou appuyez sur **Alt+3**. Faites glisser le curseur le long de la bande des teintes, puis choisissez une nuance dans le carré. Utilisez les touches fléchées pour modifier la saturation et la luminosité, **Alt+←/→** pour modifier la teinte et **Shift** pour des pas plus fins. **Terminé** ou **Entrée** conserve l’aperçu. **Rétablir** ou **Esc** revient à la couleur initiale. Pour indiquer une couleur exacte, appuyez sur **Tab** après avoir ouvert la page Apparence et saisissez une valeur hexadécimale telle que `#38bdf8`.
4. Diminuez l’**Opacité de l’arrière-plan** pour voir le bureau en transparence derrière les volets après enregistrement. Essayez d’abord 90 %. Les boutons règlent l’opacité par paliers de cinq points de pourcentage, de 50 % à 100 %. La valeur par défaut est 100 % (opaque). Cet effet nécessite un compositeur compatible avec les fenêtres transparentes. La composition du bureau peut solliciter davantage le GPU, notamment lorsque les fenêtres derrière le terminal se déplacent.
5. Activez le **Flou d’arrière-plan** ou appuyez sur **Alt+5** dans la page Apparence. Par défaut, le flou est désactivé. Choisissez une opacité inférieure à 100 % et enregistrez. À 100 %, GladTerm mémorise le réglage sans demander de flou. Un compositeur Wayland compatible détermine l’intensité du flou. Sous X11 et sur les bureaux sans prise en charge du flou, l’arrière-plan reste translucide. Si le défilement ou les animations du bureau semblent ralentir, désactivez d’abord le flou.

Le terminal, le chat, les sessions, les fichiers, l’éditeur et Git mélangent leurs arrière-plans avec le bureau dans les volets comme dans les panneaux fixes. Le texte, les barres d’outils, les menus, les champs de saisie, les bulles de message, les sélections et les arrière-plans ANSI ou RVB explicites conservent leurs couleurs. Un programme plein écran qui peint chaque cellule peut recouvrir la zone transparente.

Cliquez sur **Terminal**, **Chat** ou **Éditeur** dans l’aperçu de la page Apparence ou Polices et disposition. Les onglets changent l’exemple sans modifier votre travail. L’exemple du terminal de la page Apparence comporte des couleurs ANSI cliquables. L’exemple du chat présente un message, la zone de rédaction et un exemple de ligne d’état. L’éditeur utilise la police de l’éditeur et colore la syntaxe d’une fonction Rust.

### Thèmes du terminal et de l’éditeur

Choisissez un **Thème du terminal** (**Alt+7**) pour les couleurs par défaut du premier plan, de l’arrière-plan, du curseur, de la sélection et des 16 couleurs ANSI. Le **Thème de l’éditeur** (**Alt+6**) est initialement réglé sur **Suivre le terminal**. Choisissez un thème distinct pour l’éditeur si vous souhaitez des couleurs de syntaxe indépendantes. La palette de l’éditeur s’applique aussi à l’éditeur JSON des paramètres et aux aperçus de code source en lecture seule. Un thème importé uniquement pour le terminal ne comporte pas de couleurs correspondantes pour l’éditeur : dans ce cas, **Suivre le terminal** utilise GladTerm.

Ouvrez le [comparatif des thèmes](color-study.html) dans votre navigateur. Si vous consultez GitHub, téléchargez d’abord le fichier HTML. Choisissez un thème à gauche, puis utilisez **Thème du terminal** pour le comparer à une autre palette de terminal. Survolez un échantillon pour voir sa couleur et son contraste avec l’arrière-plan affiché.

Les 17 paires sont GladTerm (par défaut), GitHub, Catppuccin, VS Code 2026, VS Code +, One Dark Pro, Dracula Official, Night Owl, Gruvbox, Kanagawa, Modus, Monokai, Paraiso, Rosé Pine, Solarized, Tokyo Night et Xcode. Consultez les [crédits](../NOTICE.md#editor-and-terminal-palettes) pour les sources et adaptations.

**Toujours utiliser l’arrière-plan de la palette** est activé par défaut. Le terminal et l’éditeur partagent l’arrière-plan de la palette de la fenêtre tout en conservant leurs propres couleurs de texte, ANSI et de syntaxe. Désactivez ce réglage pour utiliser l’arrière-plan propre à chaque thème. Avec GladTerm, les deux vues utilisent `#11151f` en mode sombre et `#f8fbff` en mode clair. Le thème GitHub utilise `#0d1117` et `#f7f7f7`. L’exportation repose toujours sur les palettes sous-jacentes.

### Enregistrer et échanger des couleurs

Sélectionnez un crayon, puis ouvrez **Modifier les couleurs** (**Alt+8**). Enregistrer les couleurs modifiées ne change jamais le thème de départ. Elles sont enregistrées sous le nom **Personnalisée**, à la suite des thèmes intégrés dans la liste. La palette, le thème du terminal et le thème de l’éditeur ont chacun leur propre entrée **Personnalisée**, remplacée lors de la modification suivante. Si vous modifiez les couleurs d’un autre thème alors qu’une palette **Personnalisée** différente est enregistrée, une ligne au-dessus de l’aperçu vous l’indique. **Enregistrer sous** permet plutôt de conserver vos couleurs sous le nom de votre choix. Vous pouvez aussi renommer **Personnalisée**. La modification suivante en crée alors une nouvelle. L’entrée **Personnalisée** et vos propres thèmes peuvent être renommés ou supprimés. **Rétablir les valeurs par défaut** réinitialise la palette sélectionnée. Le bouton **Réinitialiser** de la page réinitialise toutes les préférences d’Apparence.

**Exporter** écrit immédiatement la palette sélectionnée. **Exporter toutes les couleurs** inclut la fenêtre, le terminal et l’éditeur. Choisissez un format à la souris ou avec **↑** et **↓**, puis un chemin absolu encore inutilisé. Pour importer, sélectionnez un fichier, examinez l’aperçu, choisissez les sections à utiliser et confirmez. **Enregistrer** valide les modifications de la bibliothèque en même temps que les paramètres. **Annuler** abandonne les modifications en attente.

GladTerm détecte le format d’un fichier importé :

| Application | Fichier | Importation | Exportation |
|---|---|---|---|
| GladTerm | `.gladtheme.json` | Fenêtre, terminal, éditeur | Fenêtre, terminal, éditeur |
| VS Code | `.vsix`, un thème `.json` ou le `package.json` d’une extension | Fenêtre, terminal, éditeur | Terminal, éditeur |
| Zed | Thème `.json` | Fenêtre, terminal, éditeur | Terminal, éditeur |
| iTerm2 | `.itermcolors` | Terminal | Terminal |
| Ghostty | Fichier de thème | Terminal | Terminal |
| Kitty | `.conf` | Terminal | Terminal |
| Alacritty, WezTerm | `.toml` | Terminal | Terminal |
| Windows Terminal | Une palette `.json` ou l’intégralité de `settings.json` | Terminal | Terminal |
| Sublime Text | `.sublime-color-scheme` | Éditeur | |
| Sublime Text, TextMate | `.tmTheme` | Éditeur | |
| JetBrains | `.icls` | Éditeur | |

- De nombreux fichiers ne contiennent que des couleurs sombres ou claires. GladTerm complète le mode correspondant et conserve vos couleurs actuelles dans l’autre. Si un fichier contient une version claire et une version sombre d’un thème, GladTerm les importe par paire. S’il contient plusieurs thèmes, choisissez-en un.
- Les formats de terminal ne contiennent qu’un seul mode. L’exportation écrit le mode affiché dans les paramètres.
- L’éditeur comporte sept couleurs de syntaxe. D’autres applications en ont davantage : GladTerm utilise la correspondance la plus proche. Les couleurs transparentes sont mélangées avec l’arrière-plan.
- Une palette JetBrains ne contient que ce qui diffère de sa palette parente. GladTerm ajoute les couleurs des parentes **Default** et **Darcula**. Avec toute autre parente, les couleurs que le fichier omet reprennent les couleurs du texte et de l’arrière-plan. Si celles-ci manquent aussi, ce sont le noir et le blanc.
- **Toujours utiliser l’arrière-plan de la palette** s’applique aussi aux thèmes importés. Désactivez ce réglage pour voir l’arrière-plan du thème.
- GladTerm ne lit que les couleurs. Il n’exécute jamais le code d’une extension. Vérifiez la licence d’un thème avant de le partager.

**Onglet** colore les onglets inactifs. **Message** définit l’arrière-plan de vos messages dans le chat. **Rédaction** colore la zone autour du champ de texte et **Saisie** colore le champ lui-même.

Les paramètres prévisualisent la palette pendant sa modification. Après l’enregistrement, **État** colore également des volets comme Sessions, **Barre d’outils** colore les menus, **Onglet** colore les commandes et **Accent** distingue les actions et sélections. Les extensions, la coloration syntaxique et les couleurs d’avertissement peuvent toujours utiliser leur propre palette. Appuyez sur **Esc** pour abandonner un aperçu difficile à lire ou sur **Réinitialiser** pour recommencer.

### Thèmes d’icônes de fichiers

Le **Thème d’icônes de fichiers**, à la fin de la page Apparence, change les icônes de Fichiers et des onglets de l’éditeur. Choisissez **Material** (par défaut), **Catppuccin**, **Symbols** ou **Seti**. Les exemples à côté de la liste montrent le thème sélectionné. Seti n’a pas d’icônes de dossier : GladTerm dessine un dossier ordinaire. Les thèmes comportant des icônes claires les utilisent en mode clair.

Ouvrez **Importation / exportation** pour utiliser un thème d’une autre application ou en partager un :

- **Importer** lit un fichier `.gladicons`, une extension d’icônes de VS Code au format `.vsix` ou le `package.json` d’une extension décompressée. Téléchargez des extensions sur [Open VSX](https://open-vsx.org). Si le fichier contient plusieurs thèmes, choisissez-en un. GladTerm ne lit que les règles d’icônes et les fichiers SVG. Il n’exécute jamais le code d’une extension. Les thèmes qui dessinent les icônes à l’aide d’une police ou d’images matricielles ne peuvent pas être importés.
- **Exporter** écrit le thème sélectionné pour **GladTerm** (`.gladicons`) ou **VS Code** (`.vsix`). Dans VS Code, choisissez **Install from VSIX** dans la vue Extensions.
- **Renommer** et **Supprimer** apparaissent pour les thèmes importés.

**Enregistrer** conserve une importation. **Annuler** l’abandonne.

## Terminal

Ouvrez **Terminal** avec **Ctrl+3**. **Lignes par cran** définit le nombre de lignes parcourues à chaque cran de la molette dans l’historique du terminal et dans les programmes plein écran sans prise en charge de la souris, comme `less` (1–20, 3 par défaut). **Clic droit pour copier ou coller** est désactivé par défaut. Activez-le pour copier et effacer la sélection d’un clic droit, puis coller d’un autre. **Shift+right-click** ouvre toujours le menu. Les applications qui reçoivent les événements de souris ont la priorité sur les clics droits ordinaires.

## Langue

Choisissez une [langue](languages.md) par son nom dans cette langue, son nom anglais ou son code ISO. GladTerm enregistre la langue du système au premier lancement. Appuyez sur **Entrée** pour ouvrir la liste, puis à nouveau pour choisir une langue. Appuyez sur **Tab** pour passer à **Forme des caractères CJK**.

**Forme des caractères CJK** choisit une police Source Han Sans régionale de substitution lorsque la police sélectionnée ne contient pas un caractère. **Auto** utilise les formes de Chine continentale pour le chinois simplifié, les formes taïwanaises pour le chinois traditionnel, japonaises pour le japonais et coréennes pour le coréen. Les autres langues d’interface suivent les paramètres régionaux du système et utilisent les formes de Chine continentale par défaut en l’absence de préférence CJK. Choisissez **CN**, **TW**, **HK**, **JP** ou **KR** pour remplacer la valeur par défaut. Les interfaces chinoise, japonaise et coréenne affichent les noms locaux des régions plutôt que les codes. Comparez le premier trait de **门** dans l’aperçu. Changer de région ne change pas le texte. Une police principale contenant déjà le caractère a la priorité.

**Utiliser les guillemets et les points de suspension chinois** est désactivé par défaut dans toutes les régions. Activez ce réglage pour utiliser Source Han Sans pour les guillemets courbes et les doubles points de suspension (……) dans les champs de saisie. TW et HK utilisent leurs formes régionales. Toutes les autres régions utilisent la ponctuation de Chine continentale. Les apostrophes entre des lettres ou des chiffres ASCII conservent la police de saisie, comme dans *don’t*. Cela ne concerne que l’affichage. La grille du terminal et l’éditeur de code conservent leurs propres polices.

**Aligner les caractères CJK sur deux colonnes dans l’éditeur** est désactivé par défaut. Lorsqu’il est activé avec une police à chasse fixe, l’éditeur centre chaque caractère CJK large sur deux colonnes. Les polices proportionnelles conservent leurs largeurs naturelles. Le terminal utilise toujours sa grille.

**Espacement automatique entre le texte CJK et le texte latin** ajoute un espace d’un huitième de caractère à pleine chasse entre le texte CJK et les lettres ou chiffres décimaux adjacents. Il s’applique à l’interface, au corps du chat, aux champs de saisie et à la ligne d’état. L’éditeur, le terminal et les blocs de code délimités conservent leur propre espacement.

**Adapter à l’espacement automatique les espaces existantes entre le texte CJK et le texte latin ou les chiffres** donne à une espace ordinaire unique à cette même frontière l’apparence de cet espacement dans les phrases des réponses du chat. Par exemple, `第3行` et `第 3 行` ont la même apparence. Les espaces répétées, tabulations, espaces insécables et espaces à pleine chasse conservent leur largeur. Les noms, chemins, liens, codes, tableaux, vos propres messages, champs de saisie et le reste de l’interface affichent chacune des espaces. Les deux options d’espacement sont activées par défaut. La normalisation reste sans effet si l’espacement automatique est désactivé. La copie et l’enregistrement préservent le texte d’origine.

## Polices et disposition

**Interface globale** définit la famille et la taille de base du texte de l’interface, notamment dans les paramètres, les menus, les boutons et les indications du chat. **Volets d’outils** contrôle les titres, listes et champs des sessions, des fichiers, de Git et de l’éditeur, qu’ils soient dans des panneaux fixes ou des volets. Les messages du chat, la zone de saisie et le texte d’état ont leur propre rôle.

Chaque rôle comporte trois champs de police, un réglage **Taille de police (px)** et une case **Ligatures**. **Deuxième police** et **Troisième police** fournissent les glyphes manquants dans cet ordre. Laissez un champ sur **Auto** ou utilisez son bouton d’effacement pour l’ignorer. Après vos polices, tous les rôles utilisent la police Source Han Sans régionale (sous macOS, les polices régionales du système), la police d’émojis en couleur, la police Symbols Nerd Font Mono fournie pour les icônes de l’invite et des fichiers, puis d’autres polices du système. Sous Linux, la police en couleur est celle que Fontconfig sélectionne pour `emoji`, ou la police fournie Noto Color Emoji en l’absence de celle-ci.

- Une police que vous choisissez précède la famille régionale. Une deuxième police japonaise peut par exemple fournir **门** même quand **CN** est sélectionné.
- Sous Linux, une police de substitution déjà utilisée fournit aussi le caractère manquant suivant si elle le peut, même si une police précédente dans la liste le contient.
- Dans le terminal, les symboles d’une colonne comme ⏺ et ✻ proviennent de Symbols Nerd Font Mono ou de JuliaMono, fournie, avant la famille régionale. Les émojis et les drapeaux utilisent en priorité la police en couleur. Un symbole toujours plus large que ses cellules est réduit pour y tenir.
- Le terminal dessine lui-même les segments de l’invite, tels que les flèches Powerline, quelle que soit la police choisie. Quelques rares bords qu’il ne dessine pas proviennent de JetBrains Mono ou JuliaMono si la police du terminal ne les possède pas.
- Les icônes dont les codes sont à usage privé proviennent de la police Symbols, sauf si une police à chasse fixe dispose de ses propres icônes.

Le choix d’un rôle de police sélectionne également l’exemple correspondant. Cliquez sur un autre onglet d’aperçu pour comparer le résultat tout en conservant les mêmes commandes de police ouvertes. L’exemple à côté de **Ligatures** montre `4!=9`, d’autres opérateurs et différents systèmes d’écriture. Modifiez une police ou l’ordre de substitution pour comparer les caractères dans le rôle sélectionné.

Cliquez sur un rôle ou appuyez sur **Alt+1** à **Alt+8** dans l’ordre indiqué ci-dessous. Ouvrez la liste de polices à l’aide de la flèche à côté du nom ou appuyez sur **↓**. Tapez une partie d’un nom pour filtrer la liste. Cliquez sur une famille ou utilisez **↑**, **↓** et **Entrée**. **Esc** ferme la liste et sélectionne le nom pour modification.

Les trois menus de polices regroupent les familles selon leur chasse. **Terminal**, **Éditeur** et **État du chat** affichent d’abord les familles à chasse fixe. **Interface globale**, **Volets d’outils**, **Chat**, **Saisie** et **Barre du bas** inversent les groupes. La recherche conserve les mêmes groupes et le même ordre pour les familles correspondantes.

- Le groupe à chasse fixe commence par **JetBrains Mono**, **Geist Mono** et **Cascadia Code**, suivies des familles à chasse fixe installées.
- L’autre groupe commence par **Inter**, **IBM Plex Sans** et **Geist**, suivies des autres familles.

Le rôle État du chat utilise Geist Mono par défaut. Chaque autre rôle utilise par défaut la première police de sa liste. Les choix enregistrés ont la priorité. Chaque ligne présente un aperçu de sa famille. Le terminal exige que `i` et `W` aient la même avance dans la police principale. L’éditeur accepte également les polices proportionnelles. Les blocs de code du chat utilisent la police et la taille du terminal.

Le réglage **Ligatures** est désactivé par défaut pour le terminal, et activé pour les sept autres rôles. Désactiver ce réglage désactive les fonctionnalités OpenType `liga`, `clig` et `calt`, ce qui peut affecter à la fois `fi` et des opérateurs tels que `->`. Pour Geist Mono, l’activation sélectionne les ligatures de programmation de la police (`ss11`) et laisse `liga` désactivé. Les couleurs, les styles ou les limites des cellules du terminal peuvent séparer un opérateur. Les écritures comme l’arabe conservent la mise en forme des glyphes dont elles ont besoin, et le texte original reste toujours inchangé. Utilisez **−** et **+** pour régler indépendamment chaque taille.

| Rôle de la police | Emplacement | Valeur par défaut (px) | Plage (px) |
|---|---|---|---|
| Terminal | Grille du terminal et code du chat | 14 | 10–32 |
| Éditeur | Fichiers texte, numéros de ligne, édition hexadécimale et aperçus de fichiers en lecture seule | 14 | 10–32 |
| Interface globale | Onglets du haut, paramètres, menus et commandes du chat | 14 | 10–24 |
| Volets d’outils | Titres de volets, listes, barres d’adresse et commandes | 14 | 10–24 |
| Chat | Texte, titres et tableaux du chat | 14 | 10–24 |
| Saisie | Texte des brouillons du chat | 14 | 10–24 |
| Barre du bas | Barres PTY du terminal et du chat, détails des fichiers, pieds de page de l’éditeur, de Git, de l’aperçu et de la recherche | 12 | 10–24 |
| État du chat | État de la CLI et informations de modèle et d’utilisation ACP dans le chat | 14 | 10–24 |

Les barres d’adresse de Fichiers et d’Éditeur utilisent **Volets d’outils**. **Éditeur** couvre également les octets hexadécimaux et les différences Git. Les identifiants de commits Git, les champs à chasse fixe et le code du chat utilisent **Terminal**. Les titres du chat sont 2 ou 4 px plus grands que la taille du chat. Des familles différentes peuvent présenter des hauteurs de lettres différentes à taille égale.

Faites un clic droit dans un champ de texte pour coller à l’endroit du pointeur ou remplacer la sélection. Couper et Copier nécessitent une sélection dans un champ. Dans l’éditeur de fichiers, Couper et Copier fonctionnent aussi sur la ligne actuelle.

Sous **Largeur du chat**, **Pleine largeur** utilise par défaut l’intégralité du volet. **Largeur de lecture** centre les messages et la zone de rédaction dans une colonne d’une largeur maximale de 840 px. L’aperçu illustre le changement de marges.

## Mode chat

Le chat affiche vos messages à droite et les réponses à gauche, chacun dans une bulle. Les appels d’outils, les avis et les approbations n’ont pas de bulle. **Paramètres → Mode chat** (**Ctrl+4**) propose les options suivantes, toutes désactivées par défaut :

| Paramètre | Clé JSON | Effet |
|---|---|---|
| Désactiver le mode chat | `chat_disabled` | Les agents ne s’exécutent que dans leur terminal. Voir [Chat](guide/terminal.md#chat). |
| Masquer les lignes d’état | `chat_hide_status` | Masque les lignes sous le champ de message, comme le modèle et la consommation. |
| Toujours afficher les boutons | `chat_buttons` | Sinon, **Copier**, **Citer** et le bouton Markdown apparaissent quand le pointeur survole un message ou que le clavier est dessus. |
| Messages d’un seul côté | `chat_one_side` | Affiche aussi vos messages à gauche. |
| Bulles sur toute la largeur | `chat_wide_bubbles` | Les messages courts occupent aussi toute la largeur du chat. |

## Enregistrer ou annuler

**Réinitialiser** prévisualise les valeurs par défaut de la page actuelle uniquement. La réinitialisation de Polices et disposition couvre les huit rôles, la largeur du chat et les retours automatiques à la ligne. Les couleurs et la langue restent inchangées. La réinitialisation de Langue sélectionne la langue du système et **Auto** pour la forme des caractères CJK. Cela désactive la ponctuation chinoise et l’alignement sur deux colonnes, et active les deux options d’espacement automatique. Cliquez sur **Enregistrer** ou appuyez sur **Ctrl+S** pour appliquer les modifications à toutes les fenêtres. Pour abandonner l’aperçu, cliquez sur **Annuler** ou sur le **×** du panneau, ou appuyez sur **Esc**.

Choisissez **Tout réinitialiser** en bas de la barre latérale des paramètres ou appuyez sur **Alt+Shift+R**. La confirmation rétablit toutes les préférences et tous les raccourcis clavier, abandonne les modifications non enregistrées et conserve les hôtes, les agents modifiés et personnalisés, les extensions installées et les sessions. Les [extensions en dossier](worker.md#plugins-in-folders-experimental) sont désactivées et vous pouvez les réactiver. La boîte de dialogue sélectionne d’abord **Annuler**. Appuyez sur **Esc** pour annuler ou sur **Tab** puis **Entrée** pour confirmer.

Modifier la famille ou la taille de police du terminal réinitialise le zoom de la grille dans toute la fenêtre et peut redimensionner le PTY actif si vous en avez le contrôle. Les modifications d’autres polices, des couleurs et de la largeur du chat préservent le zoom de la grille.

## Modifier le fichier manuellement

Cliquez sur le bouton de code dans Apparence, Polices et disposition, Terminal, Mode chat, Langue, Outils et notifications, Autorisations CLI ou À propos et mises à jour pour modifier les préférences actuelles en JSON brut. Cliquez à nouveau dessus pour valider et prévisualiser les modifications, ou appuyez sur **Ctrl+S** pour enregistrer. Les champs omis utilisent leurs valeurs par défaut. Un JSON invalide reste dans l’éditeur et ne modifie pas le fichier enregistré. Dans l’éditeur, **Esc** abandonne les modifications textuelles. Pour les autres pages, consultez les [fichiers de configuration](guide/configuration.md).

Pour utiliser un éditeur externe, modifiez `~/.config/gladterm/settings.json`. Si `XDG_CONFIG_HOME` est un chemin absolu, utilisez plutôt `$XDG_CONFIG_HOME/gladterm/settings.json`. N’incluez que les champs dont vous souhaitez remplacer la valeur. Les fenêtres ouvertes [appliquent le fichier](guide/configuration.md#changes-from-other-programs) immédiatement. Enregistrer depuis les paramètres écrit tous les champs. Si le fichier a changé ou n’a pas pu être lu depuis l’ouverture des paramètres, Enregistrer ne le modifie pas et conserve vos modifications dans le formulaire. Copiez ce dont vous avez besoin depuis la vue JSON, puis rouvrez les paramètres.

```json
{
  "appearance": "dark",
  "color_scheme": "graphite-gray",
  "terminal_theme": "gladterm",
  "editor_theme": "follow_terminal",
  "file_icons": "material",
  "use_scheme_background": true,
  "cursor_shape": "solid_block",
  "always_blink": false,
  "minimum_contrast": "4.5",
  "terminal_engine": "libghostty",
  "right_click_copy_paste": false,
  "ctrl_v_paste": false,
  "ctrl_c_copy": false,
  "program_copy": true,
  "shell_marks": true,
  "language": "en",
  "cjk": "auto",
  "chinese_punctuation": false,
  "editor_cjk_columns": false,
  "auto_spacing": true,
  "normalize_spaces": true,
  "font_family": "JetBrains Mono",
  "font_fallbacks": ["", ""],
  "font_ligatures": false,
  "font_size": 14,
  "ui_family": "Inter",
  "ui_fallbacks": ["", ""],
  "ui_ligatures": true,
  "ui_size": 14,
  "pane_family": "Inter",
  "pane_fallbacks": ["", ""],
  "pane_ligatures": true,
  "pane_size": 14,
  "chat_family": "Inter",
  "chat_fallbacks": ["", ""],
  "chat_ligatures": true,
  "chat_disabled": false,
  "chat_hide_status": false,
  "chat_buttons": false,
  "chat_one_side": false,
  "chat_wide_bubbles": false,
  "chat_size": 14,
  "composer_family": "Inter",
  "composer_fallbacks": ["", ""],
  "composer_ligatures": true,
  "composer_size": 14,
  "editor_family": "JetBrains Mono",
  "editor_fallbacks": ["", ""],
  "editor_ligatures": true,
  "editor_size": 14,
  "bar_family": "Inter",
  "bar_fallbacks": ["", ""],
  "bar_ligatures": true,
  "bar_size": 12,
  "status_family": "Geist Mono",
  "status_fallbacks": ["", ""],
  "status_ligatures": true,
  "status_size": 14,
  "full_width": true,
  "wheel_lines": 3,
  "vertical_scrollbars": true,
  "background_opacity": 100,
  "background_blur": false,
  "editor_wrap": true
}
```

Réglez `appearance` sur `"dark"` ou `"light"`. Retrouvez les identifiants disponibles et la définition complète des couleurs dans [builtins.json](../native-ui/src/theme/builtins.json). Chaque entrée associe un identifiant à un objet de thème de version 1. Un fichier autonome contient uniquement l’objet. Par exemple, enregistrez-le sous `themes/Ink.gladtheme.json` à côté de `settings.json`, puis réglez `color_scheme` sur `"user:Ink"`. Les identifiants des thèmes nommés **Personnalisée** sont `"custom:interface"`, `"custom:terminal"` et `"custom:editor"`. Leurs fichiers sont `themes/custom-interface.json`, etc. Si GladTerm ne peut pas lire un thème personnalisé au démarrage, il utilise les couleurs par défaut, affiche la raison au-dessus du terminal et conserve votre réglage. Restaurez ou corrigez le fichier. Les fenêtres ouvertes l’appliquent alors. Un fichier de thème peut aussi être un lien. Supprimer ce thème dans les Paramètres ne retire que le lien.

```json
{
  "version": 1,
  "name": "Ink",
  "light": {
    "ui": {
      "accent": "#0369b1",
      "toolbar": "#e3effb",
      "tab": "#d6e5f5",
      "status": "#eff5fb",
      "foreground": "#193249",
      "background": "#ffffff",
      "chat": "#f7fbff",
      "message": "#dceeff",
      "composer": "#ebf3fc",
      "input": "#ffffff"
    }
  },
  "dark": {
    "ui": {
      "accent": "#38bdf8",
      "toolbar": "#1b2839",
      "tab": "#223146",
      "status": "#151f2c",
      "foreground": "#d9e2ef",
      "background": "#10151e",
      "chat": "#111823",
      "message": "#213149",
      "composer": "#182333",
      "input": "#10151e"
    }
  }
}
```

Utilisez les mêmes sections (`ui`, `terminal`, `editor` ou leur combinaison) dans `light` et `dark`. Chaque section doit contenir toutes ses couleurs. Si vous incluez `ansi`, fournissez les 16 couleurs dans l’ordre des indices ANSI de 0 à 15. GladTerm signale les fichiers mal formés, champs inconnus et valeurs hors plage. Corrigez le fichier dans un éditeur ou choisissez une autre palette.

## Quelles couleurs du terminal changent

Le client applique vos couleurs lorsqu’il dessine la grille. Il préserve les couleurs RVB explicites, les indices de palette 16–255 et les couleurs que l’application définit par OSC. Les vérifications de saisie du chat et les extensions lisent toujours la trame d’origine.

### Les programmes suivent votre thème

Les programmes peuvent demander les couleurs du terminal à l’aide d’OSC 4 (couleurs 0–15), 10, 11 et 12. Ils reçoivent celles de la fenêtre qui contrôle la session, de sorte qu’un programme choisissant son propre thème clair ou sombre s’accorde avec le vôtre. Une nouvelle session commence avec les couleurs de la dernière fenêtre qui en détenait le contrôle, même si un script la crée. Avant la connexion d’une fenêtre, le service répond avec ses propres couleurs sombres.

`CSI ? 996 n` demande si le terminal est sombre (`CSI ? 997 ; 1 n`) ou clair (`CSI ? 997 ; 2 n`). Un programme qui active le mode privé 2031 reçoit le même rapport à chaque changement. La réponse découle de la couleur d’arrière-plan d’OSC 11. Un programme qui ne pose la question qu’à son démarrage conserve son thème jusqu’à ce que vous le redémarriez. Claude Code suit les modes clair et sombre si vous choisissez **Auto (match terminal)** dans `/theme`.

GladTerm transmet ce rapport uniquement au programme qui a activé le mode, tant qu’il est au premier plan et lit les touches individuellement. En cas de doute, il ne transmet rien, car le rapport apparaîtrait sous forme de texte saisi à l’invite. Les shells ne reçoivent donc aucun rapport, pas plus que les programmes derrière `ssh`, `docker`, `sudo` ou un script shell. Ils reçoivent toujours une réponse lorsqu’ils posent la question. Si une commande exécutée depuis un programme interactif tel que `python` a activé le mode et l’a laissé actif, un rapport peut néanmoins y apparaître sous forme de texte saisi. Un programme suspendu manque un changement et reçoit le suivant après avoir repris son exécution.

Cela nécessite une fenêtre et un service à jour. Un service ancien continue de répondre avec ses couleurs sombres.

### Contraste du texte du terminal

Certains programmes écrivent en gris clair même sur un arrière-plan clair. **Paramètres → Apparence → Contraste du texte du terminal** assombrit ce texte, ou l’éclaircit sur un arrière-plan sombre, jusqu’à atteindre le [rapport de contraste](https://www.w3.org/TR/WCAG22/#dfn-contrast-ratio) choisi. Choisissez **3**, **4.5** (par défaut), **7** ou **Désactivé**. Le texte déjà lisible conserve exactement sa couleur. Le texte estompé nécessite deux tiers du rapport, de sorte qu’il reste moins prononcé.

Les caractères de tracé, les blocs, les motifs braille et les symboles Powerline conservent leurs couleurs, ainsi que le texte sur une image. Le texte de la couleur de son arrière-plan reste invisible. Seul le rendu visuel change, dans la fenêtre et dans les captures d’écran. Le texte copié, les extensions et `gladterm terminal read` obtiennent la version originale.

### Limites des anciens services

Les anciens services peuvent ne pas connaître l’origine d’une couleur. Le texte et les arrière-plans de la grille peuvent alors conserver les couleurs de l’hôte. Pour contrôler entièrement les couleurs ANSI et par défaut, exécutez une version à jour du service sur l’hôte. Vous pouvez modifier les couleurs sans terminer les sessions actives.
