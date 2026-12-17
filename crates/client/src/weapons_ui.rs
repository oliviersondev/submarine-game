use crate::button_activation::{self, ButtonActivated};
use crate::network::{CommandQueue, GameState, LocalPlayer};
use bevy::prelude::*;
use shared::{CrewRole, PlayerCommand, ShotSettings, ShotTarget, TubePhase};

#[derive(Resource)]
pub(crate) struct WeaponUi {
    pub(crate) tube: usize,
    target: Option<ShotTarget>,
    depth: f32,
    heading: f32,
    speed: f32,
    map_x: f32,
    map_y: f32,
    field: u8,
    confirmation: Option<(u8, ShotSettings)>,
    notice: String,
}

impl Default for WeaponUi {
    fn default() -> Self {
        Self {
            tube: 0,
            target: None,
            depth: 4.0,
            heading: 0.0,
            speed: 0.0,
            map_x: 0.0,
            map_y: 1000.0,
            field: 0,
            confirmation: None,
            notice: String::new(),
        }
    }
}

#[derive(Component, Clone, Copy)]
enum Action {
    Target,
    Tube,
    Field,
    Minus,
    Plus,
    Configure,
    Prepare,
    Fire,
    Cancel,
}
#[derive(Component)]
pub(crate) struct WeaponStatus;
#[derive(Component)]
struct ActionLabel(Action);
#[derive(Component)]
struct WeaponSummary;
#[derive(Component)]
struct WeaponGrid;

pub struct WeaponsUiPlugin;
impl Plugin for WeaponsUiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WeaponUi>().add_systems(
            Update,
            (buttons, update, layout)
                .chain()
                .after(crate::network::NetworkReceiveSet),
        );
    }
}

pub fn spawn(parent: &mut ChildSpawnerCommands) {
    parent
        .spawn((
            Node {
                flex_direction: FlexDirection::Column,
                row_gap: px(4),
                width: percent(100),
                flex_shrink: 0.0,
                ..default()
            },
            BackgroundColor(Color::srgb(0.01, 0.055, 0.075)),
        ))
        .with_children(|panel| {
            panel.spawn((
                WeaponSummary,
                Text::new("ARMEMENT"),
                TextFont {
                    font_size: FontSize::Px(12.0),
                    ..default()
                },
                TextColor(Color::srgb(0.8, 0.95, 1.0)),
            ));
            panel
                .spawn((
                    WeaponGrid,
                    Node {
                        display: Display::Grid,
                        grid_template_columns: RepeatedGridTrack::flex(3, 1.0),
                        column_gap: px(4),
                        row_gap: px(4),
                        width: percent(100),
                        flex_shrink: 0.0,
                        ..default()
                    },
                ))
                .with_children(|line| {
                    for action in [
                        Action::Target,
                        Action::Tube,
                        Action::Field,
                        Action::Minus,
                        Action::Plus,
                        Action::Configure,
                        Action::Prepare,
                        Action::Fire,
                        Action::Cancel,
                    ] {
                        let mut button = line.spawn((
                            Button,
                            action,
                            Node {
                                min_height: px(44),
                                min_width: px(0),
                                justify_content: JustifyContent::Center,
                                align_items: AlignItems::Center,
                                padding: UiRect::all(px(4)),
                                ..default()
                            },
                            BackgroundColor(Color::srgb(0.04, 0.18, 0.23)),
                        ));
                        button_activation::enable(&mut button);
                        button.with_children(|button| {
                            button.spawn((
                                ActionLabel(action),
                                Text::new("..."),
                                TextFont {
                                    font_size: FontSize::Px(12.0),
                                    ..default()
                                },
                                TextColor(Color::WHITE),
                                Pickable::IGNORE,
                            ));
                        });
                    }
                });
        });
}

fn layout(
    window: Single<&Window, With<bevy::window::PrimaryWindow>>,
    state: Res<GameState>,
    player: Res<LocalPlayer>,
    mut grids: Query<&mut Node, With<WeaponGrid>>,
) {
    let weapons_human = state.lobby.as_ref().is_some_and(|lobby| lobby.slots.iter().any(|slot| slot.role == CrewRole::Weapons && matches!(slot.occupant, shared::RoleOccupant::Human { .. })));
    let captain_human_weapons = player.role == Some(CrewRole::Captain) && weapons_human;
    let columns = if window.width() >= 960.0 {
        if captain_human_weapons { 8 } else { 9 }
    } else if window.width() >= 600.0 {
        5
    } else {
        3
    };
    for mut node in &mut grids {
        node.grid_template_columns = RepeatedGridTrack::flex(columns, 1.0);
    }
}

fn buttons(
    query: Query<&Action>,
    mut clicks: MessageReader<ButtonActivated>,
    player: Res<LocalPlayer>,
    state: Res<GameState>,
    mut ui: ResMut<WeaponUi>,
    mut commands: ResMut<CommandQueue>,
) {
    if !state.game_started {
        return;
    }
    let Some(role @ (CrewRole::Captain | CrewRole::Weapons)) = player.role else {
        return;
    };
    let Some(weapons) = &state.weapons else {
        return;
    };
    let Some(tactical) = &state.tactical else {
        return;
    };
    for click in clicks.read() {
        let Ok(action) = query.get(click.0) else {
            continue;
        };
        if !matches!(action, Action::Fire) {
            ui.confirmation = None;
        }
        let Some(tube) = weapons.tubes.get(ui.tube) else {
            ui.notice = "Tube indisponible : attendre la synchronisation de l'armement.".into();
            continue;
        };
        match action {
            Action::Tube => {
                ui.tube = (ui.tube + 1) % weapons.tubes.len();
                ui.confirmation = None;
                ui.notice.clear();
                let applied = weapons.tubes.get(ui.tube).and_then(|tube| tube.settings);
                if role == CrewRole::Weapons {
                    // A player's unapplied draft belongs to the tube they just left.
                    restore_tube_draft(&mut ui, applied);
                } else if let Some(settings) = applied
                    .filter(|settings| !matches!(settings.target, ShotTarget::Manual { .. }))
                {
                    // Preserve the existing bot-source prefill for configured tubes.
                    // A blank or manual tube must not replace the Captain's choice.
                    ui.target = Some(settings.target);
                }
            }
            Action::Target => {
                let targets = available_targets(&tactical.shared_tracks, weapons, ui.map_x, ui.map_y, role == CrewRole::Weapons);
                let index = targets.iter().position(|t| Some(*t) == ui.target)
                    .map_or(0, |i| (i + 1) % targets.len().max(1));
                ui.target = targets.get(index).copied();
            }
            Action::Field => ui.field = (ui.field + 1) % 5,
            Action::Minus | Action::Plus if role == CrewRole::Weapons => {
                let delta = if matches!(action, Action::Minus) {
                    -1.0
                } else {
                    1.0
                };
                match ui.field {
                    0 => {
                        ui.depth = (ui.depth + delta).clamp(
                            1.0,
                            state
                                .weapons_config
                                .unwrap_or_default()
                                .max_surface_impact_depth
                                .min(15.0)
                                .max(1.0),
                        )
                    }
                    1 => ui.heading = (ui.heading + delta * 5.0).clamp(-45.0, 45.0),
                    2 => ui.speed = (ui.speed + delta).clamp(-10.0, 10.0),
                    3 => ui.map_x = (ui.map_x + delta * 100.0).clamp(-100_000.0, 100_000.0),
                    _ => ui.map_y = (ui.map_y + delta * 100.0).clamp(-100_000.0, 100_000.0),
                }
            }
            Action::Configure => {
                let Some(target) = ui.target.map(|target| match target {
                    ShotTarget::Manual { .. } => ShotTarget::Manual { map_x: ui.map_x, map_y: ui.map_y },
                    other => other,
                }) else {
                    ui.notice = "Choisir une piste sonar ou une designation visuelle".into();
                    continue;
                };
                if role == CrewRole::Captain && matches!(target, ShotTarget::Manual { .. }) {
                    ui.notice = "Une estimation manuelle ne peut pas etre transmise a l'Armement bot.".into();
                    continue;
                }
                if role == CrewRole::Captain {
                    commands.push(PlayerCommand::OrderWeaponsBot { target });
                } else {
                    commands.push(PlayerCommand::ConfigureShot {
                        tube: ui.tube as u8,
                        settings: ShotSettings {
                            target,
                            depth: ui.depth,
                            heading_correction: ui.heading,
                            speed_correction: ui.speed,
                        },
                    });
                }
                ui.notice = if role == CrewRole::Captain {
                    format!(
                        "Ordre de preparation envoye pour {}. Le bot choisit un tube disponible.",
                        target
                    )
                } else {
                    format!("Configuration envoyee : {} vers tube {}. Attendre la confirmation du serveur.", target, ui.tube + 1)
                };
            }
            Action::Prepare if role == CrewRole::Captain => {
                let Some(settings) = tube.settings else {
                    ui.notice = "Autorisation impossible : ce tube n'a pas de configuration. L'Armement doit d'abord le configurer.".into();
                    continue;
                };
                commands.push(PlayerCommand::AuthorizeShot {
                    tube: ui.tube as u8,
                    settings,
                });
                ui.notice = "Autorisation envoyee".into();
            }
            Action::Prepare => {
                let command = match tube.phase {
                    TubePhase::Empty => PlayerCommand::LoadTube(ui.tube as u8),
                    TubePhase::Loaded => PlayerCommand::FloodTube(ui.tube as u8),
                    TubePhase::Flooded if tube.settings.is_some() => {
                        PlayerCommand::OpenTube(ui.tube as u8)
                    }
                    TubePhase::Flooded => PlayerCommand::PurgeTube(ui.tube as u8),
                    _ => {
                        ui.notice = tube_guidance(weapons, &tactical.shared_tracks, &ui, false, false);
                        continue;
                    }
                };
                commands.push(command);
                ui.notice = "Preparation envoyee".into();
            }
            Action::Cancel if role == CrewRole::Weapons => {
                let command = match tube.phase {
                    TubePhase::Ready => PlayerCommand::CloseTube(ui.tube as u8),
                    TubePhase::Flooded => PlayerCommand::PurgeTube(ui.tube as u8),
                    _ => {
                        ui.notice = format!("Etat du tube : {} ({:.0}s restantes). Fermer un tube ouvert, puis purger une fois la fermeture terminee.", phase_label(tube.phase), tube.remaining_seconds);
                        continue;
                    }
                };
                commands.push(command);
            }
            Action::Fire if role == CrewRole::Weapons => {
                let Some(settings) = tube.settings else {
                    ui.notice = "Tir impossible : aucune cible configuree dans ce tube. Choisir une piste puis Configurer.".into();
                    continue;
                };
                if tube.phase != TubePhase::Ready
                    || !tube.loaded
                    || !tube.authorized
                    || pending_configuration(&ui, tube.settings)
                    || !weapons
                        .solutions
                        .get(ui.tube)
                        .and_then(|s| s.as_ref())
                        .is_some_and(|s| s.launch_allowed)
                {
                    ui.notice = tube_guidance(weapons, &tactical.shared_tracks, &ui, false, false);
                    continue;
                }
                let shot = (ui.tube as u8, settings);
                if ui.confirmation == Some(shot) {
                    commands.push(PlayerCommand::FireTorpedo {
                        tube: ui.tube as u8,
                    });
                    ui.confirmation = None;
                    ui.notice = "Tir envoye".into();
                } else {
                    ui.confirmation = Some(shot);
                    ui.notice = "Appuyer CONFIRMER TIR pour lancer".into();
                }
            }
            _ => {}
        }
    }
}

fn update(
    state: Res<GameState>,
    player: Res<LocalPlayer>,
    mut ui: ResMut<WeaponUi>,
    mut status: Query<&mut Text, With<WeaponStatus>>,
    mut labels: Query<(&ActionLabel, &mut Text), (Without<WeaponStatus>, Without<WeaponSummary>)>,
    mut summary: Query<
        &mut Text,
        (
            With<WeaponSummary>,
            Without<WeaponStatus>,
            Without<ActionLabel>,
        ),
    >,
    mut actions: Query<(&Action, &mut BackgroundColor, &mut Visibility, &mut Node)>,
) {
    let captain = player.role == Some(CrewRole::Captain);
    let weapons_human = state.lobby.as_ref().is_some_and(|lobby| lobby.slots.iter().any(|slot| slot.role == CrewRole::Weapons && matches!(slot.occupant, shared::RoleOccupant::Human { .. })));
    for (action, _, mut visibility, mut node) in &mut actions {
        if matches!(action, Action::Configure) {
            let hide = captain && weapons_human;
            *visibility = if hide { Visibility::Hidden } else { Visibility::Inherited };
            node.display = if hide { Display::None } else { Display::Flex };
        }
    }
    let Some(weapons) = &state.weapons else {
        return;
    };
    if weapons.tubes.is_empty() {
        for mut text in &mut summary {
            **text = "ARMEMENT : en attente des tubes".into();
        }
        ui.confirmation = None;
        for mut text in &mut status {
            **text = "Armement indisponible : aucun tube recu. Attendre la synchronisation.".into();
        }
        for (_, mut color, _, _) in &mut actions {
            *color = BackgroundColor(Color::srgb(0.045, 0.065, 0.075));
        }
        return;
    }
    if ui.tube >= weapons.tubes.len() {
        ui.tube = 0;
        ui.confirmation = None;
        ui.notice.clear();
        if player.role == Some(CrewRole::Weapons) {
            restore_tube_draft(&mut ui, weapons.tubes[0].settings);
        }
    }
    let Some(tube) = weapons.tubes.get(ui.tube) else {
        return;
    };
    for mut text in &mut summary {
        **text = format!(
            "T{} / {} / {:.0}s / AUT. {}",
            ui.tube + 1,
            phase_label(tube.phase),
            tube.remaining_seconds,
            if tube.authorized { "OUI" } else { "NON" }
        );
    }
    let current_solution = weapons.solutions.get(ui.tube).and_then(|s| s.as_ref());
    let tracks = state
        .tactical
        .as_ref()
        .map(|t| t.shared_tracks.as_slice())
        .unwrap_or(&[]);
    let targets = available_targets(tracks, weapons, ui.map_x, ui.map_y, player.role == Some(CrewRole::Weapons));
    let selected_target_is_available = selection_is_available(ui.target, &targets, player.role == Some(CrewRole::Weapons));
    if !selected_target_is_available {
        if let Some(lost) = ui.target {
            ui.notice = format!("Source selectionnee {} perdue ou remplacee. La selection change ; la configuration du tube reste inchangee.", lost);
        }
        ui.target = targets.first().copied();
        ui.confirmation = None;
    } else if matches!(ui.target, Some(ShotTarget::Manual { .. })) {
        // Manual source identity is the variant; coordinates are editable payload.
        ui.target = Some(ShotTarget::Manual { map_x: ui.map_x, map_y: ui.map_y });
    }
    if ui.confirmation.is_some_and(|(index, settings)| {
        index as usize != ui.tube
            || tube.settings != Some(settings)
            || !tube.authorized
            || tube.phase != TubePhase::Ready
            || pending_configuration(&ui, tube.settings)
            || !current_solution.is_some_and(|s| s.launch_allowed)
    }) {
        ui.confirmation = None;
    }
    let solution = current_solution
        .map(|s| {
            format!(
                "Tir {:.0} deg / {:.0}s / {}\n{}",
                s.bearing,
                s.run_seconds,
                s.uncertainty_meters
                    .map_or_else(|| "precision inconnue".into(), |v| format!("+/- {v:.0}m")),
                s.warnings.join(", ")
            )
        })
        .unwrap_or_else(|| "Aucune solution de tir pour ce tube.".into());
    let field = match ui.field {
        0 => format!("Prof. torpille {:.0}m", ui.depth),
        1 => format!("Correction cap cible {:+.0} deg", ui.heading),
        3 => format!("Est. carte X {:.0}m", ui.map_x),
        4 => format!("Est. carte Y {:.0}m", ui.map_y),
        _ => format!("Correction vit. cible {:+.0} kn", ui.speed),
    };
    let feedback = state
        .last_error
        .as_ref()
        .map(|error| {
            format!(
                "Derniere commande refusee : {}",
                crate::render::error_label(error)
            )
        })
        .unwrap_or_else(|| {
            state.last_accepted_command.map_or_else(String::new, |id| {
                format!("Derniere commande acceptee : #{}.", id.0)
            })
        });
    let events = state
        .events
        .iter()
        .rev()
        .filter_map(|(tick, event)| match event {
            shared::GameEvent::SurfaceExplosionObserved { bearing, .. } => Some(format!(
                "[tick {}] Gerbe observee au periscope / {:.0} deg (navire detruit non confirme)",
                tick, bearing
            )),
            shared::GameEvent::ExplosionHeard => Some(format!(
                "[tick {}] Explosion entendue / origine non confirmee",
                tick
            )),
            shared::GameEvent::TorpedoImpact { torpedo_id } => Some(format!(
                "[tick {}] Explosion observee / torpille {}",
                tick, torpedo_id
            )),
            shared::GameEvent::TorpedoExpired { torpedo_id } => Some(format!(
                "[tick {}] Fin de course estimee / torpille {} (impact non confirme)",
                tick, torpedo_id
            )),
            shared::GameEvent::TorpedoFired { bearing } => Some(format!(
                "[tick {}] Torpille lancee / {:.0} deg",
                tick, bearing
            )),
            _ => None,
        })
        .take(6)
        .collect::<Vec<_>>();
    let event = events.into_iter().rev().collect::<Vec<_>>().join("\n");
    let courses = weapons.torpedoes.iter().map(|t| format!(
        "TOR{} : interception dans ~{:.0}s / autonomie ~{:.0}s ({:.0}m) / course estimee, impact non garanti",
        t.id, (t.estimated_intercept_seconds - t.elapsed_seconds).max(0.0),
        t.remaining_meters / (state.weapons_config.unwrap_or_default().torpedo_speed_knots * 0.514444).max(0.1),
        t.remaining_meters)).collect::<Vec<_>>().join("\n");
    let event = format!("{event}\n{courses}");
    let selected = tracks
        .iter()
        .find(|t| Some(ShotTarget::Sonar(t.id)) == ui.target)
        .map(|t| {
            format!(
                "SELECTION : P{} / {:.0} deg / {} / confiance piste {:.0}%\nCible estimee : cap {} / {}",
                t.id.0,
                t.bearing,
                t.distance.map_or("distance inconnue".into(), |v| format!("{v:.0}m")),
                t.confidence,
                t.heading.map_or("inconnu".into(), |v| format!("{v:.0} deg")),
                t.speed.map_or("vitesse inconnue".into(), |v| format!("{v:.1} kn"))
            )
        })
        .or_else(|| weapons.visual_target.filter(|v| Some(ShotTarget::Visual(v.revision)) == ui.target)
            .map(|v| format!("SELECTION : Visuel {} / r{} / {}\nObservation {:.1}s / age {:.0}s / relevement {:.0} deg\nEstimations : {:.0}m / cap {:.0} deg / {:.1} kn (non confirmees)",
                v.contact.0, v.revision, crate::periscope_ui::kind_label(v.kind), v.observed_at, weapons.visual_target_age, v.bearing, v.distance, v.heading, v.speed)))
        .or_else(|| matches!(ui.target, Some(ShotTarget::Manual { .. })).then(|| format!("SELECTION : Estimation manuelle / X {:.0}m / Y {:.0}m (non partagee)", ui.map_x, ui.map_y)))
        .unwrap_or_else(|| "Aucune source de tir : partager une piste sonar ou appliquer une estimation au periscope".into());
    let captain = player.role == Some(CrewRole::Captain);
    let weapons_human = state.lobby.as_ref().is_some_and(|lobby| lobby.slots.iter().any(|slot| slot.role == CrewRole::Weapons && matches!(slot.occupant, shared::RoleOccupant::Human { .. })));
    let guidance = tube_guidance(weapons, tracks, &ui, captain, weapons_human);
    let configured = tube.settings.map_or_else(|| "CONFIGURATION APPLIQUEE : aucune cible.".into(), |s| {
        let target = applied_target_description(s);
        format!("CONFIGURATION APPLIQUEE : {} / torpille {:.0}m / correction cap {:+.0} deg / vit. {:+.0} kn", target, s.depth, s.heading_correction, s.speed_correction)
    });
    for mut text in &mut status {
        **text = format!("{}\nTUBE {} {} // {} / {:.0}s\nReserve {} / courses suivies {} / autorisation {}\n{}\n{}\n{}\n{}\nDerniere action locale : {}\n{}",
            selected,
            ui.tube + 1, if ui.tube == 4 { "ARR" } else { "AV" }, phase_label(tube.phase), tube.remaining_seconds,
            weapons.reserve, weapons.torpedoes.len(), if tube.authorized { "OUI" } else { "NON" },
            configured, guidance, solution, feedback, ui.notice, event);
    }
    for (ActionLabel(action), mut text) in &mut labels {
        **text = match action {
            Action::Target => format!(
                "Source {} >",
                ui.target.map_or("---".into(), |id| id.to_string())
            ),
            Action::Tube => format!("Tube {} >", ui.tube + 1),
            Action::Field => field.clone(),
            Action::Minus => "-".into(),
            Action::Plus => "+".into(),
            Action::Configure => if captain { "Ordre bot" } else { "Configurer" }.into(),
            Action::Prepare => {
                if captain {
                    "Autoriser".into()
                } else {
                    match tube.phase {
                        TubePhase::Empty => "Charger",
                        TubePhase::Loaded => "Inonder",
                        TubePhase::Flooded if tube.settings.is_some() => "Ouvrir",
                        TubePhase::Flooded => "Purger",
                        TubePhase::Ready => "Tube ouvert",
                        _ => "Attendre...",
                    }
                    .into()
                }
            }
            Action::Fire => if captain {
                "Tir : Armement"
            } else if ui.confirmation.is_some() {
                "CONFIRMER TIR"
            } else {
                "Tirer..."
            }
            .into(),
            Action::Cancel => if captain {
                "Armement uniquement"
            } else {
                "Fermer / purger"
            }
            .into(),
        };
    }
    for (action, mut color, mut visibility, mut node) in &mut actions {
        if matches!(action, Action::Configure) && captain {
            *visibility = if weapons_human { Visibility::Hidden } else { Visibility::Inherited };
            node.display = if weapons_human { Display::None } else { Display::Flex };
        }
        let enabled = match action {
            Action::Target => !targets.is_empty(),
            Action::Tube | Action::Field => true,
            Action::Minus | Action::Plus => !captain,
            Action::Configure if captain => {
                ui.target.is_some()
                    && state.lobby.as_ref().is_some_and(|lobby| {
                        lobby.slots.iter().any(|slot| {
                            slot.role == CrewRole::Weapons
                                && slot.occupant == shared::RoleOccupant::Bot
                        })
                    })
            }
            Action::Configure => {
                ui.target.is_some()
                    && tube.loaded
                    && matches!(
                        tube.phase,
                        TubePhase::Loaded | TubePhase::Flooded | TubePhase::Ready
                    )
            }
            Action::Prepare if captain => tube.settings.is_some() && current_solution.is_some(),
            Action::Prepare => {
                matches!(tube.phase, TubePhase::Empty | TubePhase::Flooded)
                    || (tube.phase == TubePhase::Loaded && tube.settings.is_some())
            }
            Action::Fire => {
                !captain
                    && tube.loaded
                    && !pending_configuration(&ui, tube.settings)
                    && tube.phase == TubePhase::Ready
                    && tube.authorized
                    && current_solution.is_some_and(|s| s.launch_allowed)
            }
            Action::Cancel => {
                !captain && matches!(tube.phase, TubePhase::Ready | TubePhase::Flooded)
            }
        };
        *color = BackgroundColor(if enabled {
            Color::srgb(0.04, 0.18, 0.23)
        } else {
            Color::srgb(0.045, 0.065, 0.075)
        });
    }
}

fn applied_target_description(settings: ShotSettings) -> String {
    match settings.target {
        ShotTarget::Manual { map_x, map_y } => format!("Estimation manuelle / X {:.0}m / Y {:.0}m", map_x, map_y),
        other => other.to_string(),
    }
}

fn pending_configuration(ui: &WeaponUi, applied: Option<ShotSettings>) -> bool {
    let target = ui.target.map(|target| match target {
        ShotTarget::Manual { .. } => ShotTarget::Manual { map_x: ui.map_x, map_y: ui.map_y },
        other => other,
    });
    target.map(|target| ShotSettings {
        target,
        depth: ui.depth,
        heading_correction: ui.heading,
        speed_correction: ui.speed,
    }) != applied
}

fn restore_tube_draft(ui: &mut WeaponUi, applied: Option<ShotSettings>) {
    ui.depth = applied.map_or(4.0, |settings| settings.depth);
    ui.heading = applied.map_or(0.0, |settings| settings.heading_correction);
    ui.speed = applied.map_or(0.0, |settings| settings.speed_correction);
    ui.map_x = 0.0;
    ui.map_y = 1000.0;
    ui.target = applied.map(|settings| settings.target);
    if let Some(ShotSettings { target: ShotTarget::Manual { map_x, map_y }, .. }) = applied {
        ui.map_x = map_x;
        ui.map_y = map_y;
    }
}

fn selection_is_available(selection: Option<ShotTarget>, targets: &[ShotTarget], human_weapons: bool) -> bool {
    match selection {
        Some(ShotTarget::Manual { .. }) => human_weapons,
        Some(target) => targets.contains(&target),
        None => false,
    }
}

fn available_targets(
    tracks: &[shared::TrackEstimate],
    weapons: &shared::WeaponsMeasurements,
    map_x: f32,
    map_y: f32,
    include_manual: bool,
) -> Vec<ShotTarget> {
    tracks
        .iter()
        .map(|t| ShotTarget::Sonar(t.id))
        .chain(weapons.visual_target.map(|v| ShotTarget::Visual(v.revision)))
    .chain(include_manual.then_some(ShotTarget::Manual { map_x, map_y }))
    .collect()
}

fn tube_guidance(
    weapons: &shared::WeaponsMeasurements,
    tracks: &[shared::TrackEstimate],
    ui: &WeaponUi,
    captain: bool,
    weapons_human: bool,
) -> String {
    let Some(tube) = weapons.tubes.get(ui.tube) else {
        return "Tube indisponible : attendre la synchronisation de l'armement.".into();
    };
    let current_solution = weapons.solutions.get(ui.tube).and_then(|s| s.as_ref());
    let mut messages = Vec::new();
    if let Some(settings) = tube.settings {
        if matches!(settings.target, ShotTarget::Sonar(id) if !tracks.iter().any(|track| track.id == id))
        {
            let recovery = if captain && weapons_human {
                "Demander a l'Armement de reconfigurer ce tube."
            } else if captain {
                "Demander a l'Armement de reconfigurer ce tube, ou donner un nouvel Ordre bot."
            } else {
                "Choisir une piste partagee puis Configurer."
            };
            messages.push(format!(
                "TIR BLOQUE : le tube {} vise {}, piste perdue ou non partagee. {}",
                ui.tube + 1,
                settings.target,
                recovery
            ));
        }
        if !captain && ui.target != Some(settings.target) {
            messages.push(format!("SELECTION NON APPLIQUEE : le tube vise toujours {}. Appuyer sur Configurer pour changer de cible.", settings.target));
        } else if !captain && pending_configuration(ui, tube.settings) {
            messages.push("REGLAGES NON APPLIQUES : appuyer sur Configurer avant de tirer (nouvelle autorisation necessaire).".into());
        }
        if let Some(error) = weapons
            .solution_errors
            .get(ui.tube)
            .and_then(|error| error.as_ref())
        {
            if !matches!(error, shared::ProtocolError::TrackNotShared) {
                messages.push(format!(
                    "SOLUTION BLOQUEE POUR {} : {}",
                    settings.target,
                    crate::render::error_label(error)
                ));
            }
        }
    }
    let next = match tube.phase {
        TubePhase::Loading | TubePhase::Flooding | TubePhase::Opening | TubePhase::Closing | TubePhase::Purging =>
            format!("EN COURS : {}. Attendre {:.0}s ; ne pas relancer l'operation.", phase_label(tube.phase), tube.remaining_seconds.ceil()),
        TubePhase::Empty if weapons.reserve == 0 => "STOCK VIDE : aucune torpille en reserve. Verifier les autres tubes deja charges.".into(),
        TubePhase::Empty if captain && weapons_human => "PROCHAINE ETAPE : demander a l'Armement de charger et configurer un tube.".into(),
        TubePhase::Empty if captain => "PROCHAINE ETAPE : donner un Ordre bot ou demander a l'Armement de charger et configurer un tube.".into(),
        TubePhase::Empty => "PROCHAINE ETAPE : Charger, puis attendre la fin du chargement.".into(),
        TubePhase::Loaded if tube.settings.is_none() && captain && weapons_human => "PROCHAINE ETAPE : demander a l'Armement de configurer ce tube sur une piste partagee.".into(),
        TubePhase::Loaded if tube.settings.is_none() && captain => "PROCHAINE ETAPE : demander a l'Armement de configurer ce tube, ou donner un Ordre bot sur une piste partagee.".into(),
        TubePhase::Loaded if tube.settings.is_none() => "PROCHAINE ETAPE : choisir une piste et appuyer sur Configurer. Une torpille chargee ne suffit pas pour inonder.".into(),
        TubePhase::Loaded if captain => "PROCHAINE ETAPE : l'Armement doit Inonder puis Ouvrir le tube.".into(),
        TubePhase::Loaded => "PROCHAINE ETAPE : Inonder (8s), puis Ouvrir (3s).".into(),
        TubePhase::Flooded if tube.settings.is_none() => "PROCHAINE ETAPE : Purger avant de recharger.".into(),
        TubePhase::Flooded => "PROCHAINE ETAPE : Ouvrir pour poursuivre, ou Fermer / purger pour annuler la preparation.".into(),
        TubePhase::Ready if !tube.loaded => "TUBE VIDE : Fermer puis purger avant de charger une nouvelle torpille.".into(),
        TubePhase::Ready if current_solution.is_none() => "Tube ouvert, mais aucune solution valide : resoudre le blocage indique ci-dessus, puis Configurer si necessaire.".into(),
        TubePhase::Ready if !current_solution.is_some_and(|s| s.launch_allowed) => "TIR BLOQUE PAR LE POSITIONNEMENT : consulter les avertissements de la solution et demander une manoeuvre au Pilote.".into(),
        TubePhase::Ready if !tube.authorized && captain => "AUTORISATION MANQUANTE : verifier la configuration appliquee puis appuyer sur Autoriser.".into(),
        TubePhase::Ready if !tube.authorized => "AUTORISATION MANQUANTE : demander au Capitaine d'autoriser ce tube (automatique si le Capitaine est un bot).".into(),
        TubePhase::Ready if captain => "TUBE PRET ET AUTORISE : l'Armement peut declencher le tir ; le bot le fait automatiquement.".into(),
        TubePhase::Ready if pending_configuration(ui, tube.settings) => "Tir suspendu : appliquer la selection et les reglages locaux avec Configurer, ou revenir aux reglages appliques.".into(),
        TubePhase::Ready => "PRET A TIRER : Tirer..., puis CONFIRMER TIR. Le tube ouvert n'a plus d'etape de preparation.".into(),
    };
    messages.push(next);
    messages.join("\n")
}

fn phase_label(phase: TubePhase) -> &'static str {
    match phase {
        TubePhase::Empty => "Vide",
        TubePhase::Loading => "Chargement",
        TubePhase::Loaded => "Charge",
        TubePhase::Flooding => "Inondation",
        TubePhase::Flooded => "Inonde",
        TubePhase::Opening => "Ouverture",
        TubePhase::Ready => "Ouvert / pret",
        TubePhase::Closing => "Fermeture",
        TubePhase::Purging => "Purge",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::{ProtocolError, TrackId, TubeMeasurements, WeaponsMeasurements};

    fn lost_target() -> WeaponsMeasurements {
        WeaponsMeasurements {
            visual_target: None,
            visual_target_age: 0.0,
            tubes: vec![TubeMeasurements {
                phase: TubePhase::Ready,
                loaded: true,
                remaining_seconds: 0.0,
                settings: Some(ShotSettings::for_target(TrackId(41))),
                authorized: false,
            }],
            reserve: 4,
            solutions: vec![None],
            solution_errors: vec![Some(ProtocolError::TrackNotShared)],
            torpedoes: vec![],
        }
    }

    #[test]
    fn captain_can_authorize_the_manual_settings_applied_by_human_weapons() {
        let settings = ShotSettings::for_source(ShotTarget::Manual { map_x: 120.0, map_y: 800.0 });
        let mut weapons = lost_target();
        weapons.tubes[0].settings = Some(settings);
        let mut app = App::new();
        let mut player = LocalPlayer::default();
        player.role = Some(CrewRole::Captain);
        app.insert_resource(player)
            .insert_resource(GameState {
                game_started: true,
                weapons: Some(weapons),
                tactical: Some(shared::TacticalMeasurements { shared_tracks: vec![] }),
                lobby: Some(shared::LobbySnapshot {
                    briefing: shared::MissionBriefing::level_one(1),
                    room_id: shared::RoomId("TEST".into()),
                    phase: shared::LobbyPhase::Running,
                    slots: vec![shared::RoleSlot {
                        role: CrewRole::Weapons,
                        occupant: shared::RoleOccupant::Human { player_id: shared::PlayerId(2), ready: true },
                    }],
                }),
                ..default()
            })
            .init_resource::<WeaponUi>()
            .init_resource::<CommandQueue>()
            .add_message::<ButtonActivated>()
            .add_systems(Startup, |mut commands: Commands| {
                commands.spawn(Node::default()).with_children(spawn);
            })
            .add_systems(Update, (buttons, update).chain());
        app.update();
        let world = app.world_mut();
        let (button, children) = world.query::<(Entity, &Action, &Children)>().iter(world)
            .find_map(|(entity, action, children)| matches!(action, Action::Prepare).then_some((entity, children.to_vec())))
            .expect("the real Autoriser button must exist");
        assert_eq!(world.get::<Node>(button).unwrap().display, Display::Flex);
        assert!(children.iter().any(|child| world.get::<Text>(*child).is_some_and(|text| text.0 == "Autoriser")));
        assert!(world.resource::<CommandQueue>().queued_mission_commands().is_empty());
        world.write_message(ButtonActivated(button));
        app.update();
        assert!(matches!(app.world().resource::<CommandQueue>().queued_mission_commands(),
            [shared::MissionCommand::Player { command: PlayerCommand::AuthorizeShot { tube: 0, settings: applied }, .. }]
                if *applied == settings));
    }

    #[test]
    fn applied_manual_summary_uses_server_settings_not_local_draft() {
        let applied = ShotSettings::for_source(ShotTarget::Manual { map_x: 120.0, map_y: 800.0 });
        let draft = ShotSettings::for_source(ShotTarget::Manual { map_x: 900.0, map_y: 700.0 });
        assert_eq!(applied_target_description(applied), "Estimation manuelle / X 120m / Y 800m");
        assert_ne!(applied_target_description(applied), applied_target_description(draft));
    }

    #[test]
    fn manual_selection_survives_coordinate_edits_and_is_not_available_to_bot_orders() {
        let weapons = lost_target();
        let manual_before = ShotTarget::Manual { map_x: 0.0, map_y: 1000.0 };
        let for_human = available_targets(&[], &weapons, 350.0, 1700.0, true);
        assert!(selection_is_available(Some(manual_before), &for_human, true));
        assert_eq!(for_human.last(), Some(&ShotTarget::Manual { map_x: 350.0, map_y: 1700.0 }));

        let for_captain = available_targets(&[], &weapons, 350.0, 1700.0, false);
        assert!(!for_captain.iter().any(|target| matches!(target, ShotTarget::Manual { .. })));
        assert!(!selection_is_available(Some(manual_before), &for_captain, false));
    }

    #[test]
    fn manual_edit_with_visual_source_queues_the_edited_estimate_only_for_weapons() {
        let mut weapons = lost_target();
        weapons.visual_target = Some(shared::VisualTargetEstimate {
            revision: 1,
            contact: shared::VisualContactId(4),
            kind: shared::SilhouetteKind::SingleFunnelCargo,
            bearing: 0.0,
            observed_at: 0.0,
            origin_x: 0.0,
            origin_y: 0.0,
            distance: 1000.0,
            heading: 90.0,
            speed: 8.0,
        });
        let mut app = App::new();
        let mut player = LocalPlayer::default();
        player.role = Some(CrewRole::Weapons);
        app.insert_resource(player)
            .insert_resource(GameState {
                game_started: true,
                weapons: Some(weapons),
                tactical: Some(shared::TacticalMeasurements { shared_tracks: vec![] }),
                ..default()
            })
            .insert_resource(WeaponUi { field: 3, ..default() })
            .init_resource::<CommandQueue>()
            .add_message::<ButtonActivated>()
            .add_systems(Update, (buttons, update).chain());
        let source = app.world_mut().spawn(Action::Target).id();
        let plus = app.world_mut().spawn(Action::Plus).id();
        let field = app.world_mut().spawn(Action::Field).id();
        let minus = app.world_mut().spawn(Action::Minus).id();
        let configure = app.world_mut().spawn(Action::Configure).id();
        app.update(); // Select the available visual source first.
        for entity in [source, plus, field, minus, configure] {
            app.world_mut().write_message(ButtonActivated(entity));
            app.update();
        }
        let queued = app.world().resource::<CommandQueue>().queued_mission_commands();
        assert!(matches!(queued, [shared::MissionCommand::Player {
            command: PlayerCommand::ConfigureShot { tube: 0, settings }, ..
        }] if settings.target == (ShotTarget::Manual { map_x: 100.0, map_y: 900.0 })));

        // A stale manual selection must not send a bot order on the role change.
        app.world_mut().resource_mut::<LocalPlayer>().role = Some(CrewRole::Captain);
        app.world_mut().write_message(ButtonActivated(configure));
        app.update();
        assert_eq!(app.world().resource::<CommandQueue>().queued_mission_commands().len(), 1);
    }

    #[test]
    fn captain_keeps_bot_source_when_switching_to_an_unconfigured_tube() {
        for automatic_fallback in [false, true] {
            let mut weapons = lost_target();
            weapons.tubes[0].settings = None;
            weapons.tubes.push(weapons.tubes[0].clone());
            let tracks = [1, 2].map(|id| shared::TrackEstimate {
                id: TrackId(id),
                bearing: 0.0,
                bearing_uncertainty: 0.0,
                distance: Some(1000.0),
                distance_uncertainty: None,
                heading: None,
                speed: None,
                classification: shared::ContactClassification::Unknown,
                confidence: 100.0,
                last_observation_tick: 0,
                shared: true,
            });
            let mut app = App::new();
            let mut player = LocalPlayer::default();
            player.role = Some(CrewRole::Captain);
            app.insert_resource(player)
                .insert_resource(GameState {
                    game_started: true,
                    weapons: Some(weapons),
                    tactical: Some(shared::TacticalMeasurements { shared_tracks: tracks.into() }),
                    ..default()
                })
                .insert_resource(WeaponUi { tube: usize::from(automatic_fallback), ..default() })
                .init_resource::<CommandQueue>()
                .add_message::<ButtonActivated>()
                .add_systems(Update, (buttons, update).chain());
            let source = app.world_mut().spawn(Action::Target).id();
            let tube = app.world_mut().spawn(Action::Tube).id();
            let configure = app.world_mut().spawn(Action::Configure).id();
            app.update(); // P1 is the initial source.
            app.world_mut().write_message(ButtonActivated(source)); // Select P2.
            app.update();
            if automatic_fallback {
                app.world_mut().resource_mut::<GameState>().weapons.as_mut().unwrap().tubes.truncate(1);
            } else {
                app.world_mut().write_message(ButtonActivated(tube));
            }
            app.update();
            assert_eq!(app.world().resource::<WeaponUi>().tube, usize::from(!automatic_fallback));
            app.world_mut().write_message(ButtonActivated(configure));
            app.update();
            let queued = app.world().resource::<CommandQueue>().queued_mission_commands();
            assert!(matches!(queued, [shared::MissionCommand::Player {
                command: PlayerCommand::OrderWeaponsBot { target: ShotTarget::Sonar(TrackId(2)) }, ..
            }]), "automatic_fallback={automatic_fallback}: {queued:?}");
        }
    }

    #[test]
    fn tube_switch_restores_applied_settings_or_discards_unapplied_draft() {
        let mut ui = WeaponUi {
            tube: 0,
            target: Some(ShotTarget::Manual { map_x: 123.0, map_y: 456.0 }),
            map_x: 123.0,
            map_y: 456.0,
            depth: 9.0,
            ..default()
        };
        restore_tube_draft(&mut ui, None);
        assert_eq!(ui.target, None);
        assert_eq!((ui.map_x, ui.map_y, ui.depth), (0.0, 1000.0, 4.0));

        let applied = ShotSettings { target: ShotTarget::Sonar(TrackId(12)), depth: 6.0, heading_correction: 5.0, speed_correction: 2.0 };
        restore_tube_draft(&mut ui, Some(applied));
        assert_eq!(ui.target, Some(applied.target));
        assert_eq!((ui.map_x, ui.map_y, ui.depth), (0.0, 1000.0, 6.0));
    }

    #[test]
    fn visual_source_works_without_sonar_and_local_changes_suspend_firing() {
        let mut weapons = lost_target();
        weapons.visual_target = Some(shared::VisualTargetEstimate {
            revision: 1,
            contact: shared::VisualContactId(4),
            kind: shared::SilhouetteKind::SingleFunnelCargo,
            bearing: 0.0,
            observed_at: 0.0,
            origin_x: 0.0,
            origin_y: 0.0,
            distance: 1000.0,
            heading: 90.0,
            speed: 8.0,
        });
        let target = ShotTarget::Visual(1);
        assert_eq!(available_targets(&[], &weapons, 10.0, 20.0, true), vec![target, ShotTarget::Manual { map_x: 10.0, map_y: 20.0 }]);
        let settings = ShotSettings::for_source(target);
        weapons.tubes[0].settings = Some(settings);
        weapons.solution_errors[0] = None;
        let mut ui = WeaponUi {
            target: Some(target),
            ..default()
        };
        assert!(!pending_configuration(&ui, Some(settings)));
        assert!(!tube_guidance(&weapons, &[], &ui, false, false).contains("piste perdue"));
        ui.depth += 1.0;
        assert!(pending_configuration(&ui, Some(settings)));
        assert!(tube_guidance(&weapons, &[], &ui, false, false).contains("REGLAGES NON APPLIQUES"));
        weapons.visual_target.as_mut().unwrap().revision = 2;
        assert_eq!(
            available_targets(&[], &weapons, 0.0, 1000.0, true),
            vec![ShotTarget::Visual(2), ShotTarget::Manual { map_x: 0.0, map_y: 1000.0 }],
        );
    }

    #[test]
    fn guidance_distinguishes_lost_applied_target_and_unapplied_selection() {
        let weapons = lost_target();
        let ui = WeaponUi {
            target: Some(ShotTarget::Sonar(TrackId(48))),
            ..default()
        };
        let text = tube_guidance(&weapons, &[], &ui, false, false);
        assert!(text.contains("vise P41, piste perdue"));
        assert!(text.contains("SELECTION NON APPLIQUEE"));
        assert!(text.contains("Configurer"));
        assert!(!text.contains("PRET A TIRER"));
        let captain = tube_guidance(&weapons, &[], &ui, true, false);
        assert!(captain.contains("Ordre bot"));
        let human_weapons = tube_guidance(&weapons, &[], &ui, true, true);
        assert!(!human_weapons.contains("Ordre bot"));
        assert!(human_weapons.contains("Demander a l'Armement"));
        assert!(!captain.contains("SELECTION NON APPLIQUEE"));
    }

    #[test]
    fn guidance_handles_timer_specific_failure_and_missing_tube() {
        let mut weapons = lost_target();
        weapons.solution_errors[0] = Some(ProtocolError::MissingTargetSpeed);
        weapons.tubes[0].phase = TubePhase::Opening;
        weapons.tubes[0].remaining_seconds = 1.4;
        let ui = WeaponUi {
            target: Some(ShotTarget::Sonar(TrackId(41))),
            ..default()
        };
        let text = tube_guidance(&weapons, &[], &ui, false, false);
        assert!(text.contains("Vitesse cible inconnue"));
        assert!(text.contains("Attendre 2s"));
        let invalid = WeaponUi {
            tube: 9,
            ..default()
        };
        assert!(tube_guidance(&weapons, &[], &invalid, false, false).contains("Tube indisponible"));
    }

    #[test]
    fn empty_and_reduced_snapshots_do_not_panic_or_keep_fire_confirmation() {
        let mut app = App::new();
        let mut player = LocalPlayer::default();
        player.role = Some(CrewRole::Weapons);
        let empty = WeaponsMeasurements {
            visual_target: None,
            visual_target_age: 0.0,
            tubes: vec![],
            reserve: 0,
            solutions: vec![],
            solution_errors: vec![],
            torpedoes: vec![],
        };
        app.insert_resource(GameState {
            game_started: true,
            weapons: Some(empty),
            tactical: Some(shared::TacticalMeasurements {
                shared_tracks: vec![],
            }),
            ..default()
        })
        .insert_resource(player)
        .insert_resource(WeaponUi {
            tube: 4,
            confirmation: Some((4, ShotSettings::for_target(TrackId(1)))),
            target: Some(ShotTarget::Manual { map_x: 900.0, map_y: 700.0 }),
            map_x: 900.0,
            map_y: 700.0,
            depth: 9.0,
            ..default()
        })
        .init_resource::<CommandQueue>()
        .add_message::<ButtonActivated>()
        .add_systems(Update, (buttons, update).chain());
        app.update();
        assert!(app.world().resource::<WeaponUi>().confirmation.is_none());
        let mut reduced = lost_target();
        let applied = ShotSettings::for_source(ShotTarget::Manual { map_x: 100.0, map_y: 800.0 });
        reduced.tubes[0].settings = Some(applied);
        reduced.solutions.clear();
        reduced.solution_errors.clear();
        app.world_mut().resource_mut::<GameState>().weapons = Some(reduced);
        app.update();
        let ui = app.world().resource::<WeaponUi>();
        assert_eq!(ui.tube, 0);
        assert!(ui.confirmation.is_none());
        assert_eq!(ui.target, Some(applied.target));
        assert_eq!((ui.map_x, ui.map_y, ui.depth), (100.0, 800.0, 4.0));
    }
}
