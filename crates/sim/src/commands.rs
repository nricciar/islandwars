use serde::{Deserialize, Serialize};

use crate::types::{
    BuildingKind, ClanPerk, EntityId, ResourceKind, UnitKind, UnitRole, Vec2, WeaponKind,
};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum PlayerCommand {
    MoveUnits {
        unit_ids: Vec<EntityId>,
        target: Vec2,
        attack_move: bool,
    },
    GatherTarget {
        unit_ids: Vec<EntityId>,
        node_id: EntityId,
    },
    AttackEntity {
        unit_ids: Vec<EntityId>,
        target_id: EntityId,
    },
    LootBag {
        unit_ids: Vec<EntityId>,
        bag_id: EntityId,
    },
    SetUnitRole {
        unit_ids: Vec<EntityId>,
        role: UnitRole,
        preferred_resource: Option<ResourceKind>,
    },
    PlaceBuilding {
        kind: BuildingKind,
        pos: Vec2,
    },
    BuildStructure {
        unit_ids: Vec<EntityId>,
        building_id: EntityId,
    },
    UpgradeBuilding {
        building_id: EntityId,
    },
    RepairBuilding {
        building_id: EntityId,
    },
    RecruitSurvivor {
        near_building_id: Option<EntityId>,
    },
    CraftWeapon {
        unit_ids: Vec<EntityId>,
        weapon: WeaponKind,
    },
    CraftArmor {
        unit_ids: Vec<EntityId>,
    },
    CraftSatchel {
        unit_ids: Vec<EntityId>,
    },
    BuildVehicle {
        kind: UnitKind,
    },
    ChoosePerk {
        perk: ClanPerk,
    },
    ToggleAutoExpand,
    ToggleGatherPriority {
        resource: ResourceKind,
    },
}
