# Langues de l’interface

Ouvrez les **Paramètres** avec **Ctrl+,**. Sélectionnez **Langue** (**Ctrl+6**) et choisissez l’une des 42 langues de l’interface. Ouvrez la liste déroulante Langue et recherchez par nom dans la langue elle-même, nom anglais ou code ISO. Essayez `Français`, `French`, `fr` ou `fra`. Utilisez les flèches et la touche **Entrée** pour choisir, ou **Échap** pour fermer la liste. Une fois la liste refermée, le champ affiche le même libellé que dans la liste, y compris le nom anglais s’il diffère. Enregistrez avec **Ctrl+S**. Si vous annulez, la langue ne change pas. Toutes les fenêtres utilisent le choix enregistré. Le [guide des paramètres](theme.md) décrit les autres options d’affichage.

Lorsque vous sélectionnez l’arabe, l’hébreu ou le persan, un avis s’affiche avant l’enregistrement. La disposition de droite à gauche reste limitée et certains textes ou commandes peuvent apparaître dans le désordre.

Cliquez sur Aide dans la page Langue pour voir comment GladTerm choisit une police pour chaque caractère, et dans quels cas la ponctuation chinoise passe outre cet ordre. Sur la même page, utilisez [Forme des caractères CJK](theme.md#language) pour prévisualiser les formes régionales des caractères et remplacer la sélection automatique. **Utiliser les guillemets et les points de suspension chinois** règle l’espacement dans les champs de saisie indépendamment de la région. Réglez [l’espacement des écritures mixtes et les colonnes de l’éditeur](theme.md#language) sur la même page. **Réinitialiser** sélectionne la langue du système et **Auto** pour la forme des caractères CJK, désactive la ponctuation chinoise et l’alignement sur deux colonnes, et active les deux options d’espacement automatique. Les polices et les couleurs restent inchangées.

Au premier lancement, GladTerm enregistre la langue d’après la première valeur non vide de `LC_ALL`, `LC_MESSAGES` et `LANG`. Par la suite, un changement des paramètres régionaux du système ne modifie pas la langue enregistrée. Pour en tenir compte, réinitialisez la page Langue, puis enregistrez. L’anglais est utilisé pour les langues non reconnues. Les paramètres régionaux chinois qui contiennent Hant, TW, HK ou MO sélectionnent le chinois traditionnel. Le portugais du Brésil est utilisé pour les paramètres régionaux portugais, sauf si la région est le Portugal. Pour modifier à la main le champ `language` de `settings.json`, utilisez l’une des étiquettes de langue de ce tableau. Les dix premières langues apparaissent dans l’ordre indiqué, puis les autres sont triées par code à deux lettres.

| Langue | Nom dans la langue elle-même | Code de langue |
| --- | --- | --- |
| Anglais | English | en |
| Français | Français | fr |
| Allemand | Deutsch | de |
| Espagnol | Español | es |
| Chinois simplifié | 简体中文 | zh-CN |
| Chinois traditionnel | 繁體中文 | zh-TW |
| Japonais | 日本語 | ja |
| Coréen | 한국어 | ko |
| Portugais (Brésil) | Português (Brasil) | pt-BR |
| Portugais (Portugal) | Português (Portugal) | pt-PT |
| Arabe | العربية | ar |
| Bulgare | Български | bg |
| Bengali | বাংলা | bn |
| Catalan | Català | ca |
| Tchèque | Čeština | cs |
| Danois | Dansk | da |
| Grec | Ελληνικά | el |
| Estonien | Eesti | et |
| Persan | فارسی | fa |
| Finnois | Suomi | fi |
| Hébreu | עברית | he |
| Hindi | हिन्दी | hi |
| Croate | Hrvatski | hr |
| Hongrois | Magyar | hu |
| Indonésien | Bahasa Indonesia | id |
| Italien | Italiano | it |
| Lituanien | Lietuvių | lt |
| Letton | Latviešu | lv |
| Malais | Bahasa Melayu | ms |
| Norvégien bokmål | Norsk bokmål | nb |
| Néerlandais | Nederlands | nl |
| Polonais | Polski | pl |
| Roumain | Română | ro |
| Russe | Русский | ru |
| Slovaque | Slovenčina | sk |
| Slovène | Slovenščina | sl |
| Serbe (cyrillique) | Српски | sr |
| Suédois | Svenska | sv |
| Thaï | ไทย | th |
| Turc | Türkçe | tr |
| Ukrainien | Українська | uk |
| Vietnamien | Tiếng Việt | vi |

Dans la palette de commandes, faites vos recherches dans la langue sélectionnée. Un ID d’action tel que `tab.new` fonctionne dans toutes les langues. Les scripts, les raccourcis clavier, les octets du PTY, la sortie des programmes, les réponses des modèles, les chemins et les libellés de l’utilisateur conservent leurs valeurs d’origine. Un formulaire déjà ouvert peut conserver l’invite d’origine jusqu’à sa réouverture. Les libellés d’événements générés s’actualisent à l’événement suivant ou lors du rechargement. Les extensions externes fournissent leur propre texte. Certains diagnostics du service et outils de développement restent en anglais.

Les [clients mobiles](../mobile/README.md) utilisent les préférences linguistiques du téléphone. L’[application Android](../mobile/android/app/src/main/res/) utilise les ressources d’Android. L’[application iOS](../mobile/ios/README.md) utilise des chaînes traduites pour l’interface et la demande d’autorisation d’accès au réseau local. Toutes deux traduisent les erreurs de connexion et les messages de l’hôte connus. Le téléphone et l’application de bureau peuvent utiliser des langues différentes.

## Mettre à jour les traductions

1. Sur l’application de bureau, gardez le texte source anglais à côté du contrôle. Utilisez `tr("Settings")` pour un texte fixe et `msg("Font size {} px", &[&size])` pour un message contenant des valeurs. Conservez le nombre et l’ordre des substitutions. Mettez à jour chaque catalogue source de l’application de bureau, dont le [français](../native-ui/locales/fr.json) et le [chinois simplifié](../native-ui/locales/zh-CN.json), avec les mêmes clés anglaises. Sur mobile, utilisez les systèmes de ressources de la plateforme.
2. Exécutez le générateur ci-dessous. Il génère les ressources en chinois traditionnel **uniquement** à partir des sources en chinois simplifié. Modifiez la source en chinois simplifié pour lever l’ambiguïté d’un terme. Gardez les fichiers générés sous gestion de versions. Ne les modifiez jamais à la main.
3. Relisez le résultat affiché. Vérifiez les longs textes français, le focus du terminal et de l’éditeur, les fenêtres compactes et les données non traduites de l’application. Pour ajouter une langue, enregistrez sa locale et son catalogue dans [i18n.rs](../native-ui/src/i18n.rs) et ajoutez les ressources des plateformes.

```bash
python3 -m pip install OpenCC==1.4.1
python3 scripts/localize.py
python3 scripts/localize.py --check
```

Le [générateur](../scripts/localize.py) exécute [OpenCC](https://github.com/BYVoid/OpenCC) dans sa version d’origine avec le [profil s2twp](https://github.com/BYVoid/OpenCC/blob/master/data/config/s2twp.json). Il vérifie la conversion du terme désignant la police avant d’écrire les fichiers. Ce profil inclut le vocabulaire régional de Taïwan. La conversion peut tout de même dépendre de la segmentation des mots et du contexte. Il n’y a aucune étape de traduction par IA. Les applications chargent directement les ressources obtenues : OpenCC et ses dictionnaires n’ajoutent donc aucune dépendance à l’exécution. Les scripts de compilation actualisent les fichiers concernés quand la source a un horodatage plus récent. Utilisez `--check` pour vérifier le contenu indépendamment des horodatages, ou `--platform desktop`, `android` ou `ios` pour ne mettre à jour qu’une plateforme.

Le [test des langues](../native-ui/tests/language.py) de l’application de bureau change la langue à chaud, recherche une action traduite, crée un onglet, envoie une vraie commande Bash et vérifie que le réglage persiste à la réouverture. Exécutez-le depuis une copie compilée du dépôt sous Linux.

```bash
native-ui/tests/run.sh native-ui/tests/language.py
```
