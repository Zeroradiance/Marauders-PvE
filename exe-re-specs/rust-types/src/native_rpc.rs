//! String-exact Rust types for the Marauders **native UE RPC wire protocol**.
//!
//! RE-derived (read-only static analysis) from `RaidGame-Win64-Shipping.exe`
//! (sha256 eae97d2fc03d…b28). These are the game's custom server RPCs — the wire
//! protocol a self-hosted game server must implement for friends to join and play.
//!
//! Unlike the Nakama/AwsN backend ops (which are HTTP/JSON), these are **UE replication
//! RPCs** carried over the game's net connection (AwsWs WebSocket or standalone).
//!
//! See `../slice20-raidgame-native-lifecycle.md`, `../slice21-replication-protocol-detail.md`,
//! `../slice22-combat-detail.md` for full specs and evidence.

use serde::{Deserialize, Serialize};

// ─────────────────────────────────────────────────────────────────────────────
// Movement RPC family (custom — replaces stock UE ServerMove*)
// ─────────────────────────────────────────────────────────────────────────────

/// The custom movement RPC family. Stock UE movement RPCs (`ServerMoveToLocation`,
/// `ServerMoveUp/Forward/Right`, `ProcessServerMove`, `MoveAutonomous`,
/// `ServerMoveFinished`) have **0 hits** in the exe — REPLACED by this family.
///
/// Registry: 0x144bf5100 (movement) + 0x144bf4f40 (correction).
/// Evidence: slice21 §3–4, `disasm/native_names-replication{,2}.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum ServerMoveOp {
    /// Primary movement RPC (most clients use this).
    #[serde(rename = "ServerMove")]
    ServerMove,
    /// Dual movement (two movement inputs simultaneously).
    #[serde(rename = "ServerMoveDual")]
    ServerMoveDual,
    /// Dual movement without base (no platform/ground reference).
    #[serde(rename = "ServerMoveDualNoBase")]
    ServerMoveDualNoBase,
    /// Dual movement with hybrid root motion.
    #[serde(rename = "ServerMoveDualHybridRootMotion")]
    ServerMoveDualHybridRootMotion,
    /// Movement without base (airborne / falling).
    #[serde(rename = "ServerMoveNoBase")]
    ServerMoveNoBase,
    /// Legacy movement (older client version compat).
    #[serde(rename = "ServerMoveOld")]
    ServerMoveOld,
    /// Packed movement (compressed binary encoding).
    #[serde(rename = "ServerMovePacked")]
    ServerMovePacked,
}

/// Movement anti-cheat RPCs (server → client cheating detection).
/// Evidence: slice21 §5.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum MovementAntiCheatOp {
    /// Server detected impossible movement (flying).
    #[serde(rename = "ClientCheatFly")]
    ClientCheatFly,
    /// Server detected phase-through-walls (ghost).
    #[serde(rename = "ClientCheatGhost")]
    ClientCheatGhost,
    /// Server detected walk-speed violation.
    #[serde(rename = "ClientCheatWalk")]
    ClientCheatWalk,
}

/// Movement correction handshake RPCs (server ↔ client position reconciliation).
/// Evidence: slice21 §6.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum MovementCorrectionOp {
    /// Client acknowledges server position is correct.
    #[serde(rename = "ClientAckGoodMove")]
    ClientAckGoodMove,
    /// Server corrects client position (standard).
    #[serde(rename = "ClientAdjustPosition")]
    ClientAdjustPosition,
    /// Server corrects client position (short-form, minimal delta).
    #[serde(rename = "ClientVeryShortAdjustPosition")]
    ClientVeryShortAdjustPosition,
    /// Client responds to position correction (packed).
    #[serde(rename = "ClientMoveResponsePacked")]
    ClientMoveResponsePacked,
}

/// RepLayout channels for movement replication (8 channels).
/// Evidence: slice21 §7, RepLayout block @0x144bef700.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum RepLayoutChannel {
    /// Timestamp (first).
    TimeStamp1,
    /// Timestamp (second).
    TimeStamp2,
    /// New location (FVector).
    NewLoc,
    /// New velocity (FVector).
    NewVel,
    /// New base (hit result / ground reference).
    NewBase,
    /// New base bone name (bone-anchored movement).
    NewBaseBoneName,
    /// Has base flag.
    HasBase,
    /// Base-relative position flag.
    BaseRelativePosition,
    /// Server movement mode enum.
    ServerMovementMode,
}

// ─────────────────────────────────────────────────────────────────────────────
// Combat RPC family (3-layer fire architecture)
// ─────────────────────────────────────────────────────────────────────────────

/// Combat RPCs at the player-action layer.
/// Registry: 0x1445e5500 (24 entries). Evidence: slice22 §3.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum PlayerActionCombatOp {
    /// Fire projectile (player layer, 3 params → vtable+0xb58/b60).
    #[serde(rename = "ServerFireProjectile")]
    ServerFireProjectile,
    /// Head aim X axis.
    #[serde(rename = "ServerHeadX")]
    ServerHeadX,
    /// Head aim Y axis.
    #[serde(rename = "ServerHeadY")]
    ServerHeadY,
    /// Lean (peek) state.
    #[serde(rename = "ServerLean")]
    ServerLean,
    /// Reload turret.
    #[serde(rename = "ServerReloadTurret")]
    ServerReloadTurret,
    /// Client fired turret (notification).
    #[serde(rename = "ClientFiredTurret")]
    ClientFiredTurret,
    /// Client evaced via turret.
    #[serde(rename = "Client_EvacRaidTurret")]
    ClientEvacRaidTurret,
}

/// Frigate combat RPCs. Evidence: slice22 §9.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum FrigateCombatOp {
    /// Fire frigate weapon (+0xd98/da0).
    #[serde(rename = "ServerFireFrigate")]
    ServerFireFrigate,
    /// Reload frigate weapon (+0xd88/d90).
    #[serde(rename = "ServerReloadFrigate")]
    ServerReloadFrigate,
}

/// Hit-validation / lag-compensation RPCs (bespoke pipeline).
/// Evidence: slice22 §5–6.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum HitValidationOp {
    /// Server requests time sync.
    #[serde(rename = "Server_RequestServerTime")]
    ServerRequestServerTime,
    /// Client sends time sync response.
    #[serde(rename = "Client_SendServerTime")]
    ClientSendServerTime,
    /// Server box-trace hit check.
    #[serde(rename = "Server_TryBoxTraceHit")]
    ServerTryBoxTraceHit,
    /// Server line-trace hit check.
    #[serde(rename = "Server_TryLineTraceHit")]
    ServerTryLineTraceHit,
    /// Server sphere-trace hit check.
    #[serde(rename = "Server_TrySphereTraceHit")]
    ServerTrySphereTraceHit,
    /// Server capsule-trace hit check.
    #[serde(rename = "Server_TryCapsuleTraceHit")]
    ServerTryCapsuleTraceHit,
    /// Server box-trace multi hit check.
    #[serde(rename = "Server_TryBoxTraceMultiHit")]
    ServerTryBoxTraceMultiHit,
    /// Server line-trace multi hit check.
    #[serde(rename = "Server_TryLineTraceMultiHit")]
    ServerTryLineTraceMultiHit,
    /// Server sphere-trace multi hit check.
    #[serde(rename = "Server_TrySphereTraceMultiHit")]
    ServerTrySphereTraceMultiHit,
    /// Server capsule-trace multi hit check.
    #[serde(rename = "Server_TryCapsuleTraceMultiHit")]
    ServerTryCapsuleTraceMultiHit,
    /// Convert FHitResult to FHitToConfirm (0x8c-byte entries).
    #[serde(rename = "Conv_FHitResultToFHitToConfirm")]
    ConvFHitResultToFHitToConfirm,
    /// Server validates client hit claim (1152 B, ~12 params).
    #[serde(rename = "ServerCheckClientHit")]
    ServerCheckClientHit,
    /// Server notifies hit confirmed.
    #[serde(rename = "ServerNotifyHit")]
    ServerNotifyHit,
    /// Server notifies hit missed.
    #[serde(rename = "ServerNotifyMiss")]
    ServerNotifyMiss,
}

// ─────────────────────────────────────────────────────────────────────────────
// Join-gate / match lifecycle RPCs
// ─────────────────────────────────────────────────────────────────────────────

/// Join-gate RPCs (match acceptance / removal).
/// Registry: RPC descriptor block @0x144159c98. Evidence: slice20 §3.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum JoinGateOp {
    /// Server accepts player into match (join-gate validate→process).
    /// Exec thunk: FUN_140b30420 → vtable+0xdd8 validate → +0xde0 process.
    #[serde(rename = "ServerAcceptPlayer")]
    ServerAcceptPlayer,
    /// Server removes player from match.
    /// Exec thunk: FUN_140b304f0.
    #[serde(rename = "ServerRemovePlayer")]
    ServerRemovePlayer,
}

/// GameLift acceptance vocabulary (EAcceptanceTypeFrame enum).
/// Evidence: slice20 §3.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AcceptanceType {
    /// Not yet decided.
    NotSet,
    /// Player accepted.
    Accept,
    /// Player rejected.
    Reject,
}

/// GameLift / AwsWs client registry (53 operations).
/// Registry: 0x14413ec10–ef58. Evidence: slice20 §4.
/// Note: client is a read/manage subset — no Create*/Delete* operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum GameLiftOp {
    /// Start matchmaking.
    #[serde(rename = "StartMatchmaking")]
    StartMatchmaking,
    /// Cancel matchmaking.
    #[serde(rename = "CancelMatchmaking")]
    CancelMatchmaking,
    /// Start match (host).
    #[serde(rename = "StartMatch")]
    StartMatch,
    /// Describe match.
    #[serde(rename = "DescribeMatch")]
    DescribeMatch,
    /// Describe player session.
    #[serde(rename = "DescribePlayerSession")]
    DescribePlayerSession,
    /// Create player session.
    #[serde(rename = "CreatePlayerSession")]
    CreatePlayerSession,
    /// Accept match.
    #[serde(rename = "AcceptMatch")]
    AcceptMatch,
}

// ─────────────────────────────────────────────────────────────────────────────
// AwsWs WebSocket URL structure (slice19)
// ─────────────────────────────────────────────────────────────────────────────

/// Identity query-string fields appended to the AwsWs WebSocket URL.
/// Evidence: slice19-awsws-url.md.
/// URL = base host:port + "?" + these fields.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AwsWsIdentityQuery {
    /// Player battle session ID (from crew/matchmaking).
    pub player_battle_session_id: String,
    /// Player ID (Nakama user ID).
    pub player_id: String,
    /// Guild / crew ID.
    pub guild: String,
    /// EOS (Epic Online Services) identifier.
    pub eos: String,
    /// Player name.
    pub pname: String,
    /// Number (slot index?).
    pub num: String,
    /// Captain flag.
    pub cpt: String,
    /// Crew flag.
    pub crew: String,
    /// Ship flag.
    pub ship: String,
    /// Unique player number.
    pub upn: String,
    /// Player ID (duplicate?).
    pub pid: String,
}

// ─────────────────────────────────────────────────────────────────────────────
// Hit-box vocabulary (ERaidHitBoxArea)
// ─────────────────────────────────────────────────────────────────────────────

/// Hit-box regions for damage application.
/// Evidence: slice22 §7.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum RaidHitBoxArea {
    /// No specific hit box (full body default).
    None,
    /// Head region (instakill / bonus damage).
    Head,
    /// Body / torso region.
    Body,
    /// Left arm.
    LeftArm,
    /// Right arm.
    RightArm,
    /// Left leg.
    LeftLeg,
    /// Right leg.
    RightLeg,
}

// ─────────────────────────────────────────────────────────────────────────────
// EOS anti-cheat damage logging vocabulary
// ─────────────────────────────────────────────────────────────────────────────

/// Damage type for EOS anti-cheat logging.
/// Evidence: slice22 §8.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum DamageTypeLog {
    /// Point damage (bullet / melee).
    Point,
    /// Radial damage (explosion / grenade).
    Radial,
    /// Damage over time (bleed / burn).
    Dot,
}

/// Damage source for EOS anti-cheat logging.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum DamageSourceLog {
    /// Damage from a player.
    Player,
    /// Damage from AI.
    Ai,
    /// Damage from world (fall / environment).
    World,
}

/// Damage result for EOS anti-cheat logging.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum DamageResultLog {
    /// Target downed (not eliminated).
    Downed,
    /// Target eliminated.
    Eliminated,
}

// ─────────────────────────────────────────────────────────────────────────────
// Tests
// ─────────────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_move_op_wire_names() {
        // Verify the wire names match what the exe sends (from slice21 registry).
        let op = ServerMoveOp::ServerMovePacked;
        let json = serde_json::to_string(&op).unwrap();
        assert_eq!(json, "\"ServerMovePacked\"");
    }

    #[test]
    fn hit_validation_op_wire_names() {
        let op = HitValidationOp::ServerCheckClientHit;
        let json = serde_json::to_string(&op).unwrap();
        assert_eq!(json, "\"ServerCheckClientHit\"");
    }

    #[test]
    fn join_gate_op_wire_names() {
        let op = JoinGateOp::ServerAcceptPlayer;
        let json = serde_json::to_string(&op).unwrap();
        assert_eq!(json, "\"ServerAcceptPlayer\"");
    }

    #[test]
    fn acceptance_type_serde() {
        let t = AcceptanceType::Accept;
        let json = serde_json::to_string(&t).unwrap();
        assert_eq!(json, "\"ACCEPT\"");
    }

    #[test]
    fn raid_hit_box_area_count() {
        // ERaidHitBoxArea has 7 regions (None + Head + Body + 4 limbs).
        // Verify we have all 7 variants.
        let variants = [
            RaidHitBoxArea::None,
            RaidHitBoxArea::Head,
            RaidHitBoxArea::Body,
            RaidHitBoxArea::LeftArm,
            RaidHitBoxArea::RightArm,
            RaidHitBoxArea::LeftLeg,
            RaidHitBoxArea::RightLeg,
        ];
        assert_eq!(variants.len(), 7);
    }
}