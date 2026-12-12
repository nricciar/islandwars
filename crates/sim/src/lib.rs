pub mod commands;
pub mod map;
pub mod snapshot;
pub mod systems;
pub mod types;

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use rand::seq::SliceRandom;
use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;

use crate::commands::PlayerCommand;
use crate::map::{IslandMap, MAP_GRID, WORLD_SIZE};
use crate::snapshot::{
    BuildingSummary, FactionHudInfo, HudSnapshot, RenderSnapshot, RespawningMember, UnitSummary,
};
use crate::types::*;

const UNIT_NAMES: &[&str] = &[
    "Vex", "Koda", "Rusk", "Mina", "Tark", "Bram", "Sera", "Juno", "Dax", "Kira", "Orin", "Nyx",
    "Cade", "Zara", "Flint", "Echo", "Rook", "Vane", "Skye", "Grit", "Bolt", "Ash", "Pike", "Wren",
];

pub const FOG_GRID: usize = 64;

pub struct SimWorld {
    pub seed: u64,
    pub mutator: WipeMutator,
    pub difficulty: Difficulty,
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
    pub rad_zones: Vec<RadiationZone>,
    pub pings: Vec<SoundPing>,
    pub fx_queue: Vec<FxEvent>,
    pub events: Vec<GameEvent>,
    pub blocked_grid: Vec<bool>,
    pub blocked_dirty: bool,
    pub fog: Vec<u8>,
    pub wipe_climax_announced: bool,
    pub next_airdrop_tick: u64,
    pub next_heli_tick: u64,
    pub next_chaos_tick: u64,
    pub next_oil_rig_tick: u64,
    pub outcome: MatchOutcome,
}

impl SimWorld {
    pub fn new(seed: u64) -> Self {
        let mut rng = ChaCha8Rng::seed_from_u64(seed);
        let all = WipeMutator::all();
        let mutator = all[rng.gen_range(0..all.len())];
        Self::new_configured(seed, mutator, Difficulty::Normal)
    }

    pub fn new_with_mutator(seed: u64, mutator: WipeMutator) -> Self {
        Self::new_configured(seed, mutator, Difficulty::Normal)
    }

    pub fn new_configured(seed: u64, mutator: WipeMutator, difficulty: Difficulty) -> Self {
        let mut rng = ChaCha8Rng::seed_from_u64(seed);
        let (map, nodes, next_id) = IslandMap::generate(&mut rng, mutator);

        let start_res = if mutator == WipeMutator::RichIsland {
            ResourceBundle::new(190, 120, 60, 25)
        } else if mutator == WipeMutator::SkyWarfare {
            ResourceBundle::new(160, 80, 70, 20)
        } else {
            ResourceBundle::new(140, 50, 0, 0)
        };

        // Pick 3 of 4 distinct AI clan archetypes for replayability!
        let mut rival_pool = vec![
            (
                RED_RAIDERS_FACTION,
                "Red Raiders",
                AiPersonality::AggressiveRaider,
                1300_u32,
            ),
            (
                IRON_SYNDICATE_FACTION,
                "Iron Syndicate",
                AiPersonality::FortressBuilder,
                1900_u32,
            ),
            (
                SKY_PIRATES_FACTION,
                "Sky Pirates",
                AiPersonality::SkyPirate,
                1600_u32,
            ),
            (
                GRUB_SWARM_FACTION,
                "Grub Swarm",
                AiPersonality::GrubSwarm,
                1050_u32,
            ),
        ];
        rival_pool.shuffle(&mut rng);
        rival_pool.truncate(3);

        let mut factions = vec![FactionState {
            id: PLAYER_FACTION,
            name: "Your Clan".to_string(),
            resources: start_res,
            personality: None,
            auto_expand: true,
            // Early-game smart default: Auto-Gatherers prioritize Wood & Stone until Metal/Scrap are toggled ON!
            gather_priorities: [true, true, false, false],
            perks: Vec::new(),
            pending_perk_choices: Vec::new(),
            perk_xp: 0,
            next_perk_xp: 120,
            kills: 0,
            deaths: 0,
            buildings_razed: 0,
            eliminated: false,
            upkeep_ok: true,
            respawn_timer: 0,
            fallen_kits: Vec::new(),
            tc_alert_cd: 0,
            ai_raid_timer: 0,
            ai_fob_built: false,
            ai_started_tc: false,
        }];

        for (fid, name, pers, raid_t) in rival_pool {
            let brutal_bonus = if difficulty == Difficulty::Brutal {
                60
            } else {
                0
            };
            factions.push(FactionState {
                id: fid,
                name: name.to_string(),
                resources: ResourceBundle::new(
                    start_res.wood + 20 + brutal_bonus,
                    start_res.stone + 20 + brutal_bonus,
                    start_res.metal + brutal_bonus / 2,
                    start_res.scrap,
                ),
                personality: Some(pers),
                auto_expand: true,
                gather_priorities: [true, true, true, true],
                perks: Vec::new(),
                pending_perk_choices: Vec::new(),
                perk_xp: 0,
                next_perk_xp: 9999,
                kills: 0,
                deaths: 0,
                buildings_razed: 0,
                eliminated: false,
                upkeep_ok: true,
                respawn_timer: 0,
                fallen_kits: Vec::new(),
                tc_alert_cd: 0,
                ai_raid_timer: ((raid_t as f32) * difficulty.ai_raid_cd_mult()) as u32,
                ai_fob_built: false,
                ai_started_tc: false,
            });
        }

        let chaos_div = mutator.chaos_speed_mult();
        let mut world = Self {
            seed,
            mutator,
            difficulty,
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
            rad_zones: Vec::new(),
            pings: Vec::new(),
            fx_queue: Vec::new(),
            events: Vec::new(),
            blocked_grid: vec![false; MAP_GRID * MAP_GRID],
            blocked_dirty: true,
            fog: vec![0_u8; FOG_GRID * FOG_GRID],
            wipe_climax_announced: false,
            next_airdrop_tick: (1000.0 / chaos_div) as u64,
            next_heli_tick: (2100.0 / chaos_div) as u64,
            next_chaos_tick: (850.0 / chaos_div) as u64,
            next_oil_rig_tick: (1400.0 / chaos_div) as u64,
            outcome: MatchOutcome::Ongoing,
        };

        // Spawn starter solo survivor for Player and each of the 3 chosen rival clans
        let spawns = world.map.spawn_points.clone();
        let f_ids: Vec<FactionId> = world.factions.iter().map(|f| f.id).collect();
        for (i, fid) in f_ids.into_iter().enumerate() {
            let sp = spawns[i % spawns.len()];
            world.spawn_unit(fid, sp, WeaponKind::Rock, UnitRole::Idle);
        }

        // Spawn Bradley APC patrolling Launch Site!
        if let Some(launch_pos) = world.map.monument_pos(MonumentKind::LaunchSite) {
            let bpos = Vec2::new(launch_pos.x + 8.0, launch_pos.y);
            world.spawn_unit_of_kind(
                BOSS_FACTION,
                UnitKind::BradleyApc,
                bpos,
                WeaponKind::AssaultRifle,
                UnitRole::Roamer,
                Some("Bradley APC".into()),
                None,
            );
        }

        // Spawn territorial Grizzly Bears in wild forests/highlands
        let bear_count = if mutator == WipeMutator::BloodMoon {
            5
        } else {
            3
        };
        let mut spawned_bears = 0;
        for _ in 0..80 {
            if spawned_bears >= bear_count {
                break;
            }
            let p = Vec2::new(
                world.rng.gen_range(35.0..(WORLD_SIZE - 35.0)),
                world.rng.gen_range(35.0..(WORLD_SIZE - 35.0)),
            );
            if world.map.is_walkable_world(p)
                && spawns.iter().all(|sp| sp.dist(p) > 38.0)
                && world.map.monuments.iter().all(|m| m.pos.dist(p) > 16.0)
            {
                world.spawn_unit_of_kind(
                    WILDLIFE_FACTION,
                    UnitKind::Bear,
                    p,
                    WeaponKind::Rock,
                    UnitRole::Roamer,
                    Some("Grizzly Bear".into()),
                    None,
                );
                spawned_bears += 1;
            }
        }

        let rival_names: Vec<String> = world
            .factions
            .iter()
            .filter(|f| f.id != PLAYER_FACTION)
            .map(|f| f.name.clone())
            .collect();
        world.push_event(
            EventSeverity::Info,
            format!(
                "WIPE: {} [{}]! Rivals: {}. Drop a Base (B) & scout the fog!",
                mutator.label(),
                difficulty.label(),
                rival_names.join(", ")
            ),
            Some(spawns[0]),
        );

        world.update_fog();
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
        self.spawn_unit_of_kind(faction, UnitKind::Survivor, pos, weapon, role, None, None)
    }

    pub fn spawn_unit_of_kind(
        &mut self,
        faction: FactionId,
        kind: UnitKind,
        pos: Vec2,
        weapon: WeaponKind,
        role: UnitRole,
        custom_name: Option<String>,
        ttl_ticks: Option<u32>,
    ) -> EntityId {
        let id = self.alloc_id();
        let name = custom_name.unwrap_or_else(|| {
            if kind == UnitKind::Survivor {
                UNIT_NAMES[(id.0 as usize) % UNIT_NAMES.len()].to_string()
            } else {
                kind.label().to_string()
            }
        });

        let has_ace = self.faction_has_perk(faction, ClanPerk::AcePilots);
        let has_jack = self.faction_has_perk(faction, ClanPerk::JackhammerEconomy);
        let has_counter = self.faction_has_perk(faction, ClanPerk::CounterRaider);

        let mut hp = kind.base_hp();
        let mut spd = kind.base_speed();
        if kind.is_vehicle() && has_ace {
            hp *= 1.4;
            spd *= 1.35;
        }
        if kind == UnitKind::Survivor && has_counter {
            spd *= 1.25;
        }
        let carry_cap = if kind == UnitKind::Survivor {
            if has_jack { 80 } else { 50 }
        } else {
            100
        };

        let unit = Unit {
            id,
            faction,
            kind,
            name,
            pos,
            yaw: self.rng.gen_range(0.0..std::f32::consts::TAU),
            hp,
            max_hp: hp,
            weapon,
            has_armor: false,
            satchels: 0,
            role,
            preferred_resource: None,
            order: UnitOrder::None,
            attack_move_dest: None,
            path: Vec::new(),
            carry: ResourceBundle::ZERO,
            carry_cap,
            attack_cd: 0,
            gather_cd: 0,
            repath_cd: 0,
            recent_hit_cd: 0,
            last_hit_by: None,
            swing_timer: 0.0,
            move_speed: spd,
            ttl_ticks,
        };
        self.units.push(unit);
        id
    }

    pub fn is_night(&self) -> bool {
        let tod = self.time_of_day();
        tod < 0.22 || tod >= 0.82
    }

    pub fn is_wipe_climax(&self) -> bool {
        self.tick >= 10800
    }

    pub fn fog_at(&self, p: Vec2) -> u8 {
        let cell = WORLD_SIZE / (FOG_GRID as f32);
        let gx = ((p.x / cell).floor() as isize).clamp(0, (FOG_GRID - 1) as isize) as usize;
        let gz = ((p.y / cell).floor() as isize).clamp(0, (FOG_GRID - 1) as isize) as usize;
        self.fog[gz * FOG_GRID + gx]
    }

    pub fn update_fog(&mut self) {
        // Demote currently-visible cells to explored (1)
        for v in &mut self.fog {
            if *v == 2 {
                *v = 1;
            }
        }
        let cell = WORLD_SIZE / (FOG_GRID as f32);
        let mut sources: Vec<(Vec2, f32)> = Vec::new();
        for u in &self.units {
            if u.faction == PLAYER_FACTION {
                let r = match u.kind {
                    UnitKind::Minicopter | UnitKind::HotAirBalloon => 42.0,
                    UnitKind::Gunboat | UnitKind::ArmoredCar => 30.0,
                    _ => 26.0,
                };
                sources.push((u.pos, r));
            }
        }
        for b in &self.buildings {
            if b.faction == PLAYER_FACTION {
                let r = match b.kind {
                    BuildingKind::Base => 32.0,
                    BuildingKind::WatchTower => 28.0,
                    _ => 18.0,
                };
                sources.push((b.pos, r));
            }
        }

        for (pos, rad) in sources {
            let r_cells = (rad / cell).ceil() as isize;
            let cx = (pos.x / cell).floor() as isize;
            let cz = (pos.y / cell).floor() as isize;
            let r2 = rad * rad;
            for dz in -r_cells..=r_cells {
                let nz = cz + dz;
                if nz < 0 || nz >= FOG_GRID as isize {
                    continue;
                }
                for dx in -r_cells..=r_cells {
                    let nx = cx + dx;
                    if nx < 0 || nx >= FOG_GRID as isize {
                        continue;
                    }
                    let wx = (nx as f32 + 0.5) * cell;
                    let wz = (nz as f32 + 0.5) * cell;
                    if Vec2::new(wx, wz).dist_sq(pos) <= r2 {
                        self.fog[nz as usize * FOG_GRID + nx as usize] = 2;
                    }
                }
            }
        }
    }

    /// True if survivor is inside a friendly Base/Workbench zone OR next to a friendly Armored Car (mobile resupply!).
    pub fn unit_near_craft_station(&self, faction: FactionId, pos: Vec2) -> bool {
        let near_base = self.buildings.iter().any(|b| {
            b.faction == faction
                && b.is_complete()
                && matches!(
                    b.kind,
                    BuildingKind::Base | BuildingKind::WorkbenchT1 | BuildingKind::WorkbenchT2
                )
                && b.pos.dist(pos) <= TC_TERRITORY_RADIUS + 4.0
        });
        if near_base {
            return true;
        }
        self.units.iter().any(|u| {
            u.faction == faction && u.kind == UnitKind::ArmoredCar && u.pos.dist(pos) <= 13.0
        })
    }

    pub fn faction_has_perk(&self, faction: FactionId, perk: ClanPerk) -> bool {
        self.faction_state(faction)
            .map(|f| f.has_perk(perk))
            .unwrap_or(false)
    }

    pub fn grant_xp(&mut self, faction: FactionId, xp: u32) {
        if faction != PLAYER_FACTION {
            return;
        }
        let should_roll = if let Some(pf) = self.faction_state_mut(PLAYER_FACTION) {
            pf.perk_xp += xp;
            pf.perk_xp >= pf.next_perk_xp
                && pf.pending_perk_choices.is_empty()
                && pf.perks.len() < ClanPerk::all().len()
        } else {
            false
        };

        if should_roll {
            let owned = self.faction_state(PLAYER_FACTION).unwrap().perks.clone();
            let mut avail: Vec<ClanPerk> = ClanPerk::all()
                .iter()
                .copied()
                .filter(|p| !owned.contains(p))
                .collect();
            avail.shuffle(&mut self.rng);
            avail.truncate(3);

            if !avail.is_empty() {
                if let Some(pf) = self.faction_state_mut(PLAYER_FACTION) {
                    pf.pending_perk_choices = avail;
                }
                let fx_pos = self
                    .nearest_friendly_base(PLAYER_FACTION, self.map.monument_center)
                    .map(|(_, p)| p)
                    .unwrap_or(self.map.monument_center);
                self.push_fx(FxKind::PerkUnlock, fx_pos, 0, 0);
                self.push_event(
                    EventSeverity::Good,
                    "CLAN DOCTRINE READY! Choose 1 of 3 powerful perks!".into(),
                    None,
                );
            }
        }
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
            .filter(|b| {
                b.faction == faction && b.kind == BuildingKind::SleepingBag && b.is_complete()
            })
            .count();
        let base_bonus: usize = self
            .buildings
            .iter()
            .filter(|b| b.faction == faction && b.kind == BuildingKind::Base && b.is_complete())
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

    pub fn nearest_friendly_base(
        &self,
        faction: FactionId,
        from: Vec2,
    ) -> Option<(EntityId, Vec2)> {
        self.buildings
            .iter()
            .filter(|b| b.faction == faction && b.kind == BuildingKind::Base && b.is_complete())
            .min_by(|a, b| {
                a.pos
                    .dist_sq(from)
                    .partial_cmp(&b.pos.dist_sq(from))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .map(|b| (b.id, b.pos))
    }

    /// Instantly finishes any under-construction buildings (helper for focused unit tests).
    pub fn complete_all_buildings(&mut self) {
        for b in &mut self.buildings {
            if !b.is_complete() {
                b.build_progress = 1.0;
                b.hp = b.max_hp;
            }
        }
        for u in &mut self.units {
            if matches!(u.order, UnitOrder::Build(_)) {
                u.order = UnitOrder::None;
                u.path.clear();
            }
        }
    }

    /// Alerts & aggros nearby hostile NPCs / rival fighters onto a newly placed or hammered Base!
    pub fn aggro_nearby_hostiles_to_construction(
        &mut self,
        builder_faction: FactionId,
        site_id: EntityId,
        site_pos: Vec2,
    ) {
        self.push_ping(site_pos, PingKind::UnderAttack, builder_faction, 75);
        let aggro_radius = 34.0;
        let hostiles: Vec<usize> = self
            .units
            .iter()
            .enumerate()
            .filter(|(_, u)| {
                if u.hp <= 0.0 || u.faction == builder_faction || u.kind.is_boss() {
                    return false;
                }
                let r = if u.kind == UnitKind::Bear {
                    18.0
                } else {
                    aggro_radius
                };
                if u.pos.dist(site_pos) > r {
                    return false;
                }
                // Don't pull Gatherers or units already fighting something closer
                if u.role == UnitRole::Gatherer && !u.faction.is_npc_hazard() {
                    return false;
                }
                matches!(
                    u.order,
                    UnitOrder::None | UnitOrder::MoveTo(_) | UnitOrder::AttackMove(_)
                )
            })
            .map(|(idx, _)| idx)
            .collect();

        for idx in hostiles {
            let start = self.units[idx].pos;
            let domain = self.units[idx].kind.domain();
            let ukind = self.units[idx].kind;
            // Bears attack the nearby builder survivor (since Bears don't chew buildings);
            // armed NPCs / rivals rush either the builder or the fragile construction site!
            let target_id = if ukind == UnitKind::Bear {
                self.units
                    .iter()
                    .filter(|u| {
                        u.faction == builder_faction
                            && u.kind == UnitKind::Survivor
                            && u.pos.dist(site_pos) <= 18.0
                    })
                    .min_by(|a, b| {
                        a.pos
                            .dist_sq(start)
                            .partial_cmp(&b.pos.dist_sq(start))
                            .unwrap_or(std::cmp::Ordering::Equal)
                    })
                    .map(|u| u.id)
            } else {
                Some(site_id)
            };
            if let Some(tid) = target_id {
                let tpos = self
                    .units
                    .iter()
                    .find(|u| u.id == tid)
                    .map(|u| u.pos)
                    .unwrap_or(site_pos);
                let path = self
                    .map
                    .find_path_domain(start, tpos, &self.blocked_grid, domain);
                self.units[idx].order = UnitOrder::AttackEntity(tid);
                self.units[idx].path = path;
                self.units[idx].repath_cd = 15;
            }
        }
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
                        if nx >= 0
                            && nz >= 0
                            && (nx as usize) < MAP_GRID
                            && (nz as usize) < MAP_GRID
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
            // Requires at least one living friendly Survivor nearby to walk over and build the Base!
            let has_nearby_builder = self.units.iter().any(|u| {
                u.faction == faction
                    && u.kind == UnitKind::Survivor
                    && u.hp > 0.0
                    && u.pos.dist(pos) <= BASE_BUILD_PROXIMITY
            });
            if !has_nearby_builder {
                return false;
            }
        } else {
            let in_friendly_base = self.buildings.iter().any(|b| {
                b.faction == faction
                    && b.kind == BuildingKind::Base
                    && b.is_complete()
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
                        let ring = 1.8 + ((idx / 6) as f32) * 2.0;
                        Vec2::new(angle.cos() * ring, angle.sin() * ring)
                    } else {
                        Vec2::ZERO
                    };
                    let dest = Vec2::new(
                        (target.x + offset.x).clamp(6.0, WORLD_SIZE - 6.0),
                        (target.y + offset.y).clamp(6.0, WORLD_SIZE - 6.0),
                    );
                    if let Some(u_idx) = self
                        .units
                        .iter()
                        .position(|u| u.id == uid && u.faction == faction)
                    {
                        let start = self.units[u_idx].pos;
                        let domain = self.units[u_idx].kind.domain();
                        let path =
                            self.map
                                .find_path_domain(start, dest, &self.blocked_grid, domain);
                        let u = &mut self.units[u_idx];
                        if attack_move {
                            u.order = UnitOrder::AttackMove(dest);
                            u.attack_move_dest = Some(dest);
                        } else {
                            u.order = UnitOrder::MoveTo(dest);
                            u.attack_move_dest = None;
                        }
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
                    if let Some(u_idx) = self.units.iter().position(|u| {
                        u.id == uid && u.faction == faction && u.kind == UnitKind::Survivor
                    }) {
                        let start = self.units[u_idx].pos;
                        let path = self.map.find_path(start, npos, &self.blocked_grid);
                        let u = &mut self.units[u_idx];
                        u.role = UnitRole::Gatherer;
                        u.preferred_resource = Some(nkind);
                        u.order = UnitOrder::Gather(node_id);
                        u.attack_move_dest = None;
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
                        let domain = self.units[u_idx].kind.domain();
                        let path =
                            self.map
                                .find_path_domain(start, tpos, &self.blocked_grid, domain);
                        let u = &mut self.units[u_idx];
                        u.order = UnitOrder::AttackEntity(target_id);
                        u.attack_move_dest = None;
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
                        let domain = self.units[u_idx].kind.domain();
                        let path =
                            self.map
                                .find_path_domain(start, bpos, &self.blocked_grid, domain);
                        let u = &mut self.units[u_idx];
                        u.order = UnitOrder::LootBag(bag_id);
                        u.attack_move_dest = None;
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
                    if let Some(u) = self.units.iter_mut().find(|u| {
                        u.id == uid && u.faction == faction && u.kind == UnitKind::Survivor
                    }) {
                        u.role = role;
                        if role == UnitRole::Gatherer {
                            u.preferred_resource = preferred_resource;
                            u.repath_cd = 0;
                        } else if preferred_resource.is_some() {
                            u.preferred_resource = preferred_resource;
                        }
                        if role != UnitRole::Roamer {
                            u.order = UnitOrder::None;
                            u.attack_move_dest = None;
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
                if matches!(kind, BuildingKind::SamSite | BuildingKind::AutoTurret)
                    && self.faction_wb_tier(faction) < 1
                {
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
                let max_hp = kind.base_hp();
                let is_base = kind == BuildingKind::Base;
                let init_progress = if is_base { 0.0 } else { 1.0 };
                let init_hp = if is_base {
                    (max_hp * 0.15).max(50.0)
                } else {
                    max_hp
                };
                self.buildings.push(Building {
                    id,
                    faction,
                    kind,
                    tier: BuildingTier::Wood,
                    base_stage: BaseStage::Wood2x1,
                    pos,
                    hp: init_hp,
                    max_hp,
                    attack_cd: 0,
                    respawn_cd: 0,
                    raid_block_ticks: 0,
                    build_progress: init_progress,
                    decaying: false,
                });
                self.blocked_dirty = true;
                self.push_fx(FxKind::Build, pos, 0, faction.0);

                if is_base {
                    // Dispatch nearest friendly survivor within range to actually hammer the Base up!
                    if let Some(b_idx) = self
                        .units
                        .iter()
                        .enumerate()
                        .filter(|(_, u)| {
                            u.faction == faction
                                && u.kind == UnitKind::Survivor
                                && u.hp > 0.0
                                && u.pos.dist(pos) <= BASE_BUILD_PROXIMITY
                        })
                        .min_by(|(_, a), (_, b)| {
                            a.pos
                                .dist_sq(pos)
                                .partial_cmp(&b.pos.dist_sq(pos))
                                .unwrap_or(std::cmp::Ordering::Equal)
                        })
                        .map(|(idx, _)| idx)
                    {
                        let start = self.units[b_idx].pos;
                        let path = self.map.find_path(start, pos, &self.blocked_grid);
                        self.units[b_idx].order = UnitOrder::Build(id);
                        self.units[b_idx].attack_move_dest = None;
                        self.units[b_idx].path = path;
                        self.units[b_idx].repath_cd = 15;
                    }
                    // Placing a Base foundation makes noise and aggros nearby hostile NPCs!
                    self.aggro_nearby_hostiles_to_construction(faction, id, pos);
                }

                if faction == PLAYER_FACTION {
                    let msg = match kind {
                        BuildingKind::Base => {
                            "Base foundation laid! Survivor is building (watch for aggroed hostiles!)."
                                .to_string()
                        }
                        BuildingKind::WorkbenchT1 => {
                            "Workbench T1 online! Guns, Boats, Cars, Balloons & SAM Sites unlocked!"
                                .to_string()
                        }
                        BuildingKind::WorkbenchT2 => {
                            "Workbench T2 online! SAR, AK-47 & Minicopters unlocked!".to_string()
                        }
                        BuildingKind::SamSite => {
                            "SAM Site armed! Ready to shoot down enemy aircraft & Patrol Heli!"
                                .to_string()
                        }
                        BuildingKind::AutoTurret => {
                            "Auto-Turret armed! Rapid-fire ground defense perimeter online."
                                .to_string()
                        }
                        _ => format!("Built {}.", kind.label()),
                    };
                    self.push_event(EventSeverity::Good, msg, Some(pos));
                    if !is_base {
                        self.grant_xp(PLAYER_FACTION, 20);
                    }
                }
                true
            }
            PlayerCommand::BuildStructure {
                unit_ids,
                building_id,
            } => {
                let Some(bpos) = self
                    .buildings
                    .iter()
                    .find(|b| b.id == building_id && b.faction == faction && !b.is_complete())
                    .map(|b| b.pos)
                else {
                    return false;
                };
                let mut issued = false;
                for uid in unit_ids {
                    if let Some(u_idx) = self.units.iter().position(|u| {
                        u.id == uid && u.faction == faction && u.kind == UnitKind::Survivor
                    }) {
                        let start = self.units[u_idx].pos;
                        let path = self.map.find_path(start, bpos, &self.blocked_grid);
                        let u = &mut self.units[u_idx];
                        u.order = UnitOrder::Build(building_id);
                        u.attack_move_dest = None;
                        u.path = path;
                        u.repath_cd = 15;
                        issued = true;
                    }
                }
                issued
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
                if self.buildings[b_idx].raid_block_ticks > 0
                    || !self.buildings[b_idx].is_complete()
                {
                    return false;
                }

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
                    let delta = (new_max - b.max_hp).max(0.0);
                    b.base_stage = next_stage;
                    b.max_hp = new_max;
                    b.hp = (b.hp + delta).min(new_max);
                    b.decaying = false;
                    self.push_fx(FxKind::Upgrade, pos, 0, next_stage as u8);
                    if faction == PLAYER_FACTION {
                        self.push_event(
                            EventSeverity::Good,
                            format!("Base evolved to {}!", next_stage.label()),
                            Some(pos),
                        );
                        self.grant_xp(PLAYER_FACTION, 45);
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
                // RAID BLOCK: cannot repair a building for 10s after taking combat damage!
                if self.buildings[b_idx].raid_block_ticks > 0 {
                    if faction == PLAYER_FACTION {
                        let secs = (self.buildings[b_idx].raid_block_ticks as u32 + 19) / 20;
                        self.push_event(
                            EventSeverity::Warn,
                            format!("Raid Blocked! Cannot repair for {}s.", secs),
                            Some(self.buildings[b_idx].pos),
                        );
                    }
                    return false;
                }
                let missing = self.buildings[b_idx].max_hp - self.buildings[b_idx].hp;
                if missing < 1.0 || !self.buildings[b_idx].is_complete() {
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
                // Chunk repair (+260 HP per repair action) instead of instant full-heal exploit!
                self.buildings[b_idx].hp =
                    (self.buildings[b_idx].hp + 260.0).min(self.buildings[b_idx].max_hp);
                self.buildings[b_idx].decaying = false;
                self.push_fx(FxKind::Build, pos, 0, faction.0);
                true
            }
            PlayerCommand::RecruitSurvivor { near_building_id } => {
                let queued = self
                    .faction_state(faction)
                    .map(|f| f.fallen_kits.len())
                    .unwrap_or(0);
                if self.faction_pop(faction) + queued >= self.faction_pop_cap(faction) {
                    return false;
                }
                let anchor = near_building_id
                    .and_then(|bid| {
                        self.buildings
                            .iter()
                            .find(|b| b.id == bid && b.faction == faction && b.is_complete())
                            .map(|b| b.pos)
                    })
                    .or_else(|| {
                        self.buildings
                            .iter()
                            .find(|b| {
                                b.faction == faction
                                    && b.kind == BuildingKind::SleepingBag
                                    && b.is_complete()
                            })
                            .map(|b| b.pos)
                    })
                    .or_else(|| {
                        self.buildings
                            .iter()
                            .find(|b| {
                                b.faction == faction
                                    && b.kind == BuildingKind::Base
                                    && b.is_complete()
                            })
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
            PlayerCommand::BuildVehicle { kind } => {
                if !kind.is_vehicle() {
                    return false;
                }
                if self.faction_pop(faction) >= self.faction_pop_cap(faction) {
                    return false;
                }
                if self.faction_wb_tier(faction) < kind.required_wb_tier() {
                    return false;
                }
                let Some((_, base_pos)) =
                    self.nearest_friendly_base(faction, self.map.monument_center)
                else {
                    return false;
                };
                let cost = kind.craft_cost(self.mutator);
                let Some(fs) = self.faction_state_mut(faction) else {
                    return false;
                };
                if !fs.resources.subtract(&cost) {
                    return false;
                }

                let spawn_pos = if kind == UnitKind::Gunboat {
                    self.map.find_nearest_water(base_pos)
                } else {
                    let ang = self.rng.gen_range(0.0..std::f32::consts::TAU);
                    Vec2::new(
                        (base_pos.x + ang.cos() * 6.5).clamp(8.0, WORLD_SIZE - 8.0),
                        (base_pos.y + ang.sin() * 6.5).clamp(8.0, WORLD_SIZE - 8.0),
                    )
                };

                self.spawn_unit_of_kind(
                    faction,
                    kind,
                    spawn_pos,
                    WeaponKind::SemiAutoRifle,
                    UnitRole::Roamer,
                    None,
                    None,
                );
                self.push_fx(FxKind::Upgrade, spawn_pos, 0, faction.0);
                if faction == PLAYER_FACTION {
                    self.push_event(
                        EventSeverity::Good,
                        format!("{} deployed & ready for battle!", kind.label()),
                        Some(spawn_pos),
                    );
                    self.grant_xp(PLAYER_FACTION, 35);
                }
                true
            }
            PlayerCommand::ChoosePerk { perk } => {
                let valid = self
                    .faction_state(faction)
                    .map(|f| f.pending_perk_choices.contains(&perk))
                    .unwrap_or(false);
                if !valid {
                    return false;
                }
                if let Some(fs) = self.faction_state_mut(faction) {
                    fs.perks.push(perk);
                    fs.pending_perk_choices.clear();
                    fs.next_perk_xp = fs.perk_xp + 160 + (fs.perks.len() as u32) * 70;
                }

                // Apply immediate retroactive perk buffs to existing clan units
                for u in &mut self.units {
                    if u.faction != faction {
                        continue;
                    }
                    match perk {
                        ClanPerk::JackhammerEconomy if u.kind == UnitKind::Survivor => {
                            u.carry_cap = 80;
                        }
                        ClanPerk::AcePilots if u.kind.is_vehicle() => {
                            u.max_hp = u.kind.base_hp() * 1.4;
                            u.hp = (u.hp * 1.4).min(u.max_hp);
                            u.move_speed = u.kind.base_speed() * 1.35;
                        }
                        ClanPerk::CounterRaider if u.kind == UnitKind::Survivor => {
                            u.move_speed = u.kind.base_speed() * 1.25;
                        }
                        _ => {}
                    }
                }

                self.push_event(
                    EventSeverity::Good,
                    format!("DOCTRINE ACTIVE: {} — {}", perk.label(), perk.description()),
                    None,
                );
                true
            }
            PlayerCommand::CraftWeapon { unit_ids, weapon } => {
                if self.faction_wb_tier(faction) < weapon.required_wb_tier() {
                    return false;
                }
                let needs_station = weapon.required_wb_tier() >= 1;
                let cost = weapon.craft_cost();
                let mut crafted_any = false;
                let mut out_of_range = false;
                for uid in unit_ids {
                    let Some(u_idx) = self.units.iter().position(|u| {
                        u.id == uid && u.faction == faction && u.kind == UnitKind::Survivor
                    }) else {
                        continue;
                    };
                    if self.units[u_idx].weapon >= weapon {
                        continue;
                    }
                    let pos = self.units[u_idx].pos;
                    if needs_station && !self.unit_near_craft_station(faction, pos) {
                        out_of_range = true;
                        continue;
                    }
                    let Some(fs) = self.faction_state_mut(faction) else {
                        break;
                    };
                    if !fs.resources.subtract(&cost) {
                        break;
                    }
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
                } else if !crafted_any && out_of_range && faction == PLAYER_FACTION {
                    self.push_event(
                        EventSeverity::Warn,
                        "Move survivors near a friendly Base or Armored Car to craft guns!".into(),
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
                let mut out_of_range = false;
                for uid in unit_ids {
                    let Some(u_idx) = self.units.iter().position(|u| {
                        u.id == uid && u.faction == faction && u.kind == UnitKind::Survivor
                    }) else {
                        continue;
                    };
                    if self.units[u_idx].has_armor {
                        continue;
                    }
                    let pos = self.units[u_idx].pos;
                    if !self.unit_near_craft_station(faction, pos) {
                        out_of_range = true;
                        continue;
                    }
                    let Some(fs) = self.faction_state_mut(faction) else {
                        break;
                    };
                    if !fs.resources.subtract(&ARMOR_COST) {
                        break;
                    }
                    let u = &mut self.units[u_idx];
                    u.has_armor = true;
                    u.max_hp = u.effective_max_hp();
                    u.hp = (u.hp + 75.0).min(u.max_hp);
                    self.push_fx(FxKind::Upgrade, pos, 0, 2);
                    crafted_any = true;
                }
                if crafted_any && faction == PLAYER_FACTION {
                    self.push_event(
                        EventSeverity::Good,
                        "Equipped Road Sign Armor!".into(),
                        None,
                    );
                } else if !crafted_any && out_of_range && faction == PLAYER_FACTION {
                    self.push_event(
                        EventSeverity::Warn,
                        "Move survivors near a friendly Base or Armored Car to craft armor!".into(),
                        None,
                    );
                }
                crafted_any
            }
            PlayerCommand::CraftSatchel { unit_ids } => {
                if self.faction_wb_tier(faction) < 1 {
                    return false;
                }
                let mut crafted_any = false;
                let mut out_of_range = false;
                for uid in unit_ids {
                    let Some(u_idx) = self.units.iter().position(|u| {
                        u.id == uid && u.faction == faction && u.kind == UnitKind::Survivor
                    }) else {
                        continue;
                    };
                    if self.units[u_idx].satchels >= 4 {
                        continue;
                    }
                    let pos = self.units[u_idx].pos;
                    if !self.unit_near_craft_station(faction, pos) {
                        out_of_range = true;
                        continue;
                    }
                    let Some(fs) = self.faction_state_mut(faction) else {
                        break;
                    };
                    if !fs.resources.subtract(&SATCHEL_COST) {
                        break;
                    }
                    self.units[u_idx].satchels += 1;
                    self.push_fx(FxKind::Upgrade, pos, 0, 3);
                    crafted_any = true;
                }
                if crafted_any && faction == PLAYER_FACTION {
                    let item = if self.faction_has_perk(PLAYER_FACTION, ClanPerk::C4Mastery) {
                        "Timed C4"
                    } else {
                        "Satchel Charge"
                    };
                    self.push_event(
                        EventSeverity::Good,
                        format!("Crafted {}! Attack enemy bases to breach.", item),
                        None,
                    );
                } else if !crafted_any && out_of_range && faction == PLAYER_FACTION {
                    self.push_event(
                        EventSeverity::Warn,
                        "Move survivors near a friendly Base or Armored Car to craft explosives!"
                            .into(),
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
            PlayerCommand::ToggleGatherPriority { resource } => {
                let idx = resource.index();
                let new_val = if let Some(fs) = self.faction_state_mut(faction) {
                    fs.gather_priorities[idx] = !fs.gather_priorities[idx];
                    fs.gather_priorities[idx]
                } else {
                    return false;
                };
                // If turned OFF, immediately pivot Auto-Gatherers currently targeting that resource!
                if !new_val {
                    let matching_nodes: Vec<EntityId> = self
                        .nodes
                        .iter()
                        .filter(|n| n.kind == resource)
                        .map(|n| n.id)
                        .collect();
                    for u in &mut self.units {
                        if u.faction == faction
                            && u.role == UnitRole::Gatherer
                            && u.preferred_resource.is_none()
                        {
                            if let UnitOrder::Gather(nid) = u.order {
                                if matching_nodes.contains(&nid) {
                                    u.order = UnitOrder::None;
                                    u.path.clear();
                                    u.repath_cd = 0;
                                }
                            }
                        }
                    }
                } else {
                    // Wake up any idle Auto-Gatherers immediately!
                    for u in &mut self.units {
                        if u.faction == faction
                            && u.role == UnitRole::Gatherer
                            && u.preferred_resource.is_none()
                            && matches!(u.order, UnitOrder::None)
                        {
                            u.repath_cd = 0;
                        }
                    }
                }
                true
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

        if self.tick % 4 == 0 {
            self.update_fog();
        }
    }

    pub fn time_of_day(&self) -> f32 {
        let cycle = if self.mutator == WipeMutator::BloodMoon {
            3200.0
        } else {
            4800.0
        };
        ((self.tick as f32 / cycle) + 0.30) % 1.0
    }

    pub fn drain_render_snapshot(&mut self) -> RenderSnapshot {
        let mut snap = RenderSnapshot {
            units: Vec::with_capacity(self.units.len() * snapshot::UNIT_STRIDE),
            buildings: Vec::with_capacity(self.buildings.len() * snapshot::BUILDING_STRIDE),
            nodes: Vec::with_capacity(self.nodes.len() * snapshot::NODE_STRIDE),
            loot_bags: Vec::with_capacity(self.loot_bags.len() * snapshot::LOOT_STRIDE),
            projectiles: Vec::with_capacity(self.projectiles.len() * snapshot::PROJ_STRIDE),
            territories: Vec::with_capacity(8 * snapshot::TERRITORY_STRIDE),
            rad_zones: Vec::with_capacity(self.rad_zones.len() * snapshot::RAD_STRIDE),
            fx_events: Vec::with_capacity(self.fx_queue.len() * snapshot::FX_STRIDE),
            fog: self.fog.clone(),
            time_of_day: self.time_of_day(),
        };

        for u in &self.units {
            // Fog of War: Enemy ground/water units only show when inside live Player vision (2)!
            // Patrol Helicopter is high in the sky so always visible across the island.
            let visible = u.faction == PLAYER_FACTION
                || u.kind == UnitKind::PatrolHeli
                || self.fog_at(u.pos) == 2;
            if !visible {
                continue;
            }
            let ground_y = if u.kind == UnitKind::Gunboat {
                0.25
            } else {
                self.map.elevation_3d(u.pos)
            };
            let y3d = ground_y + u.kind.hover_altitude();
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
                u.kind.code(),
            ]);
        }

        for b in &self.buildings {
            // Enemy buildings stay visible once scouted (fog >= 1)
            if b.faction != PLAYER_FACTION && self.fog_at(b.pos) == 0 {
                continue;
            }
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
                b.build_progress,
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
            // Airdrops & Elite Crates shine through fog; normal bags show once explored
            if !bag.is_airdrop && self.fog_at(bag.pos) == 0 {
                continue;
            }
            let y3d = if self.map.is_water_world(bag.pos) {
                3.6 // sits on Offshore Oil Rig deck!
            } else {
                self.map.elevation_3d(bag.pos)
            };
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
            let y3d = self.map.elevation_3d(p.pos) + p.altitude;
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

        for rz in &self.rad_zones {
            let y3d = self.map.elevation_3d(rz.pos);
            snap.rad_zones
                .extend_from_slice(&[rz.pos.x, y3d, rz.pos.y, rz.radius]);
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
        let main_base = player_bases.iter().max_by_key(|b| b.base_stage).copied();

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
                UnitOrder::Gather(nid) => {
                    if let Some(n) = self.nodes.iter().find(|n| n.id == *nid) {
                        format!("Gathering {}", n.kind.label())
                    } else {
                        "Gathering".to_string()
                    }
                }
                UnitOrder::ReturnToTc => {
                    if let Some(pref) = u.preferred_resource {
                        format!("Hauling ({})", pref.label())
                    } else {
                        "Hauling to Base".to_string()
                    }
                }
                UnitOrder::AttackEntity(_) => "Combat".to_string(),
                UnitOrder::AttackMove(_) => "Attack-Moving".to_string(),
                UnitOrder::MoveTo(_) => "Moving".to_string(),
                UnitOrder::LootBag(_) => "Looting".to_string(),
                UnitOrder::Build(bid) => {
                    if let Some(b) = self.buildings.iter().find(|b| b.id == *bid) {
                        format!("Building ({:.0}%)", b.build_progress * 100.0)
                    } else {
                        "Building".to_string()
                    }
                }
                UnitOrder::None => {
                    if u.kind.is_vehicle() {
                        u.kind.label().to_string()
                    } else if u.role == UnitRole::Gatherer {
                        if let Some(pref) = u.preferred_resource {
                            format!("Gather ({})", pref.label())
                        } else {
                            "Gather (Auto)".to_string()
                        }
                    } else {
                        u.role.label().to_string()
                    }
                }
            };
            UnitSummary {
                id: u.id,
                kind: u.kind,
                name: u.name.clone(),
                pos: u.pos,
                hp: u.hp,
                max_hp: u.max_hp,
                weapon: u.weapon,
                has_armor: u.has_armor,
                satchels: u.satchels,
                role: u.role,
                preferred_resource: u.preferred_resource,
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

        // Compute greyed-out respawning clanmates with accurate per-Bag / per-Base ETA!
        let mut anchor_slots: Vec<(u32, u32)> = self
            .buildings
            .iter()
            .filter(|b| {
                b.faction == PLAYER_FACTION
                    && matches!(b.kind, BuildingKind::SleepingBag | BuildingKind::Base)
            })
            .map(|b| {
                let period = if b.kind == BuildingKind::SleepingBag {
                    360_u32
                } else {
                    440_u32
                };
                (b.respawn_cd as u32, period)
            })
            .collect();

        let respawning_roster: Vec<RespawningMember> = pf
            .fallen_kits
            .iter()
            .rev()
            .map(|k| {
                let death_rem = k.ready_tick.saturating_sub(self.tick) as u32;
                let eta_secs = if anchor_slots.is_empty() {
                    None
                } else {
                    let best_idx = anchor_slots
                        .iter()
                        .enumerate()
                        .min_by_key(|(_, (rem, _))| *rem)
                        .map(|(idx, _)| idx)
                        .unwrap_or(0);
                    let wait_ticks = anchor_slots[best_idx].0.max(death_rem);
                    anchor_slots[best_idx].0 = wait_ticks + anchor_slots[best_idx].1;
                    Some((wait_ticks + 19) / 20)
                };
                let bag_pos = k
                    .bag_id
                    .and_then(|bid| self.loot_bags.iter().find(|b| b.id == bid).map(|b| b.pos));
                RespawningMember {
                    name: k.name.clone(),
                    role: k.role,
                    preferred_resource: k.preferred_resource,
                    eta_secs,
                    bag_pos,
                }
            })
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
                    respawn_cd_secs: if b.respawn_cd > 0 {
                        (b.respawn_cd as u32 + 19) / 20
                    } else {
                        0
                    },
                    raid_block_secs: if b.raid_block_ticks > 0 {
                        (b.raid_block_ticks as u32 + 19) / 20
                    } else {
                        0
                    },
                    build_pct: (b.build_progress * 100.0).round().clamp(0.0, 100.0) as u8,
                    decaying: b.decaying,
                    can_upgrade: b.is_complete() && next_info.is_some(),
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
            .filter(|u| {
                !u.faction.is_npc_hazard()
                    && (u.faction == PLAYER_FACTION || self.fog_at(u.pos) == 2)
            })
            .map(|u| (u.pos.x * inv_world, u.pos.y * inv_world, u.faction.0))
            .collect();
        let minimap_bosses = self
            .units
            .iter()
            .filter(|u| {
                u.kind.is_boss() && (u.kind == UnitKind::PatrolHeli || self.fog_at(u.pos) >= 1)
            })
            .map(|u| (u.pos.x * inv_world, u.pos.y * inv_world, u.kind as u8))
            .collect();
        let minimap_buildings = self
            .buildings
            .iter()
            .filter(|b| b.faction == PLAYER_FACTION || self.fog_at(b.pos) >= 1)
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
            .filter(|b| {
                b.kind == BuildingKind::Base
                    && (b.faction == PLAYER_FACTION || self.fog_at(b.pos) >= 1)
            })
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
        let minimap_monuments = self
            .map
            .monuments
            .iter()
            .map(|m| (m.pos.x * inv_world, m.pos.y * inv_world, m.kind as u8))
            .collect();
        let minimap_rad_zones = self
            .rad_zones
            .iter()
            .map(|r| {
                (
                    r.pos.x * inv_world,
                    r.pos.y * inv_world,
                    r.radius * inv_world,
                )
            })
            .collect();

        let next_airdrop_secs = if self.next_airdrop_tick > self.tick {
            ((self.next_airdrop_tick - self.tick) / 20) as u32
        } else {
            0
        };

        let patrol_heli_active = self.units.iter().any(|u| u.kind == UnitKind::PatrolHeli);

        let events = self
            .events
            .iter()
            .rev()
            .take(8)
            .cloned()
            .collect::<Vec<_>>();

        let selected_can_craft = selected_units.iter().any(|u| {
            u.kind == UnitKind::Survivor && self.unit_near_craft_station(PLAYER_FACTION, u.pos)
        });

        HudSnapshot {
            tick: self.tick,
            match_seconds: (self.tick / 20) as u32,
            time_of_day: self.time_of_day(),
            next_airdrop_secs,
            mutator: self.mutator,
            difficulty: self.difficulty,
            is_night: self.is_night(),
            wipe_climax: self.is_wipe_climax(),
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
            player_gather_priorities: pf.gather_priorities,
            player_main_base_stage,
            player_next_base_label,
            player_next_base_cost,
            player_perks: pf.perks.clone(),
            pending_perk_choices: pf.pending_perk_choices.clone(),
            perk_xp: pf.perk_xp,
            next_perk_xp: pf.next_perk_xp,
            player_respawn_secs: if pf.respawn_timer > 0 {
                Some((pf.respawn_timer as u32 + 19) / 20)
            } else {
                None
            },
            player_respawn_queue: pf.fallen_kits.len(),
            selected_can_craft,
            patrol_heli_active,
            clan_roster,
            respawning_roster,
            selected_units,
            selected_building,
            factions,
            events,
            minimap_units,
            minimap_buildings,
            minimap_territories,
            minimap_pings,
            minimap_airdrops,
            minimap_monuments,
            minimap_rad_zones,
            minimap_bosses,
            minimap_fog: self.fog.clone(),
        }
    }

    pub fn state_hash(&self) -> u64 {
        let mut h = DefaultHasher::new();
        self.tick.hash(&mut h);
        self.units.len().hash(&mut h);
        for u in &self.units {
            u.id.0.hash(&mut h);
            u.faction.0.hash(&mut h);
            (u.kind as u8).hash(&mut h);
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
