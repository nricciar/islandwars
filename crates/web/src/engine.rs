use islandwars_sim::SimWorld;
use islandwars_sim::commands::PlayerCommand;
use islandwars_sim::snapshot::HudSnapshot;
use islandwars_sim::types::*;

use crate::bridge;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiMode {
    Normal,
    AttackMove,
    Placing(BuildingKind),
}

pub struct GameEngine {
    pub world: SimWorld,
    pub selected_units: Vec<EntityId>,
    pub selected_building: Option<EntityId>,
    pub mode: UiMode,
    pub paused: bool,
    pub speed_mult: u8,
    pub muted: bool,
    pub renderer_booted: bool,
    pub accum_sec: f64,
    pub last_frame_ms: f64,
    pub frame_count: u32,
    pub hud_dirty: bool,
    pub terrain_version: u32,
    pub last_hover: Vec2,
}

impl GameEngine {
    pub fn new(seed: u64) -> Self {
        let world = SimWorld::new(seed);
        let starter_units: Vec<EntityId> = world
            .units
            .iter()
            .filter(|u| u.faction == PLAYER_FACTION)
            .map(|u| u.id)
            .collect();

        Self {
            world,
            selected_units: starter_units,
            selected_building: None,
            mode: UiMode::Normal,
            paused: false,
            speed_mult: 1,
            muted: false,
            renderer_booted: false,
            accum_sec: 0.0,
            last_frame_ms: 0.0,
            frame_count: 0,
            hud_dirty: true,
            terrain_version: 1,
            last_hover: Vec2::new(128.0, 128.0),
        }
    }

    fn pack_monuments(&self) -> Vec<f32> {
        let mut out = Vec::with_capacity(self.world.map.monuments.len() * 4);
        for m in &self.world.map.monuments {
            let y3d = self.world.map.elevation_3d(m.pos);
            out.extend_from_slice(&[(m.kind as u8) as f32, m.pos.x, y3d, m.pos.y]);
        }
        out
    }

    pub fn boot_renderer_if_ready(&mut self) -> bool {
        if self.renderer_booted {
            return true;
        }
        if !bridge::is_renderer_ready() {
            return false;
        }
        bridge::init_renderer("game-canvas");
        let mon = self.pack_monuments();
        bridge::init_terrain(
            self.world.map.width,
            self.world.map.height,
            &self.world.map.heights,
            &self.world.map.biomes,
            &mon,
        );
        if let Some(&sp) = self.world.map.spawn_points.first() {
            bridge::focus_camera(sp.x, sp.y);
        }
        self.renderer_booted = true;
        true
    }

    pub fn restart(&mut self, seed: u64, difficulty: Difficulty) {
        let mutator_idx = ((seed >> 8) as usize) % WipeMutator::all().len();
        let mutator = WipeMutator::all()[mutator_idx];
        self.world = SimWorld::new_configured(seed, mutator, difficulty);
        self.selected_units = self
            .world
            .units
            .iter()
            .filter(|u| u.faction == PLAYER_FACTION)
            .map(|u| u.id)
            .collect();
        self.selected_building = None;
        self.mode = UiMode::Normal;
        self.paused = false;
        self.accum_sec = 0.0;
        self.hud_dirty = true;
        self.terrain_version += 1;
        bridge::set_build_ghost(-1, false);
        if self.renderer_booted {
            let mon = self.pack_monuments();
            bridge::init_terrain(
                self.world.map.width,
                self.world.map.height,
                &self.world.map.heights,
                &self.world.map.biomes,
                &mon,
            );
            if let Some(&sp) = self.world.map.spawn_points.first() {
                bridge::focus_camera(sp.x, sp.y);
            }
        }
    }

    pub fn step_frame(&mut self, now_ms: f64) -> bool {
        if !self.boot_renderer_if_ready() {
            return false;
        }

        if self.last_frame_ms == 0.0 {
            self.last_frame_ms = now_ms;
        }
        let dt_sec = ((now_ms - self.last_frame_ms) / 1000.0).clamp(0.0, 0.1);
        self.last_frame_ms = now_ms;

        if !self.paused && self.world.outcome == MatchOutcome::Ongoing {
            self.accum_sec += dt_sec * (self.speed_mult as f64);
            let step_dt = TICK_DT as f64;
            let mut ticks = 0;
            while self.accum_sec >= step_dt && ticks < 6 {
                self.world.tick();
                self.accum_sec -= step_dt;
                ticks += 1;
            }
        }

        // Prune dead selections
        self.selected_units.retain(|id| {
            self.world
                .units
                .iter()
                .any(|u| u.id == *id && u.faction == PLAYER_FACTION)
        });
        if let Some(bid) = self.selected_building {
            if !self.world.buildings.iter().any(|b| b.id == bid) {
                self.selected_building = None;
            }
        }

        // Sync 3D viewport at full 60 FPS
        let snap = self.world.drain_render_snapshot();
        let mut sel_u32: Vec<u32> = self.selected_units.iter().map(|id| id.0).collect();
        if let Some(bid) = self.selected_building {
            sel_u32.push(bid.0);
        }
        bridge::sync_frame(&snap, &sel_u32);

        self.frame_count = self.frame_count.wrapping_add(1);
        let should_refresh_hud = self.hud_dirty || (self.frame_count % 6 == 0);
        self.hud_dirty = false;
        should_refresh_hud
    }

    pub fn hud_snapshot(&self) -> HudSnapshot {
        let snap = self
            .world
            .build_hud_snapshot(&self.selected_units, self.selected_building);
        bridge::set_music_mood(snap.is_night, snap.patrol_heli_active || snap.wipe_climax);
        snap
    }

    pub fn set_mode(&mut self, mode: UiMode) {
        self.mode = mode;
        match mode {
            UiMode::Placing(kind) => {
                let valid = self
                    .world
                    .is_build_valid(PLAYER_FACTION, kind, self.last_hover);
                bridge::set_build_ghost(kind as i32, valid);
            }
            _ => {
                bridge::set_build_ghost(-1, false);
            }
        }
        self.hud_dirty = true;
    }

    pub fn on_box_select(&mut self, ids: Vec<u32>, additive: bool) {
        let picked: Vec<EntityId> = ids.into_iter().map(EntityId).collect();
        if !additive {
            self.selected_units.clear();
            self.selected_building = None;
        } else if !picked.is_empty() {
            self.selected_building = None;
        }
        for id in picked {
            if !self.selected_units.contains(&id) {
                self.selected_units.push(id);
            }
        }
        self.hud_dirty = true;
    }

    pub fn on_single_select(&mut self, hit_type: &str, id: u32, faction: u8, additive: bool) {
        if hit_type == "unit" && faction == PLAYER_FACTION.0 {
            let eid = EntityId(id);
            self.selected_building = None;
            if additive {
                if let Some(pos) = self.selected_units.iter().position(|x| *x == eid) {
                    self.selected_units.remove(pos);
                } else {
                    self.selected_units.push(eid);
                }
            } else {
                self.selected_units = vec![eid];
            }
        } else if hit_type == "building" {
            if !additive || self.selected_units.is_empty() {
                self.selected_units.clear();
                self.selected_building = Some(EntityId(id));
            }
        } else if !additive {
            self.selected_units.clear();
            self.selected_building = None;
        }
        self.hud_dirty = true;
    }

    pub fn on_right_click(&mut self, wx: f32, wz: f32, hit_type: &str, id: u32, faction: u8) {
        if self.selected_units.is_empty() {
            return;
        }
        let unit_ids = self.selected_units.clone();
        let target_pos = Vec2::new(wx, wz);

        if self.mode == UiMode::AttackMove {
            self.world.apply_command(
                PLAYER_FACTION,
                PlayerCommand::MoveUnits {
                    unit_ids,
                    target: target_pos,
                    attack_move: true,
                },
            );
            self.mode = UiMode::Normal;
        } else if (hit_type == "unit" || hit_type == "building") && faction != PLAYER_FACTION.0 {
            self.world.apply_command(
                PLAYER_FACTION,
                PlayerCommand::AttackEntity {
                    unit_ids,
                    target_id: EntityId(id),
                },
            );
        } else if hit_type == "building" && faction == PLAYER_FACTION.0 {
            let bid = EntityId(id);
            if !self.world.apply_command(
                PLAYER_FACTION,
                PlayerCommand::BuildStructure {
                    unit_ids: unit_ids.clone(),
                    building_id: bid,
                },
            ) {
                self.world.apply_command(
                    PLAYER_FACTION,
                    PlayerCommand::MoveUnits {
                        unit_ids,
                        target: target_pos,
                        attack_move: false,
                    },
                );
            }
        } else if hit_type == "node" {
            self.world.apply_command(
                PLAYER_FACTION,
                PlayerCommand::GatherTarget {
                    unit_ids,
                    node_id: EntityId(id),
                },
            );
        } else if hit_type == "loot" {
            self.world.apply_command(
                PLAYER_FACTION,
                PlayerCommand::LootBag {
                    unit_ids,
                    bag_id: EntityId(id),
                },
            );
        } else {
            self.world.apply_command(
                PLAYER_FACTION,
                PlayerCommand::MoveUnits {
                    unit_ids,
                    target: target_pos,
                    attack_move: false,
                },
            );
        }
        self.hud_dirty = true;
    }

    pub fn on_build_hover(&mut self, wx: f32, wz: f32) {
        self.last_hover = Vec2::new(wx, wz);
        if let UiMode::Placing(kind) = self.mode {
            let valid = self
                .world
                .is_build_valid(PLAYER_FACTION, kind, self.last_hover);
            bridge::set_build_ghost(kind as i32, valid);
        }
    }

    pub fn on_build_click(&mut self, wx: f32, wz: f32, keep_placing: bool) {
        let UiMode::Placing(kind) = self.mode else {
            return;
        };
        let pos = Vec2::new(wx, wz);
        let ok = self
            .world
            .apply_command(PLAYER_FACTION, PlayerCommand::PlaceBuilding { kind, pos });
        if ok && !self.selected_units.is_empty() {
            // Also send any selected nearby survivors to help hammer the new deployable faster!
            if let Some(new_bid) = self
                .world
                .buildings
                .iter()
                .rev()
                .find(|b| b.faction == PLAYER_FACTION && b.kind == kind && !b.is_complete())
                .map(|b| b.id)
            {
                self.world.apply_command(
                    PLAYER_FACTION,
                    PlayerCommand::BuildStructure {
                        unit_ids: self.selected_units.clone(),
                        building_id: new_bid,
                    },
                );
            }
        }
        if ok && !keep_placing {
            self.set_mode(UiMode::Normal);
        } else {
            let still_valid = self.world.is_build_valid(PLAYER_FACTION, kind, pos);
            bridge::set_build_ghost(kind as i32, still_valid);
        }
        self.hud_dirty = true;
    }

    pub fn select_all_player_units(&mut self) {
        self.selected_building = None;
        self.selected_units = self
            .world
            .units
            .iter()
            .filter(|u| u.faction == PLAYER_FACTION)
            .map(|u| u.id)
            .collect();
        self.hud_dirty = true;
    }

    pub fn select_roster_unit(&mut self, id: EntityId, focus: bool, additive: bool) {
        self.selected_building = None;
        if additive {
            if let Some(pos) = self.selected_units.iter().position(|x| *x == id) {
                self.selected_units.remove(pos);
            } else {
                self.selected_units.push(id);
            }
        } else {
            self.selected_units = vec![id];
        }
        if focus {
            if let Some(u) = self.world.units.iter().find(|u| u.id == id) {
                bridge::focus_camera(u.pos.x, u.pos.y);
            }
        }
        self.hud_dirty = true;
    }

    pub fn focus_tc_or_unit(&mut self) {
        let pos = self
            .world
            .buildings
            .iter()
            .find(|b| b.faction == PLAYER_FACTION && b.kind == BuildingKind::Base)
            .map(|b| b.pos)
            .or_else(|| {
                self.world
                    .units
                    .iter()
                    .find(|u| u.faction == PLAYER_FACTION)
                    .map(|u| u.pos)
            });
        if let Some(p) = pos {
            bridge::focus_camera(p.x, p.y);
        }
    }
}
