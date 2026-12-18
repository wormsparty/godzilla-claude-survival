//! Viseur et munitions, visibles seulement en visant ou en rechargeant.

use bevy::prelude::*;
use game_core::{
    AppState,
    combat::{Aim, Arsenal, DamageDealt, Weapon, WeaponCatalog},
    player::{PlayerId, PlayerIntent},
};

use crate::{
    input::LocalPlayer,
    render::{InkCamera, InkStyle, PaletteBlend, StyleAssets},
};

const TICK_LENGTH: f32 = 13.0;
const TICK_WIDTH: f32 = 3.0;

pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(AppState::InGame), spawn_hud)
            .add_systems(
                Update,
                (update_reticle, update_ammunition, update_hit_mark, tint)
                    .run_if(in_state(AppState::InGame)),
            );
    }
}

#[derive(Component)]
struct Reticle;

/// Direction d'un trait du viseur depuis le centre de l'écran.
#[derive(Component)]
struct Tick(Vec2);

#[derive(Component)]
struct HitMark(f32);

#[derive(Component)]
struct Ammunition;

/// Élément coloré avec le ton clair de la palette. Les formes ont un filet d'encre autour.
#[derive(Component)]
struct Light;

fn bar(center: Vec2, size: Vec2) -> impl Bundle {
    (
        Light,
        bar_node(center, size),
        BackgroundColor(Color::WHITE),
        Outline::new(px(1.5), px(0), Color::BLACK),
    )
}

fn bar_node(center: Vec2, size: Vec2) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: px(center.x - size.x / 2.0),
        top: px(center.y - size.y / 2.0),
        width: px(size.x),
        height: px(size.y),
        ..default()
    }
}

fn tick_size(direction: Vec2) -> Vec2 {
    direction.abs() * (TICK_LENGTH - TICK_WIDTH) + Vec2::splat(TICK_WIDTH)
}

fn spawn_hud(mut commands: Commands) {
    // Un point sans taille au centre de l'écran, d'où tout est mesuré.
    let center = Node {
        position_type: PositionType::Absolute,
        left: percent(50),
        top: percent(50),
        ..default()
    };
    commands
        .spawn((
            Reticle,
            center.clone(),
            Visibility::Hidden,
            DespawnOnExit(AppState::InGame),
        ))
        .with_children(|reticle| {
            reticle.spawn(bar(Vec2::ZERO, Vec2::splat(TICK_WIDTH)));
            for direction in [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y] {
                reticle.spawn((Tick(direction), bar(direction * 20.0, tick_size(direction))));
            }
        });
    commands
        .spawn((
            HitMark(0.0),
            center,
            Visibility::Hidden,
            DespawnOnExit(AppState::InGame),
        ))
        .with_children(|mark| {
            for (x, y) in [(1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0f32)] {
                mark.spawn((
                    bar(Vec2::new(x, y) * 11.0, Vec2::new(11.0, TICK_WIDTH)),
                    UiTransform::from_rotation(Rot2::degrees(45.0 * x * y)),
                ));
            }
        });
    commands.spawn((
        Ammunition,
        Light,
        Text::default(),
        TextFont {
            font_size: FontSize::Px(34.0),
            ..default()
        },
        TextColor(Color::WHITE),
        TextShadow {
            offset: Vec2::splat(2.0),
            color: Color::BLACK,
        },
        Node {
            position_type: PositionType::Absolute,
            right: percent(6),
            bottom: percent(7),
            ..default()
        },
        Visibility::Hidden,
        DespawnOnExit(AppState::InGame),
    ));
}

fn shown(visible: bool) -> Visibility {
    if visible {
        Visibility::Visible
    } else {
        Visibility::Hidden
    }
}

fn update_reticle(
    players: Query<(&Aim, &Weapon, &PlayerIntent), With<LocalPlayer>>,
    cameras: Query<(&Camera, &Projection), With<InkCamera>>,
    mut reticle: Query<&mut Visibility, With<Reticle>>,
    mut ticks: Query<(&Tick, &mut Node)>,
) {
    let (Some((aim, weapon, intent)), Some((camera, Projection::Perspective(lens)))) =
        (players.iter().next(), cameras.iter().next())
    else {
        return;
    };
    for mut visibility in &mut reticle {
        let ready = intent.aiming && aim.raised >= 1.0 && !weapon.is_reloading();
        visibility.set_if_neq(shown(ready));
    }
    // L'écart des traits montre la vraie dispersion à l'écran.
    let height = camera.logical_viewport_size().map_or(1080.0, |size| size.y);
    let radius = aim.spread.to_radians().tan() / (lens.fov * 0.5).tan() * height * 0.5;
    for (tick, mut node) in &mut ticks {
        let center = tick.0 * (radius + 4.0 + TICK_LENGTH / 2.0);
        *node = bar_node(center, tick_size(tick.0));
    }
}

fn update_ammunition(
    catalog: Option<Res<WeaponCatalog>>,
    players: Query<(&Aim, &Weapon, &Arsenal), With<LocalPlayer>>,
    mut texts: Query<(&mut Text, &mut Visibility), With<Ammunition>>,
) {
    let (Some((aim, weapon, arsenal)), Some(_)) = (players.iter().next(), catalog) else {
        return;
    };
    for (mut text, mut visibility) in &mut texts {
        visibility.set_if_neq(shown(aim.raised > 0.0 || weapon.is_reloading()));
        let label = format!("{} / {}", weapon.loaded, arsenal.reserve);
        if text.0 != label {
            text.0 = label;
        }
    }
}

fn update_hit_mark(
    time: Res<Time>,
    players: Query<&PlayerId, With<LocalPlayer>>,
    mut hits: MessageReader<DamageDealt>,
    mut marks: Query<(&mut HitMark, &mut Visibility)>,
) {
    let landed = hits
        .read()
        .any(|hit| players.iter().any(|player| *player == hit.by));
    for (mut mark, mut visibility) in &mut marks {
        mark.0 = if landed {
            0.12
        } else {
            (mark.0 - time.delta_secs()).max(0.0)
        };
        visibility.set_if_neq(shown(mark.0 > 0.0));
    }
}

fn tint(
    styles: Res<Assets<InkStyle>>,
    assets: Res<StyleAssets>,
    blend: Res<PaletteBlend>,
    mut shapes: Query<(&mut BackgroundColor, &mut Outline), With<Light>>,
    mut texts: Query<(&mut TextColor, &mut TextShadow), With<Light>>,
) {
    let Some(style) = styles.get(&assets.style) else {
        return;
    };
    let light = Color::from(style.survival.light.mix(&style.monster.light, blend.value));
    let ink = Color::from(style.survival.ink.mix(&style.monster.ink, blend.value));
    for (mut fill, mut outline) in &mut shapes {
        fill.0 = light;
        outline.color = ink;
    }
    for (mut fill, mut shadow) in &mut texts {
        fill.0 = light;
        shadow.color = ink;
    }
}
