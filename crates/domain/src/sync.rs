/// Décision issue d'une comparaison à trois versions.
///
/// Les empreintes représentent l'état local, l'état distant et le dernier état
/// confirmé des deux côtés. Aucun secret de fournisseur ne fait partie de ce
/// contrat métier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncDecision {
    NoChange,
    UploadLocal,
    DownloadRemote,
    Conflict,
}

/// Prépare une synchronisation sans appliquer silencieusement un conflit.
///
/// `base_hash` vaut `None` au premier échange. Dans ce cas, deux états présents
/// et différents doivent être arbitrés par l'utilisateur.
pub fn plan_sync(
    local_hash: Option<&str>,
    remote_hash: Option<&str>,
    base_hash: Option<&str>,
) -> SyncDecision {
    if local_hash == remote_hash {
        return SyncDecision::NoChange;
    }

    match (local_hash, remote_hash, base_hash) {
        (Some(_), None, _) => SyncDecision::UploadLocal,
        (None, Some(_), _) => SyncDecision::DownloadRemote,
        (Some(local), Some(_), Some(base)) if local == base => SyncDecision::DownloadRemote,
        (Some(_), Some(remote), Some(base)) if remote == base => SyncDecision::UploadLocal,
        (Some(_), Some(_), _) => SyncDecision::Conflict,
        (None, None, _) => SyncDecision::NoChange,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uploads_a_local_first_workspace() {
        assert_eq!(
            plan_sync(Some("local-v1"), None, None),
            SyncDecision::UploadLocal
        );
    }

    #[test]
    fn downloads_when_only_the_remote_changed() {
        assert_eq!(
            plan_sync(Some("base"), Some("remote-v2"), Some("base")),
            SyncDecision::DownloadRemote
        );
    }

    #[test]
    fn preserves_an_explicit_conflict_for_user_resolution() {
        assert_eq!(
            plan_sync(Some("local-v2"), Some("remote-v2"), Some("base")),
            SyncDecision::Conflict
        );
    }
}
