//! Écran des options, ouvert depuis le titre ou la pause. Chaque changement agit aussitôt.

use bevy::prelude::*;
use game_core::AppState;

use super::{
    Localized, Overlay, OverlaySystems, Texts,
    menu::{
        ChoiceList, MenuInput, MenuSound, Rank, move_choice, paint_choices, text, under_pointer,
    },
};
use crate::{
    input::touch::TouchMode,
    platform,
    settings::{Settings, WEB},
};

pub struct OptionsPlugin;

impl Plugin for OptionsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (
                leave.in_set(OverlaySystems::Toggle),
                show.in_set(OverlaySystems::Draw),
                change.after(move_choice),
                (write_values, paint_values)
                    .after(paint_choices)
                    .after(change),
            ),
        )
        .add_systems(Update, (show_rate, measure_rate).chain());
    }
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
enum Row {
    Fullscreen,
    Vsync,
    Resolution,
    FieldOfView,
    MasterVolume,
    EffectsVolume,
    MouseSensitivity,
    StickSensitivity,
    TouchSensitivity,
    InvertY,
    ShowFps,
    Back,
}

const ROWS: [Row; 12] = [
    Row::Fullscreen,
    Row::Vsync,
    Row::Resolution,
    Row::FieldOfView,
    Row::MasterVolume,
    Row::EffectsVolume,
    Row::MouseSensitivity,
    Row::StickSensitivity,
    Row::TouchSensitivity,
    Row::InvertY,
    Row::ShowFps,
    Row::Back,
];

enum Value<'a> {
    Switch(&'a mut bool),
    /// Valeur, pas, unité.
    Number(&'a mut i32, i32, &'static str),
}

impl Row {
    fn key(self) -> &'static str {
        match self {
            Self::Fullscreen => "options.fullscreen",
            Self::Vsync => "options.vsync",
            Self::Resolution => "options.resolution",
            Self::FieldOfView => "options.fov",
            Self::MasterVolume => "options.master",
            Self::EffectsVolume => "options.effects",
            Self::MouseSensitivity => "options.mouse",
            Self::StickSensitivity => "options.stick",
            Self::TouchSensitivity => "options.touch",
            Self::InvertY => "options.invert",
            Self::ShowFps => "options.fps",
            Self::Back => "options.back",
        }
    }

    fn is_available(self, touch: bool) -> bool {
        match self {
            Self::Fullscreen => platform::can_fullscreen(),
            Self::Vsync => !WEB,
            Self::MouseSensitivity | Self::StickSensitivity => !touch,
            Self::TouchSensitivity => touch,
            _ => true,
        }
    }

    fn value(self, settings: &mut Settings) -> Option<Value<'_>> {
        use Value::{Number, Switch};
        Some(match self {
            Self::Fullscreen if platform::is_handheld() => Switch(&mut settings.phone_fullscreen),
            Self::Fullscreen => Switch(&mut settings.fullscreen),
            Self::Vsync => Switch(&mut settings.vsync),
            Self::Resolution => Number(&mut settings.resolution, 10, "%"),
            Self::FieldOfView => Number(&mut settings.field_of_view, 5, "°"),
            Self::MasterVolume => Number(&mut settings.master_volume, 10, "%"),
            Self::EffectsVolume => Number(&mut settings.effects_volume, 10, "%"),
            Self::MouseSensitivity => Number(&mut settings.mouse_sensitivity, 10, "%"),
            Self::StickSensitivity => Number(&mut settings.stick_sensitivity, 10, "%"),
            Self::TouchSensitivity => Number(&mut settings.touch_sensitivity, 10, "%"),
            Self::InvertY => Switch(&mut settings.invert_y),
            Self::ShowFps => Switch(&mut settings.show_fps),
            Self::Back => return None,
        })
    }

    /// Options après un pas dans ce sens, positif ou négatif.
    fn stepped(self, settings: &Settings, step: i32) -> Settings {
        let mut next = settings.clone();
        match self.value(&mut next) {
            Some(Value::Switch(on)) => *on = !*on,
            Some(Value::Number(value, size, _)) => *value += size * step,
            None => {}
        }
        next.clamp();
        next
    }

    fn label(self, settings: &Settings, texts: &Texts) -> String {
        match self.value(&mut settings.clone()) {
            Some(Value::Switch(on)) => texts.get(if *on { "options.on" } else { "options.off" }),
            Some(Value::Number(value, _, unit)) => {
                let sign = if unit == "°" && *value > 0 { "+" } else { "" };
                format!("<   {sign}{value}{unit}   >")
            }
            None => String::new(),
        }
    }
}

#[derive(Component)]
struct OptionsScreen;

/// Texte de la valeur, à droite de la ligne.
#[derive(Component)]
struct Shown(Row);

fn leave(
    input: MenuInput,
    state: Res<State<AppState>>,
    screens: Query<(), With<OptionsScreen>>,
    mut overlay: ResMut<Overlay>,
) {
    if *overlay == Overlay::Options && !screens.is_empty() && input.back() {
        *overlay = parent(*state.get());
    }
}

fn parent(state: AppState) -> Overlay {
    if state == AppState::InGame {
        Overlay::Pause
    } else {
        Overlay::Closed
    }
}

fn show(
    mut commands: Commands,
    overlay: Res<Overlay>,
    touch: Res<TouchMode>,
    state: Res<State<AppState>>,
    screens: Query<Entity, With<OptionsScreen>>,
) {
    if *overlay != Overlay::Options {
        for screen in &screens {
            commands.entity(screen).despawn();
        }
        return;
    }
    if !screens.is_empty() {
        return;
    }
    let rows: Vec<Row> = ROWS
        .into_iter()
        .filter(|row| row.is_available(touch.0))
        .collect();
    // Un doigt demande des lignes plus hautes que le curseur.
    let height = if touch.0 { 11 } else { 3 };
    commands
        .spawn((
            OptionsScreen,
            DespawnOnExit(*state.get()),
            ChoiceList::new(rows.len()),
            GlobalZIndex(21),
            BackgroundColor(Color::srgba(0.03, 0.05, 0.06, 0.88)),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                padding: UiRect::left(percent(12)),
                row_gap: px(3),
                ..default()
            },
        ))
        .with_children(|list| {
            list.spawn((
                Localized("options.heading"),
                text(48.0),
                Node {
                    margin: UiRect::bottom(px(14)),
                    ..default()
                },
            ));
            for (rank, row) in rows.into_iter().enumerate() {
                let line = Node {
                    width: px(600),
                    justify_content: JustifyContent::SpaceBetween,
                    padding: UiRect::axes(px(18), px(height)),
                    ..default()
                };
                list.spawn((
                    row,
                    Rank(rank),
                    line,
                    TextColor::WHITE,
                    BackgroundColor::DEFAULT,
                ))
                .with_children(|line| {
                    line.spawn((Localized(row.key()), text(22.0)));
                    line.spawn((
                        Shown(row),
                        Text::default(),
                        text(22.0),
                        TextLayout::justify(Justify::Center),
                        Node {
                            width: px(190),
                            ..default()
                        },
                    ));
                });
            }
        });
}

fn change(
    input: MenuInput,
    state: Res<State<AppState>>,
    lists: Query<(Ref<ChoiceList>, &Children), With<OptionsScreen>>,
    rows: Query<(&Row, &Rank, &Children, &ComputedNode, &UiGlobalTransform)>,
    values: Query<(&ComputedNode, &UiGlobalTransform), With<Shown>>,
    mut overlay: ResMut<Overlay>,
    mut settings: ResMut<Settings>,
    mut sounds: MessageWriter<MenuSound>,
) {
    for (list, children) in &lists {
        // L'appui qui ouvre l'écran ne doit rien y changer.
        if list.is_added() {
            continue;
        }
        let selected = children
            .iter()
            .filter_map(|child| rows.get(child).ok())
            .find(|(_, rank, ..)| rank.0 == list.selected);
        let Some((row, _, parts, node, at)) = selected else {
            continue;
        };
        let pointer = input.pointer();
        let clicked = input.click() && under_pointer(node, at, pointer);
        if *row == Row::Back {
            if clicked || input.confirm() {
                *overlay = parent(*state.get());
                sounds.write(MenuSound::Confirm);
            }
            continue;
        }
        // Un clic sur la moitié gauche de la valeur la diminue.
        let lower = parts
            .iter()
            .filter_map(|part| values.get(part).ok())
            .any(|(_, at)| pointer.is_some_and(|point| point.x < at.translation.x));
        let step = match input.step().x {
            0 if clicked && lower => -1,
            0 if clicked || input.confirm() => 1,
            step => step,
        };
        if step == 0 {
            continue;
        }
        let next = row.stepped(&settings, step);
        if settings.set_if_neq(next) {
            sounds.write(MenuSound::Move);
        }
    }
}

fn write_values(settings: Res<Settings>, texts: Texts, mut values: Query<(&Shown, &mut Text)>) {
    for (shown, mut text) in &mut values {
        let label = shown.0.label(&settings, &texts);
        if text.0 != label {
            text.0 = label;
        }
    }
}

/// Les deux textes d'une ligne prennent la couleur que `paint_choices` donne à la ligne.
fn paint_values(
    rows: Query<(&TextColor, &Children), (With<Row>, Changed<TextColor>)>,
    mut texts: Query<&mut TextColor, Without<Row>>,
) {
    for (color, children) in &rows {
        for child in children {
            if let Ok(mut text) = texts.get_mut(*child) {
                *text = *color;
            }
        }
    }
}

/// Cadence affichée dans un coin.
#[derive(Component, Default)]
struct Rate {
    frames: u32,
    elapsed: f32,
    slowest: f32,
}

fn show_rate(mut commands: Commands, settings: Res<Settings>, rates: Query<Entity, With<Rate>>) {
    if settings.show_fps && rates.is_empty() {
        commands.spawn((
            Rate::default(),
            Text::default(),
            text(16.0),
            GlobalZIndex(30),
            BackgroundColor(Color::srgba(0.03, 0.05, 0.06, 0.8)),
            Node {
                position_type: PositionType::Absolute,
                bottom: px(8),
                left: px(8),
                padding: UiRect::axes(px(8), px(2)),
                ..default()
            },
        ));
    } else if !settings.show_fps {
        for entity in &rates {
            commands.entity(entity).despawn();
        }
    }
}

/// La moyenne cache les saccades : on montre aussi la plus longue image.
fn measure_rate(time: Res<Time<Real>>, mut rates: Query<(&mut Rate, &mut Text)>) {
    for (mut rate, mut text) in &mut rates {
        let frame = time.delta_secs();
        rate.frames += 1;
        rate.elapsed += frame;
        rate.slowest = rate.slowest.max(frame);
        if rate.elapsed >= 0.5 {
            let average = rate.frames as f32 / rate.elapsed;
            text.0 = format!("{average:.0} FPS   max {:.0} ms", rate.slowest * 1000.0);
            *rate = Rate::default();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_row_moves_both_ways_and_stops_at_its_bounds() {
        let settings = Settings::default();
        for row in ROWS.into_iter().filter(|row| *row != Row::Back) {
            let moved = |step| row.stepped(&settings, step) != settings;
            assert!(moved(1) || moved(-1), "{row:?} ne change rien");
            let mut far = settings.clone();
            for _ in 0..100 {
                far = row.stepped(&far, -1);
            }
            let mut bounded = far.clone();
            bounded.clamp();
            assert_eq!(far, bounded, "{row:?} sort de ses bornes");
        }
    }
}
