# Simple Free

Simple Free est une application libre et local-first pour gérer l’activité d’un
freelance : clients, tarifs, projets, minuteur, CRA, devis, factures, avoirs,
paiements, relances et export UBL 2.1.

La version desktop fonctionne immédiatement, sans compte et sans serveur. La
création de compte et la synchronisation sont optionnelles : elles passent par
l’API Simple Free, jamais directement par une base Supabase depuis le binaire.

## Utiliser l’application

### Linux AppImage

1. Télécharge `Simple Free_0.2.0_amd64.AppImage` et le fichier `SHA256SUMS` de
   la release GitHub.
2. Vérifie la somme :

   ```bash
   sha256sum --check SHA256SUMS
   ```

3. Rends le fichier exécutable puis lance-le :

   ```bash
   chmod +x "Simple Free_0.2.0_amd64.AppImage"
   "./Simple Free_0.2.0_amd64.AppImage"
   ```

Sur Fedora, le RPM s’installe avec :

```bash
sudo dnf install "./Simple Free-0.2.0-1.x86_64.rpm"
```

Au premier démarrage, choisis **Créer mon espace**. Toutes les données sont
enregistrées dans une base SQLite privée à l’application. Dans **Réglages →
Données & sauvegardes**, choisis une phrase secrète d’au moins 12 caractères
pour créer une sauvegarde `.sfbackup` chiffrée. Conserve cette phrase ailleurs :
elle ne peut pas être récupérée par le projet.

## Compte et synchronisation optionnels

Le mode local reste la valeur par défaut. Pour activer le cloud :

1. déploie ta propre API et ton propre projet Supabase en suivant
   [docs/SELF_HOSTING.md](docs/SELF_HOSTING.md) ;
2. ouvre **Réglages → Compte & synchronisation** ;
3. saisis uniquement l’URL HTTPS de ton API Simple Free ;
4. crée ton compte, confirme l’email, puis connecte-toi ;
5. active éventuellement le second facteur TOTP ;
6. lance **Synchroniser** et choisis explicitement la version à conserver si
   le local et le distant ont divergé.

Le jeton de renouvellement est conservé dans le trousseau sécurisé du système.
Un secret Supabase privilégié n’est jamais demandé par l’application.

## Installer le projet pour développer

Prérequis : Rust stable, la cible `wasm32-unknown-unknown`, Trunk, les
dépendances système Tauri 2 et, pour Supabase local, Docker.

```bash
git clone https://github.com/gneed49/simple-free.git
cd simple-free
rustup target add wasm32-unknown-unknown
cargo install trunk --locked
cargo test --workspace
```

Interface navigateur de développement :

```bash
cd apps/frontend
trunk serve
```

Application desktop :

```bash
cd apps/desktop
CCACHE_DISABLE=1 cargo tauri dev
```

API locale :

```bash
cp .env.example .env
cargo run -p simple-free-api
```

Le fichier `.env.example` ne contient aucune valeur privée. Le `.env` réel est
ignoré par Git. Sans configuration Supabase, `/health` fonctionne et le mode
local desktop reste entièrement utilisable.

## Construire les paquets définitifs

Pour un build local non signé :

```bash
cd apps/desktop
NO_COLOR=false NO_STRIP=1 CCACHE_DISABLE=1 APPIMAGE_EXTRACT_AND_RUN=1 \
  cargo tauri build --bundles appimage,rpm \
  --config '{"bundle":{"createUpdaterArtifacts":false}}'
```

Résultats :

- `target/release/bundle/appimage/`
- `target/release/bundle/rpm/`

Une release officielle est produite par `.github/workflows/release.yml` depuis
un tag `v*`. Elle exige la clé privée `TAURI_SIGNING_PRIVATE_KEY` dans les
secrets GitHub, crée les signatures de mise à jour, signe aussi les fichiers
AppImage/RPM et publie `SHA256SUMS`. La clé publique est dans
`tauri.conf.json` ; la clé privée ne doit jamais entrer dans Git.

## Vérifications avant contribution

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cd apps/frontend && trunk build --release
cargo audit
supabase test db
```

La CI répète ces contrôles depuis une copie Git fraîche, ajoute un scan de
secrets et reconstruit le frontend.

## Sécurité et vie privée

- aucune URL de projet Supabase, clé, mot de passe ou URL de base n’est versionné ;
- le client desktop ne reçoit que l’URL de l’API Simple Free ;
- l’API valide chaque session auprès de Supabase Auth, applique CORS strict,
  une limite de requêtes, une limite de corps et des erreurs publiques neutres ;
- toutes les tables distantes ont RLS et des tests Alice/Bob interdisent les
  accès croisés ;
- la suppression de compte nécessite une session valide et le secret serveur
  reste exclusivement dans l’environnement de l’API ;
- les mises à jour sont acceptées uniquement si leur signature correspond à la
  clé publique intégrée.

Consulte [SECURITY.md](SECURITY.md) pour signaler une vulnérabilité. Le projet
est distribué sous [licence MIT](LICENSE).

## Limite réglementaire

L’export UBL aide à préparer une facture structurée. Il ne remplace ni une
plateforme agréée, ni une validation fiscale ou comptable, ni un dépôt
Factur-X certifié.
