//! nakama-core `multi` — the port of the oracle's `core_multi.go`
//! `MultiUpdate`: one atomic batch over account updates, storage writes,
//! storage deletes and wallet updates, in the oracle's order
//! (accounts → storage writes → storage deletes → wallets).
//!
//! The oracle gets its all-or-nothing isolation from one pgx transaction;
//! the in-memory editions reach the same guarantee by snapshot-and-rollback:
//! every account row and every storage row the batch touches is captured
//! before the first mutation, and restored in reverse if any part fails.
//! Wallets are already all-or-nothing inside `wallets_update`, and wallets
//! run last, so their failure only ever needs the snapshot restore.
//!
//! Divergences (house style: documented, not hidden):
//! - No storage-index update after the commit: this port's listings scan the
//!   backend (`StorageService::list` / `list_all`), so there is no separate
//!   index for `storageIndexWrite` / `storageIndex.Delete` to maintain.
//! - Writes and deletes run authoritative (server-side), exactly as the
//!   oracle's runtime-driven `MultiUpdate` passes `true`.

use nakama_auth::{AuthService, AuthError};
use nakama_protocol::{Account, AccountUpdateOp, StorageObject};
use nakama_storage::{
    StorageAck, StorageDeleteError, StorageOpDelete, StorageOpWrite, StorageService,
    StorageWriteError,
};

use crate::{CoreService, WalletError, WalletUpdate, WalletUpdateResult};

/// One `MultiUpdate` call: the oracle's argument list, grouped.
#[derive(Debug, Default)]
pub struct MultiUpdateRequest {
    pub account_updates: Vec<AccountUpdateOp>,
    pub storage_writes: Vec<StorageOpWrite>,
    pub storage_deletes: Vec<StorageOpDelete>,
    pub wallet_updates: Vec<WalletUpdate>,
    /// Write a ledger row per committed wallet update (the oracle's
    /// `updateLedger` flag).
    pub update_ledger: bool,
}

/// What a committed batch produced: one ack per storage write (in input
/// order, as the oracle's `acks[i]`) and one result per wallet update.
#[derive(Debug, Default)]
pub struct MultiUpdateResult {
    pub storage_acks: Vec<StorageAck>,
    pub wallet_results: Vec<WalletUpdateResult>,
}

#[derive(Debug)]
pub enum MultiError {
    /// Account update rejected (unknown user, invalid username).
    Account(AuthError),
    /// A storage write was rejected (version or permission).
    Storage(StorageWriteError),
    /// A storage delete was rejected (not found, version, permission).
    Delete(StorageDeleteError),
    /// A wallet update was rejected (negative balance aborts the batch).
    Wallet(WalletError),
}

impl std::fmt::Display for MultiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MultiError::Account(e) => write!(f, "account update rejected: {e}"),
            MultiError::Storage(StorageWriteError::VersionRejected) => {
                write!(f, "storage write rejected: version")
            }
            MultiError::Storage(StorageWriteError::PermissionRejected) => {
                write!(f, "storage write rejected: permission")
            }
            MultiError::Delete(StorageDeleteError::Rejected) => {
                write!(f, "storage delete rejected")
            }
            MultiError::Wallet(e) => write!(f, "wallet update rejected: {e}"),
        }
    }
}

impl std::error::Error for MultiError {}

/// The oracle's `MultiUpdate`: one batch, all-or-nothing. An empty batch
/// short-circuits before any work, as the oracle does before opening its
/// transaction.
pub fn multi_update(
    auth: &AuthService,
    storage: &StorageService,
    core: &CoreService,
    req: &MultiUpdateRequest,
) -> Result<MultiUpdateResult, MultiError> {
    if req.account_updates.is_empty()
        && req.storage_writes.is_empty()
        && req.storage_deletes.is_empty()
        && req.wallet_updates.is_empty()
    {
        return Ok(MultiUpdateResult::default());
    }

    // Rollback snapshots: the touched account rows and every storage row the
    // batch touches (deduped; the snapshot is the state *before* the batch).
    let mut account_snap: Vec<Account> = Vec::new();
    for u in &req.account_updates {
        if account_snap.iter().any(|a| a.user_id == u.user_id) {
            continue;
        }
        if let Ok(acc) = auth.get_user(&u.user_id) {
            account_snap.push(acc);
        }
    }
    let mut storage_snap: Vec<(String, String, String, Option<StorageObject>)> = Vec::new();
    for (owner, collection, key) in req
        .storage_writes
        .iter()
        .map(|w| (&w.owner_id, &w.collection, &w.key))
        .chain(
            req.storage_deletes
                .iter()
                .map(|d| (&d.owner_id, &d.collection, &d.key)),
        )
    {
        if storage_snap
            .iter()
            .any(|(o, c, k, _)| o == owner && c == collection && k == key)
        {
            continue;
        }
        storage_snap.push((
            owner.clone(),
            collection.clone(),
            key.clone(),
            storage.read(owner, collection, key),
        ));
    }

    let mut result = MultiUpdateResult::default();
    let outcome = (|| -> Result<(), MultiError> {
        // The oracle's order: accounts, storage writes, storage deletes, wallets.
        for u in &req.account_updates {
            auth.update_account(u).map_err(MultiError::Account)?;
        }
        if !req.storage_writes.is_empty() {
            result.storage_acks = storage
                .write_objects(&req.storage_writes, true)
                .map_err(MultiError::Storage)?;
        }
        if !req.storage_deletes.is_empty() {
            storage
                .delete_objects(&req.storage_deletes, true)
                .map_err(MultiError::Delete)?;
        }
        if !req.wallet_updates.is_empty() {
            result.wallet_results = core
                .wallets_update(&req.wallet_updates, req.update_ledger)
                .map_err(MultiError::Wallet)?;
        }
        Ok(())
    })();
    if outcome.is_err() {
        // Undo whatever committed, reverse of the snapshot order: a row that
        // existed before the batch goes back verbatim; a row the batch
        // created goes away.
        for (owner, collection, key, snap) in storage_snap.into_iter().rev() {
            match snap {
                Some(obj) => storage.restore_object(&owner, &obj),
                None => {
                    storage.delete(&owner, &collection, &key);
                }
            }
        }
        for acc in account_snap.into_iter().rev() {
            auth.restore_account(&acc);
        }
    }
    outcome?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nakama_auth::Provider;
    use std::collections::HashMap;

    fn wallet_op(user: &str, amount: i64) -> WalletUpdate {
        let mut changeset = HashMap::new();
        changeset.insert("coins".to_string(), amount);
        WalletUpdate {
            user_id: user.to_string(),
            changeset,
            metadata: None,
        }
    }

    fn write_op(owner: &str, collection: &str, key: &str, value: serde_json::Value) -> StorageOpWrite {
        StorageOpWrite {
            owner_id: owner.to_string(),
            collection: collection.to_string(),
            key: key.to_string(),
            value,
            version: String::new(),
            permission_read: None,
            permission_write: None,
        }
    }

    fn delete_op(owner: &str, collection: &str, key: &str, version: &str) -> StorageOpDelete {
        StorageOpDelete {
            owner_id: owner.to_string(),
            collection: collection.to_string(),
            key: key.to_string(),
            version: version.to_string(),
        }
    }

    #[test]
    fn empty_batch_is_a_noop() {
        let auth = AuthService::new();
        let storage = StorageService::new();
        let core = CoreService::new();
        let r = multi_update(&auth, &storage, &core, &MultiUpdateRequest::default()).unwrap();
        assert!(r.storage_acks.is_empty() && r.wallet_results.is_empty());
    }

    #[test]
    fn happy_path_commits_all_four_parts() {
        let auth = AuthService::new();
        let storage = StorageService::new();
        let core = CoreService::new();
        let session = auth.authenticate(Provider::Custom, "u1", None).unwrap();
        let user = session.user_id;
        // Pre-existing object the batch will delete.
        storage.write(&user, "inv", "old", serde_json::json!(1));

        let req = MultiUpdateRequest {
            account_updates: vec![AccountUpdateOp {
                user_id: user.clone(),
                username: String::new(),
                display_name: Some(Some("Raid Leader".to_string())),
                ..Default::default()
            }],
            storage_writes: vec![
                write_op(&user, "stash", "player", serde_json::json!({"slots": 10})),
                write_op(&user, "inv", "new", serde_json::json!(2)),
            ],
            storage_deletes: vec![delete_op(&user, "inv", "old", "")],
            wallet_updates: vec![wallet_op(&user, 5)],
            update_ledger: false,
        };
        let r = multi_update(&auth, &storage, &core, &req).unwrap();
        assert_eq!(r.storage_acks.len(), 2);
        assert_eq!(r.wallet_results.len(), 1);
        let acc = auth.get_user(&user).unwrap();
        assert_eq!(acc.display_name.as_deref(), Some("Raid Leader"));
        assert_eq!(
            storage.read(&user, "stash", "player").unwrap().value,
            serde_json::json!({"slots": 10})
        );
        assert!(storage.read(&user, "inv", "old").is_none());
        assert_eq!(core.wallet_of(&user).get("coins"), Some(&5));
    }

    #[test]
    fn wallet_negative_rolls_back_storage_and_accounts() {
        let auth = AuthService::new();
        let storage = StorageService::new();
        let core = CoreService::new();
        let session = auth.authenticate(Provider::Custom, "u1", None).unwrap();
        let user = session.user_id;
        core.wallet_update(&user, {
            let mut c = HashMap::new();
            c.insert("coins".to_string(), 10);
            c
        }, None, false)
        .unwrap();

        let req = MultiUpdateRequest {
            account_updates: vec![AccountUpdateOp {
                user_id: user.clone(),
                username: String::new(),
                location: Some(Some("Kola".to_string())),
                ..Default::default()
            }],
            storage_writes: vec![write_op(&user, "stash", "player", serde_json::json!(1))],
            storage_deletes: Vec::new(),
            wallet_updates: vec![wallet_op(&user, -50)],
            update_ledger: false,
        };
        let err = multi_update(&auth, &storage, &core, &req).unwrap_err();
        assert!(matches!(err, MultiError::Wallet(WalletError::Negative { .. })));
        // Everything the batch touched is back to its pre-batch state.
        assert!(storage.read(&user, "stash", "player").is_none());
        assert_eq!(auth.get_user(&user).unwrap().location, None);
        assert_eq!(core.wallet_of(&user).get("coins"), Some(&10));
    }

    #[test]
    fn occ_mismatch_rolls_back_the_whole_write_batch() {
        let auth = AuthService::new();
        let storage = StorageService::new();
        let core = CoreService::new();
        storage.write("u1", "c", "stale", serde_json::json!(1));
        let stale_version = storage.read("u1", "c", "stale").unwrap().version;
        let mut bad = write_op("u1", "c", "stale", serde_json::json!(2));
        bad.version = "not-the-current-version".to_string();
        let req = MultiUpdateRequest {
            account_updates: Vec::new(),
            storage_writes: vec![
                write_op("u1", "c", "would-have-won", serde_json::json!(9)),
                bad,
            ],
            storage_deletes: Vec::new(),
            wallet_updates: Vec::new(),
            update_ledger: false,
        };
        let err = multi_update(&auth, &storage, &core, &req).unwrap_err();
        assert!(matches!(
            err,
            MultiError::Storage(StorageWriteError::VersionRejected)
        ));
        // The op that would have succeeded before the rejected one is gone.
        assert!(storage.read("u1", "c", "would-have-won").is_none());
        assert_eq!(
            storage.read("u1", "c", "stale").unwrap().value,
            serde_json::json!(1)
        );
        assert_eq!(
            storage.read("u1", "c", "stale").unwrap().version,
            stale_version
        );
    }

    #[test]
    fn delete_rejection_rolls_back_writes() {
        let auth = AuthService::new();
        let storage = StorageService::new();
        let core = CoreService::new();
        storage.write("u1", "c", "keep", serde_json::json!(1));
        let req = MultiUpdateRequest {
            account_updates: Vec::new(),
            storage_writes: vec![write_op("u1", "c", "fresh", serde_json::json!(2))],
            storage_deletes: vec![delete_op("u1", "c", "keep", "wrong-version")],
            wallet_updates: Vec::new(),
            update_ledger: false,
        };
        let err = multi_update(&auth, &storage, &core, &req).unwrap_err();
        assert!(matches!(err, MultiError::Delete(StorageDeleteError::Rejected)));
        assert!(storage.read("u1", "c", "fresh").is_none());
        assert!(storage.read("u1", "c", "keep").is_some());
    }

    #[test]
    fn invalid_username_rejects_the_batch() {
        let auth = AuthService::new();
        let storage = StorageService::new();
        let core = CoreService::new();
        let session = auth.authenticate(Provider::Custom, "u1", None).unwrap();
        let user = session.user_id;
        let req = MultiUpdateRequest {
            account_updates: vec![AccountUpdateOp {
                user_id: user.clone(),
                username: "bad\nname".to_string(),
                ..Default::default()
            }],
            storage_writes: vec![write_op(&user, "c", "k", serde_json::json!(1))],
            storage_deletes: Vec::new(),
            wallet_updates: vec![wallet_op(&user, 1)],
            update_ledger: false,
        };
        let err = multi_update(&auth, &storage, &core, &req).unwrap_err();
        assert!(matches!(err, MultiError::Account(AuthError::InvalidUsername)));
        assert!(storage.read(&user, "c", "k").is_none());
        assert_eq!(core.wallet_of(&user).get("coins"), None);
        assert_eq!(auth.get_user(&user).unwrap().username, session.username);
    }

    #[test]
    fn unknown_account_rejects_the_batch() {
        let auth = AuthService::new();
        let storage = StorageService::new();
        let core = CoreService::new();
        let req = MultiUpdateRequest {
            account_updates: vec![AccountUpdateOp {
                user_id: "custom-ghost".to_string(),
                username: "named".to_string(),
                ..Default::default()
            }],
            storage_writes: Vec::new(),
            storage_deletes: Vec::new(),
            wallet_updates: Vec::new(),
            update_ledger: false,
        };
        let err = multi_update(&auth, &storage, &core, &req).unwrap_err();
        assert!(matches!(err, MultiError::Account(AuthError::AccountNotFound)));
    }

    #[test]
    fn ledger_rows_written_when_update_ledger_is_set() {
        let auth = AuthService::new();
        let storage = StorageService::new();
        let core = CoreService::new();
        let session = auth.authenticate(Provider::Custom, "u1", None).unwrap();
        let user = session.user_id;
        let req = MultiUpdateRequest {
            account_updates: Vec::new(),
            storage_writes: Vec::new(),
            storage_deletes: Vec::new(),
            wallet_updates: vec![wallet_op(&user, 7)],
            update_ledger: true,
        };
        let r = multi_update(&auth, &storage, &core, &req).unwrap();
        assert_eq!(r.wallet_results.len(), 1);
        let page = core.list_wallet_ledger(&user, None, None, None, None).unwrap();
        assert_eq!(page.entries.len(), 1);
        assert_eq!(page.entries[0].changeset.get("coins"), Some(&7));
    }
}