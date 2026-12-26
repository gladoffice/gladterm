# Démarrage du PTY

## Démarrage global

Le démarrage global s’exécute sur la **machine qui héberge le PTY**, une fois pour chaque nouvelle session, y compris les nouveaux onglets qui créent un PTY et les lancements détachés. La reconnexion, le rechargement, les changements de vue ou d’onglet ne modifient pas le programme en cours. Lors d’un transfert via SSH, c’est l’environnement, le système de fichiers et le shell du service qui s’appliquent.

Le [lanceur du service](../../src/startup.rs) sélectionne la première option applicable dans l’ordre suivant.

1. `GLADTERM_NO_STARTUP=1` désactive la personnalisation globale.
2. `GLADTERM_STARTUP_EXEC` sélectionne un exécutable de confiance par son chemin absolu. Un chemin incorrect fait échouer le lancement.
3. Un fichier ordinaire `startup.lua` présent dans la [racine de configuration](README.md#installation-and-recovery) du service s’exécute dans le nouveau PTY. Aucune recherche n’est effectuée dans les répertoires des projets. Gardez le répertoire de configuration sur un système de fichiers réactif.
4. Le service démarre directement le programme demandé. Aucune machine virtuelle Lua ne s’exécute dans ce cas ni lorsque vous choisissez un exécutable de démarrage.

Le service relit le fichier Lua à chaque lancement. Supprimez-le pour désactiver son exécution à l’avenir. Pour modifier les variables d’environnement du service, démarrez-le dans l’environnement voulu. Le démarrage global précède le lanceur d’un adaptateur : le premier argument d’une telle session peut donc être le lanceur lui-même. Son environnement est transmis au programme cible. L’adaptateur se place dans le répertoire qu’il a demandé.

### Essayer le démarrage global de manière isolée

Pour effectuer un essai sans perturber les autres sessions, exécutez ceci depuis la racine du dépôt dans un environnement où aucune des deux variables de démarrage n’est définie. Conservez le chemin du socket affiché pour un second terminal.

```sh
lab=$(mktemp -d)
mkdir -p "$lab/config/gladterm"
cat > "$lab/config/gladterm/startup.lua" <<'LUA'
env.EDITOR = "vim"
if argv[1]:match("[^/]+$") == "bash" then
    cwd = os.getenv("HOME")
    print("Welcome to GladTerm")
end
LUA
printf 'Socket for the other terminal: %s/control\n' "$lab"
XDG_CONFIG_HOME="$lab/config" ./gladterm --socket "$lab/control" serve
```

Exécutez `./gladterm --socket /path/from/above/control open -- /bin/bash --noprofile --norc -i` depuis un second terminal en remplaçant le chemin par celui qui a été affiché. Dans le nouveau PTY, utilisez `printf '%s\n' "$EDITOR" "$PWD"` pour vérifier que les deux valeurs affichées sont `vim` et le chemin de votre répertoire personnel. Un shell interactif normal peut remplacer les paramètres précédents dans ses propres fichiers de démarrage. Quittez le shell de test, arrêtez uniquement ce service de test, puis supprimez sa configuration temporaire et son répertoire. En cas de problème, démarrez un service distinct avec `GLADTERM_NO_STARTUP=1` et son propre socket privé.

### Champs Lua

- `argv` est un tableau non vide, sans trou, commençant à 1. Son premier élément est l’exécutable. Si la commande est omise, le service choisit son propre `SHELL`, ou `/bin/sh` si la variable manque ou est vide. Pour le remplacer, définissez par exemple `argv = {"/bin/bash", "--noprofile", "--norc", "-i"}`. Chaque argument est transmis séparément. Aucune expansion de motifs de fichiers ou de variables ni substitution par le shell n’a lieu.
- `env` est au départ une table vide dans laquelle vous pouvez redéfinir des variables pour le processus enfant. Lisez les valeurs héritées avec `os.getenv("NAME")`. Utilisez des clés composées de chaînes non vides sans `=` et des valeurs de type chaîne.
- `cwd` vaut initialement `nil`, ce qui conserve le répertoire de travail initial de la session. En local, `open` utilise par défaut le répertoire du processus appelant. Utilisez `--cd` pour en choisir un autre. Un lancement distant sans répertoire spécifié utilise celui du service.

Le Lua global s’exécute avec les permissions de l’utilisateur du service, y compris pour accéder aux fichiers et aux processus. L’environnement Lua restreint et ses limites ne s’appliquent pas. Évitez de bloquer l’exécution dans l’attente d’une saisie et ne concaténez jamais d’arguments non fiables dans du code shell. Si le script ou le lancement du programme cible échoue, ce PTY se termine en erreur. Les échecs de recherche de fichier peuvent faire rejeter directement la demande de création. Corrigez le fichier avant d’ouvrir une autre session.

### Démarrage avec un exécutable compilé

L’[exemple Rust](../../examples/startup.rs) définit l’invite de Bash sur `ready> `. Exécutez les commandes en réservant un nouveau répertoire temporaire au seul socket, tout en restant dans la racine du dépôt dans votre shell.

```sh
cargo build --release --locked --bins --example startup
lab=$(mktemp -d)
printf 'Socket for the other terminal: %s/control\n' "$lab"
GLADTERM_STARTUP_EXEC="$PWD/target/release/examples/startup" \
  ./gladterm --socket "$lab/control" serve
```

Utilisez la même commande Bash isolée que ci-dessus. L’exécutable reçoit le programme cible et ses arguments après son propre nom de programme. Préservez chaque élément avec `args_os()`, configurez `Command`, puis utilisez `exec` d’Unix pour conserver le PID du chef de session et son PTY de contrôle. Compilez vous-même le binaire. Une bibliothèque partagée Rust ou un fichier source ne peut pas faire office de commande. Les [tests d’intégration du démarrage](../../tests/test_startup.py) couvrent l’exécution, les échecs et la reconnexion.
