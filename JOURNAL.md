# Journal de bord

Où en est RUSTY-RDC, jour par jour. Le plus récent en premier. Les règles de tenue sont dans `CLAUDE.md`.

## Où on en est

- **Version publiée** : 0.21.0.
- **RUSTY-RDC est dans la liste de Rusty Files** depuis le 2026-12-27, version 0.19.0, « expérimental » : [#6870](https://github.com/gelenmedya/rustyfiles/pull/6870).
- **Mises à jour là-bas** : `rusty-files.yml` prépare la demande après chaque version et ouvre une issue ici. John passe le zip sur VirusTotal, coche ce qu'il a essayé et envoie. Ne pas supprimer le fork `SimplementJohn/rustyfiles`.
- **Ensuite, dans l'ordre** (détail dans `ROADMAP.md`) :
  1. [ ] Essayer avec de vrais serveurs Windows : connexion, certificats, redimensionnement, presse-papiers, son, lecteurs, imprimantes, passerelle, UDP, H.264
  2. [ ] Essayer sur Windows 10, un PC ARM, un PC sans carte graphique
  3. [ ] Répondre aux premiers retours et réparer
  4. [ ] Version suivante : premier vrai passage de `rusty-files.yml`
  5. [ ] Étape 0.9 : quels serveurs répondent, Wake-on-LAN, recherche rapide
- **À savoir** : peu de choses ont été essayées avec de vrais serveurs Windows. Voir « Status: early » dans le README.

## 2026-12-31

- Premiers retours d'un utilisateur, réparés :
  - Le dock suivait la fenêtre d'une session avec du retard. Mesuré dans le vrai programme, avec le serveur de test : un déplacement entier de retard à chaque pas (8 px sur 8). Maintenant 0 : la fenêtre emmène le dock dans le même appel de Windows.
  - Le même déplacement sous Linux (Openbox, écran virtuel) : 4,7 ms de retard avant, 0,45 ms après.
  - Clic molette dans un terminal SSH : colle le dernier texte sélectionné, sinon le presse-papiers. Sous Linux, c'est la sélection du système.
  - Les points du bouton « ··· » des cartes sont au milieu.
- Deux nouvelles failles de D-Bus sous Linux (RUSTSEC-2026-0740 et 0741) : `zbus` et `zvariant` mis à jour. La version 5.19.2 de `zbus` répare aussi celle du 27 : la copie de `vendor/zbus` est retirée, son test reste.
- Version 0.21.0 : ces réparations (#82, #84). Ensuite, envoyer la demande préparée par `rusty-files.yml` ; celle de la 0.20.0 (#80) n'était pas encore partie.
- Pas essayé : un vrai serveur SSH, le clic molette sur un écran Linux, et le passage d'un écran à un autre d'échelle différente pendant le déplacement.

## 2026-12-29

- Première contribution de l'extérieur : l'interface en coréen, [#75](https://github.com/SimplementJohn/RUSTY-RDC/pull/75), fusionnée. Neuf langues.
- Essayé sur Windows 11 avec `--demo` : les sept onglets de la fenêtre principale s'affichent bien. Le bouton « Enregistrer sous » passait sur deux lignes : il s'élargit maintenant avec son texte.
- Pas encore essayé en coréen : les autres fenêtres, et Linux à l'écran (les tests automatiques y passent).
- Feuille de route fusionnée (#74). L'action qui publie les versions passe en 3.1.0 (#1).
- HyperGlass parfois tout à fait transparent : corrigé. La fenêtre laissait tout voir avant la première image du verre. Mesuré sur Windows 11, là où la capture de Windows échoue et où le verre démarre plus lentement : l'acrylique tient maintenant la place. Le verre perdu est retenté après 5 s, 30 s et 2 min, et le journal du programme dit pourquoi il s'est arrêté.
- Aussi corrigé, sans l'avoir vu à l'écran : la matière suit le passage de Windows du clair au sombre.
- Pas trouvé : pourquoi le verre s'est arrêté une fois, 12 s après un démarrage. La raison sera dans le journal du programme la prochaine fois.
- Version 0.20.0 : le coréen et la réparation de HyperGlass (#79). Ensuite, envoyer la demande préparée par `rusty-files.yml`.

## 2026-12-27

- Règles de la liste de Rusty Files lues, écarts trouvés, mode module écrit : aspect de Rusty Files suivi en direct (HyperGlass compris), pas de mise à jour ni d'installation par le programme lui-même, `--uninstall` sans effet de bord. Voir `docs/decisions/0024`.
- `vendor/gpui_renderer_d3d11` : copie du moteur de rendu de GPUI, une ligne changée, pour laisser la place à HyperGlass.
- Essayé sur Windows 11, dans un faux dossier de modules : thèmes sombre, clair et noir, HyperGlass, Mica, texte à 125 %, langue, le tout changé pendant que le programme tourne ; `--uninstall`. Tous les tests passent.
- Pas encore essayé : Windows 10, un PC ARM.
- Dépôt public contrôlé avant la publication (fichiers, historique, images, PR, versions) : aucune donnée personnelle trouvée.
- Version 0.18.0 publiée : la première avec les zips du module.
- Dans une copie de test de Rusty Files, avec une liste locale : la fiche s'affiche, Installer et Supprimer marchent. Un RUSTY-RDC installé à côté n'est pas touché.
- Style Rusty plus proche de Rusty Files : la carte Apparence a une ligne par réglage, les listes et les curseurs ont la même forme. Les styles Original ne changent pas. Publié dans la version 0.18.1.
- Mise à jour de 0.18.0 vers 0.18.1 depuis la copie de test de Rusty Files : marche.
- HyperGlass dans le style Rusty pour tout le monde, avec les cinq réglages de Rusty Files. RUSTY-RDC installé à côté de Rusty Files peut prendre son aspect, par défaut si aucun style n'a été choisi. Voir `docs/decisions/0025`.
- README refait en anglais, toutes les images reprises (style Rusty avec Mica, HyperGlass, Original).
- Pas encore essayé : l'aspect de Rusty Files dans un RUSTY-RDC installé normalement (seulement un test automatique).
- Faille de `zbus` 5 sous Linux (RUSTSEC-2026-0724) : un message piégé coupait la connexion à D-Bus. Pas de version 5 réparée, donc copie réparée dans `vendor/zbus`, avec un test de bout en bout. À retirer quand GPUI passera à une version réparée.
- Version 0.19.0 publiée. Mise à jour vers elle et « Ouvrir » essayés dans la copie de test de Rusty Files : ça marche.
- Demande d'ajout envoyée à Rusty Files : [#6870](https://github.com/gelenmedya/rustyfiles/pull/6870).
- Première réponse : intéressé, il lira le code de la 0.19.0. Il demande un résultat VirusTotal du zip x64, et « rustyfiles » en minuscules dans nos textes. Les deux sont faits et envoyés : 0 alerte sur 54.
- Une fenêtre de Rusty Files avec une liste locale ressemble à la vraie : RUSTY-RDC y était visible, puis plus. Il n'a jamais été dans la liste officielle avant la demande.
- Mises à jour chez Rusty Files préparées par la CI : après chaque version, `rusty-files.yml` vérifie les zips, change notre entrée sur notre fork et ouvre une issue ici avec la demande déjà remplie. John coche ce qu'il a essayé et l'envoie. Script essayé avec les vrais fichiers de la 0.19.0 ; le workflow entier, pas encore : il lui faut une version plus récente que la 0.19.0. Sa clé, `RUSTY_FILES_FORK_KEY`, est en place : elle n'écrit que dans le fork, et seul `main` peut s'en servir.
- Demande [#6870](https://github.com/gelenmedya/rustyfiles/pull/6870) acceptée à 18 h 11. Il a lu les parties sensibles du code (mots de passe, réseau, certificats, SSH, mises à jour), pas tout, et n'a pas essayé de connexion.
- Feuille de route mise à jour : une partie « Now » dit quoi faire d'abord.
- Ce journal commence.

## 2026-12-26

- Versions 0.13.0 à 0.17.1 : jusqu'à quatre sessions côte à côte, transfert de fichiers par SSH, style Original (Rewind) par défaut, menu des serveurs SSH, barre de connexion des terminaux.
- Décision : proposer RUSTY-RDC à Rusty Files.

## 2026-12-25

- Versions 0.9.0 à 0.12.1 : serveurs SSH dans un terminal, une seule fenêtre pour toutes les sessions, fichiers `.rrdp` modifiables. Les coupures au premier son sont corrigées.

## 2026-12-24

- Versions 0.1.0 à 0.8.0 : premières versions publiées, serveurs enregistrés, dock, groupes, imports, huit langues, Linux et Steam Deck.

## 2026-12-23

- Début du projet : interface, moteur, mise à jour, organisation du dépôt.
