# Sillon

YouTube Music dans une petite fenêtre Windows séparée, avec raccourcis utilisables en jeu.
Projet personnel, sans lien avec Google ni YouTube.

## Utilisation

- **Fermer la fenêtre ne coupe pas la musique.** Sillon reste près de l'horloge (parfois derrière la flèche ^). Clic gauche : rouvrir. Clic droit : menu, avec **Paramètres** et **Quitter**.
- Raccourcis de départ : `Ctrl+F9` précédent, `Ctrl+F10` lecture/pause, `Ctrl+F11` suivant. À changer dans Paramètres.
- « Précédent » reprend d'abord le morceau au début s'il est déjà bien entamé, comme sur le site.

## Filtre anti-pub

Activé au départ, il se coupe dans Paramètres et ne donne aucune fonction Premium.
**Bloquer les publicités est contraire aux conditions d'utilisation de YouTube** : un avertissement ou un blocage de la lecture reste possible. YouTube peut aussi changer son format, et le filtre cesse alors de marcher jusqu'à une mise à jour de Sillon.

## En cas de souci

| Problème | Solution |
|---|---|
| Raccourci sans effet en jeu | Passer le jeu en « fenêtré sans bordure ». |
| « Déjà pris par une autre application » | Choisir une autre combinaison. |
| Bouton de souris à utiliser | Dans le logiciel de la souris, lui attribuer une touche, puis choisir cette touche dans Sillon. |
| Lecture bloquée ou avertissement sur les bloqueurs | Désactiver « Bloquer les publicités » dans Paramètres, puis relancer Sillon. |
| Site mal affiché | Désactiver « Style allégé » dans Paramètres. |
| Avertissement SmartScreen au premier lancement | Normal, le programme n'est pas signé. |
| Compte professionnel avec connexion hors Google | Non pris en charge : la page de connexion s'ouvre dans le navigateur. |

## Données

Tout est dans `%LOCALAPPDATA%\Sillon` : réglages, journal `pauses.log` (heure et cause des coupures, sans titre écouté) et session Google.
**Ne jamais partager ce dossier : il donne accès au compte connecté.** Partager seulement `Sillon.exe` ou l'installateur.

## Développement

Rust 1.86 ou plus récent, avec les Build Tools de Visual Studio.

```
cargo test
cargo build --release
```

Essais sans toucher à la vraie session : définir `SILLON_DATA_DIR` vers un autre dossier. En version de développement, `SILLON_DEBUG_PORT` ouvre les outils Chrome sur ce port et coupe le son.

Si YouTube Music change ses pages, les sélecteurs à corriger sont en haut de `ui/inject.js`, avec les champs publicitaires retirés. Les adresses bloquées sont dans `src/adblock.rs`. L'icône est produite par `tools/make_icon.py`.
