mod damage;
mod depth_charges;
mod detection;
mod enemy_ai;
#[cfg(test)]
mod mission_tests;
mod periscope;
mod tracks;
mod visual_detection;
mod weapons;
mod world;

use shared::{
    AcousticLevel, AlertKind, BallastState, DiveState, GameEvent, MissionConfig, PilotOrder,
    PlayerCommand, ProtocolError, SonarMeasurements, SonarObservation, SubmarineState,
    TacticalMeasurements, TrackId, ALERT_KINDS,
};

use tracks::{TrackError, Tracker};
use world::World;

const KNOTS_TO_METERS_PER_SECOND: f32 = 0.514_444;
const PASSIVE_INTERVAL_TICKS: u64 = 20;
const PING_COOLDOWN_SECONDS: f32 = 8.0;

#[derive(Debug, Clone, PartialEq)]
pub enum SimulationError {
    Weapons(ProtocolError),
    DamageControl(ProtocolError),
    Periscope(ProtocolError),
    TrackNotFound(TrackId),
    InvalidTrackMerge,
    SonarPingCoolingDown,
    SubmarineDestroyed,
    MissionFinished,
}

impl From<TrackError> for SimulationError {
    fn from(error: TrackError) -> Self {
        match error {
            TrackError::NotFound(id) => Self::TrackNotFound(id),
            TrackError::InvalidMerge => Self::InvalidTrackMerge,
        }
    }
}

impl From<SimulationError> for ProtocolError {
    fn from(error: SimulationError) -> Self {
        match error {
            SimulationError::Weapons(error) => error,
            SimulationError::DamageControl(error) => error,
            SimulationError::Periscope(error) => error,
            SimulationError::TrackNotFound(id) => Self::TrackNotFound(id),
            SimulationError::InvalidTrackMerge => Self::InvalidTrackMerge,
            SimulationError::SonarPingCoolingDown => Self::SonarPingCoolingDown,
            SimulationError::SubmarineDestroyed => Self::SubmarineDestroyed,
            SimulationError::MissionFinished => Self::MissionFinished,
        }
    }
}

pub struct Simulation {
    pub state: SubmarineState,
    pub config: MissionConfig,
    pub tick: u64,
    active_alerts: [bool; ALERT_KINDS.len()],
    world: World,
    tracker: Tracker,
    observations: Vec<SonarObservation>,
    next_observation_id: u64,
    ping_cooldown_remaining: f32,
    weapons: weapons::Weapons,
    damage: damage::Damage,
    periscope: periscope::Periscope,
    mission: shared::MissionProgress,
}

#[cfg(test)]
mod visual_fire_tests {
    use super::*;
    use shared::{ShotSettings, ShotTarget, VisualContactId};

    #[test]
    fn distant_visual_impact_is_observed_once_only_when_scope_is_watching() {
        fn attack(watching: bool) -> (Simulation, Vec<GameEvent>) {
            let mut sim = observed();
            sim.world.vessels.truncate(1);
            sim.world.vessels[0].y = 7000.0;
            sim.world.vessels[0].speed = 0.0;
            sim.apply_command(PlayerCommand::DesignateVisualTarget {
                contact: VisualContactId(1),
                distance: 7000.0,
                heading: 0.0,
                speed: 0.0,
            })
            .unwrap();
            if !watching {
                sim.apply_command(PlayerCommand::SetPeriscopeRaised(false))
                    .unwrap();
            }
            sim.apply_command(PlayerCommand::OrderWeaponsBot {
                target: ShotTarget::Visual(1),
            })
            .unwrap();
            for _ in 0..800 {
                sim.tick(0.05);
                sim.automate_weapons(true, false);
            }
            let settings = sim.weapons_measurements().tubes[0].settings.unwrap();
            sim.apply_command(PlayerCommand::AuthorizeShot { tube: 0, settings })
                .unwrap();
            sim.automate_weapons(true, false);
            let mut events = vec![];
            for _ in 0..7000 {
                events.extend(sim.tick(0.05));
            }
            assert!(!sim.world.vessels[0].afloat());
            // A visual plume is not a precise tracking update of an own torpedo.
            assert_eq!(sim.weapons_measurements().torpedoes.len(), 1);
            (sim, events)
        }
        let (mut hidden, events) = attack(false);
        assert!(!events.iter().any(|e| matches!(
            e,
            GameEvent::SurfaceExplosionObserved { .. }
                | GameEvent::ExplosionHeard
                | GameEvent::TorpedoImpact { .. }
        )));
        hidden
            .apply_command(PlayerCommand::SetPeriscopeRaised(true))
            .unwrap();
        assert!(!hidden
            .tick(0.05)
            .iter()
            .any(|e| matches!(e, GameEvent::SurfaceExplosionObserved { .. })));
        let (_, events) = attack(true);
        assert_eq!(
            events
                .iter()
                .filter(|e| matches!(e, GameEvent::SurfaceExplosionObserved { .. }))
                .count(),
            1
        );
        assert!(!events.iter().any(|e| matches!(
            e,
            GameEvent::ExplosionHeard | GameEvent::TorpedoImpact { .. }
        )));
    }

    fn observed() -> Simulation {
        let mut sim = Simulation::new();
        sim.world.vessels[0].x = 0.0;
        sim.world.vessels[0].y = 1000.0;
        sim.world.vessels[0].heading = 90.0;
        sim.world.vessels[0].speed = 8.0;
        sim.apply_command(PlayerCommand::SetPeriscopeRaised(true))
            .unwrap();
        let token = sim.periscope_measurements().silhouettes[0].observation_id;
        sim.apply_command(PlayerCommand::CreateVisualContact {
            observation_id: token,
        })
        .unwrap();
        sim
    }

    fn designate(sim: &mut Simulation) {
        sim.apply_command(PlayerCommand::DesignateVisualTarget {
            contact: VisualContactId(1),
            distance: 1000.0,
            heading: 90.0,
            speed: 8.0,
        })
        .unwrap();
    }

    #[test]
    fn visual_bot_prepares_without_any_sonar_track_and_waits_for_authorization() {
        let mut sim = observed();
        designate(&mut sim);
        sim.apply_command(PlayerCommand::SetPeriscopeRaised(false))
            .unwrap();
        sim.apply_command(PlayerCommand::OrderWeaponsBot {
            target: ShotTarget::Visual(1),
        })
        .unwrap();
        // Advance procedures without invoking sonar acquisition at all.
        for _ in 0..800 {
            sim.weapons
                .update(0.05, &mut sim.world, sim.config.weapons, &sim.state);
            assert!(sim.automate_weapons(true, false).is_empty());
        }
        assert!(sim.sonar_measurements().tracks.is_empty());
        let w = sim.weapons_measurements();
        assert_eq!(w.tubes[0].phase, shared::TubePhase::Ready);
        assert!(!w.tubes[0].authorized);
        assert!(w.torpedoes.is_empty());
        let settings = w.tubes[0].settings.unwrap();
        assert_eq!(settings, ShotSettings::for_source(ShotTarget::Visual(1)));
        designate(&mut sim);
        sim.apply_command(PlayerCommand::OrderWeaponsBot {
            target: ShotTarget::Visual(2),
        })
        .unwrap();
        assert!(sim.automate_weapons(true, false).is_empty());
        let settings = sim.weapons_measurements().tubes[0].settings.unwrap();
        assert_eq!(settings.target, ShotTarget::Visual(2));
        assert!(!sim.weapons_measurements().tubes[0].authorized);
        sim.apply_command(PlayerCommand::AuthorizeShot { tube: 0, settings })
            .unwrap();
        assert!(sim
            .automate_weapons(true, false)
            .iter()
            .any(|e| matches!(e, GameEvent::TorpedoFired { .. })));
    }

    #[test]
    fn hidden_target_motion_does_not_change_estimate_or_solution_and_expiry_does_not_track_it() {
        let mut sim = observed();
        sim.apply_command(PlayerCommand::SetPeriscopeRaised(false))
            .unwrap();
        sim.state.x = 200.0;
        sim.state.y = -300.0;
        designate(&mut sim);
        let estimate = sim.weapons_measurements().visual_target.unwrap();
        assert_eq!((estimate.origin_x, estimate.origin_y), (0.0, 0.0));
        sim.apply_command(PlayerCommand::LoadTube(0)).unwrap();
        sim.weapons
            .update(20.0, &mut sim.world, sim.config.weapons, &sim.state);
        let settings = ShotSettings::for_source(ShotTarget::Visual(1));
        sim.apply_command(PlayerCommand::ConfigureShot { tube: 0, settings })
            .unwrap();
        let before = sim.weapons_measurements();
        sim.world.vessels[0].x = 100_000.0;
        sim.world.vessels[0].heading = 270.0;
        sim.world.vessels[0].speed = 30.0;
        sim.update_periscope(121.0);
        assert!(sim.visual_contacts(false).is_empty());
        assert_eq!(sim.weapons_measurements(), before);
        assert!(sim
            .apply_command(PlayerCommand::DesignateVisualTarget {
                contact: VisualContactId(1),
                distance: 1000.0,
                heading: 90.0,
                speed: 8.0,
            })
            .is_err());
    }

    #[test]
    fn visual_replay_is_deterministic() {
        fn run() -> Vec<shared::WeaponsMeasurements> {
            let mut sim = observed();
            designate(&mut sim);
            sim.apply_command(PlayerCommand::SetPeriscopeRaised(false))
                .unwrap();
            sim.apply_command(PlayerCommand::OrderWeaponsBot {
                target: ShotTarget::Visual(1),
            })
            .unwrap();
            (0..900)
                .map(|_| {
                    sim.tick(0.05);
                    sim.automate_weapons(true, false);
                    if sim.weapons_measurements().tubes[0].phase == shared::TubePhase::Ready {
                        let settings = sim.weapons_measurements().tubes[0].settings.unwrap();
                        sim.apply_command(PlayerCommand::AuthorizeShot { tube: 0, settings })
                            .unwrap();
                    }
                    sim.weapons_measurements()
                })
                .collect()
        }
        assert_eq!(run(), run());
    }
}

impl Simulation {
    pub fn new() -> Self {
        Self::with_config(MissionConfig::new(0))
    }

    pub fn with_config(config: MissionConfig) -> Self {
        let mut sim = Self {
            state: SubmarineState::default(),
            config,
            tick: 0,
            active_alerts: [false; ALERT_KINDS.len()],
            world: World::new(config.seed),
            tracker: Tracker::default(),
            observations: Vec::new(),
            next_observation_id: 0,
            ping_cooldown_remaining: 0.0,
            weapons: weapons::Weapons::new(),
            damage: damage::Damage::default(),
            periscope: periscope::Periscope::default(),
            mission: shared::MissionProgress {
                briefing: shared::MissionBriefing::level_one(config.seed),
                phase: shared::MissionPhase::Attack,
                elapsed_seconds: 0.0,
            },
        };
        sim.update_periscope(0.0);
        sim
    }

    pub fn tick(&mut self, dt: f32) -> Vec<GameEvent> {
        if !dt.is_finite() || dt <= 0.0 {
            return vec![];
        }
        if self.mission.phase.finished() {
            return vec![];
        }
        self.mission.elapsed_seconds += f64::from(dt);
        if self.damage_summary().destroyed {
            self.mission.phase = shared::MissionPhase::Defeat(shared::MissionDefeat::SubmarineLost);
            self.tick = self.tick.wrapping_add(1);
            self.update_periscope(dt);
            return vec![];
        }
        let mut events = self.sync_systems();
        self.update_dive_state();
        self.enforce_air_intake_constraints();
        self.update_heading(dt);
        self.update_depth(dt);
        self.update_dive_state();
        self.enforce_air_intake_constraints();
        self.update_speed(dt);
        self.update_position(dt);
        self.update_resources(dt);
        self.update_acoustic_signature();
        self.sanitize_state();
        // Enforce automatic lowering before enemy lookouts sample this tick.
        self.update_periscope(0.0);
        self.world.observe_periscope(
            dt,
            &self.state,
            self.tick.wrapping_add(1),
            self.config.escort.visual,
            self.periscope.raised(),
        );
        events.extend(self.world.update(
            dt,
            &self.state,
            self.tick.wrapping_add(1),
            self.config.escort,
        ));
        self.ping_cooldown_remaining = (self.ping_cooldown_remaining - dt).max(0.0);
        self.tick = self.tick.wrapping_add(1);
        let mut exploded = Vec::new();
        self.world.charges.retain_mut(|charge| {
            if charge.advance(dt) {
                exploded.push(charge.clone());
                false
            } else {
                true
            }
        });
        for charge in exploded {
            let distance = charge.distance(self.state.x, self.state.y, self.state.depth);
            if charge.audible_at(distance) {
                events.push(GameEvent::ExplosionHeard);
            }
            // Local damage is real physics, not an observation fed back to the AI.
            let dx = charge.x - self.state.x;
            let dy = charge.y - self.state.y;
            let angle = self.state.heading.to_radians();
            let longitudinal = dx * angle.sin() + dy * angle.cos();
            let compartment = if longitudinal > 10.0 {
                0
            } else if longitudinal < -10.0 {
                2
            } else {
                1
            };
            events.extend(self.damage.hit(
                &mut self.state.hull_integrity,
                charge.damage_at(distance),
                compartment,
                self.tick,
                self.config.damage,
            ));
        }
        self.damage.advance_control(dt, self.state.battery > 0.0);
        events.extend(self.damage.advance(
            &mut self.state.hull_integrity,
            dt,
            self.state.depth,
            self.config.submarine.crush_depth,
            self.tick,
            self.config.damage,
        ));
        events.extend(self.sync_systems());
        if self.damage_summary().destroyed {
            self.state.speed = 0.0;
            self.state.vertical_speed = 0.0;
            self.state.turn_rate = 0.0;
        }
        self.tracker.update(self.tick, &self.state, dt);
        if self.tick % PASSIVE_INTERVAL_TICKS == 0 && self.damage.available(shared::SystemId::Sonar)
        {
            let observations = detection::passive_observations(
                &self.world,
                &self.state,
                self.config.seed,
                self.tick,
                &mut self.next_observation_id,
            );
            self.record_observations(observations);
        }
        events.extend(
            self.weapons
                .update(dt, &mut self.world, self.config.weapons, &self.state),
        );
        events.extend(self.update_alerts());
        self.update_periscope(dt);
        for (x, y) in self.weapons.take_impacts() {
            if let Some(observation) =
                self.periscope
                    .observe_explosion(x, y, &self.state, self.config.periscope)
            {
                events.push(observation);
            }
        }
        self.update_mission(&mut events);
        events
    }

    pub fn mission_progress(&self) -> shared::MissionProgress {
        self.mission
    }

    fn update_mission(&mut self, events: &mut Vec<GameEvent>) {
        use shared::{MissionDefeat, MissionPhase};
        if self.mission.phase.finished() {
            return;
        }
        // Own loss takes priority, including on the extraction tick.
        if self.damage_summary().destroyed {
            self.mission.phase = MissionPhase::Defeat(MissionDefeat::SubmarineLost);
            return;
        }
        if self.mission.phase == MissionPhase::Attack {
            // This index remains private to simulation. The briefing only names a profile.
            let Some(target) = self.world.vessels.get((self.config.seed % 2) as usize) else {
                return;
            };
            if !target.afloat() {
                self.mission.phase = MissionPhase::Extract;
                events.push(GameEvent::ObjectiveDestroyed);
            } else if target.x.abs() > self.mission.briefing.operation_half_extent
                || target.y.abs() > self.mission.briefing.operation_half_extent
            {
                self.mission.phase = MissionPhase::Defeat(MissionDefeat::TargetEscaped);
                return;
            }
        }
        let zone = self.mission.briefing.extraction;
        if self.mission.phase == MissionPhase::Extract
            && (self.state.x - zone.x).hypot(self.state.y - zone.y) <= zone.radius
        {
            self.mission.phase = MissionPhase::Victory;
        }
    }

    pub fn apply_command(
        &mut self,
        command: PlayerCommand,
    ) -> Result<Vec<GameEvent>, SimulationError> {
        if self.damage_summary().destroyed {
            return Err(SimulationError::SubmarineDestroyed);
        }
        if self.mission.phase.finished() {
            return Err(SimulationError::MissionFinished);
        }
        let parameters = self.config.submarine;
        use shared::SystemId;
        let required = match &command {
            PlayerCommand::SetHeading(_)
            | PlayerCommand::SetDepth(_)
            | PlayerCommand::SetBallast(_) => Some(SystemId::Navigation),
            PlayerCommand::SetSpeed(_)
            | PlayerCommand::SetDiesels(true)
            | PlayerCommand::SetElectricMotors(true)
            | PlayerCommand::SetBatteryCharging(true) => Some(SystemId::Engine),
            PlayerCommand::SetVentilation(true) => Some(SystemId::Life),
            PlayerCommand::SonarPing => Some(SystemId::Sonar),
            PlayerCommand::FireTorpedo { .. }
            | PlayerCommand::LoadTube(_)
            | PlayerCommand::ConfigureShot { .. }
            | PlayerCommand::FloodTube(_)
            | PlayerCommand::OpenTube(_)
            | PlayerCommand::AuthorizeShot { .. }
            | PlayerCommand::OrderWeaponsBot { .. } => Some(SystemId::Torpedo),
            _ => None,
        };
        if let Some(id) = required {
            if !self.damage.available(id) {
                return Err(SimulationError::DamageControl(
                    ProtocolError::SystemUnavailable(id),
                ));
            }
        }
        match command {
            PlayerCommand::DesignateVisualTarget {
                contact,
                distance,
                heading,
                speed,
            } => {
                self.update_periscope(0.0);
                let (observation, origin) = self
                    .periscope
                    .firing_observation(contact)
                    .map_err(SimulationError::Periscope)?;
                self.weapons
                    .designate_visual(observation, origin, distance, heading, speed)
                    .map_err(SimulationError::Weapons)?;
            }
            command @ (PlayerCommand::SetPeriscopeRaised(_)
            | PlayerCommand::SetPeriscopeBearing(_)
            | PlayerCommand::CreateVisualContact { .. }
            | PlayerCommand::ShareVisualContact(_)) => {
                self.update_periscope(0.0);
                self.periscope
                    .command(command)
                    .map_err(SimulationError::Periscope)?;
                self.update_periscope(0.0);
            }
            PlayerCommand::SetHeading(value) if value.is_finite() => {
                self.state.ordered_heading = value.rem_euclid(360.0);
            }
            PlayerCommand::SetDepth(value) if value.is_finite() => {
                self.state.ordered_depth = value.clamp(0.0, parameters.crush_depth);
                if self.state.ordered_depth > 0.5 && self.state.emergency_surface {
                    self.state.emergency_surface = false;
                    self.state.ballast = BallastState::Hold;
                }
            }
            PlayerCommand::SetSpeed(value) if value.is_finite() => {
                self.state.ordered_speed = value.clamp(0.0, parameters.max_surface_speed);
            }
            PlayerCommand::SetBallast(ballast) => {
                self.state.ballast = ballast;
            }
            PlayerCommand::EmergencySurface => {
                self.state.emergency_surface = true;
                self.state.ordered_depth = 0.0;
                self.state.ballast = BallastState::Blow;
                return Ok(vec![GameEvent::EmergencySurfaceStarted]);
            }
            PlayerCommand::SetDiesels(enabled) => {
                self.state.propulsion.diesels_on = enabled && self.air_intake_available();
            }
            PlayerCommand::SetElectricMotors(enabled) => {
                self.state.propulsion.electric_motors_on = enabled;
            }
            PlayerCommand::SetVentilation(enabled) => {
                self.state.propulsion.ventilation_on = enabled && self.air_intake_available();
            }
            PlayerCommand::SetBatteryCharging(enabled) => {
                self.state.propulsion.charging = enabled;
            }
            command @ (PlayerCommand::FireTorpedo { .. }
            | PlayerCommand::LoadTube(_)
            | PlayerCommand::ConfigureShot { .. }
            | PlayerCommand::FloodTube(_)
            | PlayerCommand::OpenTube(_)
            | PlayerCommand::CloseTube(_)
            | PlayerCommand::PurgeTube(_)
            | PlayerCommand::AuthorizeShot { .. }
            | PlayerCommand::OrderWeaponsBot { .. }) => {
                return self
                    .weapons
                    .apply(
                        command,
                        &self.state,
                        &self.tracker.shared_estimates(),
                        self.config.weapons,
                    )
                    .map_err(SimulationError::Weapons);
            }
            command @ (PlayerCommand::RepairSystem(_)
            | PlayerCommand::SetCompartmentPump { .. }
            | PlayerCommand::SetCompartmentIsolated { .. }
            | PlayerCommand::StartDamageControl { .. }
            | PlayerCommand::CancelDamageControl) => {
                self.damage
                    .command(command, self.state.battery, self.config.damage)
                    .map_err(SimulationError::DamageControl)?;
            }
            PlayerCommand::SonarPing => {
                if self.ping_cooldown_remaining > 0.0 {
                    return Err(SimulationError::SonarPingCoolingDown);
                }
                self.ping_cooldown_remaining = PING_COOLDOWN_SECONDS;
                let observations = detection::active_observations(
                    &self.world,
                    &self.state,
                    self.config.seed,
                    self.tick,
                    &mut self.next_observation_id,
                );
                self.record_observations(observations);
                self.world
                    .observe_active_ping(&self.state, self.tick, self.config.escort);
            }
            PlayerCommand::MergeTracks { primary, secondary } => {
                self.tracker.merge(primary, secondary)?;
            }
            PlayerCommand::SetTrackShared { track_id, shared } => {
                self.tracker.set_shared(track_id, shared)?;
            }
            PlayerCommand::DropTrack(track_id) => {
                self.tracker.drop_track(track_id)?;
            }
            _ => {}
        }
        Ok(vec![])
    }

    pub fn apply_pilot_order(
        &mut self,
        order: PilotOrder,
    ) -> Result<Vec<GameEvent>, SimulationError> {
        let mut events = Vec::new();
        for command in [
            PlayerCommand::SetHeading(order.heading),
            PlayerCommand::SetSpeed(order.speed),
            PlayerCommand::SetDepth(order.depth),
        ] {
            events.extend(self.apply_command(command)?);
        }
        self.state.ballast = if order.depth > self.state.depth + 1.0 {
            BallastState::Flood
        } else if order.depth + 1.0 < self.state.depth {
            BallastState::Blow
        } else {
            BallastState::Hold
        };
        Ok(events)
    }

    fn update_periscope(&mut self, dt: f32) {
        let destroyed = self.damage_summary().destroyed;
        self.periscope.update(
            &self.world,
            &self.state,
            self.config.periscope,
            destroyed,
            dt,
        );
    }

    pub fn periscope_measurements(&self) -> shared::PeriscopeMeasurements {
        self.periscope.measurements(self.config.periscope)
    }

    pub fn visual_contacts(&self, shared_only: bool) -> Vec<shared::VisualContact> {
        self.periscope.contacts(shared_only)
    }

    pub fn automate_engineer(&mut self) {
        if self.mission.phase.finished() || self.damage_summary().destroyed {
            return;
        }
        let intake = self.air_intake_available();
        for command in self.damage.bot_commands(self.state.battery) {
            let _ = self.apply_command(command);
        }
        for command in [
            PlayerCommand::SetElectricMotors(true),
            PlayerCommand::SetDiesels(intake),
            PlayerCommand::SetVentilation(intake),
            PlayerCommand::SetBatteryCharging(intake && self.state.battery < 99.9),
        ] {
            let _ = self.apply_command(command);
        }
    }

    pub fn damage_summary(&self) -> shared::DamageSummary {
        self.damage.summary(self.state.hull_integrity)
    }

    pub fn compartments(&self) -> [shared::CompartmentState; 3] {
        self.damage.compartments
    }

    pub fn damage_history(&self) -> Vec<shared::DamageRecord> {
        self.damage.history.iter().cloned().collect()
    }

    pub fn damage_control_status(&self) -> shared::DamageControlStatus {
        shared::DamageControlStatus {
            intervention: self.damage.intervention,
            faults: self.damage.faults(),
            systems: shared::SystemId::ALL
                .into_iter()
                .map(|id| {
                    (
                        id,
                        shared::SystemStatus {
                            operational: self.damage.available(id),
                            power: if self.damage.available(id) { 1.0 } else { 0.0 },
                        },
                    )
                })
                .collect(),
        }
    }

    fn sync_systems(&mut self) -> Vec<GameEvent> {
        let mut events = Vec::new();
        for (id, status) in &mut self.state.systems {
            let available = self.damage.available(*id);
            if status.operational != available {
                events.push(if available {
                    GameEvent::SystemRepaired(*id)
                } else {
                    GameEvent::SystemDamaged(*id)
                });
            }
            status.operational = available;
            status.power = if available { 1.0 } else { 0.0 };
        }
        if !self.damage.available(shared::SystemId::Engine) {
            self.state.propulsion.diesels_on = false;
            self.state.propulsion.electric_motors_on = false;
            self.state.propulsion.charging = false;
        }
        if !self.damage.available(shared::SystemId::Life) {
            self.state.propulsion.ventilation_on = false;
        }
        events
    }

    pub fn automate_sonar(&mut self) {
        if self.mission.phase.finished()
            || self.damage_summary().destroyed
            || !self.damage.available(shared::SystemId::Sonar)
        {
            return;
        }
        let track_ids: Vec<_> = self
            .tracker
            .estimates()
            .into_iter()
            .filter(|track| track.confidence >= 60.0 && !track.shared)
            .map(|track| track.id)
            .collect();
        for track_id in track_ids {
            let _ = self.tracker.set_shared(track_id, true);
        }
    }

    pub fn sonar_measurements(&self) -> SonarMeasurements {
        SonarMeasurements {
            operational: self.damage.available(shared::SystemId::Sonar),
            observations: self.observations.clone(),
            tracks: self.tracker.estimates(),
            own_noise: self.state.acoustic_signature,
            ping_cooldown_remaining: self.ping_cooldown_remaining,
        }
    }

    pub fn weapons_measurements(&self) -> shared::WeaponsMeasurements {
        self.weapons.measurements(
            &self.state,
            &self.tracker.shared_estimates(),
            self.config.weapons,
        )
    }

    pub fn automate_weapons(&mut self, weapons_bot: bool, captain_bot: bool) -> Vec<GameEvent> {
        if self.mission.phase.finished()
            || self.damage_summary().destroyed
            || !self.damage.available(shared::SystemId::Torpedo)
        {
            return vec![];
        }
        let tracks = self.tracker.shared_estimates();
        if weapons_bot && captain_bot && self.weapons.needs_bot_order() {
            if let Some(track) = tracks
                .iter()
                .filter(|t| {
                    t.confidence >= 70.0
                        && t.classification == shared::ContactClassification::Merchant
                })
                .find(|t| {
                    weapons::solution(
                        &self.state,
                        &tracks,
                        shared::ShotSettings::for_target(t.id),
                        self.config.weapons,
                    )
                    .is_ok()
                })
            {
                let _ = self.weapons.apply(
                    PlayerCommand::OrderWeaponsBot {
                        target: shared::ShotTarget::Sonar(track.id),
                    },
                    &self.state,
                    &tracks,
                    self.config.weapons,
                );
            }
        }
        self.weapons.automate(
            &self.state,
            &tracks,
            self.config.weapons,
            weapons_bot,
            captain_bot,
        )
    }

    pub fn shared_track_measurements(&self) -> TacticalMeasurements {
        TacticalMeasurements {
            shared_tracks: self.tracker.shared_estimates(),
        }
    }

    pub fn air_intake_available(&self) -> bool {
        self.state.depth <= 0.5 && self.state.dive_state == DiveState::Surface
    }

    pub fn active_alerts(&self) -> Vec<AlertKind> {
        ALERT_KINDS
            .into_iter()
            .zip(self.active_alerts)
            .filter_map(|(alert, active)| active.then_some(alert))
            .collect()
    }

    fn update_heading(&mut self, dt: f32) {
        if !self.damage.available(shared::SystemId::Navigation) {
            self.state.turn_rate = 0.0;
            return;
        }
        let delta = shortest_angle(self.state.heading, self.state.ordered_heading);
        let turn = delta.clamp(
            -self.config.submarine.turn_rate * dt,
            self.config.submarine.turn_rate * dt,
        );
        self.state.heading = (self.state.heading + turn).rem_euclid(360.0);
        self.state.turn_rate = turn / dt;
    }

    fn update_depth(&mut self, dt: f32) {
        let parameters = self.config.submarine;
        let target_rate = if self.state.emergency_surface {
            -parameters.emergency_ascent_speed
        } else if !self.damage.available(shared::SystemId::Navigation) {
            0.0
        } else {
            let error = self.state.ordered_depth - self.state.depth;
            let ballast_factor = match self.state.ballast {
                BallastState::Flood => 1.0,
                BallastState::Blow => -1.0,
                BallastState::Hold => error.clamp(-1.0, 1.0),
            };
            parameters.vertical_speed * ballast_factor
        };

        let flooding_drift =
            self.damage.flooding() / 100.0 * self.config.damage.flooding_sink_speed;
        let target_rate = target_rate + flooding_drift;
        self.state.vertical_speed = target_rate;
        let previous_depth = self.state.depth;
        self.state.depth = (self.state.depth + target_rate * dt).clamp(0.0, parameters.crush_depth);

        if (self.state.ordered_depth - previous_depth).signum()
            != (self.state.ordered_depth - self.state.depth).signum()
            && !self.state.emergency_surface
            && flooding_drift == 0.0
        {
            self.state.depth = self.state.ordered_depth;
            self.state.vertical_speed = 0.0;
            self.state.ballast = BallastState::Hold;
        }
        if self.state.depth <= 0.0 {
            self.state.depth = 0.0;
            self.state.vertical_speed = 0.0;
            self.state.emergency_surface = false;
            self.state.ballast = BallastState::Hold;
        }
    }

    fn update_dive_state(&mut self) {
        self.state.dive_state = if self.state.depth <= 0.5 {
            DiveState::Surface
        } else if self.state.depth <= self.config.submarine.periscope_depth + 0.5 {
            DiveState::Periscope
        } else {
            DiveState::Submerged
        };
    }

    fn enforce_air_intake_constraints(&mut self) {
        if !self.air_intake_available() {
            self.state.propulsion.diesels_on = false;
            self.state.propulsion.ventilation_on = false;
        }
    }

    fn update_speed(&mut self, dt: f32) {
        let parameters = self.config.submarine;
        let max_speed = if self.state.dive_state == DiveState::Surface {
            parameters.max_surface_speed
        } else {
            parameters.max_submerged_speed
        };
        let propulsion_available = (self.air_intake_available()
            && self.state.propulsion.diesels_on)
            || (self.state.propulsion.electric_motors_on && self.state.battery > 0.0);
        let target = if propulsion_available {
            self.state.ordered_speed.min(max_speed)
        } else {
            0.0
        };
        let rate = if target >= self.state.speed {
            parameters.acceleration
        } else {
            parameters.deceleration
        };
        self.state.speed = move_towards(self.state.speed, target, rate * dt);
    }

    fn update_position(&mut self, dt: f32) {
        let distance = self.state.speed * KNOTS_TO_METERS_PER_SECOND * dt;
        let heading = self.state.heading.to_radians();
        self.state.x += heading.sin() * distance;
        self.state.y += heading.cos() * distance;
    }

    fn update_resources(&mut self, dt: f32) {
        let parameters = self.config.submarine;
        let submerged = !self.air_intake_available();
        let speed_ratio = if submerged {
            self.state.speed / parameters.max_submerged_speed
        } else {
            self.state.speed / parameters.max_surface_speed
        }
        .clamp(0.0, 1.0);
        let propulsion_load = if self.state.propulsion.electric_motors_on
            && (submerged || !self.state.propulsion.diesels_on)
        {
            parameters.battery_drain_at_full_speed * speed_ratio.powi(3)
        } else {
            0.0
        };
        let hotel_load = parameters.battery_drain_base;
        let pump_load = self.damage.pumps(self.state.battery > 0.0) as f32
            * self.config.damage.pump_battery_drain;
        self.state.electrical_load = hotel_load + propulsion_load + pump_load;

        let recharge = if self.air_intake_available()
            && self.state.propulsion.diesels_on
            && self.state.propulsion.charging
        {
            parameters.battery_recharge_rate
        } else {
            0.0
        };
        self.state.battery =
            (self.state.battery + (recharge - self.state.electrical_load) * dt).clamp(0.0, 100.0);

        if self.air_intake_available() && self.state.propulsion.ventilation_on {
            self.state.oxygen =
                (self.state.oxygen + parameters.oxygen_ventilation_rate * dt).clamp(0.0, 100.0);
        } else {
            self.state.oxygen =
                (self.state.oxygen - parameters.oxygen_drain_rate * dt).clamp(0.0, 100.0);
        }
        let fire = self.damage.compartments.iter().map(|c| c.fire).sum::<f32>() / 100.0;
        self.state.oxygen =
            (self.state.oxygen - fire * self.config.damage.fire_oxygen_drain * dt).max(0.0);
    }

    fn update_acoustic_signature(&mut self) {
        let parameters = self.config.submarine;
        let max_speed = if self.state.dive_state == DiveState::Surface {
            parameters.max_surface_speed
        } else {
            parameters.max_submerged_speed
        };
        let propeller = (self.state.speed / max_speed).clamp(0.0, 1.0) * 45.0;
        let diesels = if self.state.propulsion.diesels_on {
            25.0
        } else {
            0.0
        };
        let motors = if self.state.propulsion.electric_motors_on && self.state.speed > 0.1 {
            8.0
        } else {
            0.0
        };
        let ventilation = if self.state.propulsion.ventilation_on {
            7.0
        } else {
            0.0
        };
        let cavitation_speed = if self.state.depth < parameters.periscope_depth {
            max_speed * 0.65
        } else {
            max_speed * 0.85
        };
        self.state.cavitating = self.state.speed > cavitation_speed;
        let cavitation = if self.state.cavitating { 35.0 } else { 0.0 };
        self.state.acoustic_signature = (propeller
            + diesels
            + motors
            + ventilation
            + cavitation
            + self.damage.pumps(self.state.battery > 0.0) as f32 * self.config.damage.pump_noise
            + self.weapons.procedure_noise())
        .clamp(0.0, 100.0);
        self.state.acoustic_level = match self.state.acoustic_signature {
            value if value < 10.0 => AcousticLevel::Silent,
            value if value < 25.0 => AcousticLevel::Low,
            value if value < 50.0 => AcousticLevel::Notable,
            value if value < 75.0 => AcousticLevel::Loud,
            _ => AcousticLevel::Critical,
        };
    }

    fn update_alerts(&mut self) -> Vec<GameEvent> {
        let parameters = self.config.submarine;
        let current = [
            self.state.battery <= parameters.low_battery_threshold,
            self.state.oxygen <= parameters.critical_air_threshold,
            self.state.cavitating,
            self.state.depth >= parameters.critical_depth,
            self.state.hull_integrity < 100.0,
            self.damage.flooding() > 0.0,
            self.damage_summary().destroyed,
            self.damage_summary().fire > 0.0,
            self.damage_summary().unavailable_systems > 0,
        ];
        let mut events = Vec::new();
        for (index, alert) in ALERT_KINDS.into_iter().enumerate() {
            match (self.active_alerts[index], current[index]) {
                (false, true) => events.push(GameEvent::AlertRaised(alert)),
                (true, false) => events.push(GameEvent::AlertCleared(alert)),
                _ => {}
            }
        }
        self.active_alerts = current;
        events
    }

    fn sanitize_state(&mut self) {
        let parameters = self.config.submarine;
        for value in [
            &mut self.state.x,
            &mut self.state.y,
            &mut self.state.depth,
            &mut self.state.heading,
            &mut self.state.speed,
            &mut self.state.turn_rate,
            &mut self.state.vertical_speed,
            &mut self.state.battery,
            &mut self.state.oxygen,
            &mut self.state.electrical_load,
            &mut self.state.acoustic_signature,
        ] {
            if !value.is_finite() {
                *value = 0.0;
            }
        }
        self.state.depth = self.state.depth.clamp(0.0, parameters.crush_depth);
        self.state.speed = self.state.speed.clamp(0.0, parameters.max_surface_speed);
        self.state.battery = self.state.battery.clamp(0.0, 100.0);
        self.state.oxygen = self.state.oxygen.clamp(0.0, 100.0);
    }

    fn record_observations(&mut self, samples: Vec<detection::DetectionSample>) {
        for sample in &samples {
            self.tracker.associate(sample, &self.state);
        }
        let observations = samples
            .into_iter()
            .map(|sample| sample.observation)
            .collect::<Vec<_>>();
        self.observations.extend(observations);
        if self.observations.len() > 64 {
            self.observations
                .drain(..self.observations.len().saturating_sub(64));
        }
    }
}

impl Default for Simulation {
    fn default() -> Self {
        Self::new()
    }
}

fn move_towards(current: f32, target: f32, maximum_delta: f32) -> f32 {
    if (target - current).abs() <= maximum_delta {
        target
    } else {
        current + (target - current).signum() * maximum_delta
    }
}

fn shortest_angle(current: f32, target: f32) -> f32 {
    (target - current + 180.0).rem_euclid(360.0) - 180.0
}

#[cfg(test)]
mod tests {
    #[test]
    fn periscope_visual_detection_respects_automatic_lowering_before_sampling() {
        use shared::{PeriscopeBlock, PlayerCommand};
        for outside in [
            None,
            Some(PeriscopeBlock::Depth),
            Some(PeriscopeBlock::Speed),
        ] {
            let mut sim = super::Simulation::new();
            sim.config.escort.passive_range = 0.0;
            sim.config.escort.active_range = 0.0;
            sim.config.escort.visual.escort.acquisition_time = 0.001;
            sim.state.x = sim.world.vessels[2].x + 500.0;
            sim.state.y = sim.world.vessels[2].y;
            sim.state.depth = 12.0;
            sim.apply_command(PlayerCommand::SetPeriscopeRaised(true))
                .unwrap();
            match outside {
                Some(PeriscopeBlock::Depth) => sim.state.depth = 20.0,
                Some(PeriscopeBlock::Speed) => sim.state.speed = 8.0,
                _ => {}
            }
            sim.tick(0.05);
            assert_eq!(sim.world.enemy_track().is_some(), outside.is_none());
            assert_eq!(sim.periscope_measurements().raised, outside.is_none());
        }
    }

    fn advance_seconds(sim: &mut super::Simulation, seconds: u32) {
        for _ in 0..seconds * 20 {
            sim.tick(0.05);
        }
    }

    #[test]
    fn damage_control_recovers_after_impact_without_restoring_hull() {
        use shared::{DamageControlAction as A, PlayerCommand as C, SystemId};
        let mut sim = super::Simulation::new();
        sim.damage
            .hit(&mut sim.state.hull_integrity, 20.0, 2, 0, sim.config.damage);
        sim.apply_command(C::SetCompartmentIsolated {
            compartment: 2,
            isolated: true,
        })
        .unwrap();
        assert_eq!(
            sim.apply_command(C::SetSpeed(4.0)),
            Err(super::SimulationError::DamageControl(
                shared::ProtocolError::SystemUnavailable(SystemId::Engine)
            ))
        );
        sim.apply_command(C::SetCompartmentPump {
            compartment: 2,
            enabled: true,
        })
        .unwrap();
        sim.apply_command(C::StartDamageControl {
            compartment: 2,
            action: A::Extinguish,
        })
        .unwrap();
        advance_seconds(&mut sim, 19);
        assert_eq!(sim.compartments()[2].fire, 0.0);
        sim.apply_command(C::StartDamageControl {
            compartment: 2,
            action: A::SealBreach,
        })
        .unwrap();
        advance_seconds(&mut sim, 21);
        assert_eq!(sim.compartments()[2].breach_rate, 0.0);
        for id in [SystemId::Engine, SystemId::Life] {
            sim.apply_command(C::RepairSystem(id)).unwrap();
            advance_seconds(&mut sim, 26);
        }
        assert!(!sim.damage.available(SystemId::Engine)); // isolation still blocks the repaired system
        sim.apply_command(C::SetCompartmentIsolated {
            compartment: 2,
            isolated: false,
        })
        .unwrap();
        sim.tick(0.05);
        assert!(sim.damage.available(SystemId::Engine));
        sim.apply_command(C::SetElectricMotors(true)).unwrap();
        sim.apply_command(C::SetSpeed(4.0)).unwrap();
        advance_seconds(&mut sim, 10);
        assert!(sim.state.speed > 0.0);
        assert_eq!(sim.damage_summary().flooding, 0.0);
        assert!(sim.state.hull_integrity <= 80.0);
        assert!(!sim.active_alerts().contains(&shared::AlertKind::Fire));
    }

    #[test]
    fn pumps_cost_battery_and_noise_but_not_when_unpowered() {
        let mut pumping = super::Simulation::new();
        let mut quiet = super::Simulation::new();
        pumping
            .apply_command(shared::PlayerCommand::SetCompartmentPump {
                compartment: 0,
                enabled: true,
            })
            .unwrap();
        pumping.tick(1.0);
        quiet.tick(1.0);
        assert!(pumping.state.electrical_load > quiet.state.electrical_load);
        assert!(pumping.state.acoustic_signature > quiet.state.acoustic_signature);
        pumping.state.battery = 0.0;
        pumping.state.propulsion.diesels_on = false;
        pumping.tick(0.05);
        assert_eq!(pumping.damage.pumps(pumping.state.battery > 0.0), 0);
    }

    #[test]
    fn isolated_gouvernes_sonar_and_tubes_block_orders_but_emergency_ascent_survives() {
        let mut sim = charged_simulation();
        sim.world.charges.clear();
        for i in [0, 1] {
            sim.apply_command(shared::PlayerCommand::SetCompartmentIsolated {
                compartment: i,
                isolated: true,
            })
            .unwrap();
        }
        for command in [
            shared::PlayerCommand::SonarPing,
            shared::PlayerCommand::SetHeading(90.0),
            shared::PlayerCommand::LoadTube(0),
        ] {
            assert!(matches!(
                sim.apply_command(command),
                Err(super::SimulationError::DamageControl(
                    shared::ProtocolError::SystemUnavailable(_)
                ))
            ));
        }
        sim.apply_command(shared::PlayerCommand::EmergencySurface)
            .unwrap();
        sim.tick(0.05);
        assert!(sim.state.depth < 100.0);
        assert!(sim
            .active_alerts()
            .contains(&shared::AlertKind::SystemFailure));
        assert!(sim.automate_weapons(true, true).is_empty());
    }

    #[test]
    fn engineer_bot_handles_a_breach_fire_and_systems_with_the_same_commands() {
        let mut sim = super::Simulation::new();
        sim.damage
            .hit(&mut sim.state.hull_integrity, 20.0, 2, 0, sim.config.damage);
        let orders = (
            sim.state.ordered_heading,
            sim.state.ordered_depth,
            sim.state.ordered_speed,
        );
        for _ in 0..5_000 {
            sim.automate_engineer();
            sim.tick(0.05);
        }
        let c = sim.compartments()[2];
        assert_eq!((c.fire, c.breach_rate, c.flooding), (0.0, 0.0, 0.0));
        assert!(!c.isolated);
        assert!(shared::SystemId::ALL
            .into_iter()
            .all(|id| sim.damage.available(id)));
        assert!(!sim.damage_summary().destroyed);
        assert!(sim.state.hull_integrity < 100.0);
        assert_eq!(
            orders,
            (
                sim.state.ordered_heading,
                sim.state.ordered_depth,
                sim.state.ordered_speed
            )
        );
    }

    #[test]
    fn damage_control_and_bot_replay_deterministically() {
        let mut a = super::Simulation::new();
        let mut b = super::Simulation::new();
        for sim in [&mut a, &mut b] {
            sim.damage
                .hit(&mut sim.state.hull_integrity, 20.0, 1, 0, sim.config.damage);
        }
        for _ in 0..4_000 {
            a.automate_engineer();
            b.automate_engineer();
            assert_eq!(a.tick(0.05), b.tick(0.05));
        }
        assert_eq!(a.state, b.state);
        assert_eq!(a.damage_history(), b.damage_history());
        assert_eq!(a.compartments(), b.compartments());
        assert_eq!(a.damage_control_status(), b.damage_control_status());
    }

    #[test]
    fn acoustic_contact_can_produce_real_damage_without_injected_enemy_tracks() {
        let mut sim = super::Simulation::new();
        let escort = &sim.world.vessels[2];
        sim.state.x = escort.x;
        sim.state.y = escort.y;
        sim.state.depth = 100.0;
        sim.state.ordered_depth = 100.0;
        sim.apply_command(shared::PlayerCommand::SonarPing).unwrap();
        let mut explosions = 0;
        for _ in 0..800 {
            explosions += sim
                .tick(0.05)
                .iter()
                .filter(|e| matches!(e, shared::GameEvent::ExplosionHeard))
                .count();
        }
        assert!(explosions > 0);
        assert!(sim.state.hull_integrity < 100.0);
        assert!(sim.damage_summary().flooding > 0.0);
        assert!(!sim.damage_history().is_empty());
    }

    fn charged_simulation() -> super::Simulation {
        let mut sim = super::Simulation::new();
        sim.state.depth = 100.0;
        sim.state.ordered_depth = 100.0;
        sim.world.charges =
            crate::depth_charges::Charge::salvo(0.0, 0.0, 0.0, sim.config.escort.attack);
        sim
    }

    #[test]
    fn a_maneuver_after_release_can_avoid_damage_but_not_the_audible_explosion() {
        let mut stationary = charged_simulation();
        let mut evasive = charged_simulation();
        evasive.state.x = 200.0;
        let a = stationary.tick(20.0);
        let b = evasive.tick(20.0);
        assert!(stationary.state.hull_integrity < 100.0);
        assert_eq!(evasive.state.hull_integrity, 100.0);
        assert!(a.contains(&shared::GameEvent::ExplosionHeard));
        assert!(b.contains(&shared::GameEvent::ExplosionHeard));
        assert!(evasive.damage_history().is_empty());
        assert_eq!(evasive.world.charges.len(), stationary.world.charges.len());
        let flooding = stationary.damage_summary().flooding;
        stationary.tick(0.05);
        assert!(stationary.damage_summary().flooding > flooding);
    }

    #[test]
    fn remote_charges_are_neither_heard_nor_reported_as_damage() {
        let mut sim = charged_simulation();
        sim.state.x = 50_000.0;
        assert!(sim.tick(20.0).is_empty());
        assert_eq!(sim.damage_summary(), shared::DamageSummary::default());
    }

    #[test]
    fn flooding_changes_depth_hold_and_destruction_blocks_commands_and_bots() {
        let mut sim = charged_simulation();
        sim.damage.compartments[0].flooding = 30.0;
        sim.tick(0.05);
        assert!(sim.state.depth > 100.0);
        assert!(sim.state.vertical_speed > 0.0);
        sim.damage.hit(
            &mut sim.state.hull_integrity,
            200.0,
            1,
            sim.tick,
            sim.config.damage,
        );
        let state = sim.state.clone();
        assert_eq!(
            sim.apply_command(shared::PlayerCommand::SetSpeed(8.0)),
            Err(super::SimulationError::SubmarineDestroyed)
        );
        assert!(sim.automate_weapons(true, true).is_empty());
        sim.automate_engineer();
        assert!(sim.tick(0.05).is_empty());
        assert_eq!(sim.state, state);
    }

    #[test]
    fn heavy_flooding_can_overwhelm_emergency_ascent_without_non_finite_state() {
        let mut sim = charged_simulation();
        sim.world.charges.clear();
        for compartment in &mut sim.damage.compartments {
            compartment.flooding = 90.0;
        }
        sim.apply_command(shared::PlayerCommand::EmergencySurface)
            .unwrap();
        sim.tick(0.05);
        assert!(sim.state.vertical_speed > 0.0);
        assert!(sim.state.depth > 100.0);
        for _ in 0..8_000 {
            sim.tick(0.05);
        }
        assert!(sim.state.depth.is_finite());
        assert!(sim.state.depth <= sim.config.submarine.crush_depth);
        assert!(sim.damage_summary().destroyed);
        assert_eq!(
            sim.damage_summary().last_cause,
            Some(shared::DamageCause::Pressure)
        );
    }

    #[test]
    fn combat_damage_and_history_replay_deterministically() {
        let mut a = charged_simulation();
        let mut b = charged_simulation();
        for _ in 0..2_000 {
            assert_eq!(a.tick(0.05), b.tick(0.05));
        }
        assert_eq!(a.state, b.state);
        assert_eq!(a.damage_summary(), b.damage_summary());
        assert_eq!(a.damage_history(), b.damage_history());
        assert_eq!(a.compartments(), b.compartments());
    }

    use super::*;

    fn assert_approx_eq(actual: f32, expected: f32) {
        assert!((actual - expected).abs() < 0.001, "{actual} != {expected}");
    }

    #[test]
    fn commands_set_orders_without_teleporting_state() {
        let mut sim = Simulation::new();
        sim.apply_command(PlayerCommand::SetHeading(90.0)).unwrap();
        sim.apply_command(PlayerCommand::SetSpeed(10.0)).unwrap();
        sim.apply_command(PlayerCommand::SetDepth(50.0)).unwrap();

        assert_eq!(sim.state.ordered_heading, 90.0);
        assert_eq!(sim.state.ordered_speed, 10.0);
        assert_eq!(sim.state.ordered_depth, 50.0);
        assert_eq!(sim.state.heading, 0.0);
        assert_eq!(sim.state.speed, 0.0);
        assert_eq!(sim.state.depth, 0.0);
    }

    #[test]
    fn movement_rates_are_bounded() {
        let mut sim = Simulation::new();
        sim.apply_pilot_order(PilotOrder {
            heading: 90.0,
            speed: 18.0,
            depth: 100.0,
        })
        .unwrap();
        sim.tick(1.0);

        assert_approx_eq(sim.state.heading, sim.config.submarine.turn_rate);
        assert_approx_eq(sim.state.speed, sim.config.submarine.acceleration);
        assert_approx_eq(sim.state.depth, sim.config.submarine.vertical_speed);
    }

    #[test]
    fn non_finite_commands_are_ignored_and_state_stays_finite() {
        let mut sim = Simulation::new();
        sim.apply_command(PlayerCommand::SetHeading(f32::NAN))
            .unwrap();
        sim.apply_command(PlayerCommand::SetDepth(f32::INFINITY))
            .unwrap();
        sim.apply_command(PlayerCommand::SetSpeed(f32::NEG_INFINITY))
            .unwrap();
        sim.tick(0.05);

        assert!(sim.state.x.is_finite());
        assert!(sim.state.y.is_finite());
        assert!(sim.state.depth.is_finite());
        assert!(sim.state.heading.is_finite());
        assert!(sim.state.speed.is_finite());
    }

    #[test]
    fn electrical_consumption_increases_with_speed() {
        let mut slow = submerged_simulation(1.0);
        let mut fast = submerged_simulation(8.0);
        slow.tick(1.0);
        fast.tick(1.0);

        assert!(fast.state.electrical_load > slow.state.electrical_load);
    }

    #[test]
    fn diesels_cannot_run_without_air_intake() {
        let mut sim = submerged_simulation(0.0);
        sim.apply_command(PlayerCommand::SetDiesels(true)).unwrap();
        sim.tick(0.05);
        assert!(!sim.state.propulsion.diesels_on);
    }

    #[test]
    fn battery_recharges_at_surface_and_discharges_submerged() {
        let mut surface = Simulation::new();
        surface.state.battery = 50.0;
        surface.tick(10.0);
        assert!(surface.state.battery > 50.0);

        let mut submerged = submerged_simulation(6.0);
        let initial = submerged.state.battery;
        submerged.tick(10.0);
        assert!(submerged.state.battery < initial);
    }

    #[test]
    fn dive_states_transition_reproducibly() {
        let mut first = Simulation::new();
        let mut second = Simulation::new();
        for sim in [&mut first, &mut second] {
            sim.apply_pilot_order(PilotOrder {
                heading: 0.0,
                speed: 2.0,
                depth: 40.0,
            })
            .unwrap();
            for _ in 0..600 {
                sim.tick(0.05);
            }
        }
        assert_eq!(first.state, second.state);
        assert_eq!(first.state.dive_state, DiveState::Submerged);
    }

    #[test]
    fn threshold_events_are_edge_triggered() {
        let mut sim = submerged_simulation(0.0);
        sim.state.battery = sim.config.submarine.low_battery_threshold;
        assert_eq!(
            sim.tick(0.05),
            vec![GameEvent::AlertRaised(AlertKind::BatteryLow)]
        );
        assert!(sim.tick(0.05).is_empty());
        sim.state.battery = 50.0;
        assert_eq!(
            sim.tick(0.05),
            vec![GameEvent::AlertCleared(AlertKind::BatteryLow)]
        );
    }

    #[test]
    fn emergency_surface_returns_to_surface() {
        let mut sim = submerged_simulation(2.0);
        sim.apply_command(PlayerCommand::EmergencySurface).unwrap();
        for _ in 0..400 {
            sim.tick(0.05);
        }
        assert_eq!(sim.state.depth, 0.0);
        assert_eq!(sim.state.dive_state, DiveState::Surface);
        assert!(!sim.state.emergency_surface);
    }

    #[test]
    fn depth_order_cancels_emergency_ascent() {
        let mut sim = submerged_simulation(2.0);
        sim.apply_command(PlayerCommand::EmergencySurface).unwrap();
        sim.apply_command(PlayerCommand::SetDepth(80.0)).unwrap();
        sim.tick(1.0);

        assert!(!sim.state.emergency_surface);
        assert_eq!(sim.state.ballast, BallastState::Hold);
        assert!(sim.state.depth > 50.0);
    }

    #[test]
    fn engineer_automation_never_issues_pilot_commands() {
        let mut sim = submerged_simulation(2.0);
        sim.state.battery = sim.config.submarine.low_battery_threshold;
        sim.state.oxygen = sim.config.submarine.critical_air_threshold;
        sim.automate_engineer();

        assert!(!sim.state.emergency_surface);
        assert_eq!(sim.state.ordered_depth, 50.0);
    }

    #[test]
    fn same_seed_and_orders_are_deterministic() {
        let config = MissionConfig::new(1234);
        let order = PilotOrder {
            heading: 72.0,
            speed: 7.0,
            depth: 80.0,
        };
        let mut first = Simulation::with_config(config);
        let mut second = Simulation::with_config(config);
        first.apply_pilot_order(order).unwrap();
        second.apply_pilot_order(order).unwrap();
        for _ in 0..100 {
            first.tick(0.05);
            second.tick(0.05);
        }
        assert_eq!(first.state, second.state);
        assert_eq!(first.active_alerts, second.active_alerts);
    }

    #[test]
    fn sonar_world_and_noise_are_deterministic() {
        let mut first = submerged_simulation(0.0);
        let mut second = submerged_simulation(0.0);
        for _ in 0..60 {
            first.tick(0.05);
            second.tick(0.05);
        }

        assert_eq!(first.world, second.world);
        assert_eq!(first.sonar_measurements(), second.sonar_measurements());
        assert_eq!(first.world.vessels.len(), 3);
    }

    #[test]
    fn escort_search_and_audible_events_replay_with_the_same_commands() {
        let mut first = submerged_simulation(0.0);
        let mut second = submerged_simulation(0.0);
        let mut heard_ping = false;
        for tick in 0..4_000 {
            if tick == 0 || tick == 200 {
                assert_eq!(
                    first.apply_command(PlayerCommand::SonarPing),
                    second.apply_command(PlayerCommand::SonarPing)
                );
            }
            let events = first.tick(0.05);
            assert_eq!(events, second.tick(0.05));
            heard_ping |= events
                .iter()
                .any(|e| matches!(e, GameEvent::SonarPingHeard { .. }));
            assert_eq!(first.world, second.world);
            assert_eq!(first.sonar_measurements(), second.sonar_measurements());
        }
        assert!(heard_ping);
        assert_eq!(first.world.escort_ai.phase, enemy_ai::Phase::Escort);
    }

    #[test]
    fn own_noise_reduces_passive_detection_and_never_reveals_distance() {
        let mut quiet = submerged_simulation(0.0);
        let mut loud = Simulation::new();
        loud.state.speed = loud.config.submarine.max_surface_speed;
        loud.state.ordered_speed = loud.state.speed;
        for _ in 0..20 {
            quiet.tick(0.05);
            loud.tick(0.05);
        }

        let quiet_measurements = quiet.sonar_measurements();
        let loud_measurements = loud.sonar_measurements();
        assert!(!quiet_measurements.observations.is_empty());
        assert!(loud_measurements.observations.len() < quiet_measurements.observations.len());
        assert!(quiet_measurements
            .observations
            .iter()
            .all(
                |observation| observation.mode == shared::ObservationMode::Passive
                    && observation.distance.is_none()
                    && observation.distance_uncertainty.is_none()
            ));
    }

    #[test]
    fn repeated_passive_observations_produce_range_without_revealing_it_publicly() {
        let mut sim = submerged_simulation(0.0);
        for _ in 0..60 {
            sim.tick(0.05);
        }

        let measurements = sim.sonar_measurements();
        assert!(measurements
            .observations
            .iter()
            .all(|observation| observation.distance.is_none()
                && observation.distance_uncertainty.is_none()));
        assert!(measurements
            .tracks
            .iter()
            .any(|track| { track.distance.is_some() && track.distance_uncertainty.is_some() }));
    }

    #[test]
    fn repeated_observations_estimate_finite_bounded_motion() {
        let mut sim = submerged_simulation(0.0);
        for _ in 0..80 {
            sim.tick(0.05);
        }

        assert!(sim.sonar_measurements().tracks.iter().any(|track| {
            track.heading.is_some_and(|heading| heading.is_finite())
                && track
                    .speed
                    .is_some_and(|speed| speed.is_finite() && (0.0..=40.0).contains(&speed))
        }));
    }

    #[test]
    fn silent_convoy_keeps_multiple_distinct_tracks() {
        let mut sim = submerged_simulation(0.0);
        for _ in 0..80 {
            sim.tick(0.05);
        }

        let current_tracks = sim
            .sonar_measurements()
            .tracks
            .into_iter()
            .filter(|track| track.last_observation_tick == sim.tick)
            .count();
        assert!(
            current_tracks >= 3,
            "expected a track for each nearby vessel"
        );
    }

    #[test]
    fn active_ping_has_cooldown_and_creates_only_an_imperfect_private_enemy_track() {
        let mut sim = submerged_simulation(0.0);
        sim.apply_command(PlayerCommand::SonarPing).unwrap();

        assert_eq!(
            sim.apply_command(PlayerCommand::SonarPing),
            Err(SimulationError::SonarPingCoolingDown)
        );
        let active = sim.sonar_measurements();
        assert!(active.observations.iter().all(|observation| {
            observation.mode == shared::ObservationMode::Active
                && observation.distance.is_some()
                && observation.distance_uncertainty.is_some()
        }));
        let enemy_track = sim.world.enemy_track().expect("escort should hear ping");
        assert!(enemy_track.2 > 0.0);
        assert_ne!((enemy_track.0, enemy_track.1), (sim.state.x, sim.state.y));

        for _ in 0..160 {
            sim.tick(0.05);
        }
        sim.apply_command(PlayerCommand::SonarPing).unwrap();
    }

    #[test]
    fn active_ping_reuses_tracks_created_by_a_passive_scan_on_the_same_tick() {
        let mut sim = submerged_simulation(0.0);
        for _ in 0..20 {
            sim.tick(0.05);
        }
        let passive_track_count = sim.sonar_measurements().tracks.len();

        sim.apply_command(PlayerCommand::SonarPing).unwrap();

        assert_eq!(sim.sonar_measurements().tracks.len(), passive_track_count);
    }

    #[test]
    fn unobserved_track_loses_confidence_and_drifts() {
        let mut sim = submerged_simulation(0.0);
        for _ in 0..80 {
            sim.tick(0.05);
        }
        let initial = sim
            .sonar_measurements()
            .tracks
            .into_iter()
            .find(|track| track.heading.is_some() && track.distance.is_some())
            .expect("passive scans should establish a moving track");
        sim.world.vessels.clear();
        for _ in 0..100 {
            sim.tick(0.05);
        }
        let drifted = sim
            .sonar_measurements()
            .tracks
            .into_iter()
            .find(|track| track.id == initial.id)
            .unwrap();

        assert!(drifted.confidence < initial.confidence);
        assert!(drifted.bearing_uncertainty > initial.bearing_uncertainty);
        assert!(drifted.distance_uncertainty > initial.distance_uncertainty);
        assert_ne!(drifted.distance, initial.distance);
    }

    #[test]
    fn tracks_can_be_shared_merged_and_dropped() {
        let mut sim = submerged_simulation(0.0);
        sim.apply_command(PlayerCommand::SonarPing).unwrap();
        let tracks = sim.sonar_measurements().tracks;
        assert!(tracks.len() >= 2);
        let primary = tracks[0].id;
        let secondary = tracks[1].id;

        sim.apply_command(PlayerCommand::SetTrackShared {
            track_id: secondary,
            shared: true,
        })
        .unwrap();
        assert_eq!(sim.shared_track_measurements().shared_tracks.len(), 1);

        sim.apply_command(PlayerCommand::MergeTracks { primary, secondary })
            .unwrap();
        let shared = sim.shared_track_measurements().shared_tracks;
        assert_eq!(shared.len(), 1);
        assert_eq!(shared[0].id, primary);

        sim.apply_command(PlayerCommand::DropTrack(primary))
            .unwrap();
        assert!(sim.shared_track_measurements().shared_tracks.is_empty());
        assert_eq!(
            sim.apply_command(PlayerCommand::DropTrack(primary)),
            Err(SimulationError::TrackNotFound(primary))
        );
    }

    #[test]
    fn submarine_can_dive_run_silently_and_resurface_with_resources() {
        let mut sim = Simulation::new();
        sim.apply_pilot_order(PilotOrder {
            heading: 45.0,
            speed: 2.0,
            depth: 40.0,
        })
        .unwrap();
        for _ in 0..600 {
            sim.automate_engineer();
            sim.tick(0.05);
        }

        assert_eq!(sim.state.dive_state, DiveState::Submerged);
        assert_approx_eq(sim.state.depth, 40.0);
        assert!(matches!(
            sim.state.acoustic_level,
            AcousticLevel::Silent | AcousticLevel::Low
        ));

        sim.apply_pilot_order(PilotOrder {
            heading: 45.0,
            speed: 2.0,
            depth: 0.0,
        })
        .unwrap();
        for _ in 0..600 {
            sim.automate_engineer();
            sim.tick(0.05);
        }

        assert_eq!(sim.state.dive_state, DiveState::Surface);
        assert_eq!(sim.state.depth, 0.0);
        assert!(sim.state.battery > 0.0);
        assert!(sim.state.oxygen > 0.0);
    }

    fn submerged_simulation(speed: f32) -> Simulation {
        let mut sim = Simulation::new();
        sim.state.depth = 50.0;
        sim.state.ordered_depth = 50.0;
        sim.state.dive_state = DiveState::Submerged;
        sim.state.speed = speed;
        sim.state.ordered_speed = speed;
        sim.state.propulsion.diesels_on = false;
        sim.state.propulsion.ventilation_on = false;
        sim
    }
}

/// Test-only setup: the next real tick confirms the objective at extraction.
/// Optionally add an unobserved, genuine impact on the other cargo.
#[cfg(feature = "test-fixtures")]
pub fn extraction_report_fixture(secondary_impact: bool) -> Simulation {
    let mut sim = Simulation::with_config(MissionConfig::new(42));
    let impact = |sim: &mut Simulation, index: usize| {
        let vessel = &sim.world.vessels[index];
        let (x, y) = (vessel.x, vessel.y);
        assert_eq!(
            sim.world.impact(
                x,
                y,
                x,
                y,
                2.0,
                shared::WeaponsConfig {
                    damage: 100.0,
                    ..sim.config.weapons
                }
            ),
            Some(true)
        );
    };
    impact(&mut sim, 0);
    if secondary_impact {
        impact(&mut sim, 1);
    }
    assert!(!sim.world.vessels[0].afloat());
    assert_eq!(!sim.world.vessels[1].afloat(), secondary_impact);
    let zone = sim.mission.briefing.extraction;
    sim.state.x = zone.x;
    sim.state.y = zone.y;
    assert_eq!(sim.mission.phase, shared::MissionPhase::Attack);
    assert!(!sim.periscope_measurements().raised);
    sim
}

#[cfg(feature = "test-fixtures")]
pub fn damage_control_report_fixture(active: bool) -> Simulation {
    let mut sim = extraction_report_fixture(false);
    if active {
        sim.damage.compartments[0].fire = 1.0;
        sim.apply_command(PlayerCommand::StartDamageControl {
            compartment: 0,
            action: shared::DamageControlAction::Extinguish,
        })
        .unwrap();
    }
    assert_eq!(sim.damage.intervention.is_some(), active);
    sim
}
