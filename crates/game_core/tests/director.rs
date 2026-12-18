//! Critère de M5 : sur 1 000 parties simulées, les garanties et les plafonds tiennent toujours,
//! et les moments d'apparition varient. Seules les décisions sont simulées, pas le monde.

use std::collections::HashMap;

use game_core::{
    director::{Director, DirectorTuning, Situation, Verdict, Zone},
    level::{LevelData, Lock},
    rng::GameRng,
};
use rand::Rng;

const GAMES: u64 = 1_000;

macro_rules! data {
    ($path:literal) => {
        ron::from_str(include_str!(concat!("../../../assets/", $path))).unwrap()
    };
}

fn tuning() -> DirectorTuning {
    data!("data/main.director.ron")
}

fn zone_of(level: LevelData) -> Zone {
    level.director.expect("zone du directeur")
}

#[derive(Clone, Debug, PartialEq)]
struct Event {
    zone: &'static str,
    /// Secondes depuis l'entrée dans la zone.
    at: f32,
    /// Secondes depuis le départ de Ressac.
    since: f32,
    verdict: Verdict,
}

struct Game {
    director: Director,
    tuning: DirectorTuning,
    rng: GameRng,
    /// Hasard du joueur, distinct de celui de la simulation.
    whim: GameRng,
    events: Vec<Event>,
}

impl Game {
    /// Reste dans une zone pendant ce temps. `key` : moment où l'objet attendu est ramassé.
    fn stay(&mut self, name: &'static str, zone: &Zone, seconds: f32, key: Option<f32>) {
        self.director.change_zone();
        let mut at = 0.0;
        let mut now = Situation {
            safe: false,
            busy: false,
            health: 1.0,
            ammunition: 0.5,
            scenarios: Vec::new(),
        };
        let mut mood_left = 0.0;
        while at < seconds || self.director.owes(zone) {
            assert!(at < seconds + 600.0, "{name} : apparition due jamais venue");
            at += 1.0;
            mood_left -= 1.0;
            if mood_left <= 0.0 {
                mood_left = self.whim.random_range(5.0..40.0);
                now.safe = self.whim.random_bool(0.15);
                now.busy = self.whim.random_bool(0.1);
                now.health = self.whim.random_range(0.1..1.0);
                now.ammunition = self.whim.random_range(0.0..1.0);
                now.scenarios = (0..zone.scenarios.len())
                    .filter(|_| self.whim.random_bool(0.6))
                    .collect();
                self.director.tension = self.whim.random_range(0.0..1.0);
            }
            if key.is_some_and(|key| at >= key) && self.director.owes(zone) {
                self.director.called = true;
            }
            if !self.director.tick(1.0, &self.tuning) {
                continue;
            }
            let since = self.director.since_appearance;
            let verdict = self
                .director
                .decide(&now, zone, &self.tuning, &mut self.rng);
            let appears = matches!(verdict, Verdict::Appear { .. });
            if !appears && verdict != Verdict::FalseOmen {
                continue;
            }
            assert!(
                !now.safe && !now.busy,
                "{name} : {verdict:?} au mauvais moment"
            );
            if let Verdict::Appear { scenario, .. } = verdict {
                assert!(now.scenarios.contains(&scenario), "scénario improvisé");
                self.director.appeared();
            }
            self.director.calmed(appears);
            self.events.push(Event {
                zone: name,
                at,
                since,
                verdict,
            });
        }
    }

    /// Apparition écrite dans un niveau : le directeur ne fait que la constater.
    fn scripted(&mut self) {
        self.stay("scripted", &Zone::default(), 60.0, None);
        self.director.appeared();
        self.director.calmed(true);
    }

    /// Enchaîne toutes les zones prévues. Les hauteurs n'existent pas encore : elles reprennent
    /// les scénarios de l'avenue, sans garantie.
    fn play(seed: u64) -> Self {
        let mut game = Self {
            director: Director::default(),
            tuning: tuning(),
            rng: GameRng::from_seed(seed),
            whim: GameRng::from_seed(seed ^ 0x5EED),
            events: Vec::new(),
        };
        let hospital = zone_of(data!("levels/hospital.level.ron"));
        let avenue = zone_of(data!("levels/avenue.level.ron"));
        let heights = Zone {
            at_least: 0,
            called_by: None,
            ..avenue.clone()
        };
        let mut seconds = |range| game.whim.random_range(range);
        let (first, key, after, last) = (
            seconds(420.0..840.0),
            seconds(60.0..540.0),
            seconds(20.0..120.0),
            seconds(240.0..540.0),
        );
        game.stay("hospital", &hospital, first, None);
        game.scripted();
        game.stay("avenue", &avenue, key + after, Some(key));
        game.scripted();
        game.stay("heights", &heights, last, None);
        game
    }
}

#[test]
fn a_thousand_games_keep_every_promise() {
    let rules = tuning();
    let mut due = 0;
    let mut heights = 0;
    let mut hoaxes: HashMap<usize, u32> = HashMap::new();
    let mut moments = Vec::new();
    let mut scenarios: HashMap<usize, u32> = HashMap::new();
    for seed in 0..GAMES {
        let game = Game::play(seed);
        let appearances = |zone| {
            let of_zone = game.events.iter().filter(move |event| event.zone == zone);
            of_zone.filter(|event| matches!(event.verdict, Verdict::Appear { .. }))
        };
        assert_eq!(appearances("hospital").count(), 0, "graine {seed}");
        assert_eq!(appearances("scripted").count(), 0, "graine {seed}");
        assert_eq!(appearances("avenue").count(), 1, "graine {seed}");
        assert!(appearances("heights").count() <= 1, "graine {seed}");
        heights += appearances("heights").count();
        for event in game.events.iter() {
            if let Verdict::Appear { due: false, .. } = event.verdict {
                assert!(
                    event.since >= rules.appearance.gap,
                    "graine {seed} : {event:?}"
                );
            }
        }
        let hoax = |event: &&Event| event.verdict == Verdict::FalseOmen;
        let count = game.events.iter().filter(hoax).count();
        assert!(count <= rules.false_omen.most as usize, "graine {seed}");
        *hoaxes.entry(count).or_default() += 1;
        if let Some(event) = appearances("avenue").next()
            && let Verdict::Appear { scenario, due: d } = event.verdict
        {
            moments.push(event.at);
            *scenarios.entry(scenario).or_default() += 1;
            due += u32::from(d);
        }
    }
    let mean = moments.iter().sum::<f32>() / moments.len() as f32;
    let variance = moments.iter().map(|at| (at - mean).powi(2)).sum::<f32>();
    let deviation = (variance / moments.len() as f32).sqrt();
    println!("avenue : {mean:.0} s ± {deviation:.0}, garanties {due}, scénarios {scenarios:?}");
    println!("hauteurs : {heights}, faux présages {hoaxes:?}");
    assert!(deviation > 60.0, "apparitions trop régulières");
    assert!((200..=900).contains(&due), "{due} apparitions garanties");
    assert!((200..=800).contains(&heights), "{heights} sur les hauteurs");
    assert!(scenarios.len() == 2 && scenarios.values().all(|count| *count > 300));
    assert!((0..=2).all(|count| hoaxes.get(&count).is_some_and(|games| *games > 50)));
}

#[test]
fn the_same_seed_tells_the_same_story() {
    for seed in 0..20 {
        assert_eq!(Game::play(seed).events, Game::play(seed).events);
    }
    assert_ne!(Game::play(1).events, Game::play(2).events);
}

#[test]
fn the_chance_grows_with_time_and_spares_the_weak() {
    let rules = tuning();
    let zone = zone_of(data!("levels/avenue.level.ron"));
    let calm = Situation {
        safe: false,
        busy: false,
        health: 1.0,
        ammunition: 1.0,
        scenarios: vec![0, 1],
    };
    let after = |since: f32, tension: f32, now: &Situation| {
        let director = Director {
            since_appearance: since,
            since_alert: since,
            tension,
            ..Default::default()
        };
        director.chance(now, &zone, &rules)
    };
    assert_eq!(after(239.0, 0.0, &calm), 0.0);
    let chances = [241.0, 350.0, 450.0, 540.0].map(|since| after(since, 0.0, &calm));
    assert!(chances[0] > 0.0 && chances.is_sorted());
    let reference = after(400.0, 0.0, &calm);
    assert!(after(400.0, 1.0, &calm) < reference);
    for (health, ammunition) in [(0.2, 1.0), (1.0, 0.0)] {
        let weak = Situation {
            health,
            ammunition,
            ..calm.clone()
        };
        assert!(after(400.0, 0.0, &weak) < reference);
    }
}

/// Une garantie ne tient que si la sortie est verrouillée par l'objet qui la déclenche.
#[test]
fn a_guaranteed_appearance_cannot_be_skipped() {
    let level: LevelData = data!("levels/avenue.level.ron");
    let zone = level.director.as_ref().unwrap();
    let key = zone.called_by.expect("objet qui appelle Ressac");
    assert!(zone.at_least >= 1 && zone.at_most >= zone.at_least);
    assert!(level.doors.iter().any(|door| door.lock == Lock::Key(key)));
    assert!(level.items.iter().any(|spot| spot.stack.item == key));
}
