# Auto-héberger le cloud Simple Free

Le dépôt ne contient volontairement ni projet Supabase prêt à l’emploi, ni URL
privée, ni clé. Chaque exploitant crée son propre environnement. Le mode local
desktop n’a besoin d’aucune des étapes ci-dessous.

## 1. Créer et durcir Supabase

1. Crée un nouveau projet Supabase et conserve les secrets dans un gestionnaire
   de secrets.
2. Installe la CLI Supabase, lie le dossier à ton projet, puis applique les
   migrations :

   ```bash
   supabase login
   supabase link --project-ref TON_PROJECT_REF
   supabase db push
   ```

3. Dans **Authentication** :

   - exige la confirmation d’email ;
   - fixe une longueur minimale de 12 caractères ;
   - active la protection contre les mots de passe compromis ;
   - configure un SMTP de production et les URL de redirection exactes ;
   - active CAPTCHA pour l’inscription, la connexion et la récupération si le
     service est public ;
   - autorise TOTP si tu souhaites proposer le MFA.

4. Exécute `supabase test db`. Les 29 assertions doivent réussir, dont les
   16 contrôles d’isolation Alice/Bob.

## 2. Déployer l’API Simple Free

Le processus `simple-free-api` doit être placé derrière HTTPS. Configure les
variables suivantes dans le coffre de secrets de l’hébergeur, jamais dans Git :

```text
APP_HOST=0.0.0.0
APP_PORT=8787
ALLOWED_ORIGINS=https://app.ton-domaine.example
RATE_LIMIT_PER_MINUTE=60
SUPABASE_URL=<URL_HTTPS_DE_TON_PROJET>
SUPABASE_PUBLISHABLE_KEY=...
SUPABASE_SECRET_KEY=...
```

`SUPABASE_SECRET_KEY` est uniquement requis pour la suppression complète du
compte. Il ne doit être présent ni dans le frontend, ni dans Tauri, ni dans une
variable commençant par `VITE_` ou `TRUNK_`.

Vérifie `/health`, puis teste création, confirmation d’email, connexion,
récupération, révocation globale, MFA, synchronisation et suppression de compte
sur des comptes sans données réelles.

## 3. Relier l’application

Dans **Réglages → Compte & synchronisation**, renseigne l’URL HTTPS publique de
l’API. Cette configuration locale ne contient aucune clé Supabase.

## 4. Signer et publier

Génère la clé Tauri hors du dépôt :

```bash
cargo tauri signer generate --write-keys /chemin/prive/simple-free-updater.key
```

Place le contenu de la clé privée dans le secret GitHub
`TAURI_SIGNING_PRIVATE_KEY` et son mot de passe dans
`TAURI_SIGNING_PRIVATE_KEY_PASSWORD`, puis conserve une sauvegarde hors ligne.
Le workflow de release utilise cette clé pour signer les artefacts et les
manifestes de mise à jour. Perdre la clé ou son mot de passe rend impossible la
mise à jour automatique des installations existantes.

Les réglages de sécurité du tableau de bord Supabase ne sont pas des migrations
SQL : ils doivent être revérifiés manuellement pour chaque nouvel environnement.
