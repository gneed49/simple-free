use std::{
    fs::OpenOptions,
    io::Write,
    path::{Path, PathBuf},
};

use aes_gcm::{
    Aes256Gcm, KeyInit, Nonce,
    aead::{Aead, Generate, Payload},
};
use argon2::Argon2;
use base64::{Engine as _, engine::general_purpose::STANDARD_NO_PAD};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use simple_free_domain::AppData;
use sqlx_core::{query::query, query_scalar::query_scalar, row::Row};
use sqlx_sqlite::{Sqlite, SqliteConnectOptions, SqlitePool, SqlitePoolOptions};
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::DialogExt;

const DATABASE_NAME: &str = "simple-free-v2.sqlite3";
const CURRENT_STATE_ID: i64 = 1;
const SNAPSHOT_LIMIT: i64 = 30;
const BACKUP_SCHEMA_VERSION: u32 = 2;
const ENCRYPTED_BACKUP_VERSION: u32 = 1;
const BACKUP_AAD: &[u8] = b"simple-free-backup:v1";
const MAX_BACKUP_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Debug, Serialize, Deserialize)]
struct BackupEnvelope {
    format: String,
    schema_version: u32,
    app_version: String,
    exported_at: String,
    data: AppData,
}

#[derive(Debug, Serialize, Deserialize)]
struct EncryptedBackupEnvelope {
    format: String,
    version: u32,
    kdf: String,
    cipher: String,
    salt: String,
    nonce: String,
    ciphertext: String,
}

#[derive(Debug, Serialize)]
pub struct SnapshotSummary {
    pub id: i64,
    pub created_at: String,
    pub reason: String,
}

fn database_path(app: &AppHandle) -> Result<PathBuf, String> {
    let directory = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("Répertoire de données indisponible : {error}"))?;
    std::fs::create_dir_all(&directory)
        .map_err(|error| format!("Création du répertoire de données impossible : {error}"))?;
    set_private_permissions(&directory, true)?;
    Ok(directory.join(DATABASE_NAME))
}

async fn pool(app: &AppHandle) -> Result<SqlitePool, String> {
    let path = database_path(app)?;
    let options = SqliteConnectOptions::new()
        .filename(&path)
        .create_if_missing(true)
        .foreign_keys(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .map_err(|error| format!("Ouverture de la base locale impossible : {error}"))?;
    set_private_permissions(&path, false)?;
    initialize_pool(&pool).await?;
    Ok(pool)
}

#[cfg(unix)]
fn set_private_permissions(path: &Path, directory: bool) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let mode = if directory { 0o700 } else { 0o600 };
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
        .map_err(|error| format!("Protection des permissions locales impossible : {error}"))
}

#[cfg(not(unix))]
fn set_private_permissions(_path: &Path, _directory: bool) -> Result<(), String> {
    Ok(())
}

fn write_private_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut options = OpenOptions::new();
    options.create(true).truncate(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options
        .open(path)
        .map_err(|error| format!("Ouverture du fichier impossible : {error}"))?;
    file.write_all(bytes)
        .map_err(|error| format!("Écriture du fichier impossible : {error}"))?;
    file.sync_all()
        .map_err(|error| format!("Synchronisation du fichier impossible : {error}"))?;
    set_private_permissions(path, false)
}

fn derive_backup_key(passphrase: &str, salt: &[u8]) -> Result<[u8; 32], String> {
    if passphrase.chars().count() < 12 {
        return Err("La phrase secrète doit contenir au moins 12 caractères.".into());
    }
    let mut key = [0_u8; 32];
    Argon2::default()
        .hash_password_into(passphrase.as_bytes(), salt, &mut key)
        .map_err(|error| format!("Dérivation de la clé de sauvegarde impossible : {error}"))?;
    Ok(key)
}

fn encrypt_backup(plaintext: &[u8], passphrase: &str) -> Result<Vec<u8>, String> {
    let mut salt = [0_u8; 16];
    getrandom::fill(&mut salt)
        .map_err(|error| format!("Génération du sel de chiffrement impossible : {error}"))?;
    let key = derive_backup_key(passphrase, &salt)?;
    let cipher = Aes256Gcm::new_from_slice(&key)
        .map_err(|_| "Initialisation du chiffrement impossible.".to_string())?;
    let nonce = Nonce::generate();
    let ciphertext = cipher
        .encrypt(
            &nonce,
            Payload {
                msg: plaintext,
                aad: BACKUP_AAD,
            },
        )
        .map_err(|_| "Chiffrement de la sauvegarde impossible.".to_string())?;
    let envelope = EncryptedBackupEnvelope {
        format: "simple-free-encrypted-backup".into(),
        version: ENCRYPTED_BACKUP_VERSION,
        kdf: "argon2id".into(),
        cipher: "aes-256-gcm".into(),
        salt: STANDARD_NO_PAD.encode(salt),
        nonce: STANDARD_NO_PAD.encode(nonce.as_slice()),
        ciphertext: STANDARD_NO_PAD.encode(ciphertext),
    };
    serde_json::to_vec_pretty(&envelope)
        .map_err(|error| format!("Sérialisation de la sauvegarde chiffrée impossible : {error}"))
}

fn decrypt_backup(contents: &[u8], passphrase: &str) -> Result<Vec<u8>, String> {
    let envelope: EncryptedBackupEnvelope = serde_json::from_slice(contents)
        .map_err(|_| "Ce fichier n’est pas une sauvegarde chiffrée Simple Free.".to_string())?;
    if envelope.format != "simple-free-encrypted-backup"
        || envelope.version != ENCRYPTED_BACKUP_VERSION
        || envelope.kdf != "argon2id"
        || envelope.cipher != "aes-256-gcm"
    {
        return Err("Format ou version de sauvegarde chiffrée non pris en charge.".into());
    }
    let salt = STANDARD_NO_PAD
        .decode(envelope.salt)
        .map_err(|_| "Sel de sauvegarde invalide.".to_string())?;
    let nonce_bytes = STANDARD_NO_PAD
        .decode(envelope.nonce)
        .map_err(|_| "Nonce de sauvegarde invalide.".to_string())?;
    let ciphertext = STANDARD_NO_PAD
        .decode(envelope.ciphertext)
        .map_err(|_| "Contenu chiffré invalide.".to_string())?;
    let key = derive_backup_key(passphrase, &salt)?;
    let cipher = Aes256Gcm::new_from_slice(&key)
        .map_err(|_| "Initialisation du déchiffrement impossible.".to_string())?;
    let nonce = Nonce::try_from(nonce_bytes.as_slice())
        .map_err(|_| "Nonce de sauvegarde invalide.".to_string())?;
    cipher
        .decrypt(
            &nonce,
            Payload {
                msg: &ciphertext,
                aad: BACKUP_AAD,
            },
        )
        .map_err(|_| "Phrase secrète incorrecte ou sauvegarde altérée.".to_string())
}

async fn initialize_pool(pool: &SqlitePool) -> Result<(), String> {
    query::<Sqlite>(
        "create table if not exists app_state (
            id integer primary key check (id = 1),
            payload text not null,
            updated_at text not null
        )",
    )
    .execute(pool)
    .await
    .map_err(|error| format!("Initialisation de l'état local impossible : {error}"))?;
    query::<Sqlite>(
        "create table if not exists app_state_snapshots (
            id integer primary key autoincrement,
            payload text not null,
            created_at text not null,
            reason text not null
        )",
    )
    .execute(pool)
    .await
    .map_err(|error| format!("Initialisation des snapshots impossible : {error}"))?;
    Ok(())
}

fn validate_payload(payload: &str) -> Result<AppData, String> {
    serde_json::from_str(payload)
        .map_err(|error| format!("Le contenu de la sauvegarde est invalide : {error}"))
}

async fn write_state_to_pool(pool: &SqlitePool, payload: &str, reason: &str) -> Result<(), String> {
    validate_payload(payload)?;
    let mut transaction = pool
        .begin()
        .await
        .map_err(|error| format!("Transaction locale impossible : {error}"))?;
    let current = query_scalar::<Sqlite, String>("select payload from app_state where id = ?")
        .bind(CURRENT_STATE_ID)
        .fetch_optional(&mut *transaction)
        .await
        .map_err(|error| format!("Lecture de l'état courant impossible : {error}"))?;
    let now = Utc::now().to_rfc3339();
    if let Some(current) = current.filter(|current| current != payload) {
        query::<Sqlite>(
            "insert into app_state_snapshots (payload, created_at, reason) values (?, ?, ?)",
        )
        .bind(current)
        .bind(&now)
        .bind(reason)
        .execute(&mut *transaction)
        .await
        .map_err(|error| format!("Création du snapshot impossible : {error}"))?;
    }
    query::<Sqlite>(
        "insert into app_state (id, payload, updated_at) values (?, ?, ?)
         on conflict(id) do update set payload = excluded.payload, updated_at = excluded.updated_at",
    )
    .bind(CURRENT_STATE_ID)
    .bind(payload)
    .bind(&now)
    .execute(&mut *transaction)
    .await
    .map_err(|error| format!("Écriture de l'état local impossible : {error}"))?;
    query::<Sqlite>(
        "delete from app_state_snapshots
         where id not in (
            select id from app_state_snapshots order by id desc limit ?
         )",
    )
    .bind(SNAPSHOT_LIMIT)
    .execute(&mut *transaction)
    .await
    .map_err(|error| format!("Rotation des snapshots impossible : {error}"))?;
    transaction
        .commit()
        .await
        .map_err(|error| format!("Validation de la sauvegarde impossible : {error}"))
}

async fn write_state(app: &AppHandle, payload: &str, reason: &str) -> Result<(), String> {
    let pool = pool(app).await?;
    write_state_to_pool(&pool, payload, reason).await
}

#[tauri::command]
pub async fn load_app_state(app: AppHandle) -> Result<Option<String>, String> {
    let pool = pool(&app).await?;
    let payload = query_scalar::<Sqlite, String>("select payload from app_state where id = ?")
        .bind(CURRENT_STATE_ID)
        .fetch_optional(&pool)
        .await
        .map_err(|error| format!("Lecture des données locales impossible : {error}"))?;
    if let Some(payload) = &payload {
        validate_payload(payload)?;
    }
    Ok(payload)
}

#[tauri::command]
pub async fn save_app_state(app: AppHandle, payload: String) -> Result<(), String> {
    write_state(&app, &payload, "automatic").await
}

#[tauri::command]
pub async fn export_app_backup(
    app: AppHandle,
    payload: String,
    passphrase: String,
) -> Result<bool, String> {
    let data = validate_payload(&payload)?;
    let envelope = BackupEnvelope {
        format: "simple-free-backup".into(),
        schema_version: BACKUP_SCHEMA_VERSION,
        app_version: env!("CARGO_PKG_VERSION").into(),
        exported_at: Utc::now().to_rfc3339(),
        data,
    };
    let Some(path) = app
        .dialog()
        .file()
        .set_file_name(format!(
            "simple-free-backup-{}.sfbackup",
            Utc::now().format("%Y-%m-%d")
        ))
        .blocking_save_file()
    else {
        return Ok(false);
    };
    let path = path
        .into_path()
        .map_err(|error| format!("Chemin de sauvegarde invalide : {error}"))?;
    let plaintext = serde_json::to_vec_pretty(&envelope)
        .map_err(|error| format!("Création de la sauvegarde impossible : {error}"))?;
    let contents = encrypt_backup(&plaintext, &passphrase)?;
    write_private_file(&path, &contents)?;
    Ok(true)
}

#[tauri::command]
pub async fn import_app_backup(
    app: AppHandle,
    passphrase: String,
) -> Result<Option<String>, String> {
    let Some(path) = app.dialog().file().blocking_pick_file() else {
        return Ok(None);
    };
    let path = path
        .into_path()
        .map_err(|error| format!("Chemin de sauvegarde invalide : {error}"))?;
    let size = std::fs::metadata(&path)
        .map_err(|error| format!("Lecture des informations de sauvegarde impossible : {error}"))?
        .len();
    if size > MAX_BACKUP_BYTES {
        return Err("La sauvegarde dépasse la taille maximale autorisée.".into());
    }
    let contents = std::fs::read(path)
        .map_err(|error| format!("Lecture de la sauvegarde impossible : {error}"))?;
    let plaintext = match serde_json::from_slice::<EncryptedBackupEnvelope>(&contents) {
        Ok(_) => decrypt_backup(&contents, &passphrase)?,
        Err(_) => contents,
    };
    let data = match serde_json::from_slice::<BackupEnvelope>(&plaintext) {
        Ok(envelope)
            if envelope.format == "simple-free-backup"
                && envelope.schema_version <= BACKUP_SCHEMA_VERSION =>
        {
            envelope.data
        }
        Ok(_) => return Err("Format ou version de sauvegarde non pris en charge.".into()),
        Err(_) => {
            let payload = std::str::from_utf8(&plaintext)
                .map_err(|_| "Sauvegarde historique illisible.".to_string())?;
            validate_payload(payload)?
        }
    };
    let payload = serde_json::to_string(&data)
        .map_err(|error| format!("Lecture de la sauvegarde impossible : {error}"))?;
    write_state(&app, &payload, "before-import").await?;
    Ok(Some(payload))
}

#[tauri::command]
pub async fn list_app_snapshots(app: AppHandle) -> Result<String, String> {
    let pool = pool(&app).await?;
    let rows = query::<Sqlite>(
        "select id, created_at, reason from app_state_snapshots order by id desc limit ?",
    )
    .bind(SNAPSHOT_LIMIT)
    .fetch_all(&pool)
    .await
    .map_err(|error| format!("Lecture des snapshots impossible : {error}"))?;
    let snapshots = rows
        .into_iter()
        .map(|row| {
            Ok(SnapshotSummary {
                id: row.try_get("id")?,
                created_at: row.try_get("created_at")?,
                reason: row.try_get("reason")?,
            })
        })
        .collect::<Result<Vec<_>, sqlx_core::error::Error>>()
        .map_err(|error| format!("Lecture des snapshots impossible : {error}"))?;
    serde_json::to_string(&snapshots)
        .map_err(|error| format!("Sérialisation des snapshots impossible : {error}"))
}

#[tauri::command]
pub async fn restore_app_snapshot(app: AppHandle, id: i64) -> Result<String, String> {
    let pool = pool(&app).await?;
    let payload =
        query_scalar::<Sqlite, String>("select payload from app_state_snapshots where id = ?")
            .bind(id)
            .fetch_optional(&pool)
            .await
            .map_err(|error| format!("Lecture du snapshot impossible : {error}"))?
            .ok_or_else(|| "Snapshot introuvable.".to_string())?;
    validate_payload(&payload)?;
    write_state(&app, &payload, "before-restore").await?;
    Ok(payload)
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn test_pool() -> SqlitePool {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .expect("open in-memory database");
        initialize_pool(&pool).await.expect("initialize database");
        pool
    }

    #[test]
    fn backup_envelope_round_trips() {
        let envelope = BackupEnvelope {
            format: "simple-free-backup".into(),
            schema_version: BACKUP_SCHEMA_VERSION,
            app_version: "0.2.0".into(),
            exported_at: "2026-08-27T00:00:00Z".into(),
            data: AppData::empty(),
        };
        let json = serde_json::to_string(&envelope).expect("serialize backup");
        let restored: BackupEnvelope = serde_json::from_str(&json).expect("restore backup");
        assert_eq!(restored.schema_version, BACKUP_SCHEMA_VERSION);
        assert_eq!(restored.data, envelope.data);
    }

    #[test]
    fn encrypted_backup_round_trips_and_detects_tampering() {
        let plaintext = serde_json::to_vec(&AppData::empty()).expect("serialize state");
        let encrypted =
            encrypt_backup(&plaintext, "phrase-secrete-solide").expect("encrypt backup");
        let restored = decrypt_backup(&encrypted, "phrase-secrete-solide").expect("decrypt backup");
        assert_eq!(restored, plaintext);
        assert!(decrypt_backup(&encrypted, "phrase-secrete-fausse").is_err());

        let mut tampered: EncryptedBackupEnvelope =
            serde_json::from_slice(&encrypted).expect("parse envelope");
        tampered.ciphertext.push('A');
        let tampered = serde_json::to_vec(&tampered).expect("serialize tampered envelope");
        assert!(decrypt_backup(&tampered, "phrase-secrete-solide").is_err());
    }

    #[test]
    fn short_backup_passphrases_are_rejected() {
        assert!(encrypt_backup(b"payload", "trop-court").is_err());
    }

    #[test]
    fn invalid_payload_is_rejected() {
        assert!(validate_payload("{not-json}").is_err());
    }

    #[tokio::test]
    async fn state_write_is_atomic_and_snapshots_previous_value() {
        let pool = test_pool().await;
        let first = serde_json::to_string(&AppData::empty()).expect("serialize first state");
        let mut changed = AppData::empty();
        changed.profile.owner_name = "Geoffrey".into();
        let second = serde_json::to_string(&changed).expect("serialize second state");

        write_state_to_pool(&pool, &first, "automatic")
            .await
            .expect("write first state");
        write_state_to_pool(&pool, &second, "automatic")
            .await
            .expect("write second state");

        let current = query_scalar::<Sqlite, String>("select payload from app_state where id = 1")
            .fetch_one(&pool)
            .await
            .expect("read current state");
        let snapshot = query_scalar::<Sqlite, String>(
            "select payload from app_state_snapshots order by id desc limit 1",
        )
        .fetch_one(&pool)
        .await
        .expect("read snapshot");
        assert_eq!(current, second);
        assert_eq!(snapshot, first);
    }

    #[tokio::test]
    async fn rejected_payload_never_overwrites_current_state() {
        let pool = test_pool().await;
        let initial = serde_json::to_string(&AppData::empty()).expect("serialize initial state");
        write_state_to_pool(&pool, &initial, "automatic")
            .await
            .expect("write initial state");

        assert!(
            write_state_to_pool(&pool, "{not-json}", "before-import")
                .await
                .is_err()
        );
        let current = query_scalar::<Sqlite, String>("select payload from app_state where id = 1")
            .fetch_one(&pool)
            .await
            .expect("read current state");
        let snapshot_count =
            query_scalar::<Sqlite, i64>("select count(*) from app_state_snapshots")
                .fetch_one(&pool)
                .await
                .expect("count snapshots");
        assert_eq!(current, initial);
        assert_eq!(snapshot_count, 0);
    }
}
