//! Phases du monstre. Le rendu et l'audio lisent `MonsterPhase` sans jamais la modifier.

use bevy::prelude::*;

use crate::{AppState, data::RonAssetPlugin};
use serde::{Deserialize, Serialize};

pub mod encounter;
pub mod stance;
pub mod wounds;

pub use encounter::{
    Attack, AttackKind, Cue, Encounter, EncounterSpec, Exploded, GiantPart, GiantStep, GiantStruck,
    MonsterTuning, Mood, Ressac, StrikeLanded, is_giant,
};
pub use stance::Stance;
pub use wounds::{Scar, Wounds};

pub struct MonsterPlugin;

impl Plugin for MonsterPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            RonAssetPlugin::<MonsterTuning>::new("monster.ron"),
            encounter::EncounterPlugin,
        ))
        .init_resource::<MonsterPhase>()
        .add_message::<RequestMonsterPhase>()
        .add_message::<MonsterPhaseChanged>()
        .add_systems(OnEnter(AppState::Loading), fall_asleep)
        .add_systems(FixedUpdate, apply_phase_requests);
    }
}

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MonsterPhase {
    #[default]
    Dormant,
    Omen,
    Arrival,
    Rampage,
    Retreat,
}

impl MonsterPhase {
    /// Phase qui suit dans le cycle d'une apparition.
    pub fn next(self) -> Self {
        match self {
            Self::Dormant => Self::Omen,
            Self::Omen => Self::Arrival,
            Self::Arrival => Self::Rampage,
            Self::Rampage => Self::Retreat,
            Self::Retreat => Self::Dormant,
        }
    }

    /// Un faux présage retombe directement de `Omen` à `Dormant`.
    pub fn can_become(self, to: Self) -> bool {
        self.next() == to || (self == Self::Omen && to == Self::Dormant)
    }

    /// Vrai tant que le monde porte les couleurs et la musique du monstre.
    pub fn is_present(self) -> bool {
        matches!(self, Self::Arrival | Self::Rampage)
    }
}

/// Demande de changement de phase. `forced` ignore l'ordre du cycle (outils de debug).
#[derive(Message, Clone, Copy, Debug, Serialize, Deserialize)]
pub struct RequestMonsterPhase {
    pub phase: MonsterPhase,
    pub forced: bool,
}

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MonsterPhaseChanged {
    pub from: MonsterPhase,
    pub to: MonsterPhase,
}

/// Une nouvelle partie commence au calme. Une reprise rétablit ensuite sa propre phase.
fn fall_asleep(mut phase: ResMut<MonsterPhase>) {
    phase.set_if_neq(MonsterPhase::Dormant);
}

pub(crate) fn apply_phase_requests(
    mut requests: MessageReader<RequestMonsterPhase>,
    mut phase: ResMut<MonsterPhase>,
    mut changes: MessageWriter<MonsterPhaseChanged>,
) {
    for request in requests.read() {
        let from = *phase;
        if from == request.phase {
            continue;
        }
        if !request.forced && !from.can_become(request.phase) {
            warn!("transition refusée : {from:?} vers {:?}", request.phase);
            continue;
        }
        *phase = request.phase;
        changes.write(MonsterPhaseChanged {
            from,
            to: request.phase,
        });
    }
}
