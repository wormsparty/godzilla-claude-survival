//! Fondu au noir autour du chargement : le choix du joueur se voit aussitôt, et l'attente aussi.

use bevy::prelude::*;
use game_core::AppState;

use super::{Texts, menu::text};

pub struct CurtainPlugin;

impl Plugin for CurtainPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Curtain>()
            .add_systems(Startup, hang)
            .add_systems(OnEnter(AppState::Loading), loading_camera)
            .add_systems(Update, (move_curtain, draw_curtain).chain());
    }
}

/// Secondes pour se fermer, rester fermé en arrivant en jeu, puis se rouvrir.
const CLOSE: f32 = 0.45;
const HOLD: f32 = 0.2;
const OPEN: f32 = 0.9;
/// Une image très longue, fréquente au premier rendu, ne doit pas avaler le fondu.
const LONGEST_STEP: f32 = 1.0 / 30.0;

#[derive(Resource, Debug, Default)]
pub struct Curtain {
    /// 0 = ouvert, 1 = noir.
    shade: f32,
    held: f32,
    /// Le chargement commencera une fois l'écran noir.
    closing: bool,
}

impl Curtain {
    /// Ferme le rideau, puis lance le chargement.
    pub fn close(&mut self) {
        self.closing = true;
    }

    pub fn is_closing(&self) -> bool {
        self.closing
    }

    /// Avance d'une image. Renvoie vrai quand le chargement peut commencer.
    fn step(&mut self, loading: bool, dt: f32) -> bool {
        let dt = dt.min(LONGEST_STEP);
        if loading {
            *self = Self {
                shade: 1.0,
                held: HOLD,
                closing: false,
            };
        } else if self.closing {
            self.shade = (self.shade + dt / CLOSE).min(1.0);
            return self.shade >= 1.0;
        } else if self.held > 0.0 {
            self.held -= dt;
        } else {
            self.shade = (self.shade - dt / OPEN).max(0.0);
        }
        false
    }
}

#[derive(Component)]
struct Sheet;

#[derive(Component)]
struct Notice;

fn hang(mut commands: Commands) {
    commands.spawn((
        Sheet,
        GlobalZIndex(100),
        BackgroundColor(Color::NONE),
        Visibility::Hidden,
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: percent(100),
            align_items: AlignItems::End,
            padding: UiRect::axes(percent(12), percent(6)),
            ..default()
        },
        children![(Notice, Text::default(), text(28.0))],
    ));
}

/// Sans caméra, l'interface ne serait plus dessinée et l'écran resterait figé.
fn loading_camera(mut commands: Commands) {
    commands.spawn((Camera2d, DespawnOnExit(AppState::Loading)));
}

fn move_curtain(
    time: Res<Time<Real>>,
    state: Res<State<AppState>>,
    mut curtain: ResMut<Curtain>,
    mut next: ResMut<NextState<AppState>>,
) {
    if curtain.step(*state.get() == AppState::Loading, time.delta_secs()) {
        next.set(AppState::Loading);
    }
}

fn draw_curtain(
    time: Res<Time<Real>>,
    state: Res<State<AppState>>,
    curtain: Res<Curtain>,
    texts: Texts,
    mut sheets: Query<(&mut BackgroundColor, &mut Visibility), With<Sheet>>,
    mut notices: Query<&mut Text, With<Notice>>,
) {
    for (mut color, mut visibility) in &mut sheets {
        color.set_if_neq(BackgroundColor(Color::srgba(0.0, 0.0, 0.0, curtain.shade)));
        visibility.set_if_neq(if curtain.shade > 0.0 {
            Visibility::Visible
        } else {
            Visibility::Hidden
        });
    }
    // Les points qui défilent montrent que le jeu n'est pas bloqué.
    let label = if *state.get() == AppState::Loading {
        let dots = (time.elapsed_secs() * 2.0) as usize % 4;
        texts.get("menu.loading") + &".".repeat(dots)
    } else {
        String::new()
    };
    for mut text in &mut notices {
        if text.0 != label {
            text.0.clone_from(&label);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loading_waits_for_black_and_the_game_fades_in() {
        let mut curtain = Curtain::default();
        curtain.close();
        // Même après une image interminable, le fondu se voit.
        assert!(!curtain.step(false, 5.0) && curtain.shade < 0.2);
        let closing = (0..100).take_while(|_| !curtain.step(false, 0.016)).count();
        assert!((20..40).contains(&closing), "{closing} images");
        curtain.step(true, 0.016);
        assert!(!curtain.is_closing());
        curtain.step(false, 5.0);
        assert_eq!(curtain.shade, 1.0);
        for _ in 0..100 {
            curtain.step(false, 0.016);
        }
        assert_eq!(curtain.shade, 0.0);
    }
}
