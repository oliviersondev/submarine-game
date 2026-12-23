use serde::{Deserialize, Serialize};

use crate::state::{BallastState, CrewRole, MissionSnapshot, SubmarineConfig, SystemId, TrackId};

pub const PROTOCOL_VERSION: u16 = 17;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RoomId(pub String);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SessionId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PlayerId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CommandId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MissionConfig {
    pub seed: u64,
    pub submarine: SubmarineConfig,
    pub weapons: crate::WeaponsConfig,
    pub escort: EscortConfig,
    pub damage: DamageConfig,
    pub periscope: crate::PeriscopeConfig,
}

impl MissionConfig {
    pub fn new(seed: u64) -> Self {
        Self {
            seed,
            submarine: SubmarineConfig::default(),
            weapons: crate::WeaponsConfig::default(),
            escort: EscortConfig::default(),
            damage: DamageConfig::default(),
            periscope: crate::PeriscopeConfig::default(),
        }
    }
}

/// Provisional M5 tuning. Distances in metres, times in seconds, speeds in knots.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EscortConfig {
    pub passive_range: f32,
    pub ping_hearing_range: f32,
    pub active_range: f32,
    pub explosion_hearing_range: f32,
    pub passive_interval: f32,
    pub ping_interval: f32,
    pub track_lifetime: f32,
    pub suspicion_duration: f32,
    pub search_duration: f32,
    pub return_grace: f32,
    /// Confidence points lost per second (confidence is bounded to 0..=100).
    pub confidence_decay: f32,
    pub search_confidence: f32,
    /// Metres of additional uncertainty per second without a new observation.
    pub uncertainty_growth: f32,
    pub search_speed: f32,
    pub return_speed: f32,
    /// Degrees per second.
    pub turn_rate: f32,
    /// Knots per second, also used for deceleration.
    pub acceleration: f32,
    pub attack: EscortAttackConfig,
    pub visual: crate::PeriscopeDetectionConfig,
}

impl Default for EscortConfig {
    fn default() -> Self {
        Self {
            passive_range: 6_000.0,
            ping_hearing_range: 10_000.0,
            active_range: 3_000.0,
            explosion_hearing_range: 3_000.0,
            passive_interval: 1.0,
            ping_interval: 12.0,
            track_lifetime: 60.0,
            suspicion_duration: 30.0,
            search_duration: 180.0,
            return_grace: 20.0,
            confidence_decay: 1.0,
            search_confidence: 55.0,
            uncertainty_growth: 8.0,
            search_speed: 8.0,
            return_speed: 15.0,
            turn_rate: 5.0,
            acceleration: 0.75,
            attack: EscortAttackConfig::default(),
            visual: crate::PeriscopeDetectionConfig::default(),
        }
    }
}

/// Enemy doctrine: preset depths, never the player's actual depth.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EscortAttackConfig {
    pub confidence: f32,
    pub max_uncertainty: f32,
    pub max_track_age: f32,
    pub release_range: f32,
    pub cooldown: f32,
    pub salvos: u8,
    pub depth: f32,
    pub depth_spacing: f32,
    pub sink_speed: f32,
    pub arming_time: f32,
    pub blast_radius: f32,
    pub hearing_range: f32,
    pub damage: f32,
}

impl Default for EscortAttackConfig {
    fn default() -> Self {
        Self {
            confidence: 70.0,
            max_uncertainty: 350.0,
            max_track_age: 15.0,
            release_range: 120.0,
            cooldown: 30.0,
            salvos: 6,
            depth: 100.0,
            depth_spacing: 40.0,
            sink_speed: 5.0,
            arming_time: 3.0,
            blast_radius: 120.0,
            hearing_range: 3_000.0,
            damage: 24.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DamageConfig {
    /// Compartment flooding percentage/second added per hull damage point.
    pub breach_per_damage: f32,
    /// Downward drift in m/s at 100% mean flooding.
    pub flooding_sink_speed: f32,
    pub crush_damage_per_second: f32,
    pub pump_rate: f32,
    pub pump_battery_drain: f32,
    pub pump_noise: f32,
    pub seal_seconds: f32,
    pub extinguish_seconds: f32,
    pub repair_seconds: f32,
    pub fire_growth: f32,
    pub fire_spread: f32,
    pub flooding_transfer: f32,
    pub fire_damage_per_second: f32,
    pub fire_oxygen_drain: f32,
}

impl Default for DamageConfig {
    fn default() -> Self {
        Self {
            breach_per_damage: 0.003,
            flooding_sink_speed: 4.0,
            crush_damage_per_second: 2.0,
            pump_rate: 0.6,
            pump_battery_drain: 0.04,
            pump_noise: 8.0,
            seal_seconds: 20.0,
            extinguish_seconds: 18.0,
            repair_seconds: 25.0,
            fire_growth: 0.15,
            fire_spread: 0.05,
            flooding_transfer: 0.01,
            fire_damage_per_second: 0.3,
            fire_oxygen_drain: 0.01,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PilotOrder {
    pub heading: f32,
    pub speed: f32,
    pub depth: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum PlayerCommand {
    SetHeading(f32),
    SetDepth(f32),
    SetSpeed(f32),
    SetBallast(BallastState),
    EmergencySurface,
    SetDiesels(bool),
    SetElectricMotors(bool),
    SetVentilation(bool),
    SetBatteryCharging(bool),
    FireTorpedo {
        tube: u8,
    },
    RepairSystem(SystemId),
    SonarPing,
    MergeTracks {
        primary: TrackId,
        secondary: TrackId,
    },
    SetTrackShared {
        track_id: TrackId,
        shared: bool,
    },
    DropTrack(TrackId),
    LoadTube(u8),
    ConfigureShot {
        tube: u8,
        settings: crate::ShotSettings,
    },
    FloodTube(u8),
    OpenTube(u8),
    CloseTube(u8),
    PurgeTube(u8),
    AuthorizeShot {
        tube: u8,
        settings: crate::ShotSettings,
    },
    OrderWeaponsBot {
        target: crate::ShotTarget,
    },
    SetCompartmentPump {
        compartment: u8,
        enabled: bool,
    },
    SetCompartmentIsolated {
        compartment: u8,
        isolated: bool,
    },
    StartDamageControl {
        compartment: u8,
        action: crate::DamageControlAction,
    },
    CancelDamageControl,
    SetPeriscopeRaised(bool),
    SetPeriscopeBearing(f32),
    CreateVisualContact {
        observation_id: u64,
    },
    ShareVisualContact(crate::VisualContactId),
    DesignateVisualTarget {
        contact: crate::VisualContactId,
        distance: f32,
        heading: f32,
        speed: f32,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum GameEvent {
    AlertRaised(crate::AlertKind),
    AlertCleared(crate::AlertKind),
    EmergencySurfaceStarted,
    SystemDamaged(SystemId),
    SystemRepaired(SystemId),
    TorpedoFired {
        bearing: f32,
    },
    TorpedoImpact {
        torpedo_id: u64,
    },
    TorpedoExpired {
        torpedo_id: u64,
    },
    /// An audible emission, not confirmation of an enemy echo or identification.
    SonarPingHeard {
        bearing: f32,
        bearing_uncertainty: f32,
    },
    /// Audible blast only: no weapon/source identity, coordinates or hit result.
    /// Wire index 9 is unchanged from the former `DepthChargeHeard` name.
    ExplosionHeard,
    SubmarineDamaged {
        cause: crate::DamageCause,
    },
    SubmarineDestroyed {
        cause: crate::DamageCause,
    },
    /// Captain's momentary visual observation, not a confirmed kill or enemy location.
    SurfaceExplosionObserved {
        bearing: f32,
        angular_size: f32,
    },
    /// Level 1's explicit objective-confirmation exception; no other kill is confirmed.
    ObjectiveDestroyed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ProtocolError {
    IncompatibleVersion { expected: u16, received: u16 },
    RoomNotFound,
    RoomAlreadyStarted,
    RoleAlreadyTaken(CrewRole),
    CommandNotAllowedForRole,
    GameNotStarted,
    PilotControlledByHuman,
    InvalidRoomCode,
    ConnectionFailed,
    TrackNotFound(TrackId),
    InvalidTrackMerge,
    SonarPingCoolingDown,
    InvalidTube,
    InvalidTubePhase,
    NoTorpedoes,
    InvalidShotSettings,
    TrackNotShared,
    NoFiringSolution,
    ShotNotAuthorized,
    LaunchDepthExceeded,
    WeaponsControlledByHuman,
    MissingTargetDistance,
    MissingTargetHeading,
    MissingTargetSpeed,
    InterceptOutOfRange,
    TargetOutsideTubeSector,
    AuthorizationSettingsMismatch,
    TorpedoDepthExceedsImpactZone { maximum_meters: f32 },
    SubmarineDestroyed,
    InvalidCompartment,
    DamageControlBusy,
    NoDamageToRepair,
    UnsafeCompartment,
    SystemUnavailable(SystemId),
    InsufficientBattery,
    SoloCaptainRequired,
    PeriscopeUnavailable(crate::PeriscopeBlock),
    InvalidPeriscopeBearing,
    VisualObservationLost,
    VisualContactNotFound,
    VisualContactLimitReached,
    InvalidVisualEstimate,
    VisualEstimateSuperseded,
    MissionFinished,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClientMessage {
    pub version: u16,
    pub payload: ClientPayload,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ClientPayload {
    Lobby(LobbyCommand),
    Mission(MissionCommand),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum LobbyCommand {
    CreateRoom { role: CrewRole },
    JoinRoom { room_id: RoomId, role: CrewRole },
    SetReady { ready: bool },
    StartMission,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum MissionCommand {
    Player {
        command_id: CommandId,
        command: PlayerCommand,
    },
    OrderPilotBot {
        command_id: CommandId,
        order: PilotOrder,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ServerMessage {
    pub version: u16,
    pub payload: ServerPayload,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ServerPayload {
    CommandAccepted {
        command_id: CommandId,
    },
    SessionJoined {
        session_id: SessionId,
        player_id: PlayerId,
        room_id: RoomId,
        role: CrewRole,
    },
    Lobby(LobbySnapshot),
    MissionStarted {
        config: MissionConfig,
    },
    Snapshot {
        snapshot_id: u64,
        tick: u64,
        mission: MissionSnapshot,
    },
    Event {
        tick: u64,
        event: GameEvent,
    },
    Error {
        command_id: Option<CommandId>,
        error: ProtocolError,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LobbyPhase {
    Waiting,
    Running,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RoleOccupant {
    Human { player_id: PlayerId, ready: bool },
    Bot,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoleSlot {
    pub role: CrewRole,
    pub occupant: RoleOccupant,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LobbySnapshot {
    pub briefing: crate::MissionBriefing,
    pub room_id: RoomId,
    pub phase: LobbyPhase,
    pub slots: Vec<RoleSlot>,
}

impl ClientMessage {
    pub fn new(payload: ClientPayload) -> Self {
        Self {
            version: PROTOCOL_VERSION,
            payload,
        }
    }
}

impl ServerMessage {
    pub fn new(payload: ServerPayload) -> Self {
        Self {
            version: PROTOCOL_VERSION,
            payload,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codec::{decode, encode};

    #[test]
    fn version_seventeen_mission_fixtures_and_briefing_round_trip() {
        use crate::{MissionDefeat, MissionPhase};
        for (phase, fixture) in [
            (MissionPhase::Attack, vec![0]),
            (MissionPhase::Extract, vec![1]),
            (MissionPhase::Victory, vec![2]),
            (
                MissionPhase::Defeat(MissionDefeat::SubmarineLost),
                vec![3, 0],
            ),
            (
                MissionPhase::Defeat(MissionDefeat::TargetEscaped),
                vec![3, 1],
            ),
        ] {
            assert_eq!(encode(&phase), fixture);
            assert_eq!(decode::<MissionPhase>(&fixture).unwrap(), phase);
        }
        let message = ServerMessage::new(ServerPayload::Event {
            tick: 42,
            event: GameEvent::ObjectiveDestroyed,
        });
        assert_eq!(encode(&message), vec![17, 5, 42, 13]);
        assert_eq!(decode::<ServerMessage>(&[17, 5, 42, 13]).unwrap(), message);
        let lobby = ServerMessage::new(ServerPayload::Lobby(LobbySnapshot {
            briefing: crate::MissionBriefing::level_one(1),
            room_id: RoomId("000001".into()),
            phase: LobbyPhase::Waiting,
            slots: vec![],
        }));
        assert_eq!(decode::<ServerMessage>(&encode(&lobby)).unwrap(), lobby);
    }

    #[test]
    fn version_seventeen_visual_explosion_fixture_and_estimated_run_round_trip() {
        let event = ServerMessage::new(ServerPayload::Event {
            tick: 42,
            event: GameEvent::SurfaceExplosionObserved {
                bearing: 90.0,
                angular_size: 1.0,
            },
        });
        let fixture = vec![17, 5, 42, 12, 0, 0, 180, 66, 0, 0, 128, 63];
        assert_eq!(encode(&event), fixture);
        assert_eq!(decode::<ServerMessage>(&fixture).unwrap(), event);
        let run = crate::TorpedoMeasurements {
            id: 1,
            launch_x: -100.0,
            launch_y: 0.0,
            elapsed_seconds: 2.0,
            estimated_intercept_seconds: 50.0,
            x: -100.0,
            y: 40.0,
            depth: 4.0,
            bearing: 0.0,
            remaining_meters: 7960.0,
        };
        assert_eq!(
            decode::<crate::TorpedoMeasurements>(&encode(&run)).unwrap(),
            run
        );
    }

    #[test]
    fn version_seventeen_visual_fire_control_fixtures_are_stable() {
        for (command, fixture) in [
            (
                PlayerCommand::DesignateVisualTarget {
                    contact: crate::VisualContactId(2),
                    distance: 1000.0,
                    heading: 90.0,
                    speed: 8.0,
                },
                vec![
                    17, 1, 0, 9, 31, 2, 0, 0, 122, 68, 0, 0, 180, 66, 0, 0, 0, 65,
                ],
            ),
            (
                PlayerCommand::OrderWeaponsBot {
                    target: crate::ShotTarget::Visual(7),
                },
                vec![17, 1, 0, 9, 22, 1, 7],
            ),
            (
                PlayerCommand::ConfigureShot {
                    tube: 0,
                    settings: crate::ShotSettings::for_source(crate::ShotTarget::Visual(7)),
                },
                vec![
                    17, 1, 0, 9, 16, 0, 1, 7, 0, 0, 128, 64, 0, 0, 0, 0, 0, 0, 0, 0,
                ],
            ),
            (
                PlayerCommand::ConfigureShot {
                    tube: 0,
                    settings: crate::ShotSettings::for_source(crate::ShotTarget::Manual {
                        map_x: 0.0,
                        map_y: 1000.0,
                    }),
                },
                vec![
                    17, 1, 0, 9, 16, 0, 2, 0, 0, 0, 0, 0, 0, 122, 68, 0, 0, 128, 64, 0, 0, 0, 0, 0,
                    0, 0, 0,
                ],
            ),
        ] {
            let message = ClientMessage::new(ClientPayload::Mission(MissionCommand::Player {
                command_id: CommandId(9),
                command,
            }));
            assert_eq!(encode(&message), fixture);
            assert_eq!(decode::<ClientMessage>(&fixture).unwrap(), message);
        }
        let measurements = crate::WeaponsMeasurements {
            visual_target: Some(crate::VisualTargetEstimate {
                revision: 7,
                contact: crate::VisualContactId(2),
                kind: crate::SilhouetteKind::TwinFunnelCargo,
                bearing: 359.0,
                observed_at: 42.5,
                origin_x: 100.0,
                origin_y: -200.0,
                distance: 1000.0,
                heading: 90.0,
                speed: 8.0,
            }),
            visual_target_age: 30.0,
            tubes: vec![],
            reserve: 5,
            solutions: vec![Some(crate::FiringSolution {
                bearing: 10.0,
                run_seconds: 50.0,
                uncertainty_meters: None,
                warnings: vec!["Precision inconnue".into()],
                launch_allowed: true,
            })],
            solution_errors: vec![None],
            torpedoes: vec![],
        };
        assert_eq!(
            decode::<crate::WeaponsMeasurements>(&encode(&measurements)).unwrap(),
            measurements
        );
    }

    #[test]
    fn version_seventeen_periscope_command_fixtures_and_observations_round_trip() {
        for (command, fixture) in [
            (
                PlayerCommand::SetPeriscopeRaised(true),
                vec![17, 1, 0, 9, 27, 1],
            ),
            (
                PlayerCommand::SetPeriscopeBearing(90.0),
                vec![17, 1, 0, 9, 28, 0, 0, 180, 66],
            ),
            (
                PlayerCommand::CreateVisualContact { observation_id: 42 },
                vec![17, 1, 0, 9, 29, 42],
            ),
            (
                PlayerCommand::ShareVisualContact(crate::VisualContactId(2)),
                vec![17, 1, 0, 9, 30, 2],
            ),
        ] {
            let message = ClientMessage::new(ClientPayload::Mission(MissionCommand::Player {
                command_id: CommandId(9),
                command,
            }));
            assert_eq!(encode(&message), fixture);
            assert_eq!(decode::<ClientMessage>(&fixture).unwrap(), message);
        }
        let scope = crate::PeriscopeMeasurements {
            raised: true,
            bearing: 359.0,
            field_of_view: 40.0,
            blocked: None,
            last_auto_lowering: Some(crate::PeriscopeBlock::Speed),
            silhouettes: vec![crate::VisualSilhouette {
                observation_id: 42,
                contact_id: Some(crate::VisualContactId(1)),
                bearing: 1.0,
                angular_width: 2.0,
                angular_height: 0.3,
                aspect: -0.8,
                kind: crate::SilhouetteKind::TwinFunnelCargo,
            }],
        };
        assert_eq!(
            decode::<crate::PeriscopeMeasurements>(&encode(&scope)).unwrap(),
            scope
        );
        let contact = crate::VisualContact {
            id: crate::VisualContactId(1),
            bearing: 1.0,
            kind: crate::SilhouetteKind::TwinFunnelCargo,
            observed_at: 42.5,
            age: 31.0,
            old: true,
            shared: true,
            origin_x: 100.0,
            origin_y: -200.0,
        };
        assert_eq!(
            encode(&contact),
            vec![
                1, 0, 0, 128, 63, 1, 0, 0, 0, 0, 0, 64, 69, 64, 0, 0, 248, 65, 1, 1, 0, 0, 200, 66,
                0, 0, 72, 195,
            ]
        );
        assert_eq!(
            decode::<crate::VisualContact>(&encode(&contact)).unwrap(),
            contact
        );
    }

    #[test]
    fn version_seventeen_damage_control_commands_have_stable_fixtures() {
        for (command, bytes) in [
            (
                PlayerCommand::SetCompartmentPump {
                    compartment: 2,
                    enabled: true,
                },
                vec![17, 1, 0, 9, 23, 2, 1],
            ),
            (
                PlayerCommand::SetCompartmentIsolated {
                    compartment: 1,
                    isolated: true,
                },
                vec![17, 1, 0, 9, 24, 1, 1],
            ),
            (
                PlayerCommand::StartDamageControl {
                    compartment: 1,
                    action: crate::DamageControlAction::SealBreach,
                },
                vec![17, 1, 0, 9, 25, 1, 0],
            ),
            (PlayerCommand::CancelDamageControl, vec![17, 1, 0, 9, 26]),
        ] {
            let message = ClientMessage::new(ClientPayload::Mission(MissionCommand::Player {
                command_id: CommandId(9),
                command,
            }));
            assert_eq!(encode(&message), bytes);
            assert_eq!(decode::<ClientMessage>(&bytes).unwrap(), message);
        }
        let status = crate::DamageControlStatus {
            intervention: Some(crate::Intervention {
                compartment: 1,
                action: crate::DamageControlAction::RepairSystem(SystemId::Sonar),
                remaining: 12.0,
                duration: 25.0,
                paused: true,
            }),
            systems: vec![(
                SystemId::Sonar,
                crate::SystemStatus {
                    operational: false,
                    power: 0.0,
                },
            )],
            faults: vec![SystemId::Sonar],
        };
        assert_eq!(
            decode::<crate::DamageControlStatus>(&encode(&status)).unwrap(),
            status
        );
    }

    #[test]
    fn protocol_messages_round_trip() {
        let messages = [
            ClientMessage::new(ClientPayload::Lobby(LobbyCommand::CreateRoom {
                role: CrewRole::Captain,
            })),
            ClientMessage::new(ClientPayload::Lobby(LobbyCommand::JoinRoom {
                room_id: RoomId("A1B2C3".into()),
                role: CrewRole::Pilot,
            })),
            ClientMessage::new(ClientPayload::Mission(MissionCommand::OrderPilotBot {
                command_id: CommandId(42),
                order: PilotOrder {
                    heading: 90.0,
                    speed: 8.0,
                    depth: 40.0,
                },
            })),
            ClientMessage::new(ClientPayload::Mission(MissionCommand::Player {
                command_id: CommandId(43),
                command: PlayerCommand::SetBallast(BallastState::Flood),
            })),
        ];

        for message in messages {
            assert_eq!(decode::<ClientMessage>(&encode(&message)).unwrap(), message);
        }
    }

    #[test]
    fn version_seventeen_fixtures_detect_enum_reordering() {
        let create = ClientMessage::new(ClientPayload::Lobby(LobbyCommand::CreateRoom {
            role: CrewRole::Captain,
        }));
        let ready =
            ClientMessage::new(ClientPayload::Lobby(LobbyCommand::SetReady { ready: true }));

        assert_eq!(encode(&create), vec![17, 0, 0, 0]);
        assert_eq!(encode(&ready), vec![17, 0, 2, 1]);
        assert_eq!(decode::<ClientMessage>(&[17, 0, 0, 0]).unwrap(), create);
        assert_eq!(decode::<ClientMessage>(&[17, 0, 2, 1]).unwrap(), ready);
    }

    #[test]
    fn version_seventeen_m2_command_fixture_is_stable() {
        let message = ClientMessage::new(ClientPayload::Mission(MissionCommand::Player {
            command_id: CommandId(9),
            command: PlayerCommand::SetBallast(BallastState::Flood),
        }));
        let fixture = vec![17, 1, 0, 9, 3, 0];
        assert_eq!(encode(&message), fixture);
        assert_eq!(decode::<ClientMessage>(&fixture).unwrap(), message);
    }

    #[test]
    fn version_seventeen_weapons_and_acknowledgment_fixtures_are_stable() {
        let load = ClientMessage::new(ClientPayload::Mission(MissionCommand::Player {
            command_id: CommandId(9),
            command: PlayerCommand::LoadTube(0),
        }));
        let fire = ClientMessage::new(ClientPayload::Mission(MissionCommand::Player {
            command_id: CommandId(9),
            command: PlayerCommand::FireTorpedo { tube: 0 },
        }));
        for (message, fixture) in [
            (load, vec![17, 1, 0, 9, 15, 0]),
            (fire, vec![17, 1, 0, 9, 9, 0]),
        ] {
            assert_eq!(encode(&message), fixture);
            assert_eq!(decode::<ClientMessage>(&fixture).unwrap(), message);
        }
        let ack = ServerMessage::new(ServerPayload::CommandAccepted {
            command_id: CommandId(9),
        });
        assert_eq!(encode(&ack), vec![17, 0, 9]);
        assert_eq!(decode::<ServerMessage>(&[17, 0, 9]).unwrap(), ack);
        let configured = ClientMessage::new(ClientPayload::Mission(MissionCommand::Player {
            command_id: CommandId(10),
            command: PlayerCommand::ConfigureShot {
                tube: 4,
                settings: crate::ShotSettings::for_target(TrackId(42)),
            },
        }));
        assert_eq!(
            decode::<ClientMessage>(&encode(&configured)).unwrap(),
            configured
        );
    }

    #[test]
    fn version_seventeen_mission_snapshot_round_trips() {
        let message = ServerMessage::new(ServerPayload::Snapshot {
            snapshot_id: 3,
            tick: 7,
            mission: MissionSnapshot {
                progress: crate::MissionProgress {
                    briefing: crate::MissionBriefing::level_one(42),
                    phase: crate::MissionPhase::Extract,
                    elapsed_seconds: 123.5,
                },
                periscope: None,
                visual_contacts: vec![],
                submarine: crate::SubmarineSnapshot {
                    common: crate::CommonMeasurements {
                        x: 1.0,
                        y: 2.0,
                        heading: 90.0,
                        speed: 3.0,
                        depth: 12.0,
                        dive_state: crate::DiveState::Periscope,
                        acoustic_level: crate::AcousticLevel::Low,
                        alerts: vec![crate::AlertKind::BatteryLow],
                        damage: crate::DamageSummary::default(),
                    },
                    pilot: Some(crate::PilotMeasurements {
                        ordered_heading: 90.0,
                        ordered_speed: 4.0,
                        ordered_depth: 20.0,
                        turn_rate: 1.0,
                        vertical_speed: 0.5,
                        ballast: BallastState::Flood,
                        emergency_surface: false,
                        max_speed: 8.0,
                        max_depth: 250.0,
                    }),
                    engineering: None,
                },
                sonar: None,
                tactical: None,
                weapons: None,
                report: None,
            },
        });
        assert_eq!(decode::<ServerMessage>(&encode(&message)).unwrap(), message);
        let mut terminal = message;
        let ServerPayload::Snapshot { mission, .. } = &mut terminal.payload else {
            unreachable!()
        };
        mission.progress.phase = crate::MissionPhase::Victory;
        let entry = crate::MissionReportEntry {
            tick: 6,
            fact: crate::MissionReportFact::Event(GameEvent::ExplosionHeard),
        };
        assert_eq!(encode(&entry), [6, 0, 9]);
        mission.report = Some(crate::MissionReport {
            progress: mission.progress,
            hull_integrity: 90.0,
            objective_destroyed_tick: Some(5),
            timeline: vec![entry],
            timeline_truncated: true,
            engineering: None,
            ammunition: None,
            navigation: None,
        });
        assert_eq!(
            decode::<ServerMessage>(&encode(&terminal)).unwrap(),
            terminal
        );
    }

    #[test]
    fn version_seventeen_ping_fixture_and_mission_config_round_trip() {
        let ping = ServerMessage::new(ServerPayload::Event {
            tick: 42,
            event: GameEvent::SonarPingHeard {
                bearing: 90.0,
                bearing_uncertainty: 3.0,
            },
        });
        let fixture = vec![17, 5, 42, 8, 0, 0, 180, 66, 0, 0, 64, 64];
        assert_eq!(encode(&ping), fixture);
        assert_eq!(decode::<ServerMessage>(&fixture).unwrap(), ping);
        let message = ServerMessage::new(ServerPayload::MissionStarted {
            config: MissionConfig::new(123),
        });
        assert_eq!(decode::<ServerMessage>(&encode(&message)).unwrap(), message);
    }

    #[test]
    fn version_seventeen_damage_events_have_stable_fixtures() {
        for (event, fixture) in [
            (GameEvent::ExplosionHeard, vec![17, 5, 42, 9]),
            (
                GameEvent::SubmarineDamaged {
                    cause: crate::DamageCause::DepthCharge,
                },
                vec![17, 5, 42, 10, 0],
            ),
            (
                GameEvent::SubmarineDestroyed {
                    cause: crate::DamageCause::Flooding,
                },
                vec![17, 5, 42, 11, 2],
            ),
        ] {
            let message = ServerMessage::new(ServerPayload::Event { tick: 42, event });
            assert_eq!(encode(&message), fixture);
            assert_eq!(decode::<ServerMessage>(&fixture).unwrap(), message);
        }
        let engineering = crate::EngineeringMeasurements {
            propulsion: crate::PropulsionState::default(),
            battery: 80.0,
            oxygen: 70.0,
            electrical_load: 0.1,
            air_intake_available: false,
            compartments: [crate::CompartmentState {
                integrity: 80.0,
                flooding: 12.0,
                breach_rate: 0.06,
                ..Default::default()
            }; 3],
            damage_history: vec![crate::DamageRecord {
                tick: 42,
                cause: crate::DamageCause::DepthCharge,
                hull_damage: 20.0,
                compartment: Some(1),
                destroyed: false,
            }],
            damage_control: crate::DamageControlStatus::default(),
        };
        assert_eq!(
            decode::<crate::EngineeringMeasurements>(&encode(&engineering)).unwrap(),
            engineering
        );
    }
}
