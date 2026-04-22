use thiserror::Error;
use std::time::Duration;
use std::collections::BTreeMap;
use std::sync::LazyLock;

#[derive(Error, Debug)]
pub enum SwarmError {
    #[error("Peer {0} unreachable")]
    PeerUnreachable(String),

    #[error("Mesh partitioned: {0}% peers reachable")]
    MeshPartitioned(f32),

    #[error("Insufficient landmarks: {0} detected (need 3+)")]
    InsufficientLandmarks(usize),

    #[error("Position uncertainty too high: {0}m")]
    UncertaintyTooHigh(f32),

    #[error("Landmark conflict: ID {0} positions differ by >2m")]
    LandmarkConflict(u64),

    #[error("Formation impossible: {0}")]
    FormationImpossible(String),

    #[error("Collision imminent: distance <2m to peer {0}")]
    CollisionImminent(String),

    #[error("Battery low: {0}%")]
    BatteryLow(u8),
}

impl SwarmError {
    pub fn code(&self) -> ErrorCode {
        match self {
            SwarmError::PeerUnreachable(_) => ErrorCode::PeerUnreachable,
            SwarmError::MeshPartitioned(_) => ErrorCode::MeshPartitioned,
            SwarmError::InsufficientLandmarks(_) => ErrorCode::InsufficientLandmarks,
            SwarmError::UncertaintyTooHigh(_) => ErrorCode::UncertaintyTooHigh,
            SwarmError::LandmarkConflict(_) => ErrorCode::LandmarkConflict,
            SwarmError::FormationImpossible(_) => ErrorCode::FormationImpossible,
            SwarmError::CollisionImminent(_) => ErrorCode::CollisionImminent,
            SwarmError::BatteryLow(_) => ErrorCode::BatteryLow,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ErrorCode {
    PeerUnreachable,
    MeshPartitioned,
    InsufficientLandmarks,
    UncertaintyTooHigh,
    LandmarkConflict,
    FormationImpossible,
    CollisionImminent,
    BatteryLow,
}

#[derive(Clone, Debug)]
pub struct ErrorDefinition {
    pub code: ErrorCode,
    pub description: &'static str,
    pub category: ErrorCategory,
    pub severity: ErrorSeverity,
    pub triggers: Vec<TriggerCondition>,
    pub recovery_strategies: Vec<RecoveryStrategy>,
    pub broadcast_to_peers: bool,
    pub telemetry_data: Vec<TelemetryField>,
}

#[derive(Clone, Debug)]
pub struct RecoveryStrategy {
    pub name: &'static str,
    pub action: RecoveryAction,
    pub peer_collaboration: Option<PeerCollaboration>,
    pub estimated_duration: Duration,
    pub success_criteria: SuccessCriteria,
}

#[derive(Clone, Debug)]
pub enum RecoveryAction {
    SwitchToLocalizationMode,
    RequestDataFromPeers,
    RetryWithBackoff,
    EnterSafeMode,
    ReconfigureFormation,
}

#[derive(Clone, Debug)]
pub enum PeerCollaboration {
    RequestData {
        data_type: DataType,
        from_peers: PeerSelection,
        timeout: Duration,
    },
    RequestAction {
        action: SwarmAction,
        from_peers: PeerSelection,
    },
}

#[derive(Clone, Debug)]
pub enum DataType {
    LandmarksInRegion,
    PeerPositions,
    RawObservation,
}

#[derive(Clone, Debug)]
pub enum PeerSelection {
    Nearby { radius: f32 },
    Specific { peer_id: String },
    RandomSubset { count: usize },
    All,
}

#[derive(Clone, Debug)]
pub enum SwarmAction {
    VerifyPosition,
    ProvideLandmarkData,
    CoordinateEvasion,
}

#[derive(Clone, Debug)]
pub struct SuccessCriteria {
    pub criteria: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ErrorCategory {
    Network,
    Database,
    Localization,
    Formation,
    Control,
    Resource,
    Sensor,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ErrorSeverity {
    Info,
    Warning,
    Error,
    Critical,
}

#[derive(Clone, Debug)]
pub struct TriggerCondition {
    pub description: &'static str,
    pub threshold: f32,
}

#[derive(Clone, Debug)]
pub struct TelemetryField {
    pub name: &'static str,
    pub value_type: &'static str,
}

pub static ERROR_CATALOG: LazyLock<BTreeMap<ErrorCode, ErrorDefinition>> = LazyLock::new(|| {
    let mut m = BTreeMap::new();

    m.insert(ErrorCode::InsufficientLandmarks, ErrorDefinition {
        code: ErrorCode::InsufficientLandmarks,
        description: "Visual localizer detected insufficient landmarks for reliable localization",
        category: ErrorCategory::Localization,
        severity: ErrorSeverity::Warning,
        triggers: vec![
            TriggerCondition {
                description: "Landmark count < 3",
                threshold: 3.0,
            },
        ],
        recovery_strategies: vec![
            RecoveryStrategy {
                name: "Request landmarks from nearby peers",
                action: RecoveryAction::RequestDataFromPeers,
                peer_collaboration: Some(PeerCollaboration::RequestData {
                    data_type: DataType::LandmarksInRegion,
                    from_peers: PeerSelection::Nearby { radius: 50.0 },
                    timeout: Duration::from_secs(2),
                }),
                estimated_duration: Duration::from_secs(2),
                success_criteria: SuccessCriteria {
                    criteria: vec!["Received ≥3 landmarks from peers".to_string()],
                },
            },
        ],
        broadcast_to_peers: true,
        telemetry_data: vec![
            TelemetryField { name: "landmark_count", value_type: "usize" },
            TelemetryField { name: "localization_method", value_type: "String" },
        ],
    });

    m
});

pub type Result<T> = std::result::Result<T, SwarmError>;
