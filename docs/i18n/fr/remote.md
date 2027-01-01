# Exécuter des sessions sur l’hôte et les contrôler depuis votre bureau

| Objectif | Solution | Prérequis |
|---|---|---|
| Observer un terminal ou y saisir rapidement du texte sur le même réseau | [Réseau Wi-Fi / local](#pair-without-ssh) | Deux appareils joignables et une invitation privée. Aucun accès SSH, VPN ni compte cloud nécessaire. |
| Utiliser la même vue temporaire à travers différents réseaux | [Cloudflare Tunnel](#use-your-own-cloudflare-tunnel) | Vos propres tunnel, nom d’hôte et connecteur. |
| Utiliser des onglets distants complets, le chat structuré ou se connecter régulièrement depuis l’application de bureau | [SSH](#full-desktop-tabs-over-ssh) | Un serveur SSH accessible et la même version de GladTerm sur les deux ordinateurs. |

L’archive Linux comprend les deux composants de bureau. L’[application pour téléphone](../mobile/README.md) constitue un aperçu distinct.

## Appairer sans SSH

Utilisez cette solution pour consulter rapidement un terminal en cours d’exécution ou pour une transmission de contrôle ponctuelle. Vous avez besoin d’un GladTerm de bureau local sous Linux et d’une version correspondante sur téléphone ou ordinateur. Le partage est désactivé par défaut. Sur un réseau local, vous n’avez pas besoin de compte ni d’accès à Internet.

1. Ouvrez un shell sur l’hôte. Pour permettre le contrôle, sélectionnez d’abord l’onglet cible, appuyez sur **Ctrl+Shift+O** et choisissez **Libérer**. Vous pouvez garder une fenêtre distincte ouverte pour gérer le partage.
2. Appuyez sur **Ctrl+Shift+H** dans une fenêtre locale. Choisissez **Partager cet ordinateur**, sélectionnez **Réseau local** et choisissez l’adresse Wi-Fi ou Ethernet du même réseau que l’autre appareil. Ignorez les interfaces des conteneurs et VPN à moins de vouloir les utiliser.
3. Conservez **Lecture seule** pour la consultation. **Autoriser le contrôle** permet à l’appareil connecté de prendre le contrôle d’un terminal disponible et d’exécuter des commandes en votre nom. Les deux options dévoilent tous les écrans de sessions, y compris les informations privées qu’ils contiennent.
4. Choisissez **Créer un code**. Sur le téléphone, scannez le code dans GladTerm. Sur un deuxième ordinateur Linux, copiez l’invitation de manière privée, ouvrez **Ctrl+Shift+H → Connexion par code** et choisissez **Coller le code et se connecter**. Traitez le code comme un mot de passe. Quiconque l’obtient en premier peut se connecter immédiatement. Évitez les historiques de presse-papiers partagés et les captures d’écran.
5. Choisissez une session à observer. Pour saisir du texte, sélectionnez **Contrôler**, examinez l’écran et envoyez une ligne. **Entrée** est une action distincte. Gardez le panneau de partage ouvert. Choisir **Arrêter le partage**, fermer les paramètres, changer de page des paramètres ou rechercher dans les paramètres met fin à la connexion, sans fermer le terminal.

Chaque invitation dure deux minutes, même pendant la mise en veille de l’ordinateur, et autorise un seul appareil, une seule fois. Rouvrez le partage pour vous reconnecter. Le récepteur de connexions se lie à l’adresse IPv4 privée sélectionnée sur un port temporaire. Si vous ne parvenez pas à vous connecter, vérifiez que les appareils peuvent communiquer entre eux sur ce réseau Wi-Fi, que vous avez sélectionné le bon réseau et que le pare-feu de l’hôte autorise la connexion. Les réseaux invités isolent souvent les clients.

Il s’agit d’une vue de texte à fonctionnalités restreintes. Elle ne crée pas de sessions, ne gère pas les fichiers, ne reproduit pas toute la grille du terminal et ne propose pas de chat structuré. Utilisez SSH, décrit ci-dessous, pour des onglets distants complets ou un accès sans surveillance. Fermer ou quitter le panneau pendant le partage arrête l’utilitaire de partage. En cas de déconnexion, le résultat de la dernière saisie peut être inconnu. Vérifiez l’écran d’origine avant de saisir à nouveau du texte.

### Utiliser votre propre Cloudflare Tunnel

Pour un test de développement temporaire, [Cloudflare Quick Tunnels](https://developers.cloudflare.com/tunnel/get-started/quick-tunnels/) peut attribuer un nom d’hôte public aléatoire sans compte ni domaine. Sur l’hôte, exécutez la commande suivante et laissez-la tourner.

```bash
cloudflared tunnel --url http://127.0.0.1:7676
```

Utilisez le nom d’hôte `*.trycloudflare.com` affiché à l’étape 2 ci-dessous. Commencez par une session jetable, en lecture seule. Arrêtez le partage et quittez le connecteur une fois terminé. Une adresse [workers.dev](https://developers.cloudflare.com/workers/configuration/routing/workers-dev/) redirige vers un Worker déployé. Elle ne peut pas fournir ce tunnel à elle seule.

Pour disposer d’un nom d’hôte stable, vous avez besoin d’un compte Cloudflare existant, d’un domaine sur Cloudflare et d’un connecteur en cours d’exécution sur l’hôte. GladTerm ne provisionne aucun tunnel et ne demande pas d’identifiants Cloudflare. Il ne dispose pas de service de comptes hébergé et ne passe pas lui-même d’un chemin de connexion à un autre.

1. Suivez le [guide de configuration de Cloudflare](https://developers.cloudflare.com/tunnel/get-started/) pour créer un tunnel. Utilisez un nom d’hôte dédié, tel que `term.example.com`. Configurez le service en HTTP sur `127.0.0.1:7676` sur la même machine que l’application de bureau GladTerm. Le client nécessite les mises à niveau de connexion WebSocket et un certificat reconnu par une autorité de confiance publique. Les pages de connexion dans un navigateur et les défis interactifs Cloudflare Access ne sont pas pris en charge.
2. Dans **Partager cet ordinateur**, choisissez **Cloudflare Tunnel**. Saisissez uniquement le nom d’hôte public, tel que `term.example.com`, sans schéma ni chemin. Conservez **Lecture seule** pour le premier test. Créez un code et procédez à l’appairage comme précédemment. Le seul code QR ne vérifie pas le routage public.
3. Arrêtez le partage pour fermer le récepteur local de connexions. Le tunnel et son enregistrement DNS public restent sous votre contrôle. Désactivez la route une fois terminé pour éviter de rediriger le trafic vers un autre programme utilisant ultérieurement ce port.

Contrairement au mode réseau local, l’utilitaire de partage se lie uniquement à l’adresse de bouclage IPv4 sur le port 7676. Le trafic sur cette route traverse Cloudflare. Les clients natifs utilisent WSS et authentifient en outre les deux extrémités avec le secret de l’invitation via Noise NNpsk0. Le relais peut observer les métadonnées de connexion. Le secret ne figure jamais dans l’URL réseau. Le point d’accès public accepte les tentatives de négociation de connexion : une route indisponible ou occupée peut donc toujours empêcher une connexion. N’exposez pas le socket du service. Le protocole d’appairage n’a pas fait l’objet d’un audit de sécurité indépendant.

## Onglets de bureau complets via SSH

**Pour SSH, utilisez deux machines que vous contrôlez, toutes deux se connectant au même compte de confiance.** Utilisez la même version sur les deux machines. Le [guide](guide/remote.md) indique quels systèmes peuvent servir d’hôte et d’application de bureau, et ce qui est testé. L’hôte A exécute `gladtermd`, les PTY, le moteur du terminal, le shell et vos applications. Il n’a pas besoin d’environnement de bureau graphique. Le client B exécute l’interface graphique, la méthode de saisie, le presse-papiers et les adaptateurs de chat, et conserve localement vos brouillons. Lorsque vous fermez la fenêtre sur B, les sessions continuent de s’exécuter tant que le service sur A reste actif.

## Se connecter depuis le bureau

1. Sur A, exécutez `gladterm list` pour vérifier que votre service fonctionne. Si vous n’en avez pas encore démarré, exécutez `gladterm open --detach`. Pour afficher le chemin du socket par défaut, exécutez cette commande sur A. Si vous avez démarré le service avec `--socket`, utilisez le chemin absolu que vous avez indiqué.

   ```bash
   printf '%s/gladterm-%s/control\n' "${XDG_RUNTIME_DIR:-/tmp}" "$(id -u)"
   ```

   Un [hôte macOS](macos.md#where-files-are) utilise un autre répertoire.

   ```bash
   printf '%s/gladterm-%s/control\n' "${XDG_RUNTIME_DIR:-$(getconf DARWIN_USER_DIR)}" "$(id -u)"
   ```

2. Sur B, exécutez `ssh user@host` pour vérifier l’empreinte de l’hôte. Configurez une connexion par clé qui fonctionne sans invite dans le terminal. Votre agent SSH ou votre clé de sécurité peut tout de même vous solliciter. GladTerm attend votre réponse jusqu’à une minute. Une question pour un hôte de rebond dispose de beaucoup moins de temps, car le délai de connexion l’inclut. **Esc** annule l’attente. Pour un port personnalisé, un fichier d’identité, une adresse IPv6 ou un hôte de rebond, définissez un alias dans `~/.ssh/config`. Si l’alias possède son propre `LocalForward` ou `RemoteForward`, GladTerm les établit aussi et se connecte même s’ils échouent. Tant que GladTerm occupe un tel port, votre propre `ssh` pour cet alias affiche un avertissement à son sujet. Le serveur SSH sur A doit autoriser la [redirection StreamLocal](https://man.openbsd.org/sshd_config.5#AllowStreamLocalForwarding).
3. Dans GladTerm sur B, appuyez sur **Ctrl+Shift+H** ou cliquez sur le logo, puis sélectionnez **Hôtes** dans les paramètres. Cela fonctionne aussi depuis une fenêtre vide. Si Sessions affiche déjà une destination SSH, vous pouvez également cliquer sur **Hôtes** à côté de celle-ci. Saisissez un alias SSH de confiance ou `user@host`. Saisissez le chemin du socket d’A dans le deuxième champ. Vérifiez attentivement le chemin suggéré, car il utilise l’identifiant d’utilisateur de B. Cliquez sur **Enregistrer et connecter**.
4. **Sessions** répertorie les sessions sur l’hôte sélectionné. Sélectionnez une ligne et appuyez sur **Entrée** pour attacher la session ou sur **W** pour l’observer en lecture seule. Si quelqu’un contrôle déjà la session, elle s’ouvre par défaut en lecture seule. **Nouveau shell** démarre une session sur cet hôte. Lors de la première connexion, GladTerm n’installe aucun logiciel sur l’hôte ni ne redémarre le service.
5. Vous pouvez conserver des onglets locaux et SSH dans la même fenêtre. Les onglets distants et le titre de la fenêtre affichent la destination SSH. Appuyez sur **Ctrl+Alt+P** pour rechercher par destination tant que **Tous** est coché, **Ctrl+Shift+T** pour ouvrir un onglet sur l’hôte actuel ou **Ctrl+Shift+O** pour répertorier ses sessions, dans un panneau fixe ou un onglet. Si vous passez ensuite à un onglet sur un autre ordinateur, la liste reste en place et propose **Afficher** avec le nom de cet ordinateur. Pour revenir à la liste locale, ouvrez **Hôtes** et cliquez sur **Sessions** à côté de **Cet ordinateur**. Si vous avez lancé GladTerm avec `--socket`, cette ligne pointe vers le socket d’origine et porte le libellé **Socket de démarrage**.

**Reconnexion.** Les onglets de la même destination SSH partagent un tunnel dans chaque fenêtre. Un volet Sessions qui parcourt cet hôte maintient aussi le tunnel ouvert. Fermez les onglets de l’hôte et le volet Sessions correspondant pour vous déconnecter. Les sessions continuent de tourner sur A. Après une déconnexion, appuyez sur **F5** ou cliquez sur **Reconnecter**. GladTerm attend la fin de l’ancien processus SSH, ce qui peut prendre un certain temps après une panne réseau. Il reconstruit ensuite le tunnel, ce que vous pouvez annuler avec **Esc**, et tente de rattacher l’onglet uniquement à l’instance d’origine de son service et à sa session d’origine. Votre onglet reprend son propre contrôle même si l’hôte compte encore la connexion perdue, comme après un changement de réseau. Si vous avez plutôt fermé l’onglet, ouvrez la session depuis Sessions avec **Observer**, puis cliquez sur **Contrôler**. Cela fonctionne jusqu’à ce que vous quittiez GladTerm. Examinez l’écran et suivez les instructions du pied de page pour reprendre la saisie. GladTerm ne rejoue jamais les frappes. Si la connexion a été interrompue pendant l’envoi d’un message du chat ou un collage après vérification, le pied de page affiche **Envoi incertain. Vérifiez le terminal avant de continuer.**

Lorsque vous fermez la fenêtre, GladTerm n’enregistre la disposition des onglets que pour le service auquel il s’est connecté au démarrage. Reconnectez-vous aux hôtes SSH la prochaine fois que vous ouvrez la fenêtre.

**Hôtes enregistrés.** `$XDG_CONFIG_HOME/gladterm/hosts.json` (par défaut `~/.config/gladterm/hosts.json`) enregistre uniquement les destinations SSH et les chemins de sockets. Les réglages OpenSSH locaux gèrent les ports, les clés privées et la confiance accordée aux hôtes. **Oublier** supprime un hôte enregistré et laisse les onglets ouverts connectés. Utilisez **Modifier** pour changer l’hôte sélectionné. GladTerm enregistre les entrées par destination SSH. Détachez les onglets existants de cette destination avant de changer son socket. Les noms d’hôtes doivent commencer par une lettre ou un chiffre ASCII et peuvent contenir des lettres et chiffres ASCII, des points, des traits de soulignement et des traits d’union. Les chemins acceptent aussi les barres obliques.

**Outils locaux et distants.** Le shell s’exécute sur l’hôte. **Fichiers** et **Git** affichent les projets sur B, que ce soit dans un volet ou un panneau fixe. [**Fichiers sur l’hôte**](guide/remote.md#look-at-files-on-the-host) affiche un projet sur A et son historique Git, y fait des recherches et enregistre les fichiers texte modifiés. Git ne fait que lire à cet endroit. Un **Ctrl+clic** sur un chemin suivi d’un numéro de ligne dans un terminal SSH l’y ouvre. Les lanceurs de chat qui dépendent d’événements locaux ne sont disponibles que dans les onglets locaux.

## Reprendre une session Claude Code ou Codex en cours

Pour le chat structuré, utilisez le lanceur intégré **sur A**. Choisissez l’une des commandes depuis le répertoire de votre projet. Assurez-vous que le service de l’hôte peut trouver la CLI d’origine.

```bash
gladterm claude --cd "$PWD" --detach
gladterm codex --cd "$PWD" --detach
```

1. Sur B, utilisez **Ctrl+Shift+H** pour vous connecter à A et sélectionnez le numéro de session affiché sur A. Le badge **SSH** identifie la conversation distante. Le chat s’ouvre lorsque le client qui a le contrôle voit une invite reconnue. Utilisez **F6** pour changer manuellement de vue, terminer la procédure de connexion au compte ou examiner une boîte de dialogue d’autorisation dans le terminal d’origine. Une demande d’autorisation qui arrive pendant que vous contrôlez la session dans le chat suspend la saisie et affiche ce terminal. Après avoir approuvé la demande, vous pouvez rouvrir le chat et le lire pendant l’exécution de l’outil.
2. Si A contrôle toujours le programme, sélectionnez **Observer** et utilisez **F6** pour lire et copier des messages. Pour saisir du texte sur B, libérez le contrôle sur A et choisissez **Contrôler** sur B. Examinez l’invite actuelle. Les brouillons non envoyés restent dans la fenêtre où vous les avez saisis.
3. En cas d’échec de connexion, examinez l’écran d’origine après vous être reconnecté avec **F5**. Après **Envoi incertain…**, vérifiez si la CLI a accepté votre dernier message avant de l’envoyer à nouveau. Votre brouillon reste dans le chat. GladTerm ne répète jamais automatiquement un envoi.

Le bureau lit les enregistrements structurés de l’hôte via son tunnel SSH existant. La première lecture restaure les tours conservés. Un chat actif demande ensuite les nouveaux enregistrements complets à des intervalles de 350 ms augmentés de la latence réseau. L’application de bureau utilise son propre adaptateur intégré et ses [hooks du chat](agents.md). Ceux-ci peuvent voir le contenu des messages. Ne connectez que des ordinateurs de confiance et n’activez que des hooks de confiance. Le service vérifie l’instance de session, le client qui en détient le contrôle, la révision des événements, la trame du terminal et le processus au premier plan avant d’écrire. Ces vérifications réduisent les situations de concurrence. Elles ne peuvent pas garantir que la CLI acceptera un message donné.

Les lanceurs de sessions gérées de Claude Code et Codex exposent ce flux. L’hôte [libère l’espace occupé par les tours les plus anciens](agents.md#long-conversations-and-search). Une reconnexion restaure la partie conservée de la conversation. **F6** revient à l’écran d’origine si un adaptateur échoue. Une CLI démarrée directement avec `command claude` ou `command codex`, un `--socket` redirigé manuellement, les adaptateurs personnalisés et ACP n’activent pas ce mode de chat distant. Vous pouvez toujours contrôler l’interface textuelle (TUI) d’origine. GladTerm ne peut pas attacher un processus d’un terminal indépendant à partir de son PID.

[Android et iPhone](../mobile/README.md) peuvent aussi utiliser une commande SSH restreinte distincte. La [ligne d’autorisation](../mobile/README.md#connect-over-ssh) du téléphone trouve GladTerm installé à partir d’un paquet, de l’installateur, de Homebrew, de Nix ou de Snap. Commencez en lecture seule. La liste des sessions comprend les informations de programme et d’activité lorsqu’elles sont disponibles. Si vous avez le contrôle, envoyez du texte sur une seule ligne et utilisez les boutons explicites pour les flèches, Tab, Entrée, Esc et Ctrl+C. Si la vue de l’hôte est remontée dans le défilement, revenez d’abord en bas, ce qui fonctionne aussi pendant qu’un programme continue d’afficher. Le téléphone affiche l’instantané textuel du terminal. Le chat structuré est une fonctionnalité de bureau.

## Rediriger le socket manuellement

Sur A, démarrez le service dans le répertoire que vous souhaitez utiliser comme répertoire de travail. Utilisez un service utilisateur qui survit à la déconnexion ou un terminal local, afin que le système n’arrête pas le service quand votre session SSH se termine. Ces commandes créent un répertoire temporaire privé. Enregistrez le chemin absolu qu’elles affichent.

```bash
host_dir=$(mktemp -d)
printf '%s\n' "$host_dir/control"
./gladterm --socket "$host_dir/control" serve
```

Sur B, démarrez la [redirection locale d’un socket Unix avec OpenSSH](https://man.openbsd.org/ssh.1#L). Remplacez `user@host` par une destination à laquelle vous faites déjà confiance et `/tmp/host-dir/control` par le chemin affiché sur A. Laissez cette commande tourner. Vous aurez besoin du chemin qu’elle affiche sur B dans un deuxième terminal.

```bash
local_dir=$(mktemp -d)
printf '%s\n' "$local_dir/host"
ssh -NTC -oClearAllForwardings=no -L "$local_dir/host:/tmp/host-dir/control" user@host
```

Ouvrez un autre terminal sur B et définissez `sock` avec le chemin affiché sur B. Exécutez d’abord `list` pour vérifier que le tunnel atteint le service. Un socket local peut exister même si l’extrémité distante est injoignable. Le serveur doit autoriser la [redirection StreamLocal](https://man.openbsd.org/sshd_config.5#AllowStreamLocalForwarding). Si le serveur la bloque, contactez l’administrateur de l’hôte.

```bash
sock=/tmp/client-dir/host
./gladterm --socket "$sock" list
./gladterm --socket "$sock" open --ui gpui -- bash --noprofile --norc -i
# After closing the window, find the original session ID and use it in place of 1.
./gladterm --socket "$sock" list
./gladterm --socket "$sock" attach --ui gpui 1
```

**Rétablir l’onglet d’origine.** Vérifiez d’abord que le service et votre programme fonctionnent toujours sur A. Arrêtez l’ancien tunnel et reconfigurez la redirection au même chemin local sur B. Si SSH s’est arrêté de manière inattendue et a laissé un socket, ne le supprimez qu’après avoir vérifié que l’ancien tunnel est bien arrêté et que le chemin appartient à la redirection temporaire que vous avez créée sur B. **Ne supprimez jamais le socket du service sur A.**

Revenez à l’onglet déconnecté et appuyez sur **F5** ou cliquez sur **Reconnecter**. La saisie reste suspendue dans l’onglet qui a le contrôle. Examinez l’écran, puis suivez les instructions du pied de page pour reprendre la saisie. Les frappes et collages déjà envoyés ont peut-être pris effet. Le client ne les renverra pas.

Si quelqu’un d’autre a pris le contrôle, attendez qu’il le libère et réessayez. Si le service a redémarré, GladTerm refuse le rattachement, même si l’identifiant de session correspond. Si vous avez choisi un nouveau répertoire privé sur B, exécutez `list` et `attach` avec le nouveau chemin. Une fois le tunnel arrêté, nettoyez uniquement les répertoires temporaires que vous avez créés.

## Saisir du texte sur des connexions lentes

Après une pause, GladTerm envoie le premier événement de saisie seul. Il peut regrouper les touches ordinaires déjà en attente lorsque le service accepte cet événement. Un événement Entrée distinct ne part qu’après l’acceptation du texte précédent. Cela peut ajouter un aller-retour sur une connexion lente. Un collage ou la validation d’une composition par une méthode de saisie peut contenir plusieurs caractères dans un seul événement. GladTerm compresse toujours le tunnel, même avec `Compression no` dans votre configuration SSH, pour qu’un long collage arrive dans la limite de quatre secondes. Pour 128 KiB, il faut un débit montant d’environ 0,1 Mbit/s pour du texte ordinaire et de 0,3 Mbit/s pour des données encodées. Sur une ligne plus lente, collez en plusieurs fois.

Détacher un onglet ferme immédiatement sa file d’attente d’événements de saisie. Si un délai d’expiration et une réponse tardive arrivent en même temps, le délai d’expiration l’emporte. Aucune de ces actions ne peut annuler les octets déjà envoyés. Après la reconnexion, examinez l’invite et effacez toute commande partielle avant de poursuivre.

Si le service cesse de répondre et que la file d’attente des événements de saisie déborde, GladTerm suspend la saisie et attend que vous la repreniez. Les mouvements de la souris ne remplissent jamais la file : GladTerm les abandonne tant que beaucoup de saisie est en attente. Le début de la commande est peut-être déjà parvenu au service. Examinez l’écran et effacez toute commande incomplète.

## Transférer le contrôle entre machines

Contrôlez une session dans GPUI sur A, puis exécutez cette commande sur B. Vous pouvez aussi cliquer sur **Observer** dans la liste des sessions de B ou sélectionner une session que vous n’avez pas ouverte et appuyer sur **W**. Appuyez sur **F5** pour actualiser la liste. Une commande manuelle `attach ID` exige le contrôle exclusif et échoue si elle ne peut pas l’obtenir.

```bash
./gladterm --socket "$sock" attach 1 --watch
```

1. La fenêtre en lecture seule sur B affiche **Observation**. Vous pouvez sélectionner et copier du texte. La grille suit la position de défilement et les dimensions du client qui a le contrôle. Si l’écran ne tient pas, réduisez la taille de police locale ou agrandissez la fenêtre. Le collage est désactivé. La fenêtre n’envoie au PTY ni frappes, ni événements de souris, ni événements de focus ou de redimensionnement.
2. Sur A, appuyez sur **Ctrl+Shift+O** et choisissez **Libérer** pour Session 1. A continue à observer. Seul cet onglet renonce au contrôle. Les saisies déjà soumises peuvent encore prendre effet.
3. Sur B, examinez l’écran et cliquez sur **Contrôler**. Si quelqu’un détient encore le contrôle, appuyez sur **Esc** pour continuer à observer. GladTerm ne met pas les demandes en file d’attente et ne force pas la prise de contrôle. Quand le nouveau client qui détient le contrôle entre dans la grille, il peut redimensionner le PTY et déclencher un nouveau rendu de l’interface textuelle. Pour rendre le contrôle à A, répétez les étapes en inversant les rôles.

`--watch` s’applique uniquement à cet onglet. Ouvrir un nouveau shell crée une session distincte accessible en écriture. Ce mode ne convient pas pour donner à un utilisateur non fiable un accès restreint à votre compte.

## Ce que les clients partagent

- **Contrôle.** Une seule connexion à la fois a le contrôle et peut envoyer des `input`, redimensionner une session ou changer sa position de défilement. Les deux interfaces graphiques envoient `claim` avant d’accepter les frappes. Répéter `claim` sur la même connexion n’a pas d’effet supplémentaire. Un script autonome peut également prendre le contrôle avec sa première commande `input`, `scroll` ou `resize` réussie. Effectuez d’abord un `claim` avec `instance` si le numéro vient d’une liste antérieure, car un nouveau service réutilise les mêmes numéros. Dans `list`, `controlled` signifie que la session est utilisée et `detached` qu’elle est disponible. Les commandes `gladterm terminal send`, `key` et `run` n’ont pas besoin du contrôle. Elles saisissent à côté d’une fenêtre sur l’hôte lui-même, et à côté de tout autre client uniquement avec `--shared`. Aucune prise de contrôle forcée n’est possible. Après une déconnexion, attendez que le service traite la fin de fichier (EOF) avant de prendre le contrôle. Si l’adresse de l’application de bureau a changé ou si elle a perdu l’alimentation, le serveur SSH de l’hôte peut conserver la connexion morte, et avec elle le contrôle, pendant des heures. **F5** dans le même onglet la remplace aussitôt : chaque vue de bureau envoie un `secret` aléatoire avec `claim`, et un `claim` ultérieur avec le même `secret` reprend la main sur l’ancienne connexion. Le secret reste dans la mémoire de l’application de bureau et du service, et aucune réponse ne le contient. Un autre onglet, une autre fenêtre, un autre ordinateur ou un script ne peut pas prendre le contrôle de cette façon. Le même onglet ne le peut pas non plus après que vous l’avez fermé ; il s’ouvre donc en mode **Observer** jusqu’à ce que l’hôte abandonne la connexion. Pour limiter cette durée, définissez [`ClientAliveInterval 15`](https://man.openbsd.org/sshd_config.5#ClientAliveInterval) dans la configuration du serveur SSH de l’hôte. Avec le `ClientAliveCountMax` par défaut, le serveur met alors fin aux connexions mortes après environ 45 secondes. Les téléphones et les ordinateurs appairés n’ont besoin ni de l’un ni de l’autre : leur programme auxiliaire sur l’hôte abandonne le contrôle après 30 secondes sans requête. Un service ou une application de bureau sans cette fonction se comporte comme avant.
- **Couleurs.** `spawn` et `claim` acceptent `colors`, 19 nombres pour les 16 couleurs ANSI, le texte, l’arrière-plan et le curseur. `colors` avec un `id` envoie de nouvelles couleurs. Le service ignore cette commande en l’absence de contrôle. Il ne les utilise que pour [répondre aux programmes](theme.md#programs-follow-your-theme).
- **Connexions.** Chaque onglet natif possède une connexion de contrôle dédiée et une connexion d’affichage distincte. `watch` fait passer toute la connexion de contrôle en lecture seule pour `input`, `scroll` et `resize` et libère toutes les sessions qu’elle contrôle. La recherche ouvre une connexion de courte durée pour lire l’écran et l’historique de l’instance, de sorte que la recherche d’un observateur ne modifie pas la zone visible partagée. Si `claim` échoue, le client reste en lecture seule. Les clients récupèrent les trames indépendamment, mais partagent une position de défilement dans l’historique du même PTY.
- **Identité du service.** Au démarrage, le service génère un identifiant d’instance aléatoire. Les réponses `list`, `spawn`, `claim` et `watch` incluent `instance`. Lors de la création d’une session ou de la prise de contrôle, le client natif vérifie l’instance par rapport à celle déjà associée à la fenêtre. La première trame sur la connexion d’affichage doit également correspondre. Le service rejette les requêtes `spawn`, `claim` et `poll` avec une valeur `instance` périmée. L’identifiant permet de détecter les redémarrages du service. Il ne fournit aucune authentification.
- **Autorisations.** Toute personne ayant accès au socket peut démarrer des commandes arbitraires, fermer des sessions et lire l’écran. La commande administrative `close` fonctionne même si une autre connexion contrôle la saisie. Gardez les répertoires des sockets des deux machines accessibles uniquement à votre utilisateur. La redirection SSH ne fournit aucune autorisation propre à chaque utilisateur. Évitez les récepteurs de connexions publics, les chemins partagés, le transfert d’agent SSH et l’accès par des extensions non fiables.
- **Applications.** Les trames contiennent le texte visible. Les applications s’exécutent dans l’environnement d’A. Par défaut, `open` utilise le répertoire de travail du service sur A. Utilisez `open --cd /absolute/path/on/host` pour choisir un autre répertoire sur A. Le répertoire de travail de B est sans effet. Le bureau peut lire les enregistrements gérés de Claude Code et Codex via le sélecteur d’hôtes. Les fichiers d’extensions, les brouillons et les pièces jointes locales de B restent sur B.
- **Récupération.** Lorsqu’un programme se termine, son dernier écran reste disponible jusqu’à `close`. La récupération n’est pas garantie si le service plante, si le système l’arrête à la déconnexion, si le service redémarre ou si un autre service le remplace à la même adresse. Avant la diffusion générale, les versions du protocole, la régulation des flux réseau et les retours des utilisateurs à différentes latences doivent encore être testés. Exécutez `list` et prenez explicitement le contrôle de la session souhaitée. Évitez de vous reconnecter automatiquement à partir d’un identifiant mémorisé.

## Couverture des tests

### Appairage

Utilisez un répertoire personnel de test privé, avec des sessions jetables et un réseau local de confiance. Compilez d’abord l’application de bureau Linux et les [bindings Python mobiles](../mobile/README.md). Le test de bureau nécessite une interface IPv4 privée et `zbarimg`, du paquet `zbar-tools` d’Ubuntu. Seul le test utilise ce décodeur QR.

```bash
native-ui/tests/run.sh native-ui/tests/pair.py
PYTHONPATH="$PWD:$PWD/mobile/core/target/debug" python3 mobile/tests/pair.py
# Simulate a host, a phone and a laptop on a private LAN (Linux, Python 3.12+, util-linux and iproute2).
PYTHONPATH="$PWD:$PWD/mobile/core/target/debug" unshare -Urn /usr/bin/python3 mobile/tests/pair.py --lan
cargo test --locked --manifest-path pair/Cargo.toml
```

Le test de bureau décode en mémoire le code QR affiché, le compare avec **Copier le code**, connecte une seconde application de bureau et vérifie que l’ouverture d’une autre page de paramètres sur l’hôte met fin à la consultation. Le test mobile utilise l’interface de bouclage pour vérifier les invitations annulées ou déjà utilisées, l’accès en lecture seule, le contrôle, la saisie Unicode, le rejet d’un Enter périmé et la déconnexion. Les tests de transport comprennent un proxy TLS local.

### Vérifier l’appairage sur deux appareils

Utilisez des compilations identiques et un compte de test ne contenant que des sessions jetables. Gardez le terminal de l’hôte visible dans une fenêtre distincte tant que le panneau de partage est ouvert. N’enregistrez ni le code QR ni l’invitation.

1. **Consulter par Wi-Fi.** Exécutez `echo first` sur l’hôte. Créez une invitation **Lecture seule** et scannez-la dans l’application du téléphone, ou rejoignez la session en privé depuis une autre application de bureau Linux. Ouvrez la session et cherchez `first`. Exécutez `echo second` sur l’hôte. Le spectateur doit voir la nouvelle sortie sans pouvoir prendre le contrôle.
2. **Révoquer l’accès.** Choisissez **Arrêter le partage** sur l’hôte. Le spectateur doit être déconnecté. Exécutez `echo third` sur l’hôte et vérifiez que l’affichage du spectateur ne change pas. Le code d’origine ne doit plus permettre de se connecter.
3. **Vérifier le contrôle et la reprise.** Sur un appareil de confiance, utilisez une nouvelle invitation **Autoriser le contrôle** après avoir libéré le terminal de l’hôte avec **Ctrl+Shift+O → Libérer**. Choisissez **Contrôler** sur le spectateur. Envoyez `echo 你好`, vérifiez la ligne saisie, puis appuyez sur **Enter**. Vérifiez que la sortie apparaît une seule fois sur les deux appareils. Déconnectez le spectateur. Reprenez le terminal d’origine sur l’hôte et vérifiez que le shell accepte toujours la saisie.
4. **Vérifier un tunnel public à part.** Avec un [tunnel de test](#use-your-own-cloudflare-tunnel) en cours d’exécution, coupez le Wi-Fi du téléphone et répétez les vérifications de lecture seule et de révocation par le réseau mobile. Arrêtez ensuite le partage et désactivez la route de test.

Les simulations locales ne permettent pas de vérifier le scan par l’appareil photo, l’accessibilité par Wi-Fi ni la route publique Cloudflare.

### SSH

Le [test de bout en bout](../native-ui/tests/remote.py) utilise un [environnement OpenSSH isolé](../tests/ssh_tunnel.py) sur l’interface de bouclage d’une seule machine Linux. Il emploie des clés temporaires, une clé d’hôte de test épinglée, un `sshd` à connexion unique, ainsi qu’un affichage et un `HOME` distincts. Seul le socket du service de test est monté dans le processus SSH côté serveur. La machine doit prendre en charge bubblewrap. Les tests ont été exécutés sur Ubuntu 26.04 avec OpenSSH 10.2 et les [dépendances de l’interface native](../native-ui/README.md).

```bash
mkdir -p target/ssh-test
(cd target/ssh-test && apt download openssh-server && dpkg-deb -x openssh-server_*.deb .)
native-ui/tests/run.sh native-ui/tests/remote.py
native-ui/tests/run.sh native-ui/tests/remote_slow.py
native-ui/tests/run.sh native-ui/tests/remote_handoff.py
native-ui/tests/run.sh native-ui/tests/sharing.py
native-ui/tests/run.sh native-ui/tests/remote_agents.py "$(command -v claude)" "$(command -v codex)"
native-ui/tests/run.sh native-ui/tests/hosts.py
native-ui/tests/run.sh native-ui/tests/hosts.py --unknown-host
native-ui/tests/run.sh native-ui/tests/mixed_hosts.py
native-ui/tests/run.sh native-ui/tests/mixed_hosts.py --protocols
native-ui/tests/run.sh native-ui/tests/workspace.py
```

Ils couvrent les hôtes, les redirections de l’utilisateur qui échouent, la reconnexion au même shell sans rejouer les frappes, un long collage sur une liaison montante lente et le passage du contrôle entre deux fenêtres. Le [test avec plusieurs hôtes](../native-ui/tests/mixed_hosts.py) utilise deux hôtes et cet ordinateur à la fois, depuis deux fenêtres et la ligne de commande, coupe puis rétablit une connexion et vérifie que chaque écriture n’atteint que son propre terminal. Avec `--protocols`, il vérifie la souris au pixel dans un panneau divisé à trois échelles, ainsi que OSC 99. Le [test de passage des agents](../native-ui/tests/remote_agents.py) s’arrête avant qu’un choix ne soit confirmé : il ne couvre donc aucune conversation avec un compte connecté. Il ne couvre pas non plus la saisie mobile. Le [test du chat structuré](../native-ui/tests/remote_chat.py) exécute la CLI d’origine avec un serveur de modèle local. Consultez les [commandes de test de l’application de bureau](../native-ui/README.md) pour l’exécuter avec chaque CLI.
