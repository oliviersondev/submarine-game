use std::fmt::Write as _;

use shared::{DamageCause, GameEvent, MissionReport, MissionReportAction, MissionReportFact};

pub(crate) fn report_text(report: &MissionReport) -> String {
    let elapsed = report.progress.elapsed_seconds.floor() as u64;
    let mut text = format!(
        "Durée : {} min {:02} s\nCoque restante : {:.0}%\n\nCHRONOLOGIE OBSERVABLE\n",
        elapsed / 60,
        elapsed % 60,
        report.hull_integrity,
    );
    if report.timeline_truncated {
        text.push_str("Trace partielle : événements anciens non conservés.\n");
    }
    let mut entries: Vec<_> = report
        .timeline
        .iter()
        .map(|entry| {
            (
                entry.tick,
                match &entry.fact {
                    MissionReportFact::Event(event) => event_description(event),
                    MissionReportFact::Action(action) => action_description(*action),
                },
            )
        })
        .collect();
    if let Some(tick) = report.objective_destroyed_tick {
        entries.push((
            tick,
            "Cargo prioritaire détruit — annonce officielle, sans attribution.".into(),
        ));
        entries.sort_by_key(|(tick, _)| *tick);
    }
    if entries.is_empty() {
        text.push_str("Aucun événement conservé dans la trace de ce poste.\n");
    }
    for (tick, description) in entries {
        let seconds = tick / 20;
        let _ = writeln!(
            text,
            "{:02}:{:02}.{:02} — {description}",
            seconds / 60,
            seconds % 60,
            (tick % 20) * 5
        );
    }
    if let Some(pilot) = &report.navigation {
        let _ = writeln!(
            text,
            "\nPILOTAGE — dernières consignes\nCap {:.0}° · vitesse {:.1} nd · profondeur {:.0} m",
            pilot.ordered_heading, pilot.ordered_speed, pilot.ordered_depth
        );
    }
    if let Some(ammo) = report.ammunition {
        let _ = writeln!(
            text,
            "\nMunitions en fin de mission : {} en réserve, {} tubes chargés.",
            ammo.reserve, ammo.loaded_tubes
        );
    }
    if let Some(engineering) = &report.engineering {
        let _ = writeln!(
            text,
            "\nINGÉNIERIE — état final\nBatterie : {}% · oxygène : {}% · charge : {} %/s",
            display_tenth(engineering.battery),
            display_tenth(engineering.oxygen),
            display_tenth(engineering.electrical_load)
        );
        for (index, compartment) in engineering.compartments.iter().enumerate() {
            let _ = writeln!(
                text,
                "Compartiment {} : intégrité {}%, eau {}%, feu {}%.",
                index + 1,
                display_tenth(compartment.integrity),
                display_tenth(compartment.flooding),
                display_tenth(compartment.fire)
            );
        }
        if !engineering.damage_history.is_empty() {
            text.push_str("Historique conservé des dégâts propres :\n");
            for damage in &engineering.damage_history {
                let _ = writeln!(
                    text,
                    "Tick {} — {} : {:.1} pts de coque.",
                    damage.tick,
                    cause_label(damage.cause),
                    damage.hull_damage
                );
            }
        }
    }
    text
}

fn display_tenth(value: f32) -> String {
    if value > 0.0 && value < 0.05 {
        "<0.1".into()
    } else {
        format!("{value:.1}")
    }
}

fn action_description(action: MissionReportAction) -> String {
    match action {
        MissionReportAction::Heading(value) => format!("Consigne de cap demandée : {value:.0}°."),
        MissionReportAction::Depth(value) => {
            format!("Consigne de profondeur demandée : {value:.0} m.")
        }
        MissionReportAction::Speed(value) => {
            format!("Consigne de vitesse demandée : {value:.1} nd.")
        }
        MissionReportAction::PilotOrder => "Ordre transmis au pilote automatique.".into(),
        MissionReportAction::ActivePing => "Émission sonar demandée et acceptée.".into(),
        MissionReportAction::VisualEstimateShared => "Estimation visuelle transmise.".into(),
        MissionReportAction::TubeConfigured => "Configuration du tube acceptée.".into(),
        MissionReportAction::ShotAuthorized => "Autorisation de tir donnée.".into(),
        MissionReportAction::DamageControlStarted => {
            "Intervention de contrôle des dégâts engagée.".into()
        }
        MissionReportAction::DamageControlCancelled => {
            "Demande d’annulation de contrôle des dégâts acceptée.".into()
        }
    }
}

fn cause_label(cause: DamageCause) -> &'static str {
    match cause {
        DamageCause::DepthCharge => "charge de profondeur",
        DamageCause::Pressure => "pression",
        DamageCause::Flooding => "voie d’eau",
        DamageCause::Fire => "incendie",
    }
}

fn event_description(event: &GameEvent) -> String {
    match event {
        GameEvent::AlertRaised(kind) => format!("Alerte à bord : {kind:?}"),
        GameEvent::AlertCleared(kind) => format!("Alerte levée : {kind:?}"),
        GameEvent::EmergencySurfaceStarted => "Remontée d’urgence engagée.".into(),
        GameEvent::SystemDamaged(system) => format!("Système indisponible : {system:?}."),
        GameEvent::SystemRepaired(system) => format!("Système réparé : {system:?}."),
        GameEvent::TorpedoFired { bearing } => format!("Tir parti au relèvement {bearing:.0}° ; impact non confirmé par ce fait."),
        GameEvent::TorpedoImpact { .. } => "Impact signalé, sans identification du bâtiment ni bilan des dégâts.".into(),
        GameEvent::TorpedoExpired { .. } => "Fin de course signalée ; ce fait ne confirme pas un échec du tir.".into(),
        GameEvent::SonarPingHeard { bearing, bearing_uncertainty } => format!("Ping entendu à {bearing:.0}° ± {bearing_uncertainty:.0}° ; ne confirme pas la détection du sous-marin."),
        GameEvent::ExplosionHeard => "Explosion entendue ; source non établie par ce fait.".into(),
        GameEvent::SubmarineDamaged { cause } => format!("Dégâts propres : {}.", cause_label(*cause)),
        GameEvent::SubmarineDestroyed { cause } => format!("Sous-marin perdu : {}.", cause_label(*cause)),
        GameEvent::SurfaceExplosionObserved { bearing, .. } => format!("Gerbe observée à {bearing:.0}° ; aucun lien établi avec un tir."),
        GameEvent::ObjectiveDestroyed => "Cargo prioritaire détruit — annonce officielle, sans attribution.".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::{GameEvent, MissionBriefing, MissionPhase, MissionProgress, MissionReportEntry};

    #[test]
    fn report_shows_only_supplied_observations_without_attributing_the_objective() {
        let mut report = MissionReport {
            progress: MissionProgress {
                briefing: MissionBriefing::level_one(1),
                phase: MissionPhase::Victory,
                elapsed_seconds: 90.0,
            },
            hull_integrity: 93.0,
            objective_destroyed_tick: Some(40),
            timeline: vec![MissionReportEntry {
                tick: 40,
                fact: MissionReportFact::Event(GameEvent::SonarPingHeard {
                    bearing: 25.0,
                    bearing_uncertainty: 5.0,
                }),
            }],
            timeline_truncated: true,
            engineering: None,
            ammunition: None,
            navigation: None,
        };
        let text = report_text(&report);
        assert!(text.contains("Cargo prioritaire détruit"));
        assert!(text.contains("sans attribution"));
        assert!(text.contains("Ping entendu"));
        assert!(text.contains("ne confirme pas"));
        assert!(text.contains("Coque restante : 93%"));
        assert!(text.contains("Trace partielle"));
        assert!(!text.contains("Batterie"));
        assert!(!text.contains("Munitions"));
        report.timeline.clear();
        report.objective_destroyed_tick = None;
        let text = report_text(&report);
        assert!(!text.contains("Cargo prioritaire détruit"));
        assert!(!text.contains("Ping entendu"));
    }

    #[test]
    fn cancellation_entry_reports_an_accepted_request_not_a_confirmed_effect() {
        let report = MissionReport {
            progress: MissionProgress {
                briefing: MissionBriefing::level_one(1),
                phase: MissionPhase::Victory,
                elapsed_seconds: 1.0,
            },
            hull_integrity: 100.0,
            objective_destroyed_tick: None,
            timeline: vec![MissionReportEntry {
                tick: 1,
                fact: MissionReportFact::Action(MissionReportAction::DamageControlCancelled),
            }],
            timeline_truncated: false,
            engineering: None,
            ammunition: None,
            navigation: None,
        };
        let text = report_text(&report);
        assert!(text.contains("Demande d’annulation de contrôle des dégâts acceptée"));
        assert!(!text.contains("Intervention de contrôle des dégâts annulée"));
    }

    #[test]
    fn engineering_report_does_not_round_away_small_positive_values() {
        let report = MissionReport {
            progress: MissionProgress {
                briefing: MissionBriefing::level_one(1),
                phase: MissionPhase::Victory,
                elapsed_seconds: 1.0,
            },
            hull_integrity: 100.0,
            objective_destroyed_tick: None,
            timeline: vec![],
            timeline_truncated: false,
            engineering: Some(shared::EngineeringMeasurements {
                propulsion: Default::default(),
                battery: 0.0,
                oxygen: 0.0,
                electrical_load: 0.1,
                air_intake_available: true,
                compartments: [
                    shared::CompartmentState {
                        flooding: 0.02,
                        fire: 0.3,
                        ..Default::default()
                    },
                    shared::CompartmentState::default(),
                    shared::CompartmentState::default(),
                ],
                damage_history: vec![],
                damage_control: Default::default(),
            }),
            ammunition: None,
            navigation: None,
        };
        let text = report_text(&report);
        assert!(text.contains("charge : 0.1 %/s"));
        assert!(text.contains("oxygène : 0.0%"));
        assert!(text.contains("eau <0.1%, feu 0.3%"));
        assert!(text.contains("eau 0.0%, feu 0.0%"));
    }
}
