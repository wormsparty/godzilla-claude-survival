//! Panneau du directeur. F3 l'affiche, F4 demande une apparition, Maj+F4 un faux présage.

use bevy::prelude::*;
use game_core::{
    AppState,
    director::{Director, DirectorOrder, Journal},
    monster::{Encounter, MonsterPhase},
};

use super::LaunchOptions;

pub struct DirectorPanelPlugin;

impl Plugin for DirectorPanelPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(AppState::InGame), skip.run_if(run_once))
            .add_systems(Update, (order, show).run_if(in_state(AppState::InGame)));
    }
}

#[derive(Component)]
struct Panel;

/// `--skip` ouvre aussi le panneau : on veut voir ce que décide le directeur.
fn skip(
    mut commands: Commands,
    options: Res<LaunchOptions>,
    mut orders: MessageWriter<DirectorOrder>,
) {
    if options.skip > 0.0 {
        open(&mut commands);
        orders.write(DirectorOrder::Skip(options.skip));
    }
}

fn order(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    panels: Query<Entity, With<Panel>>,
    mut orders: MessageWriter<DirectorOrder>,
) {
    if keys.just_pressed(KeyCode::F4) {
        let shift = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
        orders.write(if shift {
            DirectorOrder::FalseOmen
        } else {
            DirectorOrder::Appear
        });
    }
    if !keys.just_pressed(KeyCode::F3) {
        return;
    }
    if let Some(panel) = panels.iter().next() {
        commands.entity(panel).despawn();
    } else {
        open(&mut commands);
    }
}

fn open(commands: &mut Commands) {
    commands.spawn((
        Panel,
        DespawnOnExit(AppState::InGame),
        GlobalZIndex(20),
        Text::default(),
        TextFont {
            font_size: FontSize::Px(16.0),
            ..default()
        },
        BackgroundColor(Color::srgba(0.04, 0.06, 0.07, 0.8)),
        Node {
            position_type: PositionType::Absolute,
            left: px(12),
            top: px(12),
            padding: UiRect::all(px(10)),
            ..default()
        },
    ));
}

fn show(
    director: Res<Director>,
    journal: Res<Journal>,
    phase: Res<MonsterPhase>,
    encounter: Res<Encounter>,
    mut panels: Query<&mut Text, With<Panel>>,
) {
    for mut text in &mut panels {
        let mut lines = vec![
            format!("{:?}, {:.0} s", *phase, encounter.elapsed),
            format!(
                "calme {:.0} s, alerte {:.0} s, tension {:.2}",
                director.since_appearance, director.since_alert, director.tension
            ),
            format!(
                "apparitions {}, faux présages {}, due : {}",
                director.appearances, director.false_omens, director.called
            ),
        ];
        lines.extend(journal.0.iter().rev().map(|entry| {
            let (since, chance) = (entry.since, entry.chance * 100.0);
            format!("{since:5.0} s  {chance:4.1} %  {:?}", entry.verdict)
        }));
        text.0 = lines.join("\n");
    }
}
