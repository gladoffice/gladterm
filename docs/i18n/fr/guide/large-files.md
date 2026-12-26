# Modifier un fichier texte volumineux

[Guide](README.md) · [Fichiers et éditeur](workspace.md) · [Édition](editing.md)

Ouvrez un fichier texte UTF-8 de plus de 64 Mio depuis **Fichiers** ou la barre d’adresse de l’**Éditeur**. GladTerm charge une seule page d’environ 2 Mio à la fois. La barre au-dessus du texte indique la plage d’octets sur disque et la taille du fichier. Une ligne très longue peut se poursuivre sur une autre page.

- Utilisez les flèches simples ou **Alt+Page Up** et **Alt+Page Down** pour avancer ou reculer d’une page à la fois. Les flèches doubles ou **Alt+Home** et **Alt+End** ouvrent la première ou la dernière page. Cliquez sur la barre de position pour passer à une autre partie du fichier.
- Les numéros de ligne commencent à 1 sur chaque page. **Aller à la ligne**, **Rechercher**, **Tout remplacer**, les sélections et l’annulation ne s’appliquent qu’à la page actuelle. Les changements de page effacent l’historique d’annulation. **Copier le chemin et le numéro de ligne** n’est pas disponible, car les numéros de ligne locaux ne permettent pas d’identifier les lignes du fichier.
- Plusieurs volets d’éditeur partagent la page active et les modifications qui y sont apportées. Enregistrez ou abandonnez les modifications avant de changer de page. Si vous ouvrez un résultat de la recherche Fichier, l’éditeur charge la page contenant l’occurrence trouvée. Localiser une ligne vers la fin du fichier peut prendre du temps, car GladTerm compte les sauts de ligne depuis le début. La recherche dans le projet utilise le fichier enregistré sur disque.
- **Ctrl+S** prépare un fichier de remplacement dans le même dossier et recopie les parties non modifiées depuis le disque. Prévoyez l’espace nécessaire pour une copie supplémentaire du fichier. L’éditeur vérifie les modifications sur disque avant de remplacer le fichier d’origine. Si le fichier a changé ou si l’enregistrement échoue, vos modifications restent dans l’éditeur. Si vous n’avez rien modifié, un changement sur le disque recharge le fichier sans vous faire perdre la page en cours.

L’édition par pages conserve l’encodage UTF-8 d’origine, notamment une éventuelle marque d’ordre des octets en tête du fichier. Si un fichier volumineux utilise un autre encodage, convertissez-en une copie en UTF-8 avant de la modifier.
