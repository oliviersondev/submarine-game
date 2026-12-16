# ADR — Estimation manuelle propre à un tube

- **Décision produit :** acceptée le 3 décembre 2026 (`t_7f4b5a17`).
- **Statut de livraison :** candidat local en revue ; recette navigateur à effectuer sur la carte d'origine.

## Décision

Dans le jeu coopératif, le joueur Armement humain peut appliquer une estimation manuelle au tube sélectionné à partir d'informations données à l'oral. C'est une source distincte et explicitement étiquetée : ce n'est ni un contact partagé ni une désignation visuelle du Capitaine. Pas de nouvelle piste sur la carte, de lecture de la vérité cachée, de voix intégrée ou de changement du parcours bot. L'autorisation reste réservée au Capitaine ; les validations et la préparation existantes restent en vigueur.

Nous écartons la création d'un contact partagé : elle ferait passer une saisie non vérifiée pour un renseignement de la salle et imposerait de définir une visibilité et un cycle de vie indépendants du tube.

## Contrat et tests

- Brouillon séparé de l'estimation appliquée. Le serveur valide et conserve uniquement l'estimation appliquée au tube choisi ; reconfigurer ou remettre à zéro ce tube ne modifie aucun autre tube. Le client ne réutilise pas silencieusement le brouillon d'un autre tube.
- La saisie et l'application sont réservées au joueur Armement ; lui-même ne peut pas autoriser. Le Capitaine autorise la configuration appliquée, pas un brouillon ; une modification appliquée ne conserve pas une autorisation acquise pour les anciens réglages.
- Réutiliser les abstractions et limites fictives du jeu, sans nouveau modèle d'armement réel. Conserver la carte, les pistes sonar, les désignations visuelles et les permissions des bots.
- Vérifier les fixtures réseau si le format change. Tester d'abord l'application au tube choisi sans piste ni désignation, puis l'isolation entre tubes, les permissions et l'invalidation de l'autorisation. Compiler le client WASM et vérifier le parcours avec deux joueurs lors de la recette, séparément de la revue locale.

## Recette navigateur reproductible (à exécuter sur la carte d'origine)

1. Démarrer le client et le serveur de recette issus du même candidat (protocole v16), sur les ports 8080 et 3000. Dans deux fenêtres de navigateur, créer une salle avec un client Capitaine et rejoindre avec un client Armement. Démarrer la mission depuis le Capitaine.
2. Côté Armement, sélectionner T1, appuyer sur **Charger** et attendre **Chargé**. Le Capitaine communique à l'oral les coordonnées fictives X=100 m, Y=800 m. Sans désignation préalable, choisir **Estimation manuelle** une seule fois, éditer X/Y sans recliquer sur **Source**, puis appuyer sur **Configurer**. Attendre les valeurs X=100 m / Y=800 m dans **Configuration appliquée**, pas seulement l'accusé de réception. Le Capitaine doit voir ces valeurs appliquées, jamais le brouillon.
3. Côté Armement, utiliser **Inonder**, puis **Ouvrir**, et attendre **Prêt** avec une solution admissible. Vérifier que l'Armement ne peut pas autoriser et que le tir reste refusé sans autorisation. Côté Capitaine, autoriser T1 et attendre l'état autorisé. Appliquer ensuite une estimation valide différente sur T1 et vérifier que l'autorisation retombe.

4. Rejouer l'édition X/Y avec une piste sonar ou une désignation visuelle également disponible : sans recliquer sur **Source**, **Configurer** doit toujours appliquer la saisie manuelle. En restant sur ce tube, contrôler que la carte ne reçoit ni contact, ni tracé de prévisualisation, ni marqueur `+`. Vérifier séparément que la prévisualisation fonctionne toujours pour un tube configuré sur une piste sonar ou visuelle.
5. Vérifier l'isolation : modifier T1 sans appliquer, puis passer sur un T2 non configuré. Le brouillon de T1 ne doit pas réapparaître sur T2. Tester ensuite une partie Capitaine seul : les sources habituelles du bot restent disponibles, mais une estimation manuelle ne peut pas être envoyée au bot.

Relever le candidat exact, les deux écrans et les erreurs console. Cette recette n'a pas été exécutée dans le cadre de la revue locale.
