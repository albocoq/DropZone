# Règles de développement de DROPZONE

Ces règles s'appliquent à tout le projet. Implémente uniquement le travail demandé et respecte l'architecture existante.

## Stack

- Application desktop : Tauri 2, React et TypeScript.
- Interface : Tailwind CSS et Zustand pour l'état partagé.
- Backend : Rust et Tokio pour les tâches asynchrones.
- Persistance locale : SQLite.

## Architecture et arborescence

Le MVP vise d'abord les transferts sur le réseau local (LAN). Garde l'interface React/TypeScript séparée du backend Rust : l'interface présente les données et déclenche les actions, le backend gère la découverte, le réseau, les transferts et la persistance.

Les modules Rust résident dans `apps/desktop/src-tauri/src/` et leurs responsabilités sont strictement séparées :

- `commands/` : commandes Tauri, validation des requêtes UI et orchestration; pas de logique métier lourde.
- `discovery/` : découverte des appareils sur le LAN.
- `transfer/` : orchestration et cycle de vie des transferts.
- `networking/` : connexions et transport des données entre appareils.
- `security/` : validation, intégrité et protections liées aux transferts.
- `storage/` : accès SQLite et persistance locale.

Place chaque responsabilité dans son module dédié. N'ajoute pas de logique d'un module dans un autre pour contourner cette séparation; fais communiquer les modules par des interfaces Rust explicites.

Tauri IPC sert au contrôle (demandes, réponses, progression et métadonnées), jamais au transport de chunks binaires. Les octets des fichiers doivent passer directement par le transport réseau géré par Rust, sans transiter par l'IPC Tauri.

L'interface suit un design minimaliste sombre, « Direction 3 — Frosted Glass Spatial ». Préserve cette direction visuelle et privilégie la lisibilité et la clarté des transferts.

## Méthode de travail et vérification

Travaille pas à pas : implémente uniquement l'étape explicitement demandée. Ne devance pas les étapes suivantes et ne profite pas de la tâche pour ajouter des fonctionnalités sans rapport.

Après une modification de code, vérifie le backend avec `cargo check` depuis `apps/desktop/src-tauri/` et le frontend avec `pnpm exec tsc --noEmit` depuis `apps/desktop/`. Si une commande échoue, indique clairement l'erreur et ne présente pas la vérification comme réussie.

## Explications

Explique simplement chaque étape réalisée, comme à un développeur junior : ce qui a changé, où, pourquoi, et comment la vérification a été effectuée. Définis brièvement les termes techniques nécessaires sans supposer que le lecteur les connaît déjà.
