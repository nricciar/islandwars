use serde::{Deserialize, Serialize};

use crate::types::{
    BaseStage, BuildingKind, BuildingTier, ClanPerk, Difficulty, EntityId, FactionId, GameEvent,
    MatchOutcome, ResourceBundle, ResourceKind, UnitKind, UnitRole, Vec2, WeaponKind, WipeMutator,
};

pub const UNIT_STRIDE: usize = 13;
pub const BUILDING_STRIDE: usize = 11;
pub const NODE_STRIDE: usize = 7;
pub const LOOT_STRIDE: usize = 6;
pub const PROJ_STRIDE: usize = 7;
pub const TERRITORY_STRIDE: usize = 5;
pub const FX_STRIDE: usize = 6;
pub const RAD_STRIDE: usize = 4;

#[derive(Clone, Debug, Default)]
pub struct RenderSnapshot {
    pub units: Vec<f32>,
    pub buildings: Vec<f32>,
    pub nodes: Vec<f32>,
    pub loot_bags: Vec<f32>,
    pub projectiles: Vec<f32>,
    pub territories: Vec<f32>,
    pub rad_zones: Vec<f32>,
    pub fx_events: Vec<f32>,
    pub fog: Vec<u8>,
    pub time_of_day: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UnitSummary {
    pub id: EntityId,
    pub kind: UnitKind,
    pub name: String,
    pub pos: Vec2,
    pub hp: f32,
    pub max_hp: f32,
    pub weapon: WeaponKind,
    pub has_armor: bool,
    pub satchels: u8,
    pub role: UnitRole,
    pub preferred_resource: Option<ResourceKind>,
    pub carry_total: u32,
    pub carry_cap: u32,
    pub status_label: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RespawningMember {
    pub name: String,
    pub role: UnitRole,
    pub preferred_resource: Option<ResourceKind>,
    pub eta_secs: Option<u32>,
    pub bag_pos: Option<Vec2>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BuildingSummary {
    pub id: EntityId,
    pub faction: FactionId,
    pub kind: BuildingKind,
    pub tier: BuildingTier,
    pub base_stage: BaseStage,
    pub tier_label: String,
    pub pos: Vec2,
    pub hp: f32,
    pub max_hp: f32,
    pub respawn_cd_secs: u32,
    pub raid_block_secs: u32,
    pub build_pct: u8,
    pub decaying: bool,
    pub can_upgrade: bool,
    pub next_upgrade_label: Option<String>,
    pub next_tier_cost: Option<ResourceBundle>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FactionHudInfo {
    pub id: FactionId,
    pub name: String,
    pub tc_count: usize,
    pub max_base_stage: Option<BaseStage>,
    pub unit_count: usize,
    pub kills: u32,
    pub buildings_razed: u32,
    pub eliminated: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HudSnapshot {
    pub tick: u64,
    pub match_seconds: u32,
    pub time_of_day: f32,
    pub next_airdrop_secs: u32,
    pub mutator: WipeMutator,
    pub difficulty: Difficulty,
    pub is_night: bool,
    pub wipe_climax: bool,
    pub outcome: MatchOutcome,
    pub player_resources: ResourceBundle,
    pub player_pop: usize,
    pub player_pop_cap: usize,
    pub player_upkeep_wood: u32,
    pub player_upkeep_stone: u32,
    pub player_upkeep_ok: bool,
    pub player_wb_tier: u8,
    pub player_tc_count: usize,
    pub player_tc_pos: Option<Vec2>,
    pub player_auto_expand: bool,
    pub player_gather_priorities: [bool; 4],
    pub player_main_base_stage: Option<String>,
    pub player_next_base_label: Option<String>,
    pub player_next_base_cost: Option<ResourceBundle>,
    pub player_perks: Vec<ClanPerk>,
    pub pending_perk_choices: Vec<ClanPerk>,
    pub perk_xp: u32,
    pub next_perk_xp: u32,
    pub player_respawn_secs: Option<u32>,
    pub player_respawn_queue: usize,
    pub selected_can_craft: bool,
    pub patrol_heli_active: bool,
    pub clan_roster: Vec<UnitSummary>,
    pub respawning_roster: Vec<RespawningMember>,
    pub selected_units: Vec<UnitSummary>,
    pub selected_building: Option<BuildingSummary>,
    pub factions: Vec<FactionHudInfo>,
    pub events: Vec<GameEvent>,
    pub minimap_units: Vec<(f32, f32, u8)>,
    pub minimap_buildings: Vec<(f32, f32, u8, bool)>,
    pub minimap_territories: Vec<(f32, f32, f32, u8)>,
    pub minimap_pings: Vec<(f32, f32, u8, f32)>,
    pub minimap_airdrops: Vec<(f32, f32)>,
    pub minimap_monuments: Vec<(f32, f32, u8)>,
    pub minimap_rad_zones: Vec<(f32, f32, f32)>,
    pub minimap_bosses: Vec<(f32, f32, u8)>,
    pub minimap_fog: Vec<u8>,
}
