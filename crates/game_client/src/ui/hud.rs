//! Viseur et munitions, visibles seulement en visant ou en rechargeant.

use bevy::prelude::*;
use game_core::{
    AppState,
    combat::{Aim, DamageDealt, Health, PlayerHurt, Weapon, WeaponCatalog},
    enemies::Zone,
    interaction::{Focus, Interacted, Outcome, Pickup},
    inventory::{Inventory, ItemUsed},
    level::Door,
    player::{Condition, PlayerId, PlayerIntent, PlayerTuning, Vitals},
    save::{SaveDone, SaveOutcome},
};

use super::{Overlay, Texts, item_key, shown};
use crate::{
    input::{LocalPlayer, touch::TouchMode},
    render::{InkCamera, InkStyle, StyleAssets},
};

const TICK_LENGTH: f32 = 13.0;
const TICK_WIDTH: f32 = 3.0;

pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(AppState::InGame), spawn_hud)
            .add_systems(
                Update,
                (
                    (update_reticle, update_ammunition, update_hit_mark),
                    (update_prompt, say, update_frame, update_treatment)
                        .run_if(resource_exists::<PlayerTuning>),
                    (tint, clear_thumbs),
                )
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

/// Ce que fera la touche « interagir ».
#[derive(Component)]
struct Prompt;

/// Phrase brève en bas de l'écran, et temps d'affichage restant.
#[derive(Component)]
struct Saying(f32);

/// Cadre d'encre qui se referme avec les blessures.
#[derive(Component, Default)]
struct Frame {
    shock: f32,
    width: f32,
}

#[derive(Component)]
struct TreatmentBar;

const SAYING_SECONDS: f32 = 3.2;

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
    for (kind, bottom, size) in [(0, 24.0, 26.0), (1, 12.0, 26.0)] {
        let mut line = commands.spawn((
            Light,
            Text::default(),
            TextFont {
                font_size: FontSize::Px(size),
                ..default()
            },
            TextColor(Color::WHITE),
            TextShadow {
                offset: Vec2::splat(2.0),
                color: Color::BLACK,
            },
            TextLayout::justify(Justify::Center),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                bottom: percent(bottom),
                ..default()
            },
            Visibility::Hidden,
            DespawnOnExit(AppState::InGame),
        ));
        if kind == 0 {
            line.insert(Prompt);
        } else {
            line.insert(Saying(0.0));
        }
    }
    commands.spawn((
        Frame::default(),
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: percent(100),
            ..default()
        },
        BorderColor::all(Color::BLACK),
        GlobalZIndex(-1),
        DespawnOnExit(AppState::InGame),
    ));
    commands.spawn((
        TreatmentBar,
        Light,
        Node {
            position_type: PositionType::Absolute,
            left: percent(45),
            bottom: percent(20),
            height: px(5),
            ..default()
        },
        BackgroundColor(Color::WHITE),
        Outline::new(px(1.5), px(0), Color::BLACK),
        Visibility::Hidden,
        DespawnOnExit(AppState::InGame),
    ));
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

/// Au doigt, le bas de l'écran est aux pouces : les textes montent.
fn clear_thumbs(
    touch: Res<TouchMode>,
    mut lines: Query<
        (&mut Node, Has<Prompt>, Has<Saying>),
        Or<(With<Prompt>, With<Saying>, With<Ammunition>)>,
    >,
) {
    for (mut node, prompt, saying) in &mut lines {
        let (bottom, right) = match (prompt, saying) {
            (true, _) => (if touch.0 { 36.0 } else { 24.0 }, Val::Auto),
            (_, true) => (if touch.0 { 76.0 } else { 12.0 }, Val::Auto),
            _ if touch.0 => (87.0, percent(46)),
            _ => (7.0, percent(6)),
        };
        if (node.bottom, node.right) != (percent(bottom), right) {
            (node.bottom, node.right) = (percent(bottom), right);
        }
    }
}

fn update_reticle(
    players: Query<(&Aim, &Weapon, &PlayerIntent), With<LocalPlayer>>,
    cameras: Query<(&Camera, &Projection), With<InkCamera>>,
    scale: Res<UiScale>,
    mut reticle: Query<&mut Visibility, With<Reticle>>,
    mut ticks: Query<(&Tick, &mut Node)>,
) {
    let (Some((aim, weapon, intent)), Some((camera, Projection::Perspective(lens)))) =
        (players.iter().next(), cameras.iter().next())
    else {
        return;
    };
    for mut visibility in &mut reticle {
        let ready = intent.aiming && aim.raised >= 1.0 && !weapon.is_busy();
        visibility.set_if_neq(shown(ready));
    }
    // L'écart des traits montre la vraie dispersion à l'écran.
    let height = camera.logical_viewport_size().map_or(1080.0, |size| size.y);
    let radius = aim.spread.to_radians().tan() / (lens.fov * 0.5).tan() * height * 0.5 / scale.0;
    for (tick, mut node) in &mut ticks {
        let center = tick.0 * (radius + 4.0 + TICK_LENGTH / 2.0);
        *node = bar_node(center, tick_size(tick.0));
    }
}

fn update_ammunition(
    catalog: Option<Res<WeaponCatalog>>,
    players: Query<(&Aim, &Weapon, &Inventory), With<LocalPlayer>>,
    mut texts: Query<(&mut Text, &mut Visibility), With<Ammunition>>,
) {
    let (Some((aim, weapon, inventory)), Some(catalog)) = (players.iter().next(), catalog) else {
        return;
    };
    let reserve = catalog
        .weapons
        .get(&weapon.kind)
        .map_or(0, |spec| inventory.count(spec.ammunition));
    for (mut text, mut visibility) in &mut texts {
        visibility.set_if_neq(shown(aim.raised > 0.0 || weapon.is_busy()));
        let label = format!("{} / {reserve}", weapon.loaded);
        if text.0 != label {
            text.0 = label;
        }
    }
}

fn update_hit_mark(
    time: Res<Time>,
    players: Query<&PlayerId, With<LocalPlayer>>,
    mut hits: MessageReader<DamageDealt>,
    mut marks: Query<(&mut HitMark, &mut Visibility, &mut UiTransform)>,
) {
    let (mut landed, mut head) = (false, false);
    for hit in hits
        .read()
        .filter(|hit| players.iter().any(|player| *player == hit.by))
    {
        landed = true;
        head |= hit.zone == Some(Zone::Head);
    }
    for (mut mark, mut visibility, mut transform) in &mut marks {
        if landed {
            // Dans la tête, la marque est plus grande et reste plus longtemps.
            let (seconds, size) = if head { (0.3, 1.8) } else { (0.12, 1.0) };
            mark.0 = seconds;
            transform.scale = Vec2::splat(size);
        } else {
            mark.0 = (mark.0 - time.delta_secs()).max(0.0);
        }
        visibility.set_if_neq(shown(mark.0 > 0.0));
    }
}

fn update_prompt(
    overlay: Res<Overlay>,
    touch: Res<TouchMode>,
    texts: Texts,
    players: Query<&Focus, With<LocalPlayer>>,
    pickups: Query<&Pickup>,
    doors: Query<&Door>,
    mut prompts: Query<(&mut Text, &mut Visibility), With<Prompt>>,
) {
    let target = players
        .iter()
        .find_map(|focus| focus.0)
        .filter(|_| !overlay.is_open());
    let label = target.and_then(|target| {
        Some(if let Ok(pickup) = pickups.get(target) {
            let mut name = texts.get(item_key(pickup.0.item));
            if pickup.0.count > 1 {
                name = format!("{name} x{}", pickup.0.count);
            }
            texts.with("hud.take", &name)
        } else if let Ok(door) = doors.get(target) {
            // Rien n'annonce une porte verrouillée : on l'apprend en essayant.
            texts.get(if door.open { "hud.close" } else { "hud.open" })
        } else {
            return None;
        })
    });
    let label = label.map(|label| {
        if touch.0 {
            label
        } else {
            texts.with("hud.key", &label)
        }
    });
    for (mut text, mut visibility) in &mut prompts {
        visibility.set_if_neq(shown(label.is_some()));
        if let Some(label) = &label
            && text.0 != *label
        {
            text.0.clone_from(label);
        }
    }
}

/// Met en mots le résultat des actions du joueur.
fn say(
    time: Res<Time>,
    texts: Texts,
    players: Query<&PlayerId, With<LocalPlayer>>,
    mut interactions: MessageReader<Interacted>,
    mut saves: MessageReader<SaveDone>,
    mut uses: MessageReader<ItemUsed>,
    mut lines: Query<(&mut Saying, &mut Text, &mut Visibility)>,
) {
    let local = |id: &PlayerId| players.iter().any(|player| player == id);
    let mut line = None;
    for event in interactions.read().filter(|event| local(&event.player)) {
        let name = |item| texts.get(item_key(item));
        line = match event.outcome {
            Outcome::Took(stack) => Some(texts.with("say.took", &name(stack.item))),
            Outcome::Full(_) => Some(texts.get("say.full")),
            Outcome::Unlocked(key) => Some(texts.with("say.unlocked", &name(key))),
            Outcome::Locked(key) => Some(texts.with("say.locked", &name(key))),
            Outcome::Bolted => Some(texts.get("say.bolted")),
            Outcome::Unbolted => Some(texts.get("say.unbolted")),
            Outcome::DoorOpened | Outcome::DoorClosed => continue,
        };
    }
    for done in saves.read().filter(|done| local(&done.player)) {
        line = Some(texts.get(match done.outcome {
            SaveOutcome::Saved => "say.saved",
            SaveOutcome::Failed => "say.save_failed",
        }));
    }
    for used in uses.read().filter(|used| local(&used.player)) {
        line = Some(texts.with("say.used", &texts.get(item_key(used.item))));
    }
    for (mut saying, mut text, mut visibility) in &mut lines {
        saying.0 = (saying.0 - time.delta_secs()).max(0.0);
        if let Some(line) = &line {
            saying.0 = SAYING_SECONDS;
            text.0.clone_from(line);
        }
        visibility.set_if_neq(shown(saying.0 > 0.0));
    }
}

/// Pas de jauge : l'encre gagne les bords de l'image, par paliers, et sursaute à chaque coup.
fn update_frame(
    time: Res<Time>,
    tuning: Res<PlayerTuning>,
    players: Query<(&PlayerId, &Health), With<LocalPlayer>>,
    mut hits: MessageReader<PlayerHurt>,
    mut frames: Query<(&mut Frame, &mut Node)>,
) {
    let struck = hits
        .read()
        .any(|hit| players.iter().any(|(id, _)| *id == hit.player));
    let Some((_, health)) = players.iter().next() else {
        return;
    };
    let rest = match tuning.vitals.condition(health) {
        Condition::Good => 0.0,
        Condition::Hurt => 10.0,
        // Une respiration lente, jamais un clignotement.
        Condition::Critical => 26.0 + 8.0 * (time.elapsed_secs() * 2.2).sin(),
    };
    for (mut frame, mut node) in &mut frames {
        if struck {
            frame.shock = 46.0;
        }
        frame.shock.smooth_nudge(&0.0, 4.0, time.delta_secs());
        frame.width.smooth_nudge(&rest, 3.0, time.delta_secs());
        let width = frame.width + frame.shock;
        let border = UiRect::all(px(if width < 0.5 { 0.0 } else { width }));
        if node.border != border {
            node.border = border;
        }
    }
}

fn update_treatment(
    tuning: Res<PlayerTuning>,
    players: Query<&Vitals, With<LocalPlayer>>,
    mut bars: Query<(&mut Node, &mut Visibility), With<TreatmentBar>>,
) {
    let progress = players
        .iter()
        .find_map(|vitals| vitals.treatment)
        .map(|(_, elapsed)| elapsed / tuning.vitals.treatment_seconds);
    for (mut node, mut visibility) in &mut bars {
        visibility.set_if_neq(shown(progress.is_some()));
        if let Some(progress) = progress {
            node.width = percent(10.0 * progress.min(1.0));
        }
    }
}

fn tint(
    styles: Res<Assets<InkStyle>>,
    assets: Res<StyleAssets>,
    mut shapes: Query<(&mut BackgroundColor, &mut Outline), With<Light>>,
    mut texts: Query<(&mut TextColor, &mut TextShadow), With<Light>>,
) {
    let Some(style) = styles.get(&assets.style) else {
        return;
    };
    let light = Color::from(style.palette.light);
    let ink = Color::from(style.palette.ink);
    for (mut fill, mut outline) in &mut shapes {
        fill.0 = light;
        outline.color = ink;
    }
    for (mut fill, mut shadow) in &mut texts {
        fill.0 = light;
        shadow.color = ink;
    }
}
