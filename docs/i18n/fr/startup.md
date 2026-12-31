# Démarrage global des PTY

Utilisez Lua ou un programme compilé pour personnaliser la façon dont le service démarre un PTY. Voir [Adaptateurs de chat](chat-adapters.md) pour démarrer un agent.

Pour un nouveau shell local de l’application de bureau, GladTerm peut charger les [raccourcis Bash et Zsh](agents.md#bash-and-zsh-shortcuts) sans modifier vos fichiers de démarrage. Un programme ou script de démarrage global reçoit le véritable shell en argument et prime sur cet utilitaire auxiliaire. Les commandes explicites et les lancements détachés ignorent également les raccourcis automatiques.

## Marqueurs des invites et des commandes

Les nouveaux onglets Bash et Zsh de l’application de bureau marquent les invites et les commandes avec OSC 133. `gladterm terminal run` et `gladterm events` savent alors quand une commande se termine et quel est son code de retour, et **Ctrl+Shift+Up** permet de sauter d’une invite à l’autre. Vos fichiers shell restent inchangés et sont chargés comme auparavant. Pour désactiver cette fonctionnalité dans les nouveaux onglets, décochez **Paramètres → Terminal → Marquer les invites et les commandes dans les shells**. Sous Windows, les [onglets PowerShell](windows.md#shells) ont aussi ces marqueurs et utilisent le même paramètre.

- **Points d’entrée.** Les marqueurs arrivent en dernier, après `PROMPT_COMMAND`, `precmd`, bash-preexec, Starship et Oh My Zsh. Ceux-ci reçoivent le même code de retour et le même `PIPESTATUS` que sans marqueurs.
- **Pas de marqueurs en double.** Si votre invite ou un point d’entrée envoie déjà OSC 133, GladTerm n’ajoute rien.
- **Seuls ses propres marqueurs comptent.** Ils portent une clé à laquelle les programmes n’ont pas accès. Dans un tel onglet, les marqueurs d’autres shells, par exemple Fish via SSH, ne servent qu’à sauter d’une invite à l’autre. Utilisez-y `gladterm terminal send`.
- **Points d’entrée perdus.** Avec Bash 5.1 ou ultérieur, les marqueurs survivent à `source ~/.bashrc`, à moins que `PROMPT_COMMAND` ne soit exporté. Si une commande retire le point d’entrée, elle reste considérée comme active jusqu’à ce que vous saisissiez la suivante. L’onglet fonctionne ensuite comme sans marqueurs.
- **Powerlevel10k** reconstruit son invite en dernier, de sorte que le marqueur de fin d’invite manque. Le suivi des codes de retour fonctionne. Pour obtenir tous les marqueurs, définissez `POWERLEVEL9K_TERM_SHELL_INTEGRATION=true` dans `.p10k.zsh`.
- **Fish 4** marque lui-même ses commandes. Zsh 5.10, encore en développement, le fait sans le code de retour. GladTerm remplace ces marqueurs par les siens. Si vous désactivez le réglage, ceux de Zsh restent.
- **Aucun marqueur** n’apparaît avec Bash avant 4.4 (par exemple le 3.2 de macOS), avec un `PS1` en lecture seule, dans les shells via SSH, dans un shell lancé dans un autre shell, après des commandes explicites comme `gladterm open -- bash`, ni dans aucun onglet tant qu’un `startup.lua` ou `GLADTERM_STARTUP_EXEC` est utilisé. Un tel script désactive aussi les [raccourcis du shell](agents.md#bash-and-zsh-shortcuts), et [**Changer de dossier dans le terminal**](guide/workspace.md#change-the-terminal-directory) vous fait vérifier une commande `cd`.

## Script Lua

Sur la **machine qui exécute `gladtermd`**, enregistrez du code Lua 5.4 de confiance sous `~/.config/gladterm/startup.lua`. Si le service possède une valeur absolue de `XDG_CONFIG_HOME`, il ne cherche que dans `$XDG_CONFIG_HOME/gladterm/startup.lua`. Sous Windows, le fichier est `%APPDATA%\gladterm\startup.lua`. Le service utilise son propre environnement, ignore les chemins XDG relatifs et n’examine pas les dossiers de projets à la recherche de fichiers de démarrage. Le service contient Lua : aucun interpréteur séparé n’est nécessaire.

Cet exemple définit `EDITOR` pour chaque nouvelle session. Lorsque vous lancez Bash sans argument, il passe aussi dans votre répertoire personnel et affiche un message de bienvenue. Retirez la ligne `cwd` pour garder le répertoire courant.

```lua
env.EDITOR = "vim"

if argv[1]:match("[^/]+$") == "bash" and #argv == 1 then
    cwd = os.getenv("HOME")
    print("Welcome to GladTerm")
end
```

Enregistrez le fichier, exécutez `./gladterm open -- /bin/bash` et saisissez `printf '%s\n' "$EDITOR" "$PWD"` dans le nouveau terminal. Bash lit ensuite ses propres fichiers de démarrage et peut remplacer ces paramètres. Déplacez ou supprimez le fichier Lua afin de le désactiver pour les nouvelles sessions sans redémarrer le service.

## Programme Rust de démarrage

L’[exemple autonome](../examples/startup.rs) définit l’invite Bash à `ready> `. Exécutez ces commandes depuis la racine du dépôt sur l’hôte du service pour démarrer un nouveau service. Si vous avez des sessions actives, laissez tourner leur service. Utilisez un socket distinct comme indiqué ci-dessous dans **Erreurs et récupération**, en remplaçant `GLADTERM_NO_STARTUP=1` par l’affectation de `GLADTERM_STARTUP_EXEC` montrée ici. Passez la même option `--socket` à `open`.

```sh
cargo build --release --locked --bins --example startup
GLADTERM_STARTUP_EXEC="$PWD/target/release/examples/startup" ./gladterm serve
```

Dans un autre terminal, exécutez `./gladterm open -- /bin/bash --noprofile --norc -i`. L’invite `ready>` confirme l’exécution du lanceur. Modifiez le `Command` de l’exemple pour changer l’environnement avec `.env()`, le répertoire courant avec `.current_dir()` ou les arguments avec `.args()`. Ajoutez `--features ghostty` à la commande de compilation pour inclure les deux moteurs.

Les nouveaux shells exécutent leurs propres scripts de démarrage. Définissez le répertoire courant dans la configuration de démarrage lorsqu’un projet l’exige.

Le service lance l’exécutable indiqué par le chemin absolu que vous fournissez. Son premier argument est le nom du programme cible, suivi des arguments de ce programme. L’exemple utilise `args_os()` pour préserver les limites des arguments et `exec` d’Unix pour remplacer le lanceur par le programme cible. Le PID que suit le service est ainsi conservé. Évitez de réunir les arguments en une chaîne qu’un shell doit analyser de nouveau. Compilez vous-même l’exécutable. Le service ne charge pas de bibliothèques Rust partagées et ne compile pas les saisies de l’utilisateur.

Le service vérifie ces paramètres de démarrage dans l’ordre suivant.

1. `GLADTERM_NO_STARTUP=1` ignore toute personnalisation globale du démarrage des PTY. Pour l’application de bureau, cette variable désactive aussi les [extensions en dossier](worker.md#plugins-in-folders-experimental).
2. `GLADTERM_STARTUP_EXEC` dans l’environnement du service sélectionne un exécutable de confiance par son chemin absolu. Le service ignore `startup.lua` et signale une erreur si l’exécutable est absent.
3. Sans aucune de ces deux substitutions, le service cherche le fichier Lua décrit plus haut.

Les modifications de ces variables d’environnement ne s’appliquent qu’aux services démarrés avec le nouvel environnement. Utilisez un programme et un répertoire que vous contrôlez, afin qu’un projet non fiable ne puisse pas remplacer votre lanceur global.

## Fonctionnement du démarrage

- Le démarrage s’exécute une fois pour chaque nouveau PTY, y compris les onglets qui créent des sessions et `open --detach`. Une reconnexion, un changement d’onglet ou de vue et un rechargement des adaptateurs de chat ne touchent pas au programme en cours. Avec un transfert SSH, le chemin du script, l’environnement, les fichiers et les programmes appartiennent tous à l’hôte du service. Le script peut être absent du client.
- Les [adaptateurs de lancement](extensions/chat.md#write-an-adapter) passent eux aussi par le démarrage global. Dans ce cas, `argv[1]` indique le lanceur, qui démarre ensuite le véritable programme. Le programme hérite des modifications de l’environnement. L’adaptateur passe au répertoire de l’appelant ou à celui spécifié avec `--cd`.
- `argv` contient la commande entière, en commençant par l’exécutable. Si vous omettez la commande, le service utilise sa propre variable `SHELL`, avec `/bin/sh` comme solution de repli si elle est manquante ou vide. Windows [choisit le shell autrement](windows.md#shells). Utilisez `table.insert(argv, "--login")` pour ajouter un argument quand la cible le prend en charge, ou remplacez le tableau par `argv = {"/bin/bash", "--noprofile", "--norc", "-i"}`. Le tableau doit commencer à 1, contenir au moins une entrée et ne comporter aucun trou. GladTerm transmet directement les arguments, en préservant littéralement les espaces et les signes dollar.
- `env` commence sous la forme d’une table vide de substitutions pour le processus enfant. Lisez une valeur héritée avec `os.getenv("NAME")` et définissez une valeur pour la cible avec `env.NAME = "value"`.
- `cwd` commence à `nil`, ce qui conserve le répertoire initial de ce PTY. Un `open` local utilise le répertoire de l’appelant par défaut et accepte `--cd`. Un nouvel onglet utilise le répertoire courant du terminal sélectionné. Un lancement distant sans répertoire spécifié utilise le répertoire courant du service. Les modifications de `env` et `cwd` ne concernent que ce lancement.
- Le [lanceur](../src/startup.rs) exécute le script dans le nouveau PTY, détruit l’état Lua et utilise `exec` pour démarrer la cible avec le même PID. Sous Windows, il démarre la cible comme processus enfant, attend qu’elle se termine et renvoie son code de retour. Un lancement direct ou un lanceur Rust ne crée aucun état Lua. La recherche d’un fichier de démarrage accède quand même au dossier de configuration. Gardez-le sur un système de fichiers local réactif.
- **Ne chargez que des fichiers de confiance.** Le script s’exécute avec les permissions de l’utilisateur du service. Il peut accéder aux fichiers, démarrer des programmes et lire la ligne de commande, l’environnement du service et tout ce que vous saisissez au démarrage. Ne concaténez jamais des arguments distants dans une commande `os.execute` et n’affichez pas de données sensibles dans l’historique. Le lanceur ne fournit ni bac à sable, ni limite de temps d’exécution du script, ni nouvelle tentative automatique. Un script qui attend une saisie ne retarde que sa propre session.

## Erreurs et récupération

Si le chemin du lanceur Rust est invalide ou si le fichier n’a pas les permissions d’exécution, le service refuse la demande de session. Une fois lancé, le lanceur signale les erreurs dans le PTY. Le service refuse aussi la demande s’il ne parvient pas à vérifier le chemin du fichier Lua ou si ce chemin ne pointe pas vers un fichier ordinaire.

En cas d’erreur Lua, d’arguments invalides ou d’échec de démarrage de la cible, consultez le PTY pour connaître l’erreur et la correction suggérée. La session se termine avec un code non nul, ce qui empêche la commande d’origine de s’exécuter sans la configuration attendue.

Corrigez le lanceur ou mettez le script de côté. Vous pouvez aussi démarrer un service avec `GLADTERM_NO_STARTUP=1`. Les commandes ci-dessous démarrent un service temporaire avec un socket dans son propre répertoire privé. Laissez tourner le service qui héberge vos sessions actives.

```sh
rescue=$(mktemp -d)
printf 'In another terminal, run ./gladterm --socket %s/control open\n' "$rescue"
GLADTERM_NO_STARTUP=1 ./gladterm --socket "$rescue/control" serve
rmdir "$rescue"
```

## Coût du démarrage

Dans un [test](../bench/startup.md) sur un i7-12700H, un lanceur Rust minimal a ajouté environ 0,3 à 0,4 ms au démarrage de Bash et un script Lua minimal environ 0,7 à 0,8 ms. Les deux s’exécutent une seule fois et, sauf sous Windows, ne laissent aucun processus derrière eux. Votre propre code ajoute son propre temps d’exécution.
