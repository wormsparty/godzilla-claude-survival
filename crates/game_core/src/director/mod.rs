//! Choix des apparitions du monstre hors des moments scriptés.
//!
//! Le directeur ne fait que choisir : parmi les scénarios que la zone déclare, et au moment que
//! ses règles permettent. Le déroulé appartient à `monster::encounter`. `Director::decide` ne
//! touche pas au monde, ce qui permet de simuler des centaines de parties en un instant.

use std::collections::VecDeque;

use avian3d::prelude::*;
use bevy::prelude::*;
use rand::Rng;
use serde::{Deserialize, Serialize};

use crate::{
    AppState,
    combat::{Health, PlayerHurt, ShotFired, Weapon, WeaponKind},
    data::RonAssetPlugin,
    enemies::{Brain, Enemy, EnemyState},
    inventory::{Inventory, ItemKind},
    level::{Area, LevelData, LevelSystems},
    monster::{
        Cue, Encounter, EncounterSpec, MonsterPhase, MonsterPhaseChanged, RequestMonsterPhase,
        apply_phase_requests,
    },
    navigation::{self, Navigation},
    player::{PlayerId, PlayerSystems, Vitals},
    rng::GameRng,
};

pub struct DirectorPlugin;

impl Plugin for DirectorPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(RonAssetPlugin::<DirectorTuning>::new("director.ron"))
            .init_resource::<Director>()
            .init_resource::<Journal>()
            .add_message::<DirectorOrder>()
            .add_systems(
                OnEnter(AppState::InGame),
                forget.before(LevelSystems::Populate),
            )
            .add_systems(
                FixedUpdate,
                (
                    direct
                        .after(PlayerSystems::Act)
                        .before(apply_phase_requests),
                    // Au même pas que le changement de phase : la sortie peut s'ouvrir aussitôt,
                    // et le niveau suivant doit savoir que Ressac vient de partir.
                    feel.after(apply_phase_requests),
                )
                    .run_if(in_state(AppState::InGame))
                    .run_if(resource_exists::<DirectorTuning>)
                    .run_if(resource_exists::<LevelData>),
            );
    }
}

/// Réglages chargés depuis `assets/data/main.director.ron`.
#[derive(Asset, TypePath, Resource, Clone, Debug, Deserialize)]
pub struct DirectorTuning {
    pub period: f32,
    pub retry: f32,
    pub appearance: AppearanceTuning,
    pub false_omen: FalseOmenTuning,
    pub mercy: Mercy,
    pub enough_ammunition: f32,
    pub tension: TensionTuning,
}

#[derive(Clone, Debug, Deserialize)]
pub struct AppearanceTuning {
    pub gap: f32,
    pub first: f32,
    pub peak: f32,
    pub ramp: f32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct FalseOmenTuning {
    pub most: u32,
    pub gap: f32,
    pub chance: f32,
    pub hush: f32,
    pub seconds: f32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Mercy {
    pub tension: f32,
    pub health: f32,
    pub ammunition: f32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct TensionTuning {
    pub hurt: f32,
    pub shot: f32,
    pub hunted: f32,
    pub relief: f32,
}

/// Ce qu'un niveau permet au directeur. Sans zone, il se tait.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Zone {
    /// Multiplie la chance d'une apparition.
    #[serde(default)]
    pub rate: f32,
    /// On ne quitte pas la zone avant ce nombre d'apparitions.
    #[serde(default)]
    pub at_least: u32,
    #[serde(default)]
    pub at_most: u32,
    /// Porter cet objet rend l'apparition due : elle n'attend plus ni le hasard ni le répit.
    #[serde(default)]
    pub called_by: Option<ItemKind>,
    #[serde(default)]
    pub false_omens: bool,
    /// Énigmes et scènes à ne pas interrompre.
    #[serde(default)]
    pub quiet: Vec<Area>,
    #[serde(default)]
    pub scenarios: Vec<Scenario>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Scenario {
    pub name: String,
    pub weight: f32,
    /// `trigger` y désigne là où doivent se trouver tous les joueurs.
    pub place: EncounterSpec,
    /// Points que chaque joueur doit pouvoir rejoindre à pied.
    pub escapes: Vec<Vec2>,
}

/// Mémoire du directeur. Elle suit la partie d'un niveau à l'autre et dans la sauvegarde.
#[derive(Resource, Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Director {
    /// Secondes de jeu depuis le départ de Ressac, ou depuis le début de la partie.
    pub since_appearance: f32,
    /// Secondes depuis la dernière alerte, vraie ou fausse.
    pub since_alert: f32,
    /// 0 à 1.
    pub tension: f32,
    pub false_omens: u32,
    /// Apparitions dans la zone en cours.
    pub appearances: u32,
    /// L'apparition garantie est due.
    pub called: bool,
    /// Secondes depuis la dernière évaluation.
    pub waited: f32,
}

/// Ce que le directeur sait de la partie au moment d'évaluer.
#[derive(Clone, Debug, PartialEq)]
pub struct Situation {
    /// Un joueur est dans une salle sûre.
    pub safe: bool,
    /// Un joueur est occupé par une énigme.
    pub busy: bool,
    /// Du joueur le plus mal en point, 0 à 1.
    pub health: f32,
    /// Du joueur le plus démuni, 0 à 1.
    pub ammunition: f32,
    /// Rangs des scénarios jouables ici et maintenant.
    pub scenarios: Vec<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Verdict {
    /// Rang dans `Zone::scenarios`. `due` : garantie, et non tirée au sort.
    Appear {
        scenario: usize,
        due: bool,
    },
    FalseOmen,
    /// Le sort en a décidé ainsi.
    Passed,
    SafeRoom,
    Busy,
    NoScenario,
    TooSoon,
}

impl Director {
    /// Fait passer le temps de jeu. Vrai quand il est temps de décider.
    pub fn tick(&mut self, dt: f32, tuning: &DirectorTuning) -> bool {
        self.since_appearance += dt;
        self.since_alert += dt;
        self.waited += dt;
        let wait = if self.called {
            tuning.retry
        } else {
            tuning.period
        };
        let due = self.waited >= wait;
        if due {
            self.waited = 0.0;
        }
        due
    }

    /// Chance qu'une apparition commence à cette évaluation, toutes conditions réunies.
    pub fn chance(&self, now: &Situation, zone: &Zone, tuning: &DirectorTuning) -> f32 {
        let rules = &tuning.appearance;
        let since = self.since_appearance - rules.gap;
        if since < 0.0
            || self.since_alert < tuning.false_omen.hush
            || self.appearances >= zone.at_most
        {
            return 0.0;
        }
        let growth = (since / rules.ramp).min(1.0);
        let mercy = &tuning.mercy;
        rules.first.lerp(rules.peak, growth)
            * zone.rate
            * 1f32.lerp(mercy.tension, self.tension)
            * mercy.health.lerp(1.0, now.health)
            * mercy.ammunition.lerp(1.0, now.ammunition)
    }

    pub fn decide(
        &mut self,
        now: &Situation,
        zone: &Zone,
        tuning: &DirectorTuning,
        rng: &mut impl Rng,
    ) -> Verdict {
        if now.safe {
            return Verdict::SafeRoom;
        }
        if now.busy {
            return Verdict::Busy;
        }
        let due = self.called && self.appearances < zone.at_least;
        let chance = self.chance(now, zone, tuning);
        let mut blocked = false;
        if due || chance > 0.0 && rng.random::<f32>() < chance {
            if let Some(scenario) = pick(&now.scenarios, zone, rng) {
                return Verdict::Appear { scenario, due };
            }
            blocked = true;
        }
        let rules = &tuning.false_omen;
        let quiet_enough = self.since_alert >= rules.gap;
        let hoax = zone.false_omens && !due && quiet_enough && self.false_omens < rules.most;
        if hoax && rng.random::<f32>() < rules.chance {
            self.false_omens += 1;
            return Verdict::FalseOmen;
        }
        match () {
            _ if blocked => Verdict::NoScenario,
            _ if chance > 0.0 || hoax => Verdict::Passed,
            _ => Verdict::TooSoon,
        }
    }

    /// À appeler à l'arrivée de Ressac, scriptée ou non.
    pub fn appeared(&mut self) {
        self.appearances += 1;
        self.called = false;
    }

    /// À appeler quand le calme revient.
    pub fn calmed(&mut self, appearance: bool) {
        self.since_alert = 0.0;
        self.waited = 0.0;
        if appearance {
            self.since_appearance = 0.0;
        }
    }

    /// Un nouveau niveau remet à zéro ce qui ne concernait que le précédent.
    pub fn change_zone(&mut self) {
        self.appearances = 0;
        self.called = false;
    }

    /// Vrai si la zone garde une apparition en réserve, qu'on ne peut pas fuir par la sortie.
    pub fn owes(&self, zone: &Zone) -> bool {
        self.appearances < zone.at_least
    }
}

fn pick(valid: &[usize], zone: &Zone, rng: &mut impl Rng) -> Option<usize> {
    let options = || {
        valid
            .iter()
            .filter_map(|index| Some((*index, zone.scenarios.get(*index)?.weight)))
    };
    let mut draw = rng.random::<f32>() * options().map(|option| option.1).sum::<f32>();
    for (index, weight) in options() {
        draw -= weight;
        if draw <= 0.0 {
            return Some(index);
        }
    }
    options().next_back().map(|option| option.0)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Entry {
    /// Secondes depuis le départ de Ressac.
    pub since: f32,
    pub chance: f32,
    pub tension: f32,
    pub verdict: Verdict,
}

/// Dernières décisions, pour les outils de debug. Elles ne sont pas sauvegardées.
#[derive(Resource, Clone, Debug, Default)]
pub struct Journal(pub VecDeque<Entry>);

impl Journal {
    const LENGTH: usize = 12;

    fn note(&mut self, entry: Entry) {
        match entry.verdict {
            Verdict::Appear { .. } | Verdict::FalseOmen => info!("directeur : {entry:?}"),
            _ => debug!("directeur : {entry:?}"),
        }
        if self.0.len() == Self::LENGTH {
            self.0.pop_front();
        }
        self.0.push_back(entry);
    }
}

/// Ordre des outils de debug. Il passe outre le hasard et les délais, jamais les lieux.
#[derive(Message, Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum DirectorOrder {
    Appear,
    FalseOmen,
    /// Avance l'horloge du directeur, en secondes.
    Skip(f32),
}

/// Une partie neuve commence sans passé. Une reprise ou un passage le rétablit ensuite.
fn forget(mut director: ResMut<Director>, mut journal: ResMut<Journal>) {
    *director = Director::default();
    journal.0.clear();
}

/// Suit la tension du joueur et le cycle du monstre.
fn feel(
    time: Res<Time>,
    tuning: Res<DirectorTuning>,
    brains: Query<&Brain, With<Enemy>>,
    mut director: ResMut<Director>,
    mut hurt: MessageReader<PlayerHurt>,
    mut shots: MessageReader<ShotFired>,
    mut changes: MessageReader<MonsterPhaseChanged>,
) {
    let rules = &tuning.tension;
    let dt = time.delta_secs();
    let hunted = brains.iter().any(|brain| {
        matches!(
            brain.state,
            EnemyState::Chase { .. } | EnemyState::Attack { .. }
        )
    });
    let mut tension = director.tension * (-dt / rules.relief).exp();
    tension += hurt.read().map(|hit| hit.amount * rules.hurt).sum::<f32>();
    tension += shots.read().count() as f32 * rules.shot;
    tension += if hunted { rules.hunted * dt } else { 0.0 };
    director.tension = tension.clamp(0.0, 1.0);
    for change in changes.read() {
        match change.to {
            MonsterPhase::Arrival => director.appeared(),
            MonsterPhase::Dormant => director.calmed(change.from != MonsterPhase::Omen),
            _ => {}
        }
    }
}

fn direct(
    time: Res<Time>,
    tuning: Res<DirectorTuning>,
    level: Res<LevelData>,
    phase: Res<MonsterPhase>,
    navigation: Option<Res<Navigation>>,
    players: Query<(&PlayerId, &Position, &Health, &Inventory, &Weapon, &Vitals)>,
    mut orders: MessageReader<DirectorOrder>,
    mut rng: ResMut<GameRng>,
    mut director: ResMut<Director>,
    mut journal: ResMut<Journal>,
    mut encounter: ResMut<Encounter>,
    mut requests: MessageWriter<RequestMonsterPhase>,
) {
    let mut order = None;
    for received in orders.read() {
        match received {
            DirectorOrder::Skip(seconds) => {
                director.since_appearance += seconds;
                director.since_alert += seconds;
            }
            other => order = Some(*other),
        }
    }
    let alive: Vec<_> = players
        .iter()
        .filter(|player| !player.5.is_dead())
        .collect();
    if *phase != MonsterPhase::Dormant || alive.is_empty() {
        return;
    }
    let due = director.tick(time.delta_secs(), &tuning);
    let Some(zone) = &level.director else {
        return;
    };
    if let Some(key) = zone.called_by
        && !director.called
        && director.owes(zone)
        && alive.iter().any(|player| player.3.count(key) > 0)
    {
        director.called = true;
    }
    if !due && order.is_none() {
        return;
    }

    let on_foot = |area: &Area| alive.iter().all(|player| area.contains(player.1.0.xz()));
    let can_flee = |scenario: &Scenario| {
        let Some(navigation) = &navigation else {
            return false;
        };
        scenario.escapes.iter().all(|goal| {
            alive.iter().all(|player| {
                navigation::path(&navigation.pusher, player.1.0.xz(), *goal).is_some()
            })
        })
    };
    let lowest =
        |value: &dyn Fn(&(&PlayerId, &Position, &Health, &Inventory, &Weapon, &Vitals)) -> f32| {
            alive.iter().map(value).fold(1.0, f32::min)
        };
    let now = Situation {
        safe: alive.iter().any(|player| level.is_safe(player.1.0)),
        busy: alive
            .iter()
            .any(|player| zone.quiet.iter().any(|area| area.contains(player.1.0.xz()))),
        health: lowest(&|player| player.2.current / player.2.max),
        ammunition: lowest(&|player| {
            let loaded = match player.4.kind {
                WeaponKind::Pistol => player.4.loaded,
                WeaponKind::Shotgun => player.4.loaded * 4,
            };
            let rounds = player.3.count(ItemKind::PistolAmmo)
                + player.3.count(ItemKind::Shells) * 4
                + loaded;
            rounds as f32 / tuning.enough_ammunition
        }),
        scenarios: zone
            .scenarios
            .iter()
            .enumerate()
            .filter(|(_, scenario)| on_foot(&scenario.place.trigger) && can_flee(scenario))
            .map(|(index, _)| index)
            .collect(),
    };
    let chance = director.chance(&now, zone, &tuning);
    let verdict = match order {
        Some(DirectorOrder::Appear) => {
            pick(&now.scenarios, zone, &mut *rng).map_or(Verdict::NoScenario, |scenario| {
                Verdict::Appear {
                    scenario,
                    due: false,
                }
            })
        }
        Some(DirectorOrder::FalseOmen) => Verdict::FalseOmen,
        _ => director.decide(&now, zone, &tuning, &mut *rng),
    };
    journal.note(Entry {
        since: director.since_appearance,
        chance,
        tension: director.tension,
        verdict,
    });
    let cue = match verdict {
        Verdict::Appear { scenario, .. } => Cue::Scenario(scenario),
        Verdict::FalseOmen => Cue::Hoax {
            seconds: tuning.false_omen.seconds,
        },
        _ => return,
    };
    encounter.announce(cue);
    requests.write(RequestMonsterPhase {
        phase: MonsterPhase::Omen,
        forced: false,
    });
}
