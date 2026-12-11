pub mod commands;
pub mod map;
pub mod snapshot;
pub mod systems;
pub mod types;

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;

use crate::commands::PlayerCommand;
use crate::map::{IslandMap, MAP_GRID, WORLD_SIZE};
use crate::snapshot::{
    BuildingSummary, FactionHudInfo, HudSnapshot, RenderSnapshot, UnitSummary,
};
use crate::types::*;

const UNIT_NAMES: &[&str] = &[
    "Vex", "Koda", "Rusk", "Mina", "Tark", "Bram", "Sera", "Juno",
    "Dax", "Kira", "Orin", "Nyx", "Cade", "Zara", "Flint", "Echo",
    "Rook", "Vane", "Skye", "Grit", "Bolt", "Ash", "Pike", "Wren",
];

pub struct SimWorld {
    pub seed: u64,
    pub tick: u64,
    pub rng: ChaCha8Rng,
    pub map: IslandMap,
    pub next_entity_id: u32,
    pub next_event_id: u32,
    pub factions: Vec<FactionState>,
    pub units: Vec<Unit>,
    pub buildings: Vec<Building>,
    pub nodes: Vec<ResourceNode>,
    pub loot_bags: Vec<LootBag>,
    pub projectiles: Vec<Projectile>,
    pub pings: Vec<SoundPing>,
    pub fx_queue: Vec<FxEvent>,
    pub events: Vec<GameEvent>,
    pub blocked_grid: Vec<bool>,
    pub blocked_dirty: bool,
    pub next_airdrop_tick: u64,
    pub outcome: MatchOutcome,
}

impl SimWorld {
    pub fn new(seed: u64) -> Self {
        let mut rng = ChaCha8Rng::seed_from_u64(seed);
        let (map, nodes, next_id) = IslandMap::generate(&mut rng);

        let factions = vec![
            FactionState {
                id: PLAYER_FACTION,
                name: "Your Clan".to_string(),
                resources: ResourceBundle::new(140, 50, 0, 0),
                personality: None,
                auto_expand: true,
                kills: 0,
                deaths: 0,
                buildings_razed: 0,
                eliminated: false,
                upkeep_ok: true,
                tc_alert_cd: 0,
                ai_raid_timer: 0,
                ai_started_tc: false,
            },
            FactionState {
                id: RED_RAIDERS_FACTION,
                name: "Red Raiders".to_string(),
                resources: ResourceBundle::new(150, 60, 0, 0),
                personality: Some(AiPersonality::AggressiveRaider),
                auto_expand: true,
                kills: 0,
                deaths: 0,
                buildings_razed: 0,
                eliminated: false,
                upkeep_ok: true,
                tc_alert_cd: 0,
                ai_raid_timer: 1400,
                ai_started_tc: false,
            },
            FactionState {
                id: IRON_SYNDICATE_FACTION,
                name: "Iron Syndicate".to_string(),
                resources: ResourceBundle::new(150, 80, 0, 0),
                personality: Some(AiPersonality::FortressBuilder),
                auto_expand: true,
                kills: 0,
                deaths: 0,
                buildings_razed: 0,
                eliminated: false,
                upkeep_ok: true,
                tc_alert_cd: 0,
                ai_raid_timer: 2000,
                ai_started_tc: false,
            },
        ];

        let mut world = Self {
            seed,
            tick: 0,
            rng,
            map,
            next_entity_id: next_id + 10,
            next_event_id: 1,
            factions,
            units: Vec::new(),
            buildings: Vec::new(),
            nodes,
            loot_bags: Vec::new(),
            projectiles: Vec::new(),
            pings: Vec::new(),
            fx_queue: Vec::new(),
            events: Vec::new(),
            blocked_grid: vec![false; MAP_GRID * MAP_GRID],
            blocked_dirty: true,
            next_airdrop_tick: 1100,
            outcome: MatchOutcome::Ongoing,
        };

        let spawns = world.map.spawn_points.clone();
        for (i, sp) in spawns.iter().enumerate() {
            let faction = FactionId(i as u8);
            world.spawn_unit(faction, *sp, WeaponKind::Rock, UnitRole::Idle);
        }

        world.push_event(
            EventSeverity::Info,
            "Wipe Day! Drop a starter Base (B) — it will auto-evolve from Wood 2x1 up to a Compound!".into(),
            Some(spawns[0]),
        );

        world
    }

    pub fn alloc_id(&mut self) -> EntityId {
        let id = EntityId(self.next_entity_id);
        self.next_entity_id += 1;
        id
    }

    pub fn spawn_unit(
        &mut self,
        faction: FactionId,
        pos: Vec2,
        weapon: WeaponKind,
        role: UnitRole,
    ) -> EntityId {
        let id = self.alloc_id();
        let name_idx = (id.0 as usize) % UNIT_NAMES.len();
        let name = format!("{}", UNIT_NAMES[name_idx]);
        let unit = Unit {
            id,
            faction,
            name,
            pos,
            yaw: self.rng.gen_range(0.0..std::f32::consts::TAU),
            hp: 100.0,
            max_hp: 100.0,
            weapon,
            has_armor: false,
            satchels: 0,
            role,
            preferred_resource: None,
            order: UnitOrder::None,
            path: Vec::new(),
            carry: ResourceBundle::ZERO,
            carry_cap: 50,
            attack_cd: 0,
            gather_cd: 0,
            repath_cd: 0,
            swing_timer: 0.0,
            move_speed: 6.2,
        };
        self.units.push(unit);
        id
    }

    pub fn push_event(&mut self, severity: EventSeverity, text: String, pos: Option<Vec2>) {
        let ev = GameEvent {
            id: self.next_event_id,
            tick: self.tick,
            severity,
            text,
            pos,
        };
        self.next_event_id += 1;
        self.events.push(ev);
        if self.events.len() > 24 {
            self.events.remove(0);
        }
    }

    pub fn push_fx(&mut self, kind: FxKind, pos: Vec2, value: i32, color_hint: u8) {
        if self.fx_queue.len() < 128 {
            self.fx_queue.push(FxEvent {
                kind,
                pos,
                value,
                color_hint,
            });
        }
    }

    pub fn push_ping(&mut self, pos: Vec2, kind: PingKind, faction: FactionId, ttl_ticks: u16) {
        if self.pings.len() < 40 {
            self.pings.push(SoundPing {
                pos,
                kind,
                faction,
                ttl_ticks,
            });
        }
    }

    pub fn faction_state(&self, faction: FactionId) -> Option<&FactionState> {
        self.factions.iter().find(|f| f.id == faction)
    }

    pub fn faction_state_mut(&mut self, faction: FactionId) -> Option<&mut FactionState> {
        self.factions.iter_mut().find(|f| f.id == faction)
    }

    pub fn faction_pop(&self, faction: FactionId) -> usize {
        self.units.iter().filter(|u| u.faction == faction).count()
    }

    pub fn faction_pop_cap(&self, faction: FactionId) -> usize {
        let bags = self
            .buildings
            .iter()
            .filter(|b| b.faction == faction && b.kind == BuildingKind::SleepingBag)
            .count();
        let base_bonus: usize = self
            .buildings
            .iter()
            .filter(|b| b.faction == faction && b.kind == BuildingKind::Base)
            .map(|b| b.base_stage.pop_bonus())
            .sum();
        let cap = BASE_POP_CAP + base_bonus + bags * BAG_POP_BONUS;
        cap.min(MAX_CLAN_POP)
    }

    pub fn faction_wb_tier(&self, faction: FactionId) -> u8 {
        let mut tier = 0;
        for b in &self.buildings {
            if b.faction == faction {
                if b.kind == BuildingKind::WorkbenchT2 {
                    return 2;
                } else if b.kind == BuildingKind::WorkbenchT1 {
                    tier = tier.max(1);
                }
            }
        }
        tier
    }

    pub fn nearest_friendly_base(&self, faction: FactionId, from: Vec2) -> Option<(EntityId, Vec2)> {
        self.buildings
            .iter()
            .filter(|b| b.faction == faction && b.kind == BuildingKind::Base)
            .min_by(|a, b| {
                a.pos
                    .dist_sq(from)
                    .partial_cmp(&b.pos.dist_sq(from))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .map(|b| (b.id, b.pos))
    }

    pub fn rebuild_blocked_grid(&mut self) {
        if !self.blocked_dirty {
            return;
        }
        self.blocked_grid.fill(false);
        for b in &self.buildings {
            if b.kind.blocks_enemy_path() {
                let (gx, gz) = IslandMap::world_to_grid(b.pos);
                let r = (b.kind.footprint_radius() / crate::map::TILE_SIZE).ceil() as isize;
                for dz in -r..=r {
                    for dx in -r..=r {
                        let nx = gx as isize + dx;
                        let nz = gz as isize + dz;
                        if nx >= 0 && nz >= 0 && (nx as usize) < MAP_GRID && (nz as usize) < MAP_GRID
                        {
                            let cell_center = IslandMap::grid_to_world(nx as usize, nz as usize);
                            if cell_center.dist(b.pos) <= b.kind.footprint_radius() + 0.3 {
                                self.blocked_grid[nz as usize * MAP_GRID + nx as usize] = true;
                            }
                        }
                    }
                }
            }
        }
        self.blocked_dirty = false;
    }

    pub fn is_build_valid(&self, faction: FactionId, kind: BuildingKind, pos: Vec2) -> bool {
        if !self.map.is_buildable_world(pos) {
            return false;
        }
        let rad = kind.footprint_radius();
        for b in &self.buildings {
            if b.pos.dist(pos) < rad + b.kind.footprint_radius() + 0.6 {
                return false;
            }
        }
        // Cannot build inside an enemy Base's build radius
        for b in &self.buildings {
            if b.kind == BuildingKind::Base && b.faction != faction {
                if b.pos.dist(pos) < TC_TERRITORY_RADIUS + rad {
                    return false;
                }
            }
        }
        if kind == BuildingKind::Base {
            for b in &self.buildings {
                if b.kind == BuildingKind::Base && b.pos.dist(pos) < TC_MIN_SEPARATION {
                    return false;
                }
            }
        } else {
            let in_friendly_base = self.buildings.iter().any(|b| {
                b.faction == faction
                    && b.kind == BuildingKind::Base
                    && b.pos.dist(pos) <= TC_TERRITORY_RADIUS
            });
            if !in_friendly_base {
                return false;
            }
        }
        true
    }

    pub fn apply_command(&mut self, faction: FactionId, cmd: PlayerCommand) -> bool {
        if self.outcome != MatchOutcome::Ongoing {
            return false;
        }
        self.rebuild_blocked_grid();

        match cmd {
            PlayerCommand::MoveUnits {
                unit_ids,
                target,
                attack_move,
            } => {
                let count = unit_ids.len().max(1);
                let mut issued = false;
                for (idx, uid) in unit_ids.into_iter().enumerate() {
                    let offset = if count > 1 {
                        let angle = (idx as f32 / count as f32) * std::f32::consts::TAU;
                        let ring = 1.6 + ((idx / 6) as f32) * 1.8;
                        Vec2::new(angle.cos() * ring, angle.sin() * ring)
                    } else {
                        Vec2::ZERO
                    };
                    let dest = Vec2::new(
                        (target.x + offset.x).clamp(4.0, WORLD_SIZE - 4.0),
                        (target.y + offset.y).clamp(4.0, WORLD_SIZE - 4.0),
                    );
                    if let Some(u_idx) = self
                        .units
                        .iter()
                        .position(|u| u.id == uid && u.faction == faction)
                    {
                        let start = self.units[u_idx].pos;
                        let path = self.map.find_path(start, dest, &self.blocked_grid);
                        let u = &mut self.units[u_idx];
                        u.order = if attack_move {
                            UnitOrder::AttackMove(dest)
                        } else {
                            UnitOrder::MoveTo(dest)
                        };
                        u.path = path;
                        u.repath_cd = 25;
                        issued = true;
                    }
                }
                issued
            }
            PlayerCommand::GatherTarget { unit_ids, node_id } => {
                let Some(node) = self.nodes.iter().find(|n| n.id == node_id && n.amount > 0) else {
                    return false;
                };
                let npos = node.pos;
                let nkind = node.kind;
                let mut issued = false;
                for uid in unit_ids {
                    if let Some(u_idx) = self
                        .units
                        .iter()
                        .position(|u| u.id == uid && u.faction == faction)
                    {
                        let start = self.units[u_idx].pos;
                        let path = self.map.find_path(start, npos, &self.blocked_grid);
                        let u = &mut self.units[u_idx];
                        u.role = UnitRole::Gatherer;
                        u.preferred_resource = Some(nkind);
                        u.order = UnitOrder::Gather(node_id);
                        u.path = path;
                        issued = true;
                    }
                }
                issued
            }
            PlayerCommand::AttackEntity {
                unit_ids,
                target_id,
            } => {
                let target_pos = self
                    .units
                    .iter()
                    .find(|u| u.id == target_id && u.faction != faction)
                    .map(|u| u.pos)
                    .or_else(|| {
                        self.buildings
                            .iter()
                            .find(|b| b.id == target_id && b.faction != faction)
                            .map(|b| b.pos)
                    });
                let Some(tpos) = target_pos else {
                    return false;
                };
                let mut issued = false;
                for uid in unit_ids {
                    if let Some(u_idx) = self
                        .units
                        .iter()
                        .position(|u| u.id == uid && u.faction == faction)
                    {
                        let start = self.units[u_idx].pos;
                        let path = self.map.find_path(start, tpos, &self.blocked_grid);
                        let u = &mut self.units[u_idx];
                        u.order = UnitOrder::AttackEntity(target_id);
                        u.path = path;
                        u.repath_cd = 15;
                        issued = true;
                    }
                }
                issued
            }
            PlayerCommand::LootBag { unit_ids, bag_id } => {
                let Some(bag) = self.loot_bags.iter().find(|b| b.id == bag_id) else {
                    return false;
                };
                let bpos = bag.pos;
                let mut issued = false;
                for uid in unit_ids {
                    if let Some(u_idx) = self
                        .units
                        .iter()
                        .position(|u| u.id == uid && u.faction == faction)
                    {
                        let start = self.units[u_idx].pos;
                        let path = self.map.find_path(start, bpos, &self.blocked_grid);
                        let u = &mut self.units[u_idx];
                        u.order = UnitOrder::LootBag(bag_id);
                        u.path = path;
                        issued = true;
                    }
                }
                issued
            }
            PlayerCommand::SetUnitRole {
                unit_ids,
                role,
                preferred_resource,
            } => {
                let mut changed = false;
                for uid in unit_ids {
                    if let Some(u) = self
                        .units
                        .iter_mut()
                        .find(|u| u.id == uid && u.faction == faction)
                    {
                        u.role = role;
                        if preferred_resource.is_some() {
                            u.preferred_resource = preferred_resource;
                        }
                        if role != UnitRole::Roamer {
                            u.order = UnitOrder::None;
                            u.path.clear();
                        }
                        changed = true;
                    }
                }
                changed
            }
            PlayerCommand::PlaceBuilding { kind, pos } => {
                if !self.is_build_valid(faction, kind, pos) {
                    return false;
                }
                if kind == BuildingKind::WorkbenchT2 && self.faction_wb_tier(faction) < 1 {
                    return false;
                }
                let cost = kind.cost();
                let Some(fs) = self.faction_state_mut(faction) else {
                    return false;
                };
                if !fs.resources.subtract(&cost) {
                    return false;
                }
                if kind == BuildingKind::Base {
                    fs.ai_started_tc = true;
                }

                let id = self.alloc_id();
                let hp = kind.base_hp();
                self.buildings.push(Building {
                    id,
                    faction,
                    kind,
                    tier: BuildingTier::Wood,
                    base_stage: BaseStage::Wood2x1,
                    pos,
                    hp,
                    max_hp: hp,
                    attack_cd: 0,
                    decaying: false,
                });
                self.blocked_dirty = true;
                self.push_fx(FxKind::Build, pos, 0, faction.0);

                if faction == PLAYER_FACTION {
                    let msg = match kind {
                        BuildingKind::Base => {
                            "Wood 2x1 Base placed! Gather resources to auto-evolve into a Compound.".to_string()
                        }
                        BuildingKind::WorkbenchT1 => {
                            "Workbench T1 online! Revolvers, Armor & Satchels unlocked.".to_string()
                        }
                        BuildingKind::WorkbenchT2 => {
                            "Workbench T2 online! SAR & AK-47 unlocked!".to_string()
                        }
                        _ => format!("Built {}.", kind.label()),
                    };
                    self.push_event(EventSeverity::Good, msg, Some(pos));
                }
                true
            }
            PlayerCommand::UpgradeBuilding { building_id } => {
                let Some(b_idx) = self
                    .buildings
                    .iter()
                    .position(|b| b.id == building_id && b.faction == faction)
                else {
                    return false;
                };
                let kind = self.buildings[b_idx].kind;
                let pos = self.buildings[b_idx].pos;

                if kind == BuildingKind::Base {
                    let cur_stage = self.buildings[b_idx].base_stage;
                    let Some(next_stage) = cur_stage.next() else {
                        return false;
                    };
                    let Some(cost) = cur_stage.upgrade_cost_to_next() else {
                        return false;
                    };
                    let Some(fs) = self.faction_state_mut(faction) else {
                        return false;
                    };
                    if !fs.resources.subtract(&cost) {
                        return false;
                    }
                    let new_max = next_stage.max_hp();
                    let b = &mut self.buildings[b_idx];
                    b.base_stage = next_stage;
                    b.max_hp = new_max;
                    b.hp = new_max;
                    b.decaying = false;
                    self.push_fx(FxKind::Upgrade, pos, 0, next_stage as u8);
                    if faction == PLAYER_FACTION {
                        self.push_event(
                            EventSeverity::Good,
                            format!("Base evolved to {}!", next_stage.label()),
                            Some(pos),
                        );
                    }
                    true
                } else {
                    if !kind.can_upgrade() {
                        return false;
                    }
                    let tier = self.buildings[b_idx].tier;
                    let Some(next_tier) = tier.next() else {
                        return false;
                    };
                    let Some(cost) = tier.upgrade_cost_to_next() else {
                        return false;
                    };
                    if next_tier == BuildingTier::Metal && self.faction_wb_tier(faction) < 1 {
                        return false;
                    }
                    let Some(fs) = self.faction_state_mut(faction) else {
                        return false;
                    };
                    if !fs.resources.subtract(&cost) {
                        return false;
                    }
                    let new_max = kind.base_hp() * next_tier.hp_multiplier();
                    let b = &mut self.buildings[b_idx];
                    b.tier = next_tier;
                    b.max_hp = new_max;
                    b.hp = new_max;
                    b.decaying = false;
                    self.push_fx(FxKind::Upgrade, pos, 0, next_tier as u8);
                    if faction == PLAYER_FACTION {
                        self.push_event(
                            EventSeverity::Good,
                            format!("Upgraded {} to {}!", kind.label(), next_tier.label()),
                            Some(pos),
                        );
                    }
                    true
                }
            }
            PlayerCommand::RepairBuilding { building_id } => {
                let Some(b_idx) = self
                    .buildings
                    .iter()
                    .position(|b| b.id == building_id && b.faction == faction)
                else {
                    return false;
                };
                let missing = self.buildings[b_idx].max_hp - self.buildings[b_idx].hp;
                if missing < 1.0 {
                    return false;
                }
                let cost = if self.buildings[b_idx].kind == BuildingKind::Base {
                    match self.buildings[b_idx].base_stage {
                        BaseStage::Wood2x1 => ResourceBundle::new(25, 0, 0, 0),
                        BaseStage::Stone2x2 | BaseStage::ShootingFloor => {
                            ResourceBundle::new(0, 35, 0, 0)
                        }
                        BaseStage::ExternalCompound | BaseStage::ArmoredFortress => {
                            ResourceBundle::new(0, 25, 25, 0)
                        }
                    }
                } else {
                    match self.buildings[b_idx].tier {
                        BuildingTier::Wood => ResourceBundle::new(25, 0, 0, 0),
                        BuildingTier::Stone => ResourceBundle::new(0, 25, 0, 0),
                        BuildingTier::Metal => ResourceBundle::new(0, 0, 25, 0),
                    }
                };
                let Some(fs) = self.faction_state_mut(faction) else {
                    return false;
                };
                if !fs.resources.subtract(&cost) {
                    return false;
                }
                let pos = self.buildings[b_idx].pos;
                self.buildings[b_idx].hp = self.buildings[b_idx].max_hp;
                self.buildings[b_idx].decaying = false;
                self.push_fx(FxKind::Build, pos, 0, faction.0);
                true
            }
            PlayerCommand::RecruitSurvivor { near_building_id } => {
                if self.faction_pop(faction) >= self.faction_pop_cap(faction) {
                    return false;
                }
                let anchor = near_building_id
                    .and_then(|bid| {
                        self.buildings
                            .iter()
                            .find(|b| b.id == bid && b.faction == faction)
                            .map(|b| b.pos)
                    })
                    .or_else(|| {
                        self.buildings
                            .iter()
                            .find(|b| b.faction == faction && b.kind == BuildingKind::SleepingBag)
                            .map(|b| b.pos)
                    })
                    .or_else(|| {
                        self.buildings
                            .iter()
                            .find(|b| b.faction == faction && b.kind == BuildingKind::Base)
                            .map(|b| b.pos)
                    });
                let Some(anchor_pos) = anchor else {
                    return false;
                };
                let Some(fs) = self.faction_state_mut(faction) else {
                    return false;
                };
                if !fs.resources.subtract(&RECRUIT_COST) {
                    return false;
                }
                let ang = self.rng.gen_range(0.0..std::f32::consts::TAU);
                let spawn_pos = Vec2::new(
                    (anchor_pos.x + ang.cos() * 4.5).clamp(6.0, WORLD_SIZE - 6.0),
                    (anchor_pos.y + ang.sin() * 4.5).clamp(6.0, WORLD_SIZE - 6.0),
                );
                let role = if faction == PLAYER_FACTION {
                    UnitRole::Gatherer
                } else {
                    UnitRole::Idle
                };
                self.spawn_unit(faction, spawn_pos, WeaponKind::Rock, role);
                self.push_fx(FxKind::Build, spawn_pos, 0, faction.0);
                if faction == PLAYER_FACTION {
                    self.push_event(
                        EventSeverity::Good,
                        "New clan member spawned! Assigned to Gatherer.".into(),
                        Some(spawn_pos),
                    );
                }
                true
            }
            PlayerCommand::CraftWeapon { unit_ids, weapon } => {
                if self.faction_wb_tier(faction) < weapon.required_wb_tier() {
                    return false;
                }
                let cost = weapon.craft_cost();
                let mut crafted_any = false;
                for uid in unit_ids {
                    let Some(u_idx) = self
                        .units
                        .iter()
                        .position(|u| u.id == uid && u.faction == faction)
                    else {
                        continue;
                    };
                    if self.units[u_idx].weapon >= weapon {
                        continue;
                    }
                    let Some(fs) = self.faction_state_mut(faction) else {
                        break;
                    };
                    if !fs.resources.subtract(&cost) {
                        break;
                    }
                    let pos = self.units[u_idx].pos;
                    self.units[u_idx].weapon = weapon;
                    self.push_fx(FxKind::Upgrade, pos, 0, weapon as u8);
                    crafted_any = true;
                }
                if crafted_any && faction == PLAYER_FACTION {
                    self.push_event(
                        EventSeverity::Good,
                        format!("Equipped {}!", weapon.label()),
                        None,
                    );
                }
                crafted_any
            }
            PlayerCommand::CraftArmor { unit_ids } => {
                if self.faction_wb_tier(faction) < 1 {
                    return false;
                }
                let mut crafted_any = false;
                for uid in unit_ids {
                    let Some(u_idx) = self
                        .units
                        .iter()
                        .position(|u| u.id == uid && u.faction == faction)
                    else {
                        continue;
                    };
                    if self.units[u_idx].has_armor {
                        continue;
                    }
                    let Some(fs) = self.faction_state_mut(faction) else {
                        break;
                    };
                    if !fs.resources.subtract(&ARMOR_COST) {
                        break;
                    }
                    let pos = self.units[u_idx].pos;
                    let u = &mut self.units[u_idx];
                    u.has_armor = true;
                    u.max_hp = u.effective_max_hp();
                    u.hp = (u.hp + 75.0).min(u.max_hp);
                    self.push_fx(FxKind::Upgrade, pos, 0, 2);
                    crafted_any = true;
                }
                if crafted_any && faction == PLAYER_FACTION {
                    self.push_event(EventSeverity::Good, "Equipped Road Sign Armor!".into(), None);
                }
                crafted_any
            }
            PlayerCommand::CraftSatchel { unit_ids } => {
                if self.faction_wb_tier(faction) < 1 {
                    return false;
                }
                let mut crafted_any = false;
                for uid in unit_ids {
                    let Some(u_idx) = self
                        .units
                        .iter()
                        .position(|u| u.id == uid && u.faction == faction)
                    else {
                        continue;
                    };
                    if self.units[u_idx].satchels >= 4 {
                        continue;
                    }
                    let Some(fs) = self.faction_state_mut(faction) else {
                        break;
                    };
                    if !fs.resources.subtract(&SATCHEL_COST) {
                        break;
                    }
                    let pos = self.units[u_idx].pos;
                    self.units[u_idx].satchels += 1;
                    self.push_fx(FxKind::Upgrade, pos, 0, 3);
                    crafted_any = true;
                }
                if crafted_any && faction == PLAYER_FACTION {
                    self.push_event(
                        EventSeverity::Good,
                        "Crafted Satchel Charge! Attack enemy bases to breach.".into(),
                        None,
                    );
                }
                crafted_any
            }
            PlayerCommand::ToggleAutoExpand => {
                if let Some(fs) = self.faction_state_mut(faction) {
                    fs.auto_expand = !fs.auto_expand;
                    let on = fs.auto_expand;
                    if faction == PLAYER_FACTION {
                        self.push_event(
                            EventSeverity::Info,
                            if on {
                                "Base Auto-Expand enabled: your bases will evolve automatically."
                                    .into()
                            } else {
                                "Base Auto-Expand paused: click a Base to evolve manually.".into()
                            },
                            None,
                        );
                    }
                    true
                } else {
                    false
                }
            }
        }
    }

    pub fn tick(&mut self) {
        if self.outcome != MatchOutcome::Ongoing {
            return;
        }
        self.tick += 1;
        self.rebuild_blocked_grid();

        systems::ai_clan::step_ai_clans(self);
        systems::roles::step_roles_and_gathering(self);
        systems::movement::step_movement(self);
        systems::combat::step_combat_and_projectiles(self);
        systems::economy::step_economy_and_events(self);
    }

    pub fn time_of_day(&self) -> f32 {
        ((self.tick as f32 / 4800.0) + 0.30) % 1.0
    }

    pub fn drain_render_snapshot(&mut self) -> RenderSnapshot {
        let mut snap = RenderSnapshot {
            units: Vec::with_capacity(self.units.len() * snapshot::UNIT_STRIDE),
            buildings: Vec::with_capacity(self.buildings.len() * snapshot::BUILDING_STRIDE),
            nodes: Vec::with_capacity(self.nodes.len() * snapshot::NODE_STRIDE),
            loot_bags: Vec::with_capacity(self.loot_bags.len() * snapshot::LOOT_STRIDE),
            projectiles: Vec::with_capacity(self.projectiles.len() * snapshot::PROJ_STRIDE),
            territories: Vec::with_capacity(8 * snapshot::TERRITORY_STRIDE),
            fx_events: Vec::with_capacity(self.fx_queue.len() * snapshot::FX_STRIDE),
            time_of_day: self.time_of_day(),
        };

        for u in &self.units {
            let y3d = self.map.elevation_3d(u.pos);
            snap.units.extend_from_slice(&[
                u.id.0 as f32,
                u.faction.0 as f32,
                u.pos.x,
                y3d,
                u.pos.y,
                u.yaw,
                (u.hp / u.max_hp).clamp(0.0, 1.0),
                u.weapon.code(),
                u.role.code(),
                if u.has_armor { 1.0 } else { 0.0 },
                (u.carry.total() as f32 / u.carry_cap.max(1) as f32).clamp(0.0, 1.0),
                u.swing_timer,
            ]);
        }

        for b in &self.buildings {
            let y3d = self.map.elevation_3d(b.pos);
            snap.buildings.extend_from_slice(&[
                b.id.0 as f32,
                b.faction.0 as f32,
                b.kind.code(),
                b.stage_or_tier_code(),
                b.pos.x,
                y3d,
                b.pos.y,
                (b.hp / b.max_hp).clamp(0.0, 1.0),
                if b.decaying { 1.0 } else { 0.0 },
                b.kind.footprint_radius(),
            ]);
            if b.kind == BuildingKind::Base {
                snap.territories.extend_from_slice(&[
                    b.faction.0 as f32,
                    b.pos.x,
                    y3d,
                    b.pos.y,
                    TC_TERRITORY_RADIUS,
                ]);
            }
        }

        for n in &self.nodes {
            if n.amount == 0 {
                continue;
            }
            let y3d = self.map.elevation_3d(n.pos);
            snap.nodes.extend_from_slice(&[
                n.id.0 as f32,
                n.kind.code(),
                n.pos.x,
                y3d,
                n.pos.y,
                n.scale,
                (n.amount as f32 / n.max_amount.max(1) as f32).clamp(0.0, 1.0),
            ]);
        }

        for bag in &self.loot_bags {
            let y3d = self.map.elevation_3d(bag.pos);
            snap.loot_bags.extend_from_slice(&[
                bag.id.0 as f32,
                bag.pos.x,
                y3d,
                bag.pos.y,
                if bag.is_airdrop { 1.0 } else { 0.0 },
                if bag.weapon.is_some() { 1.0 } else { 0.0 },
            ]);
        }

        for p in &self.projectiles {
            let y3d = self.map.elevation_3d(p.pos) + 1.3;
            snap.projectiles.extend_from_slice(&[
                p.id.0 as f32,
                p.kind.code(),
                p.pos.x,
                y3d,
                p.pos.y,
                p.vel.x,
                p.vel.y,
            ]);
        }

        for fx in self.fx_queue.drain(..) {
            let y3d = self.map.elevation_3d(fx.pos);
            snap.fx_events.extend_from_slice(&[
                (fx.kind as u8) as f32,
                fx.pos.x,
                y3d,
                fx.pos.y,
                fx.value as f32,
                fx.color_hint as f32,
            ]);
        }

        snap
    }

    pub fn build_hud_snapshot(
        &self,
        selected_unit_ids: &[EntityId],
        selected_building_id: Option<EntityId>,
    ) -> HudSnapshot {
        let pf = self.faction_state(PLAYER_FACTION).unwrap();
        let (up_wood, up_stone, _up_metal) = systems::economy::compute_upkeep(self, PLAYER_FACTION);

        let player_bases: Vec<&Building> = self
            .buildings
            .iter()
            .filter(|b| b.faction == PLAYER_FACTION && b.kind == BuildingKind::Base)
            .collect();
        let player_tc_count = player_bases.len();
        let main_base = player_bases
            .iter()
            .max_by_key(|b| b.base_stage)
            .copied();

        let player_tc_pos = main_base.map(|b| b.pos).or_else(|| {
            self.units
                .iter()
                .find(|u| u.faction == PLAYER_FACTION)
                .map(|u| u.pos)
        });

        let player_main_base_stage = main_base.map(|b| b.base_stage.short_label().to_string());
        let (player_next_base_label, player_next_base_cost) = main_base
            .and_then(|b| b.next_upgrade_info())
            .map(|(lbl, cost)| (Some(lbl.to_string()), Some(cost)))
            .unwrap_or((None, None));

        let to_summary = |u: &Unit| -> UnitSummary {
            let status_label = match &u.order {
                UnitOrder::Gather(_) => "Gathering".to_string(),
                UnitOrder::ReturnToTc => "Hauling to Base".to_string(),
                UnitOrder::AttackEntity(_) => "Defending / Combat".to_string(),
                UnitOrder::AttackMove(_) => "Attack-Moving".to_string(),
                UnitOrder::MoveTo(_) => "Moving".to_string(),
                UnitOrder::LootBag(_) => "Looting".to_string(),
                UnitOrder::None => format!("{}", u.role.label()),
            };
            UnitSummary {
                id: u.id,
                name: u.name.clone(),
                pos: u.pos,
                hp: u.hp,
                max_hp: u.max_hp,
                weapon: u.weapon,
                has_armor: u.has_armor,
                satchels: u.satchels,
                role: u.role,
                carry_total: u.carry.total(),
                carry_cap: u.carry_cap,
                status_label,
            }
        };

        let clan_roster: Vec<UnitSummary> = self
            .units
            .iter()
            .filter(|u| u.faction == PLAYER_FACTION)
            .map(to_summary)
            .collect();

        let selected_units: Vec<UnitSummary> = self
            .units
            .iter()
            .filter(|u| u.faction == PLAYER_FACTION && selected_unit_ids.contains(&u.id))
            .map(to_summary)
            .collect();

        let selected_building = selected_building_id.and_then(|bid| {
            self.buildings.iter().find(|b| b.id == bid).map(|b| {
                let next_info = if b.faction == PLAYER_FACTION {
                    b.next_upgrade_info()
                } else {
                    None
                };
                BuildingSummary {
                    id: b.id,
                    faction: b.faction,
                    kind: b.kind,
                    tier: b.tier,
                    base_stage: b.base_stage,
                    tier_label: b.display_tier_label().to_string(),
                    pos: b.pos,
                    hp: b.hp,
                    max_hp: b.max_hp,
                    decaying: b.decaying,
                    can_upgrade: next_info.is_some(),
                    next_upgrade_label: next_info.map(|(l, _)| l.to_string()),
                    next_tier_cost: next_info.map(|(_, c)| c),
                }
            })
        });

        let factions = self
            .factions
            .iter()
            .map(|f| {
                let f_bases: Vec<&Building> = self
                    .buildings
                    .iter()
                    .filter(|b| b.faction == f.id && b.kind == BuildingKind::Base)
                    .collect();
                FactionHudInfo {
                    id: f.id,
                    name: f.name.clone(),
                    tc_count: f_bases.len(),
                    max_base_stage: f_bases.iter().map(|b| b.base_stage).max(),
                    unit_count: self.units.iter().filter(|u| u.faction == f.id).count(),
                    kills: f.kills,
                    buildings_razed: f.buildings_razed,
                    eliminated: f.eliminated,
                }
            })
            .collect();

        let inv_world = 1.0 / WORLD_SIZE;
        let minimap_units = self
            .units
            .iter()
            .map(|u| (u.pos.x * inv_world, u.pos.y * inv_world, u.faction.0))
            .collect();
        let minimap_buildings = self
            .buildings
            .iter()
            .map(|b| {
                (
                    b.pos.x * inv_world,
                    b.pos.y * inv_world,
                    b.faction.0,
                    b.kind == BuildingKind::Base,
                )
            })
            .collect();
        let minimap_territories = self
            .buildings
            .iter()
            .filter(|b| b.kind == BuildingKind::Base)
            .map(|b| {
                (
                    b.pos.x * inv_world,
                    b.pos.y * inv_world,
                    TC_TERRITORY_RADIUS * inv_world,
                    b.faction.0,
                )
            })
            .collect();
        let minimap_pings = self
            .pings
            .iter()
            .map(|p| {
                (
                    p.pos.x * inv_world,
                    p.pos.y * inv_world,
                    p.kind as u8,
                    (p.ttl_ticks as f32 / 80.0).clamp(0.0, 1.0),
                )
            })
            .collect();
        let minimap_airdrops = self
            .loot_bags
            .iter()
            .filter(|b| b.is_airdrop)
            .map(|b| (b.pos.x * inv_world, b.pos.y * inv_world))
            .collect();

        let next_airdrop_secs = if self.next_airdrop_tick > self.tick {
            ((self.next_airdrop_tick - self.tick) / 20) as u32
        } else {
            0
        };

        let events = self
            .events
            .iter()
            .rev()
            .take(8)
            .cloned()
            .collect::<Vec<_>>();

        HudSnapshot {
            tick: self.tick,
            match_seconds: (self.tick / 20) as u32,
            time_of_day: self.time_of_day(),
            next_airdrop_secs,
            outcome: self.outcome,
            player_resources: pf.resources,
            player_pop: self.faction_pop(PLAYER_FACTION),
            player_pop_cap: self.faction_pop_cap(PLAYER_FACTION),
            player_upkeep_wood: up_wood,
            player_upkeep_stone: up_stone,
            player_upkeep_ok: pf.upkeep_ok,
            player_wb_tier: self.faction_wb_tier(PLAYER_FACTION),
            player_tc_count,
            player_tc_pos,
            player_auto_expand: pf.auto_expand,
            player_main_base_stage,
            player_next_base_label,
            player_next_base_cost,
            clan_roster,
            selected_units,
            selected_building,
            factions,
            events,
            minimap_units,
            minimap_buildings,
            minimap_territories,
            minimap_pings,
            minimap_airdrops,
        }
    }

    pub fn state_hash(&self) -> u64 {
        let mut h = DefaultHasher::new();
        self.tick.hash(&mut h);
        self.units.len().hash(&mut h);
        for u in &self.units {
            u.id.0.hash(&mut h);
            u.faction.0.hash(&mut h);
            (u.pos.x.to_bits()).hash(&mut h);
            (u.pos.y.to_bits()).hash(&mut h);
            (u.hp.to_bits()).hash(&mut h);
            (u.weapon as u8).hash(&mut h);
        }
        self.buildings.len().hash(&mut h);
        for b in &self.buildings {
            b.id.0.hash(&mut h);
            b.faction.0.hash(&mut h);
            (b.base_stage as u8).hash(&mut h);
            (b.hp.to_bits()).hash(&mut h);
        }
        for f in &self.factions {
            f.resources.wood.hash(&mut h);
            f.resources.stone.hash(&mut h);
            f.resources.metal.hash(&mut h);
            f.resources.scrap.hash(&mut h);
        }
        h.finish()
    }
}
