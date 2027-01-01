# Accès depuis un ordinateur ou un téléphone

[Guide](README.md) · [Transfert de session](workspace.md#reattach-and-restore) · [Dépannage](troubleshooting.md)

L’**hôte** exécute le service, le moteur du terminal, le shell et les programmes. L’**application de bureau** dessine la fenêtre et gère le presse-papiers, les méthodes de saisie, les adaptateurs de chat et les brouillons locaux. Les deux peuvent s’exécuter sur le même ordinateur. Pour un accès distant depuis l’application de bureau, utilisez la même version de GladTerm sur deux ordinateurs de confiance. L’hôte peut fonctionner sans interface graphique.

L’hôte doit être sous Linux ou macOS. L’application de bureau peut fonctionner sous Linux, macOS ou Windows. Nos tests automatisés connectent une application de bureau Linux à un hôte Linux. Sous macOS, ils démarrent le service via SSH, mais la fenêtre s’exécute sur le même Mac. Ils ne couvrent pas une connexion SSH depuis une application de bureau macOS ou Windows, ni depuis un autre ordinateur vers un hôte macOS. Avant de vous connecter depuis Windows, lisez ce qui concerne les [ordinateurs partagés](../windows.md#desktop). Sur un hôte Mac, un service que vous démarrez via SSH [ne peut pas utiliser le trousseau de session](../macos.md#limitations).

**Considérez le socket de contrôle comme un accès à votre shell.** Quiconque le détient peut lire les écrans, lancer des programmes et supprimer des sessions, même celles contrôlées par quelqu’un d’autre. Gardez le socket et tout point de terminaison de transfert dans des répertoires privés. Utilisez votre propre compte de confiance via SSH.

## Se connecter depuis un ordinateur

1. Sur l’hôte, exécutez `gladterm list`. S’il n’y a aucun service, `gladterm open --detach` démarre un shell sans ouvrir de fenêtre. Assurez-vous que l’hôte garde le service actif après votre déconnexion.
2. Dans l’environnement de l’hôte qui a démarré le service, affichez le chemin de socket par défaut. Si vous avez démarré un service personnalisé, utilisez son chemin absolu réel.

   ```bash
   printf '%s/gladterm-%s/control\n' "${XDG_RUNTIME_DIR:-/tmp}" "$(id -u)"
   ```

   Un [hôte macOS](../macos.md#where-files-are) utilise un autre répertoire.

   ```bash
   printf '%s/gladterm-%s/control\n' "${XDG_RUNTIME_DIR:-$(getconf DARWIN_USER_DIR)}" "$(id -u)"
   ```

3. Sur l’ordinateur client, vérifiez l’identité de l’hôte avec une empreinte de confiance et configurez la connexion OpenSSH non interactive par clé. Utilisez un alias dans `~/.ssh/config` pour personnaliser les ports, les identités ou les hôtes de rebond. Le serveur doit autoriser le transfert de sockets Unix (StreamLocal).
4. Appuyez sur **Ctrl+Shift+H** dans GladTerm. Saisissez l’alias SSH ou `user@host` et collez le chemin du socket de l’hôte. La proposition par défaut utilise votre identifiant utilisateur sur l’ordinateur local, qui peut être différent. Choisissez **Enregistrer et connecter**.
5. Dans Sessions, sélectionnez une ligne et appuyez sur **Entrée** pour vous connecter ou sur **W** pour observer. **Nouveau shell** démarre un programme sur cet hôte. Les sessions déjà contrôlées s’ouvrent en lecture seule.

Les onglets locaux et distants peuvent partager une fenêtre. Vérifiez la destination SSH dans le titre de l’onglet avant de saisir du texte. **Ctrl+Shift+T** ouvre un shell sur l’hôte actif. **Ctrl+Shift+O** répertorie les sessions de cet hôte. Pour revenir, ouvrez Hôtes et choisissez **Sessions** à côté de **Cet ordinateur** ou de **Socket de démarrage**.

- En mode observation, le contrôleur fixe la taille de grille et la position de défilement. Vous pouvez copier du texte. Demandez au contrôleur de choisir **Libérer**, puis sélectionnez **Contrôler**. Un changement de contrôleur peut redimensionner et redessiner une TUI. Un onglet d’observation ne modifie pas les autres sessions ni les nouveaux shells.
- Les shells utilisent les chemins de l’hôte. Fichiers, l’éditeur, Git et les brouillons de chat non envoyés restent sur l’ordinateur client. Pour lire un fichier de l’hôte, [consultez-le sur place](#look-at-files-on-the-host). Pour travailler avec des fichiers distants, [montez un projet sur l’ordinateur client](#open-a-mounted-remote-folder). Pour le [chat structuré](../remote.md#pick-up-a-running-claude-code-or-codex-session), démarrez une session Claude Code ou Codex gérée sur l’hôte et utilisez le sélecteur d’hôtes de l’application de bureau.
- Une fenêtre partage sa connexion SSH entre les onglets qui utilisent cette destination. Détacher le dernier onglet libère le tunnel, sauf si **Sessions** affiche encore cet hôte. Fermez Sessions ou passez à un autre hôte. Après une coupure, utilisez **F5** ou **Reconnecter** dans le volet déconnecté. Examinez l’écran avant de reprendre. Les saisies mises en file d’attente ne sont jamais rejouées.
- `hosts.json` dans le [répertoire de configuration de l’application de bureau](configuration.md) stocke les destinations et chemins de sockets. OpenSSH gère les clés et la confiance. **Oublier** retire le profil et laisse les connexions actives tourner. Déconnectez cet hôte dans toutes les fenêtres avant de changer son socket.

## Consulter les fichiers de l’hôte

**Fichiers sur l’hôte** affiche le projet d’un terminal SSH sans montage. Il permet aussi de modifier ses fichiers texte. Choisissez-le dans le menu de l’onglet du terminal ou dans la palette de commandes (**Ctrl+Shift+P**). Son titre nomme l’hôte.

- Sélectionnez un dossier pour l’ouvrir, ou un fichier pour le lire. Dans la liste, **Ctrl+C** copie le chemin sur l’hôte.
- Un texte de 4 MiB au plus est affiché en entier. Son début apparaît d’abord, et la barre du bas indique quelle part du reste est arrivée. D’un texte plus long, vous voyez les premiers 256 KiB, signalés comme aperçu partiel.
- Les images de 8 MiB au plus s’ouvrent avec les mêmes commandes de zoom que dans l’éditeur. Pour un dessin SVG, les boutons **Texte** et **Image** passent de son code source à l’image. Les fichiers de cet ordinateur qu’un dessin désigne ne sont pas chargés. Les autres fichiers n’ont pas d’aperçu.
- Le texte a les couleurs, les numéros de ligne et le repli comme dans l’éditeur. **Tab** fait entrer le clavier dans le texte et **Esc** l’en fait sortir. **Ctrl+C** copie ce que vous avez sélectionné. **Ctrl+F** recherche du texte et **F3** va à la correspondance suivante. Si les caractères sont faux, choisissez un autre encodage au-dessus du texte. **F5** revient à l’encodage détecté.
- Vous pouvez modifier un texte affiché en entier. **Ctrl+S** ou **Enregistrer** le réécrit avec ses fins de ligne et son encodage, et **Abandonner** relit le fichier. La barre du bas indique **Lecture seule** pour tout le reste : un aperçu partiel, une image, un texte dont l’encodage ne peut pas redonner les mêmes octets, et un fichier qui n’est pas à vous, qui est protégé en écriture ou qui a des liens physiques.
- La loupe ou le raccourci de **Rechercher des fichiers** (**Ctrl+Alt+F**, quand cette vue a le clavier) cherche un texte dans les fichiers du dossier ouvert. L’hôte effectue la recherche et n’envoie que les lignes qui correspondent. Les flèches choisissent une ligne, et **Enter** ou un clic y ouvre son fichier. Si ce fichier est déjà ouvert, la ligne est recherchée dans le texte à l’écran, avec vos modifications. Les boutons sous le champ sont les mêmes que dans la recherche locale : noms de fichiers et de dossiers seulement, casse, mots entiers, expressions régulières, fichiers cachés et fichiers ignorés. Les liens et les autres systèmes de fichiers sont laissés de côté. Les règles de `.gitignore`, `.ignore` et `.git/info/exclude` comptent si ces fichiers sont dans le dossier ouvert. Les fichiers de règles situés au-dessus, les liens vers des fichiers de règles et les règles globales de Git ne comptent pas. Si un fichier de règles est illisible, la recherche continue sans lui et le compte comme ignoré.
- Une recherche affiche au plus 2 000 correspondances et s’arrête après 60 secondes. La vue signale s’il peut en manquer. **F5** et le retour à la vue relancent la recherche. Saisir autre chose, appuyer sur **Esc** ou masquer la vue l’arrête aussi sur l’hôte. Elle lit les fichiers tels qu’ils sont sur le disque, sans index, et ne peut pas remplacer de texte.
- Faites **Ctrl+clic** sur un emplacement comme `src/main.rs:12:4` ou `/srv/shop/main.rs:12` dans le terminal SSH pour ouvrir ce fichier de l’hôte à la bonne ligne. Un chemin relatif part du dossier courant du shell, et non de celui d’un programme qui s’y exécute. Pour un fichier hors du projet, la vue se place dans le dossier du fichier. Les liens ne sont pas suivis, et les chemins contenant `~` ne sont pas reconnus. La fin d’un chemin qui contient des crochets, des parenthèses ou des guillemets ne l’est pas non plus, comme `src/[id]/page.tsx:3`. GladTerm n’interroge l’hôte qu’au moment du clic.
- **Esc** arrête d’abord ce qui se charge encore, puis ferme la barre de recherche, quitte le texte et le ferme.
- Un fichier qui arrive par une liaison lente peut retarder un peu les caractères saisis. **Esc** ou la fermeture de la vue l’arrête.
- **Modifications** et **Historique**, au-dessus de la liste, montrent Git pour le dossier ouvert sur l’hôte. Choisissez un fichier pour voir ce qui y a changé depuis le dernier commit, indexé ou non, ou un commit pour voir son patch. Un nouveau fichier s’ouvre comme du texte. Un patch de plus de 256 KiB est signalé comme aperçu partiel. L’historique affiche jusqu’à 10 000 commits. Les heures sont dans le fuseau horaire de l’hôte.
- Ici, Git ne fait que lire, alors que les fichiers texte peuvent être modifiés. Il faut la version 2.26 ou une version ultérieure. Git s’exécute sur l’hôte sans les programmes, hooks et filtres qu’un dépôt peut désigner, et sans réseau. Pour indexer, valider ou changer de branche, utilisez Git dans le terminal. Un dépôt qui a ses propres filtres n’affiche que son historique.
- **Dossier parent** ou **Backspace** sort du projet. Les liens sont affichés mais jamais suivis, afin que rien ne mène hors du dossier ouvert à votre insu.
- La liste ne suit pas les changements. Appuyez sur **F5** pour la relire. Une vue masquée ne charge rien et relit quand vous y revenez. Après une coupure, ce que vous avez lu reste, et **F5** rétablit aussi la connexion.
- Si un autre dossier prend la place de celui qui est ouvert, la vue indique que le dossier n’existe plus. **F5** ouvre le nouveau.
- Un dossier affiche au plus 10 000 noms, et la vue signale s’il en manque. Si le disque de l’hôte ne répond pas dans les dix secondes, la vue le dit. Les terminaux continuent de fonctionner.
- L’hôte a besoin d’un GladTerm doté de cette fonction, et son service doit avoir démarré avec lui. Sinon, la vue vous demande de mettre à jour. Les hôtes Windows ne sont pas encore pris en charge.
- Une fenêtre a une seule vue de ce type par hôte et ne la restaure pas. La fermeture du dernier terminal de l’hôte laisse la vue en place, et la vue conserve la connexion SSH. Les téléphones et les [appareils appairés](../remote.md#pair-without-ssh) ne peuvent pas lire de fichiers.

**Le texte non enregistré reste tant que vous n’avez pas décidé.** Ouvrir un autre fichier, aller au **Dossier parent**, fermer la vue ou la fenêtre et redémarrer demandent d’abord confirmation. Masquer la vue conserve le texte, une coupure aussi. Rien de ce qui arrive de l’hôte ne le remplace.

**Si le fichier a changé sur l’hôte,** l’enregistrement n’écrit rien. Il en va de même si un autre fichier ou dossier a pris sa place, même avec le même texte. Votre texte reste. **Copier** le place en entier dans le presse-papiers, et **Recharger** affiche à la place le fichier de l’hôte. Comme avec l’éditeur, un autre programme peut encore écrire ou déplacer un dossier dans l’instant qui sépare la dernière vérification du remplacement.

**Si la connexion s’interrompt pendant l’enregistrement,** le fichier contient soit l’ancien texte, soit la totalité du nouveau. Si la vue ne peut pas savoir lequel, elle le dit. Appuyez sur **F5** pour vous reconnecter et vérifier. Tant que l’hôte peut encore enregistrer le texte, la vue vous demande de réessayer dans un instant. GladTerm n’enregistre jamais une seconde fois de lui-même.

## Ouvrir un dossier distant monté

Fichiers peut ouvrir un montage **SSHFS** existant ou un dossier **GVfs SFTP** exposé sous forme de chemin Linux. Votre environnement de bureau gère l’authentification et l’accès. Le montage est distinct de [Fichiers sur l’hôte](#look-at-files-on-the-host), qui n’en a pas besoin. L’ordinateur distant doit disposer d’un serveur SFTP et peut fonctionner sans GladTerm.

1. Dans Fichiers de GNOME, connectez-vous à `sftp://myhost/` et ouvrez votre projet. Ou, si SSHFS est installé, montez un projet de confiance dans un dossier local vide. Remplacez l’alias et le chemin distant. Cet exemple démarre en lecture seule.

   ```bash
   mkdir "$HOME/work-project"
   sshfs -o ro myhost:/srv/project "$HOME/work-project"
   ```

2. Dans GladTerm, ouvrez **Fichiers** avec **Ctrl+Shift+B**. Cliquez sur le chemin et choisissez un emplacement sous **Dossiers distants montés**. GladTerm répertorie les montages actuels lorsque vous ouvrez le menu. Si le dossier manque, saisissez son chemin de montage local. Le dossier reste fixe quand vous changez de terminal.
3. Appuyez sur **Ctrl+Alt+F** pour [rechercher dans le projet](workspace.md#search-a-project). Vérifiez le dossier, notamment si plusieurs volets Fichiers sont ouverts. Appuyez sur **Alt+1** pour limiter la recherche aux noms. Appuyez sur **Entrée** sur un résultat pour l’ouvrir. Commencez à l’intérieur du montage, car une recherche dans son dossier parent ignore les autres systèmes de fichiers.
4. Sélectionnez un fichier pour l’ouvrir dans l’éditeur. Pour enregistrer des modifications, montez avec des droits d’écriture (omettez `-o ro` lors du montage). Le compte et le système de fichiers doivent permettre un remplacement sûr, notamment la création d’un fichier temporaire et son renommage. Si l’enregistrement échoue, gardez le brouillon ouvert et copiez vos modifications avant de vous déconnecter.
5. Enregistrez vos modifications, placez Fichiers dans un dossier local et fermez les documents du montage. Éjectez l’emplacement dans Fichiers de GNOME ou démontez l’exemple SSHFS sur l’ordinateur client.

   ```bash
   fusermount3 -u "$HOME/work-project"
   ```

Tant que le serveur ne répond pas, tout ce qui a besoin du dossier attend, puis reprend quand le serveur répond de nouveau. Les terminaux et les fichiers locaux continuent de fonctionner. Sous Linux, chaque action en attente peut occuper un thread d’arrière-plan, et GladTerm en ajoute selon les besoins. Au-delà de 64 actions en attente, chacune des suivantes peut bloquer les terminaux pendant quelques secondes. Un terminal sans réponse pendant quatre secondes se déconnecte. Son programme continue de tourner, et **F5** rétablit la connexion. Les threads que GladTerm ajoute pendant une telle attente ou un long travail restent inactifs jusqu’à ce que vous le quittiez.

La recherche de contenu lit les fichiers via le montage. Restreignez le dossier et utilisez un motif de noms de fichiers pour réduire les transferts. De nombreux petits fichiers peuvent être particulièrement lents sur des connexions à forte latence. Un [index de noms de fichiers](index.md) peut accélérer les recherches répétées de noms, mais ne met pas le contenu des fichiers en cache.

Si un autre programme ajoute un fichier sur le serveur, le montage peut encore afficher le contenu précédent du dossier. Laissez le cache s’actualiser et appuyez sur **F5** dans la recherche de projet.

## Utiliser une configuration SSH existante depuis le shell

Sur l’ordinateur client, remplacez les valeurs par le véritable socket de l’hôte et l’alias SSH. Laissez cette commande tourner.

```bash
local_dir=$(mktemp -d)
printf '%s\n' "$local_dir/host"
remote=/run/user/1000/gladterm-1000/control
ssh -NTC -oClearAllForwardings=no -L "$local_dir/host:$remote" myhost
```

Dans un deuxième terminal de l’ordinateur client, attribuez à `sock` le chemin **local** affiché. Vérifiez la connexion avec `list`. La dernière commande rouvre la dernière fenêtre de ce service ou démarre un shell sur l’hôte. Utilisez `attach ID` pour vous connecter à une session précise. Si vous utilisez `open --cd`, indiquez un répertoire absolu de l’hôte.

```bash
sock=/tmp/REPLACE_WITH_PRINTED_DIRECTORY/host
gladterm --socket "$sock" list
gladterm --socket "$sock"
```

Un `--socket` explicite ne démarre jamais un service de remplacement. Une fois terminé, arrêtez le processus de transfert. Voir le [guide SSH](../remote.md) pour plus de détails.

## Consulter une session sur un téléphone

Les applications complémentaires [Android](../../mobile/README.md) et [iOS](../../mobile/ios/README.md) suivent la langue de l’appareil. Les étapes ci-dessous utilisent les commandes en anglais. Utilisez un hôte accessible par votre réseau local ou votre VPN avec une connexion OpenSSH par clé publique, une clé d’hôte Ed25519 et GladTerm installé. La ligne d’autorisation [trouve les installations habituelles](../../mobile/README.md#connect-over-ssh). Vérifiez que `gladterm --help` répertorie `mobile`.

1. Sur le téléphone, ouvrez **Device public key** (clé publique de l’appareil). Choisissez **Read only** (lecture seule) ou **Allow control** (autoriser le contrôle), puis **Copy authorization line** (copier la ligne d’autorisation).
2. Ajoutez cette **ligne entière**, restrictions et commande imposée comprises, au fichier `~/.ssh/authorized_keys` de l’utilisateur de l’hôte. Conservez les autres clés. Une clé seule peut donner un accès SSH normal. Pour changer les droits, remplacez la ligne précédente de cette clé. Gardez la clé privée sur le téléphone.
3. Choisissez **Add host** (ajouter un hôte), saisissez l’adresse, l’utilisateur et le port puis touchez **Check fingerprint** (vérifier l’empreinte). Sur un terminal de confiance de l’hôte, exécutez `ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub`. Comparez l’empreinte SHA256 complète. Seulement si elle correspond, touchez **Confirm and connect** (confirmer et connecter).
4. Sélectionnez une session pour observer sa zone actuellement visible en texte brut. Faites glisser pour vous déplacer et maintenez le doigt appuyé pour copier. Pour une clé autorisant le contrôle, libérez d’abord le contrôle sur l’ordinateur puis touchez **Take control** (contrôler). Utilisez les touches fléchées ou **Tab** pour vous déplacer dans un menu. Envoyez du texte, vérifiez l’écran et utilisez le bouton séparé **Enter** (Entrée) si nécessaire. Certains programmes agissent sur les frappes individuelles. Touchez **Release** (libérer) pour rendre le contrôle.

L’accès en lecture seule couvre toutes les sessions GladTerm de ce compte, y compris le texte visible éventuellement sensible. Le contrôle permet d’exécuter des commandes via un shell existant. Le téléphone ne peut pas créer ou supprimer des sessions, redimensionner le terminal, ouvrir le chat ni recevoir des notifications en arrière-plan. Le passage en arrière-plan déconnecte l’application et efface le texte non envoyé. Si la connexion s’interrompt pendant que l’application est ouverte, une ligne envoyée restée sans réponse est conservée avec la mention **Envoi incertain**, ou **Non envoyé** si le terminal ne l’a pas acceptée. Après reconnexion, inspectez l’écran avant tout nouvel envoi. En cas de perte du téléphone, révoquez sa clé sur chaque hôte et terminez ses connexions SSH actives.
