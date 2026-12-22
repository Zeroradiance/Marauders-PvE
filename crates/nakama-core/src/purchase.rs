//! nakama-core `purchase` — the port of the oracle's `core_purchase.go`
//! store layer: the `purchase` table's semantics (`upsertPurchases` with its
//! transaction-id uniqueness and other-store conflict rule), `StorePurchases`
//! (runtime store-without-validation, all input validation up front so an
//! invalid batch stores nothing), `GetPurchaseByTransactionId`,
//! `ListPurchases` (cursor paging over (purchase_time, user_id,
//! transaction_id) with after/before/store filters), and the unified
//! `ValidatePurchase` dispatch over the IAP provider registry.
//!
//! The per-store legacy validators (`ValidatePurchasesApple`,
//! `ValidatePurchaseGoogle`, …) talk to Apple/Google/Huawei/Facebook/Samsung
//! over HTTPS with store credentials. This port's offline/self-hosted stance
//! (the same precedent as `nakama-auth`'s Steam port): provider validation
//! runs in offline-trust mode — the client-presented purchase list is parsed
//! and stored — and real store verification stays a parked item (it needs
//! store credentials and outbound network; the game's PC build shows no IAP
//! endpoints in its string table).
//!
//! Divergences (house style: documented, not hidden):
//! - `create_time`/`update_time` are monotonic sequence numbers (the oracle's
//!   `now()` timestamptz), so `seen_before` (`update > create`) is exact even
//!   within one millisecond.
//! - Cursors are base64url(JSON) (the oracle's gob), same transport as the
//!   wallet ledger.
//! - Paging boundaries follow the wallet's clean uniform rule: `next` exists
//!   iff rows older than the page's oldest do, `prev` iff rows newer than the
//!   page's newest do (the oracle's overflow-row scan produces the same
//!   existence conditions).
//! - `purchase_time`/`refund_time` are unix seconds as the runtime inputs
//!   carry them (the oracle's `time.Time`).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

use crate::wallet::{b64url_decode, b64url_encode};

// The oracle's `api.StoreProvider` enum (nakama-common api.proto).
pub const STORE_APPLE: i32 = 0;
pub const STORE_GOOGLE: i32 = 1;
pub const STORE_HUAWEI: i32 = 2;
pub const STORE_FACEBOOK_INSTANT: i32 = 3;
pub const STORE_SAMSUNG: i32 = 4;

/// The built-in store names, as `api.StoreProvider_name` reports them.
pub fn store_provider_name(code: i32) -> Option<&'static str> {
    match code {
        STORE_APPLE => Some("APPLE_APP_STORE"),
        STORE_GOOGLE => Some("GOOGLE_PLAY_STORE"),
        STORE_HUAWEI => Some("HUAWEI_APP_GALLERY"),
        STORE_FACEBOOK_INSTANT => Some("FACEBOOK_INSTANT_STORE"),
        STORE_SAMSUNG => Some("SAMSUNG_GALAXY_STORE"),
        _ => None,
    }
}

/// The oracle's `api.StoreEnvironment` enum.
pub fn store_environment_name(env: i32) -> Option<&'static str> {
    match env {
        0 => Some("UNKNOWN"),
        1 => Some("SANDBOX"),
        2 => Some("PRODUCTION"),
        _ => None,
    }
}

/// The oracle's `RuntimeIAPProviderRegistry`: module-registered providers
/// (name + 16-bit store code), with the oracle's name regex, reserved names,
/// built-in-code clash and duplicate rules.
#[derive(Default)]
pub struct IapProviderRegistry {
    by_name: HashMap<String, IapProvider>,
    by_code: HashMap<i32, String>,
}

#[derive(Debug, Clone)]
pub struct IapProvider {
    pub name: String,
    pub code: i32,
}

impl IapProviderRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, name: &str, code: i32) -> Result<(), String> {
        if name.is_empty()
            || name.len() > 128
            || !name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            return Err(format!(
                "expects provider name to be valid, must be 1-128 bytes and contain only [a-zA-Z0-9_-]: {name}"
            ));
        }
        if matches!(
            name,
            "apple" | "google" | "huawei" | "facebookinstant" | "samsung"
        ) {
            return Err(format!("IAP provider name is reserved: {name}"));
        }
        if !(i16::MIN as i32..=i16::MAX as i32).contains(&code) {
            return Err(format!("IAP provider code must fit in 16 bits: {name} has {code}"));
        }
        if store_provider_name(code).is_some() {
            return Err(format!(
                "IAP provider code {code} is used by a built-in store: {name}"
            ));
        }
        if self.by_name.contains_key(name) {
            return Err(format!("IAP provider already registered: {name}"));
        }
        if let Some(other) = self.by_code.get(&code) {
            return Err(format!("IAP provider code {code} is already used by {other}"));
        }
        self.by_code.insert(code, name.to_string());
        self.by_name.insert(
            name.to_string(),
            IapProvider {
                name: name.to_string(),
                code,
            },
        );
        Ok(())
    }

    /// The oracle's `Get` lowercases the name.
    pub fn get(&self, name: &str) -> Option<&IapProvider> {
        self.by_name.get(&name.to_lowercase())
    }

    pub fn get_name(&self, code: i32) -> Option<&str> {
        self.by_code.get(&code).map(|s| s.as_str())
    }

    pub fn names(&self) -> Vec<&str> {
        let mut names: Vec<&str> = self.by_name.keys().map(|s| s.as_str()).collect();
        names.sort_unstable();
        names
    }
}

/// The oracle's `RuntimeIAPProviderRegistry` is a module-level global shared
/// by the purchase and subscription dispatches; this handle wraps the pure
/// registry with interior mutability so one instance can be shared between
/// the two stores (`Arc<IapRegistryHandle>`).
#[derive(Default)]
pub struct IapRegistryHandle {
    inner: Mutex<IapProviderRegistry>,
}

impl IapRegistryHandle {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&self, name: &str, code: i32) -> Result<(), String> {
        self.inner.lock().unwrap().register(name, code)
    }

    pub fn get(&self, name: &str) -> Option<IapProvider> {
        self.inner.lock().unwrap().get(name).cloned()
    }

    pub fn get_name(&self, code: i32) -> Option<String> {
        self.inner.lock().unwrap().get_name(code).map(|s| s.to_string())
    }

    pub fn names(&self) -> Vec<String> {
        self.inner.lock().unwrap().names().into_iter().map(String::from).collect()
    }
}

/// One runtime store input (`runtime.PurchaseStoreInput`).
#[derive(Debug, Clone, Default)]
pub struct PurchaseStoreInput {
    pub user_id: String,
    pub transaction_id: String,
    pub product_id: String,
    pub store: i32,
    /// Unix seconds, as the runtime inputs carry them; 0 = "not set" (invalid).
    pub purchase_time: i64,
    /// Unix seconds; 0 = no refund.
    pub refund_time: i64,
    pub environment: i32,
}

/// The stored `purchase` row after an upsert.
#[derive(Debug, Clone)]
pub struct StoredPurchase {
    pub user_id: String,
    pub store: i32,
    pub transaction_id: String,
    pub product_id: String,
    pub raw_response: String,
    pub purchase_time: i64,
    /// Monotonic sequence number (the oracle's create_time timestamptz).
    pub create_time: u64,
    /// Monotonic sequence number (the oracle's update_time timestamptz).
    pub update_time: u64,
    pub refund_time: i64,
    pub environment: i32,
}

/// The oracle's `api.ValidatedPurchase`, as this port reports it.
#[derive(Debug, Clone, Serialize)]
pub struct ValidatedPurchase {
    pub user_id: String,
    pub product_id: String,
    pub transaction_id: String,
    pub store: i32,
    /// Registered provider name for the store code, empty for built-ins
    /// without a registered provider (as the oracle's `registry.GetName`).
    pub provider: String,
    pub purchase_time: i64,
    pub provider_response: String,
    pub environment: i32,
    /// Unix seconds; 0 = no refund.
    pub refund_time: i64,
    /// None when the transaction id is owned by another store (not stored).
    pub create_time: Option<u64>,
    pub update_time: Option<u64>,
    pub seen_before: bool,
}

/// The oracle's `api.PurchaseList`.
#[derive(Debug, Default)]
pub struct PurchaseList {
    pub purchases: Vec<ValidatedPurchase>,
    pub next_cursor: Option<String>,
    pub prev_cursor: Option<String>,
}

#[derive(Debug)]
pub enum PurchaseError {
    /// A `StorePurchases`/`ValidatePurchase` input failed validation
    /// (the oracle's InvalidArgument messages).
    InvalidInput(String),
    /// The cursor is undecodable, or its filters changed since it was issued.
    InvalidCursor,
    /// `ValidatePurchase` with an unregistered provider name.
    ProviderNotFound(String),
    /// The provider returned no purchases (FailedPrecondition, as the oracle).
    NoPurchases,
    /// A provider purchase without a transaction id (FailedPrecondition).
    MissingTransactionId,
}

impl std::fmt::Display for PurchaseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PurchaseError::InvalidInput(m) => write!(f, "{m}"),
            PurchaseError::InvalidCursor => write!(f, "invalid purchases list cursor"),
            PurchaseError::ProviderNotFound(n) => write!(f, "IAP provider not found: {n}"),
            PurchaseError::NoPurchases => write!(f, "invalid receipt: no purchases found"),
            PurchaseError::MissingTransactionId => {
                write!(f, "invalid receipt: transaction id is required")
            }
        }
    }
}

impl std::error::Error for PurchaseError {}

#[derive(Serialize, Deserialize)]
struct PurchasesCursor {
    transaction_id: String,
    purchase_time: i64,
    user_id: String,
    is_next: bool,
    after: i64,
    before: i64,
    /// The store filter as the oracle's cursor string it is (empty = none).
    store: String,
}

#[derive(Default)]
struct PurchaseState {
    by_tx: HashMap<String, StoredPurchase>,
    seq: u64,
}

/// The purchase store: one transaction-id-keyed table plus the provider
/// registry, over the oracle's `purchase`-table semantics.
pub struct PurchaseStore {
    state: Mutex<PurchaseState>,
    registry: Arc<IapRegistryHandle>,
}

impl PurchaseStore {
    pub fn new() -> Self {
        Self::with_registry(Arc::new(IapRegistryHandle::new()))
    }

    /// Share a provider registry with the subscription store (the oracle's
    /// registry is one module-level global).
    pub fn with_registry(registry: Arc<IapRegistryHandle>) -> Self {
        Self { state: Mutex::new(PurchaseState::default()), registry }
    }

    pub fn registry(&self) -> Arc<IapRegistryHandle> {
        self.registry.clone()
    }

    /// Register a provider (boot-time wiring).
    pub fn register_provider(&self, name: &str, code: i32) -> Result<(), String> {
        self.registry.register(name, code)
    }

    /// Registered provider names (console listing, as `registry.Names`).
    pub fn provider_names(&self) -> Vec<String> {
        self.registry.names()
    }

    fn validate_input(
        registry: &IapRegistryHandle,
        item: &PurchaseStoreInput,
        index: usize,
        seen: &mut std::collections::HashSet<String>,
    ) -> Result<(), PurchaseError> {
        if item.user_id.is_empty() {
            return Err(PurchaseError::InvalidInput(format!(
                "purchase {index}: expects user ID to be a valid identifier"
            )));
        }
        if item.transaction_id.is_empty() {
            return Err(PurchaseError::InvalidInput(format!(
                "purchase {index}: expects a transaction ID"
            )));
        }
        if !seen.insert(item.transaction_id.clone()) {
            return Err(PurchaseError::InvalidInput(format!(
                "purchase {index}: expects unique transaction IDs, duplicate: {}",
                item.transaction_id
            )));
        }
        if item.product_id.is_empty() {
            return Err(PurchaseError::InvalidInput(format!(
                "purchase {index}: expects a product ID"
            )));
        }
        if store_provider_name(item.store).is_none() && registry.get_name(item.store).is_none() {
            return Err(PurchaseError::InvalidInput(format!(
                "purchase {index}: expects store to be a built-in store or the code of a registered IAP provider: {}",
                item.store
            )));
        }
        if item.purchase_time == 0 {
            return Err(PurchaseError::InvalidInput(format!(
                "purchase {index}: expects a purchase time"
            )));
        }
        if store_environment_name(item.environment).is_none() {
            return Err(PurchaseError::InvalidInput(format!(
                "purchase {index}: expects a valid environment: {}",
                item.environment
            )));
        }
        Ok(())
    }

    fn validated_from_row(
        registry: &IapRegistryHandle,
        row: &StoredPurchase,
    ) -> ValidatedPurchase {
        ValidatedPurchase {
            user_id: row.user_id.clone(),
            product_id: row.product_id.clone(),
            transaction_id: row.transaction_id.clone(),
            store: row.store,
            provider: registry.get_name(row.store).unwrap_or_default(),
            purchase_time: row.purchase_time,
            provider_response: row.raw_response.clone(),
            environment: row.environment,
            refund_time: row.refund_time,
            create_time: Some(row.create_time),
            update_time: Some(row.update_time),
            seen_before: row.update_time > row.create_time,
        }
    }

    /// The oracle's `StorePurchases`: store without validating. All input
    /// validation happens up front, so an invalid batch stores nothing.
    /// Returns the purchases in input order.
    pub fn store_purchases(
        &self,
        ins: &[PurchaseStoreInput],
    ) -> Result<Vec<ValidatedPurchase>, PurchaseError> {
        if ins.is_empty() {
            return Err(PurchaseError::InvalidInput(
                "expects at least one purchase".to_string(),
            ));
        }
        let mut st = self.state.lock().unwrap();
        let mut seen = std::collections::HashSet::new();
        for (i, item) in ins.iter().enumerate() {
            Self::validate_input(&self.registry, item, i, &mut seen)?;
        }
        // The oracle upserts then reports; a conflict row reports seen_before
        // without create/update times.
        let mut stored: Vec<Option<StoredPurchase>> = Vec::with_capacity(ins.len());
        for item in ins.iter() {
            st.seq += 1;
            let seq = st.seq;
            match st.by_tx.get(&item.transaction_id) {
                None => {
                    let row = StoredPurchase {
                        user_id: item.user_id.clone(),
                        store: item.store,
                        transaction_id: item.transaction_id.clone(),
                        product_id: item.product_id.clone(),
                        raw_response: "{}".to_string(),
                        purchase_time: item.purchase_time,
                        create_time: seq,
                        update_time: seq,
                        refund_time: item.refund_time,
                        environment: item.environment,
                    };
                    st.by_tx.insert(item.transaction_id.clone(), row.clone());
                    stored.push(Some(row));
                }
                Some(existing) => {
                    if existing.store != item.store {
                        stored.push(None);
                        continue;
                    }
                    let row = st.by_tx.get_mut(&item.transaction_id).expect("checked");
                    row.refund_time = item.refund_time;
                    row.update_time = seq;
                    stored.push(Some(row.clone()));
                }
            }
        }
        let mut out = Vec::with_capacity(ins.len());
        for (i, item) in ins.iter().enumerate() {
            match &stored[i] {
                Some(row) => out.push(Self::validated_from_row(&self.registry, row)),
                None => {
                    // Transaction owned by another store: not stored.
                    out.push(ValidatedPurchase {
                        user_id: item.user_id.clone(),
                        product_id: item.product_id.clone(),
                        transaction_id: item.transaction_id.clone(),
                        store: item.store,
                        provider: self.registry.get_name(item.store).unwrap_or_default(),
                        purchase_time: item.purchase_time,
                        provider_response: String::new(),
                        environment: item.environment,
                        refund_time: item.refund_time,
                        create_time: None,
                        update_time: None,
                        seen_before: true,
                    });
                }
            }
        }
        Ok(out)
    }

    /// The oracle's `GetPurchaseByTransactionId`: nil when not found.
    pub fn get_purchase_by_transaction_id(
        &self,
        transaction_id: &str,
    ) -> Option<ValidatedPurchase> {
        let st = self.state.lock().unwrap();
        st.by_tx
            .get(transaction_id)
            .map(|row| Self::validated_from_row(&self.registry, row))
    }

    /// The oracle's `ListPurchases`: newest-first pages with opaque cursors
    /// over (purchase_time, user_id, transaction_id), `after`/`before` as
    /// inclusive unix-second bounds, store filter, default limit 100.
    pub fn list_purchases(
        &self,
        user: Option<&str>,
        limit: Option<usize>,
        cursor: Option<&str>,
        after: Option<i64>,
        before: Option<i64>,
        store_filter: Option<i32>,
    ) -> Result<PurchaseList, PurchaseError> {
        let store_str = store_filter.map(|s| s.to_string()).unwrap_or_default();
        let cur: Option<PurchasesCursor> = match cursor {
            None => None,
            Some(c) => {
                let raw = b64url_decode(c).ok_or(PurchaseError::InvalidCursor)?;
                let parsed: PurchasesCursor =
                    serde_json::from_slice(&raw).map_err(|_| PurchaseError::InvalidCursor)?;
                if let Some(u) = user {
                    if !u.is_empty() && u != parsed.user_id {
                        return Err(PurchaseError::InvalidCursor);
                    }
                }
                if parsed.after != after.unwrap_or(0) || parsed.before != before.unwrap_or(0) {
                    return Err(PurchaseError::InvalidCursor);
                }
                if parsed.store != store_str {
                    return Err(PurchaseError::InvalidCursor);
                }
                Some(parsed)
            }
        };

        let st = self.state.lock().unwrap();
        let mut all: Vec<&StoredPurchase> = st
            .by_tx
            .values()
            .filter(|row| user.is_none_or(|u| u.is_empty() || row.user_id == u))
            .filter(|row| after.is_none_or(|a| row.purchase_time >= a))
            .filter(|row| before.is_none_or(|b| row.purchase_time <= b))
            .filter(|row| store_filter.is_none_or(|s| row.store == s))
            .collect();
        // Newest first: (purchase_time, user_id, transaction_id) descending.
        all.sort_by(|a, b| {
            b.purchase_time
                .cmp(&a.purchase_time)
                .then_with(|| b.user_id.cmp(&a.user_id))
                .then_with(|| b.transaction_id.cmp(&a.transaction_id))
        });
        // The window this pass sees, kept newest-first: everything for a
        // first page, strictly older than an `is_next` cursor, strictly
        // newer than an `is_prev` cursor.
        let mut window: Vec<&StoredPurchase> = match &cur {
            None => all.to_vec(),
            Some(c) if c.is_next => all
                .iter()
                .copied()
                .filter(|row| {
                    (row.purchase_time, row.user_id.as_str(), row.transaction_id.as_str())
                        < (
                            c.purchase_time,
                            c.user_id.as_str(),
                            c.transaction_id.as_str(),
                        )
                })
                .collect(),
            Some(c) => all
                .iter()
                .copied()
                .filter(|row| {
                    (row.purchase_time, row.user_id.as_str(), row.transaction_id.as_str())
                        > (
                            c.purchase_time,
                            c.user_id.as_str(),
                            c.transaction_id.as_str(),
                        )
                })
                .collect(),
        };
        let take = limit.unwrap_or(100);
        // The row at `take` (if any) is the next page's cursor source — the
        // oracle's overflow row; it is not part of this page.
        let overflow_row = window.get(take).copied();
        window.truncate(take);

        let purchases: Vec<ValidatedPurchase> = window
            .iter()
            .map(|row| Self::validated_from_row(&self.registry, row))
            .collect();
        let next = overflow_row.map(|row| {
            encode_cursor(&PurchasesCursor {
                transaction_id: row.transaction_id.clone(),
                purchase_time: row.purchase_time,
                user_id: row.user_id.clone(),
                is_next: true,
                after: after.unwrap_or(0),
                before: before.unwrap_or(0),
                store: store_str.clone(),
            })
        });
        // Boundaries, one uniform rule each direction (the wallet's): `next`
        // exists iff rows older than the page's oldest do (the overflow row
        // counts), `prev` iff rows newer than the page's newest do.
        let prev = window.first().and_then(|newest| {
            all.iter()
                .any(|row| {
                    (row.purchase_time, row.user_id.as_str(), row.transaction_id.as_str())
                        > (
                            newest.purchase_time,
                            newest.user_id.as_str(),
                            newest.transaction_id.as_str(),
                        )
                })
                .then(|| {
                    encode_cursor(&PurchasesCursor {
                        transaction_id: newest.transaction_id.clone(),
                        purchase_time: newest.purchase_time,
                        user_id: newest.user_id.clone(),
                        is_next: false,
                        after: after.unwrap_or(0),
                        before: before.unwrap_or(0),
                        store: store_str.clone(),
                    })
                })
        });
        Ok(PurchaseList {
            purchases,
            next_cursor: next,
            prev_cursor: prev,
        })
    }

    /// The oracle's `ValidatePurchase`: dispatch to a registered provider,
    /// dedupe by transaction id, require transaction ids, persist via upsert
    /// and merge the stored state back into the report.
    pub fn validate_purchase(
        &self,
        provider_name: &str,
        user_id: &str,
        payload: &serde_json::Value,
        persist: bool,
    ) -> Result<Vec<ValidatedPurchase>, PurchaseError> {
        let provider = self
            .registry
            .get(provider_name)
            .ok_or_else(|| PurchaseError::ProviderNotFound(provider_name.to_string()))?;
        let mut st = self.state.lock().unwrap();
        // Offline-trust provider validation (see the module header): the
        // payload carries the purchase list the client presents.
        let parsed: Vec<PurchaseStoreInput> = match payload.get("purchases") {
            Some(serde_json::Value::Array(list)) => list
                .iter()
                .map(|p| PurchaseStoreInput {
                    user_id: user_id.to_string(),
                    transaction_id: p
                        .get("transaction_id")
                        .and_then(|v| v.as_str())
                        .unwrap_or_default()
                        .to_string(),
                    product_id: p
                        .get("product_id")
                        .and_then(|v| v.as_str())
                        .unwrap_or_default()
                        .to_string(),
                    store: provider.code,
                    purchase_time: p.get("purchase_time").and_then(|v| v.as_i64()).unwrap_or(0),
                    refund_time: p.get("refund_time").and_then(|v| v.as_i64()).unwrap_or(0),
                    environment: p
                        .get("environment")
                        .and_then(|v| v.as_i64())
                        .unwrap_or(0) as i32,
                })
                .collect(),
            _ => Vec::new(),
        };
        if parsed.is_empty() {
            return Err(PurchaseError::NoPurchases);
        }
        let mut seen = std::collections::HashSet::new();
        let mut deduped: Vec<PurchaseStoreInput> = Vec::new();
        for item in &parsed {
            if item.transaction_id.is_empty() {
                return Err(PurchaseError::MissingTransactionId);
            }
            if seen.insert(item.transaction_id.clone()) {
                deduped.push(item.clone());
            }
        }
        let mut out: Vec<ValidatedPurchase> = Vec::with_capacity(deduped.len());
        for item in &deduped {
            out.push(ValidatedPurchase {
                user_id: user_id.to_string(),
                product_id: item.product_id.clone(),
                transaction_id: item.transaction_id.clone(),
                store: provider.code,
                provider: provider.name.clone(),
                purchase_time: item.purchase_time,
                provider_response: String::new(),
                environment: item.environment,
                refund_time: item.refund_time,
                create_time: None,
                update_time: None,
                seen_before: false,
            });
        }
        if !persist {
            return Ok(out);
        }
        // Upsert and merge the stored state, as the oracle does.
        let mut stored: Vec<Option<StoredPurchase>> = Vec::with_capacity(deduped.len());
        for item in &deduped {
            st.seq += 1;
            let seq = st.seq;
            match st.by_tx.get(&item.transaction_id) {
                None => {
                    let row = StoredPurchase {
                        user_id: user_id.to_string(),
                        store: provider.code,
                        transaction_id: item.transaction_id.clone(),
                        product_id: item.product_id.clone(),
                        raw_response: "{}".to_string(),
                        purchase_time: item.purchase_time,
                        create_time: seq,
                        update_time: seq,
                        refund_time: item.refund_time,
                        environment: item.environment,
                    };
                    st.by_tx.insert(item.transaction_id.clone(), row.clone());
                    stored.push(Some(row));
                }
                Some(existing) if existing.store == provider.code => {
                    let row = st.by_tx.get_mut(&item.transaction_id).expect("checked");
                    row.refund_time = item.refund_time;
                    row.update_time = seq;
                    stored.push(Some(row.clone()));
                }
                Some(_) => stored.push(None),
            }
        }
        for (i, v) in out.iter_mut().enumerate() {
            match &stored[i] {
                Some(row) => {
                    v.product_id = row.product_id.clone();
                    v.purchase_time = row.purchase_time;
                    v.environment = row.environment;
                    v.provider_response = row.raw_response.clone();
                    v.refund_time = row.refund_time;
                    v.create_time = Some(row.create_time);
                    v.update_time = Some(row.update_time);
                    v.seen_before = row.update_time > row.create_time;
                }
                None => {
                    // Another store owns the transaction id: not stored.
                    v.seen_before = true;
                    v.create_time = None;
                    v.update_time = None;
                }
            }
        }
        Ok(out)
    }
}

impl Default for PurchaseStore {
    fn default() -> Self {
        Self::new()
    }
}

fn encode_cursor(c: &PurchasesCursor) -> String {
    b64url_encode(&serde_json::to_vec(c).expect("cursor serializes"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(tx: &str) -> PurchaseStoreInput {
        PurchaseStoreInput {
            user_id: "user-1".to_string(),
            transaction_id: tx.to_string(),
            product_id: "gems_100".to_string(),
            store: STORE_GOOGLE,
            purchase_time: 1700000000,
            refund_time: 0,
            environment: 1,
        }
    }

    #[test]
    fn new_purchase_echoes_input_with_default_raw_response() {
        let s = PurchaseStore::new();
        let p = s.store_purchases(&[input("tx-1")]).unwrap();
        assert_eq!(p.len(), 1);
        assert!(!p[0].seen_before);
        assert_eq!(p[0].user_id, "user-1");
        assert_eq!(p[0].transaction_id, "tx-1");
        assert_eq!(p[0].product_id, "gems_100");
        assert_eq!(p[0].store, STORE_GOOGLE);
        assert_eq!(p[0].environment, 1);
        assert_eq!(p[0].purchase_time, 1700000000);
        assert_eq!(p[0].refund_time, 0);
        assert!(p[0].create_time.is_some() && p[0].update_time.is_some());
        let stored = s.get_purchase_by_transaction_id("tx-1").unwrap();
        assert_eq!(stored.provider_response, "{}");
    }

    #[test]
    fn seen_before_returns_the_stored_purchase() {
        let s = PurchaseStore::new();
        s.store_purchases(&[input("tx-1")]).unwrap();
        let mut again = input("tx-1");
        again.product_id = "gems_9999".to_string();
        again.refund_time = 1700003600;
        let p = s.store_purchases(&[again.clone()]).unwrap();
        assert!(p[0].seen_before);
        assert_eq!(p[0].product_id, "gems_100");
        assert_eq!(p[0].refund_time, 1700003600);
    }

    #[test]
    fn registered_provider_name_is_reported() {
        let s = PurchaseStore::new();
        s.register_provider("custom", 1001).unwrap();
        let mut item = input("tx-1");
        item.store = 1001;
        let p = s.store_purchases(&[item]).unwrap();
        assert_eq!(p[0].provider, "custom");
        assert_eq!(p[0].provider_response, "{}");
    }

    #[test]
    fn transaction_owned_by_another_store_is_not_stored() {
        let s = PurchaseStore::new();
        s.store_purchases(&[input("tx-1")]).unwrap();
        let mut other = input("tx-1");
        other.store = STORE_APPLE;
        let p = s.store_purchases(&[other]).unwrap();
        assert!(p[0].seen_before);
        assert!(p[0].create_time.is_none());
        let stored = s.get_purchase_by_transaction_id("tx-1").unwrap();
        assert_eq!(stored.store, STORE_GOOGLE);
    }

    #[test]
    fn invalid_inputs_are_rejected() {
        let s = PurchaseStore::new();
        type InputMutator = (&'static str, Box<dyn Fn(&mut PurchaseStoreInput)>);
        let mutations: Vec<InputMutator> = vec![
            ("user ID", Box::new(|i| i.user_id = String::new())),
            ("transaction ID", Box::new(|i| i.transaction_id = String::new())),
            ("product ID", Box::new(|i| i.product_id = String::new())),
            ("store", Box::new(|i| i.store = 1002)),
            ("purchase time", Box::new(|i| i.purchase_time = 0)),
            ("environment", Box::new(|i| i.environment = 42)),
        ];
        for (name, mutate) in mutations {
            let mut item = input("tx-1");
            mutate(&mut item);
            assert!(
                s.store_purchases(&[item]).is_err(),
                "expected invalid {name} to be rejected"
            );
        }
    }

    #[test]
    fn invalid_batch_stores_nothing() {
        let s = PurchaseStore::new();
        let mut bad = input("tx-bad");
        bad.product_id = String::new();
        assert!(s.store_purchases(&[input("tx-ok"), bad]).is_err());
        assert!(s.get_purchase_by_transaction_id("tx-ok").is_none());
    }

    #[test]
    fn duplicate_transaction_ids_rejected() {
        let s = PurchaseStore::new();
        assert!(s.store_purchases(&[input("tx-1"), input("tx-1")]).is_err());
    }

    #[test]
    fn empty_batch_rejected() {
        let s = PurchaseStore::new();
        assert!(s.store_purchases(&[]).is_err());
    }

    #[test]
    fn batch_keeps_input_order_with_mixed_states() {
        let s = PurchaseStore::new();
        let existing = input("tx-existing");
        s.store_purchases(std::slice::from_ref(&existing)).unwrap();
        let other = input("tx-other");
        s.store_purchases(std::slice::from_ref(&other)).unwrap();
        let fresh = input("tx-fresh");
        let mut again = existing.clone();
        again.product_id = "gems_9999".to_string();
        let mut conflict = other.clone();
        conflict.store = STORE_APPLE;
        let mut custom = input("tx-custom");
        custom.store = 1001;
        s.register_provider("custom", 1001).unwrap();
        let p = s
            .store_purchases(&[fresh, again, conflict, custom])
            .unwrap();
        assert_eq!(p.len(), 4);
        assert_eq!(p[0].transaction_id, "tx-fresh");
        assert!(!p[0].seen_before);
        assert_eq!(p[1].transaction_id, "tx-existing");
        assert!(p[1].seen_before);
        assert_eq!(p[1].product_id, "gems_100");
        assert_eq!(p[2].transaction_id, "tx-other");
        assert!(p[2].seen_before);
        assert!(p[2].create_time.is_none());
        assert_eq!(p[3].transaction_id, "tx-custom");
        assert!(!p[3].seen_before);
        assert_eq!(p[3].provider, "custom");
    }

    #[test]
    fn registry_rules() {
        let mut r = IapProviderRegistry::new();
        assert!(r.register("bad name", 1001).is_err());
        assert!(r.register("apple", 1001).is_err());
        assert!(r.register("ok_name-1", STORE_GOOGLE).is_err());
        assert!(r.register("ok_name-1", 40000).is_err());
        assert!(r.register("ok_name-1", 1001).is_ok());
        assert!(r.register("other", 1001).is_err());
        assert!(r.register("other", 1002).is_ok());
        assert_eq!(r.get("OK_NAME-1").unwrap().code, 1001);
        assert_eq!(r.get_name(1001).unwrap(), "ok_name-1");
        assert_eq!(r.names(), vec!["ok_name-1", "other"]);
    }

    #[test]
    fn list_pages_newest_first_with_cursors_and_filters() {
        let s = PurchaseStore::new();
        for i in 0..5 {
            let mut item = input(&format!("tx-{i}"));
            item.purchase_time = 1700000000 + i;
            s.store_purchases(&[item]).unwrap();
        }
        let p1 = s.list_purchases(None, Some(2), None, None, None, None).unwrap();
        assert_eq!(p1.purchases.len(), 2);
        assert_eq!(p1.purchases[0].purchase_time, 1700000004);
        assert!(p1.next_cursor.is_some());
        let p2 = s
            .list_purchases(None, Some(2), p1.next_cursor.as_deref(), None, None, None)
            .unwrap();
        // The next cursor points at p1's overflow row, so p2 starts strictly
        // below it (the oracle's walk drops the overflow row from both pages).
        assert_eq!(p2.purchases[0].purchase_time, 1700000001);
        assert!(p2.prev_cursor.is_some());
        let back = s
            .list_purchases(None, Some(2), p2.prev_cursor.as_deref(), None, None, None)
            .unwrap();
        assert_eq!(back.purchases[0].purchase_time, 1700000004);
        // after/before bounds are inclusive, as the oracle's SQL.
        let bounded = s
            .list_purchases(None, None, None, Some(1700000001), Some(1700000002), None)
            .unwrap();
        assert_eq!(bounded.purchases.len(), 2);
        // A changed filter invalidates the cursor.
        let err = s
            .list_purchases(None, Some(2), p1.next_cursor.as_deref(), Some(9), None, None)
            .unwrap_err();
        assert!(matches!(err, PurchaseError::InvalidCursor));
        // Bad cursor bytes.
        assert!(matches!(
            s.list_purchases(None, None, Some("!!!"), None, None, None).unwrap_err(),
            PurchaseError::InvalidCursor
        ));
    }

    #[test]
    fn validate_purchase_persists_and_merges() {
        let s = PurchaseStore::new();
        s.register_provider("custom", 1001).unwrap();
        let payload = serde_json::json!({
            "purchases": [
                {"transaction_id": "tx-1", "product_id": "gems_100", "purchase_time": 1700000000, "environment": 1},
                {"transaction_id": "tx-1", "product_id": "dupe", "purchase_time": 1700000001, "environment": 1},
                {"transaction_id": "tx-2", "product_id": "gems_50", "purchase_time": 1700000000, "environment": 1},
            ]
        });
        let v = s.validate_purchase("custom", "user-1", &payload, true).unwrap();
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].transaction_id, "tx-1");
        assert_eq!(v[0].product_id, "gems_100");
        assert!(!v[0].seen_before);
        // Second call: seen before, stored fields reported.
        let payload2 = serde_json::json!({
            "purchases": [
                {"transaction_id": "tx-1", "product_id": "gems_9999", "purchase_time": 1700000005, "environment": 2, "refund_time": 1700003600},
            ]
        });
        let v2 = s.validate_purchase("custom", "user-1", &payload2, true).unwrap();
        assert!(v2[0].seen_before);
        assert_eq!(v2[0].product_id, "gems_100");
        assert_eq!(v2[0].refund_time, 1700003600);
        // Unknown provider.
        assert!(matches!(
            s.validate_purchase("ghost", "user-1", &payload, true).unwrap_err(),
            PurchaseError::ProviderNotFound(_)
        ));
        // Empty receipt.
        assert!(matches!(
            s.validate_purchase("custom", "user-1", &serde_json::json!({"purchases": []}), true)
                .unwrap_err(),
            PurchaseError::NoPurchases
        ));
    }
}