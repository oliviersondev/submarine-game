use serde::{Deserialize, Serialize};

use crate::SilhouetteKind;

/// Public mission information, never an enemy identity or position.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MissionBriefing {
    pub target: SilhouetteKind,
    pub extraction: ExtractionZone,
    /// Square operation area, in metres from the origin on each axis.
    pub operation_half_extent: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ExtractionZone {
    pub x: f32,
    pub y: f32,
    pub radius: f32,
}

impl MissionBriefing {
    pub fn level_one(seed: u64) -> Self {
        Self {
            target: if seed % 2 == 0 {
                SilhouetteKind::SingleFunnelCargo
            } else {
                SilhouetteKind::TwinFunnelCargo
            },
            extraction: ExtractionZone {
                x: 0.0,
                y: -2_000.0,
                radius: 500.0,
            },
            operation_half_extent: 7_000.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MissionDefeat {
    SubmarineLost,
    TargetEscaped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MissionPhase {
    Attack,
    Extract,
    Victory,
    Defeat(MissionDefeat),
}

impl MissionPhase {
    pub fn finished(self) -> bool {
        matches!(self, Self::Victory | Self::Defeat(_))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MissionProgress {
    pub briefing: MissionBriefing,
    pub phase: MissionPhase,
    pub elapsed_seconds: f64,
}

/// Frozen server projection for one station. No private world state belongs here.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MissionReport {
    pub progress: MissionProgress,
    pub hull_integrity: f32,
    pub objective_destroyed_tick: Option<u64>,
    pub timeline: Vec<MissionReportEntry>,
    pub timeline_truncated: bool,
    pub engineering: Option<crate::EngineeringMeasurements>,
    pub ammunition: Option<MissionAmmunition>,
    pub navigation: Option<crate::PilotMeasurements>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MissionReportEntry {
    pub tick: u64,
    pub fact: MissionReportFact,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum MissionReportFact {
    Event(crate::GameEvent),
    Action(MissionReportAction),
}

/// Selected acknowledged actions of the station receiving the report.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum MissionReportAction {
    Heading(f32),
    Depth(f32),
    Speed(f32),
    PilotOrder,
    ActivePing,
    VisualEstimateShared,
    TubeConfigured,
    ShotAuthorized,
    DamageControlStarted,
    DamageControlCancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MissionAmmunition {
    pub reserve: u8,
    pub loaded_tubes: u8,
}
