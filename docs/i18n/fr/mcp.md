# Serveur MCP de GladTerm

Utilisez un client MCP pour inspecter les fenêtres locales de GladTerm. Vous pouvez aussi autoriser un client de confiance à donner le focus aux volets et à les réorganiser existants dans **une seule** fenêtre. Démarrez le serveur sur l’hôte de l’application de bureau sous le compte utilisateur qui exécute GladTerm. Il communique par l’entrée et la sortie standard et n’ouvre aucun port réseau.

Les actions de disposition nécessitent une fenêtre exclusivement locale. Utilisez des identifiants de volets locaux explicites dans une fenêtre mêlant des sessions SSH et locales.

## Connecter un client

Si votre client utilise `mcpServers`, ajoutez cette entrée à sa configuration. Remplacez `gladterm` par le chemin absolu de l’exécutable si le client ne le trouve pas dans son PATH.

```json
{
  "mcpServers": {
    "gladterm": { "command": "gladterm", "args": ["mcp"] }
  }
}
```

Demandez au client de répertorier les fenêtres et d’afficher le volet actif de chacune. La configuration par défaut expose un seul outil en lecture seule. Pour vérifier le résultat directement depuis une copie de travail, ouvrez une fenêtre GladTerm et exécutez la commande suivante dans un autre terminal.

```sh
./gladterm mcp <<'MCP'
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"check","version":"1"}}}
{"jsonrpc":"2.0","method":"notifications/initialized"}
{"jsonrpc":"2.0","id":2,"method":"tools/list"}
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"gladterm_list_windows","arguments":{}}}
MCP
```

Lisez `result.structuredContent.windows` dans la réponse 3. Chaque `window` est un identifiant numérique d’un espace de travail local. Deux espaces de travail du même processus ont des identifiants distincts. Chaque entrée de `panes` indique un identifiant `pane` propre à la fenêtre, la position actuelle de `tab` en commençant à 1 (ou `null` en dehors d’un onglet), `active`, `watching`, `rows` et `cols`. Le même JSON est disponible en texte pour les clients qui affichent uniquement `content`. Les identifiants de fenêtres et de volets sont temporaires. Actualisez la liste après avoir réorganisé les onglets.

## Donner accès à la disposition

Remplacez `12345` par un identifiant de fenêtre actuel et redémarrez le serveur MCP via votre client.

| Arguments du serveur | Accès |
| --- | --- |
| `["mcp"]` | Lire les métadonnées de toutes les fenêtres locales |
| `["mcp","--window","12345"]` | Lire les métadonnées de cette fenêtre seulement |
| `["mcp","--window","12345","--layout"]` | Lire les métadonnées et modifier la disposition dans cette fenêtre seulement |

Le client ne peut pas modifier la portée dans un appel d’outil. Recherchez l’identifiant actuel après avoir rouvert une fenêtre. Le même numéro peut être réutilisé après l’arrêt d’un processus. **Les changements de focus modifient la destination de votre prochaine frappe.** Activez la confirmation côté client si une personne va saisir du texte dans la même fenêtre. Les changements de disposition peuvent redimensionner une TUI active.

| Outil | Exemples d’arguments | Effet |
| --- | --- | --- |
| `gladterm_list_windows` | `{}` | Renvoyer les métadonnées ci-dessus |
| `gladterm_activate_pane` | `{"pane":3}` | Donner le focus au volet indiqué |
| `gladterm_activate_tab` | `{"tab":2}` | Sélectionner le deuxième onglet |
| `gladterm_layout` | `{"action":"pane.balance"}` | Rétablir des tailles de volets égales dans l’onglet actif |

Seul le premier outil est disponible sans `--layout`. L’outil de disposition accepte une action de la liste suivante.

| Objectif | Actions |
| --- | --- |
| Changer d’onglet | `tab.next`, `tab.previous`, `tab.last` |
| Réorganiser les onglets | `tab.move_left`, `tab.move_right` |
| Déplacer le focus entre les volets | `pane.next`, `pane.left`, `pane.right`, `pane.up`, `pane.down` |
| Redimensionner les volets | `pane.widen`, `pane.narrow`, `pane.taller`, `pane.shorter`, `pane.zoom`, `pane.balance` |
| Réorganiser les volets | `pane.rotate`, `pane.to_tab` (déplacer le volet existant dans son propre onglet) |

Aucun outil n’expose les titres, le texte du terminal, les identifiants d’instances de service, les identifiants de sessions ni le contenu du presse-papiers. Aucun outil ne démarre un PTY, n’exécute de commande shell, n’envoie de saisie ni n’approuve une demande. Ces restrictions s’appliquent à ce serveur MCP. Un agent qui peut exécuter des commandes dans un shell peut utiliser à la place la [ligne de commande](cli.md), où s’appliquent les [autorisations des agents](cli.md#permissions-of-agents). Ces autorisations concernent aussi les agents qui démarrent ce serveur.

## Protocole et dépannage

- Le [transport stdio](https://modelcontextprotocol.io/specification/2026-07-28/basic/transports/stdio) accepte un message JSON-RPC 2.0 UTF-8 par ligne, de 1 MiB maximum, saut de ligne compris. Les lignes trop longues sont écartées jusqu’au prochain saut de ligne. Fermez stdin pour arrêter le serveur. Les appels s’exécutent séquentiellement. Les notifications ne reçoivent pas de réponse et ne peuvent pas déclencher d’actions. L’annulation ne peut pas annuler une action déjà envoyée à une fenêtre.
- Les [clients à requêtes indépendantes](https://modelcontextprotocol.io/specification/2026-07-28/basic/index) peuvent utiliser [server/discover](https://modelcontextprotocol.io/specification/2026-07-28/server/discover), `ping`, `tools/list` et `tools/call`. Incluez `"io.modelcontextprotocol/protocolVersion":"2026-07-28"` et `"io.modelcontextprotocol/clientCapabilities":{}` dans `params._meta` à chaque requête. Une version non prise en charge renvoie `-32022`.
- Les [clients avec phase de négociation](https://modelcontextprotocol.io/specification/2025-11-25/basic/lifecycle) peuvent négocier les versions `2025-11-25`, `2025-06-18` ou `2025-03-26` avec `initialize`, puis envoyer `notifications/initialized`, comme dans l’exemple.
- Pour un outil inconnu (`-32602`), vérifiez `tools/list` et les options de lancement. Pour `result.isError: true`, comparez les arguments au schéma de l’outil et réinspectez la fenêtre. Certaines actions nécessitent plusieurs volets ou onglets. Évitez de répéter aveuglément un appel qui a échoué, notamment une bascule ou une rotation.
