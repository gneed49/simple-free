# Registre des risques transitoires de dépendances

Dernière revue : 29 août 2026. Prochaine revue obligatoire : avant chaque
release et au plus tard le 29 septembre 2026.

`cargo audit` ne signale aucune vulnérabilité connue dans `Cargo.lock`. Les avis
ci-dessous sont des avertissements de maintenance ou d’API non sûre dans des
dépendances transitives. Ils ne sont pas ignorés silencieusement : Dependabot,
la CI et la revue de release restent actifs.

## GTK3 transitif imposé par Tauri Linux

Avis : `RUSTSEC-2024-0411`, `0412`, `0413`, `0414`, `0415`, `0416`, `0417`,
`0418`, `0419`, `0420` et `RUSTSEC-2024-0429`.

- Origine : WebKitGTK/Tauri 2 sur Linux entraîne `gtk`, `gdk`, `atk`, leurs
  bindings système et `glib 0.18`.
- Exposition : Simple Free n’utilise pas directement `glib::VariantStrIter`,
  l’API concernée par l’avis d’insuffisance de sûreté. Les bindings restent
  toutefois chargés par le runtime graphique.
- Réduction du risque : aucun contenu Web distant n’est chargé ; CSP restrictive,
  WebView locale, dépendances Tauri maintenues et builds depuis lockfile.
- Acceptation transitoire : nécessaire pour fournir AppImage/RPM avec le runtime
  Tauri Linux actuel.
- Responsable : CODE 49 LLP.
- Condition de sortie : migrer dès que la version Tauri/WebKitGTK prise en charge
  supprime GTK3/glib 0.18, puis retirer cette section.

## Macros et analyse HTML transitives

Avis : `RUSTSEC-2024-0436`, `RUSTSEC-2024-0370`,
`RUSTSEC-2026-0173`, `RUSTSEC-2025-0075`, `RUSTSEC-2025-0080`,
`RUSTSEC-2025-0081`, `RUSTSEC-2025-0098` et `RUSTSEC-2025-0100`.

- Origine : `paste`, `proc-macro-error*` et la famille `unic-*` sont amenés par
  des macros/builds Leptos, Tauri ou par l’analyse HTML du pipeline.
- Exposition : ces avis déclarent les crates non maintenues, sans vulnérabilité
  exploitable référencée. Elles ne traitent ni jeton, ni sauvegarde, ni requête
  réseau à l’exécution de Simple Free.
- Réduction du risque : Clippy strict, tests complets, scan RustSec à chaque CI,
  Dependabot hebdomadaire et aucun ajout direct de ces crates.
- Responsable : CODE 49 LLP.
- Condition de sortie : accepter les mises à jour des dépendances parentes dès
  qu’elles retirent ces crates ; interdire toute nouvelle dépendance directe.

## Règle de blocage

Une nouvelle entrée classée « vulnerability » par RustSec bloque la release. Un
nouvel avertissement doit être ajouté ici avec origine, exposition, mitigation,
responsable et condition de sortie avant toute publication.
