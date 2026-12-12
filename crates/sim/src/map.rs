use std::cmp::Ordering;
use std::collections::BinaryHeap;

use rand::Rng;
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};

use crate::types::{
    EntityId, Monument, MonumentKind, MoveDomain, ResourceKind, ResourceNode, Vec2, WipeMutator,
};

pub const MAP_GRID: usize = 128;
pub const TILE_SIZE: f32 = 2.0;
pub const WORLD_SIZE: f32 = (MAP_GRID as f32) * TILE_SIZE;
pub const WATER_LEVEL: f32 = 0.24;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum Biome {
    DeepWater = 0,
    ShallowWater = 1,
    Beach = 2,
    Grassland = 3,
    Forest = 4,
    Highland = 5,
    Monument = 6,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct IslandMap {
    pub width: usize,
    pub height: usize,
    pub heights: Vec<f32>,
    pub biomes: Vec<u8>,
    pub monument_center: Vec2,
    pub monuments: Vec<Monument>,
    pub spawn_points: Vec<Vec2>,
}

impl IslandMap {
    pub fn generate(rng: &mut ChaCha8Rng, mutator: WipeMutator) -> (Self, Vec<ResourceNode>, u32) {
        let w = MAP_GRID;
        let h = MAP_GRID;
        let mut heights = vec![0.0_f32; w * h];
        let mut biomes = vec![0_u8; w * h];

        let ox1: f32 = rng.gen_range(0.0..1000.0);
        let oy1: f32 = rng.gen_range(0.0..1000.0);
        let ox2: f32 = rng.gen_range(0.0..1000.0);
        let oy2: f32 = rng.gen_range(0.0..1000.0);
        let ox3: f32 = rng.gen_range(0.0..1000.0);
        let oy3: f32 = rng.gen_range(0.0..1000.0);

        let cx = (w as f32) * 0.5;
        let cy = (h as f32) * 0.5;
        let max_r = cx * 0.86;

        for gz in 0..h {
            for gx in 0..w {
                let dx = (gx as f32 - cx) / max_r;
                let dy = (gz as f32 - cy) / max_r;
                let dist = (dx * dx + dy * dy).sqrt();

                let warp =
                    (value_noise(gx as f32 * 0.045 + ox1, gz as f32 * 0.045 + oy1) - 0.5) * 0.24;
                let radial = (1.0 - (dist + warp).max(0.0).powf(1.85)).clamp(0.0, 1.0);

                let n1 = value_noise(gx as f32 * 0.055 + ox1, gz as f32 * 0.055 + oy1);
                let n2 = value_noise(gx as f32 * 0.12 + ox2, gz as f32 * 0.12 + oy2);
                let n3 = value_noise(gx as f32 * 0.26 + ox3, gz as f32 * 0.26 + oy3);
                let fbm = n1 * 0.55 + n2 * 0.30 + n3 * 0.15;

                let mut elev = (radial * (0.48 + fbm * 0.62)).clamp(0.0, 1.0);

                let center_dist = ((gx as f32 - cx).powi(2) + (gz as f32 - cy).powi(2)).sqrt();
                if center_dist < 11.5 {
                    let t = ((11.5 - center_dist) / 4.5).clamp(0.0, 1.0);
                    elev = elev * (1.0 - t) + 0.52 * t;
                }

                let idx = gz * w + gx;
                heights[idx] = elev;

                let biome = if elev < 0.16 {
                    Biome::DeepWater
                } else if elev < WATER_LEVEL {
                    Biome::ShallowWater
                } else if center_dist < 8.5 {
                    Biome::Monument
                } else if elev < 0.31 {
                    Biome::Beach
                } else if elev < 0.52 {
                    Biome::Grassland
                } else if elev < 0.72 {
                    Biome::Forest
                } else {
                    Biome::Highland
                };
                biomes[idx] = biome as u8;
            }
        }

        let monument_center = Vec2::new(WORLD_SIZE * 0.5, WORLD_SIZE * 0.5);

        let mut map = Self {
            width: w,
            height: h,
            heights,
            biomes,
            monument_center,
            monuments: Vec::new(),
            spawn_points: Vec::new(),
        };

        // 4 well-separated coastal/grassland spawn points (Player + 3 rival clans)
        let base_angle: f32 = rng.gen_range(0.0..std::f32::consts::TAU);
        for i in 0..4 {
            let ang = base_angle + (i as f32) * (std::f32::consts::TAU / 4.0);
            let sp = map.find_coastal_spawn(ang);
            map.spawn_points.push(sp);
        }

        // Place 4 Tactical Monuments:
        // 1. The Dome (Center)
        map.monuments.push(Monument {
            kind: MonumentKind::TheDome,
            pos: monument_center,
        });

        // 2. Launch Site (inland mid-ring, guarded by Bradley APC!)
        let launch_ang = base_angle + 0.78;
        let launch_pos = map.find_inland_monument_spot(launch_ang, 40.0);
        map.flatten_monument_pad(launch_pos, 6.0);
        map.monuments.push(Monument {
            kind: MonumentKind::LaunchSite,
            pos: launch_pos,
        });

        // 3. Oxum's Gas Station (opposite inland mid-ring)
        let gas_ang = launch_ang + std::f32::consts::PI;
        let gas_pos = map.find_inland_monument_spot(gas_ang, 38.0);
        map.flatten_monument_pad(gas_pos, 4.5);
        map.monuments.push(Monument {
            kind: MonumentKind::GasStation,
            pos: gas_pos,
        });

        // 4. Offshore Oil Rig (out in deep ocean — reachable ONLY by Gunboat or Minicopter/Balloon!)
        let rig_ang = base_angle + 2.35;
        let rig_pos = map.find_offshore_spot(rig_ang);
        map.monuments.push(Monument {
            kind: MonumentKind::OilRig,
            pos: rig_pos,
        });

        // Populate resource nodes
        let mut nodes = Vec::new();
        let mut next_id = 100_u32;
        let rich_mult = if mutator == WipeMutator::RichIsland {
            1.5
        } else {
            1.0
        };

        // Starter Wood + Stone near each spawn point
        for &sp in &map.spawn_points {
            for i in 0..5 {
                let a = (i as f32) * 1.25 + 0.3;
                let d = 8.0 + (i % 2) as f32 * 3.0;
                let p = Vec2::new(sp.x + a.cos() * d, sp.y + a.sin() * d);
                if map.is_walkable_world(p) {
                    nodes.push(ResourceNode {
                        id: EntityId(next_id),
                        kind: ResourceKind::Wood,
                        pos: p,
                        amount: (165.0 * rich_mult) as u32,
                        max_amount: (165.0 * rich_mult) as u32,
                        scale: rng.gen_range(0.9..1.2),
                        respawn_ticks: 0,
                    });
                    next_id += 1;
                }
            }
            for i in 0..3 {
                let a = (i as f32) * 2.1 + 1.0;
                let d = 10.0;
                let p = Vec2::new(sp.x + a.cos() * d, sp.y + a.sin() * d);
                if map.is_walkable_world(p) {
                    nodes.push(ResourceNode {
                        id: EntityId(next_id),
                        kind: ResourceKind::Stone,
                        pos: p,
                        amount: (150.0 * rich_mult) as u32,
                        max_amount: (150.0 * rich_mult) as u32,
                        scale: rng.gen_range(0.9..1.15),
                        respawn_ticks: 0,
                    });
                    next_id += 1;
                }
            }
        }

        // Rich Scrap + Metal rings around Dome, Launch Site, and Gas Station
        for &m in &map.monuments {
            if m.kind == MonumentKind::OilRig {
                continue;
            }
            let count = match m.kind {
                MonumentKind::TheDome => 10,
                MonumentKind::LaunchSite => 8,
                _ => 6,
            };
            for i in 0..count {
                let a = (i as f32 / count as f32) * std::f32::consts::TAU;
                let d = if i % 2 == 0 { 11.5 } else { 15.0 };
                let p = Vec2::new(m.pos.x + a.cos() * d, m.pos.y + a.sin() * d);
                if !map.is_walkable_world(p) {
                    continue;
                }
                let kind = if i % 3 == 0 {
                    ResourceKind::Metal
                } else {
                    ResourceKind::Scrap
                };
                let amt = ((if kind == ResourceKind::Scrap {
                    130.0
                } else {
                    150.0
                }) * rich_mult) as u32;
                nodes.push(ResourceNode {
                    id: EntityId(next_id),
                    kind,
                    pos: p,
                    amount: amt,
                    max_amount: amt,
                    scale: 1.1,
                    respawn_ticks: 0,
                });
                next_id += 1;
            }
        }

        // Natural forests, stone/metal boulders & scrap across island
        let mut attempts = 0;
        while nodes.len() < 225 && attempts < 2600 {
            attempts += 1;
            let x = rng.gen_range(16.0..(WORLD_SIZE - 16.0));
            let y = rng.gen_range(16.0..(WORLD_SIZE - 16.0));
            let p = Vec2::new(x, y);
            if !map.is_walkable_world(p) {
                continue;
            }
            if map.spawn_points.iter().any(|sp| sp.dist(p) < 6.5) {
                continue;
            }
            if map.monuments.iter().any(|m| m.pos.dist(p) < 10.5) {
                continue;
            }
            if nodes.iter().any(|n| n.pos.dist(p) < 4.0) {
                continue;
            }

            let biome = map.biome_at_world(p);
            let roll: f32 = rng.r#gen();
            let kind = match biome {
                Biome::Forest => {
                    if roll < 0.72 {
                        ResourceKind::Wood
                    } else if roll < 0.88 {
                        ResourceKind::Stone
                    } else {
                        ResourceKind::Metal
                    }
                }
                Biome::Highland => {
                    if roll < 0.48 {
                        ResourceKind::Metal
                    } else if roll < 0.84 {
                        ResourceKind::Stone
                    } else {
                        ResourceKind::Scrap
                    }
                }
                Biome::Grassland => {
                    if roll < 0.48 {
                        ResourceKind::Wood
                    } else if roll < 0.72 {
                        ResourceKind::Stone
                    } else if roll < 0.87 {
                        ResourceKind::Metal
                    } else {
                        ResourceKind::Scrap
                    }
                }
                Biome::Beach => {
                    if roll < 0.45 {
                        ResourceKind::Scrap
                    } else if roll < 0.78 {
                        ResourceKind::Wood
                    } else {
                        ResourceKind::Stone
                    }
                }
                _ => continue,
            };

            let base_amt = match kind {
                ResourceKind::Wood => 180.0,
                ResourceKind::Stone => 155.0,
                ResourceKind::Metal => 145.0,
                ResourceKind::Scrap => 100.0,
            };
            let amt = (base_amt * rich_mult) as u32;
            nodes.push(ResourceNode {
                id: EntityId(next_id),
                kind,
                pos: p,
                amount: amt,
                max_amount: amt,
                scale: rng.gen_range(0.85..1.25),
                respawn_ticks: 0,
            });
            next_id += 1;
        }

        (map, nodes, next_id)
    }

    pub fn monument_pos(&self, kind: MonumentKind) -> Option<Vec2> {
        self.monuments
            .iter()
            .find(|m| m.kind == kind)
            .map(|m| m.pos)
    }

    fn flatten_monument_pad(&mut self, center: Vec2, grid_r: f32) {
        let (cgx, cgz) = Self::world_to_grid(center);
        let ir = grid_r.ceil() as isize;
        let target_h = self.height_at_world(center).max(WATER_LEVEL + 0.14);
        for dz in -ir..=ir {
            for dx in -ir..=ir {
                let gx = cgx as isize + dx;
                let gz = cgz as isize + dz;
                if gx < 1
                    || gz < 1
                    || gx >= (self.width - 1) as isize
                    || gz >= (self.height - 1) as isize
                {
                    continue;
                }
                let d = ((dx * dx + dz * dz) as f32).sqrt();
                if d <= grid_r {
                    let idx = gz as usize * self.width + gx as usize;
                    let t = ((grid_r - d) / 2.2).clamp(0.0, 1.0);
                    self.heights[idx] = self.heights[idx] * (1.0 - t) + target_h * t;
                    if d <= grid_r * 0.72 {
                        self.biomes[idx] = Biome::Monument as u8;
                    }
                }
            }
        }
    }

    fn find_inland_monument_spot(&self, angle: f32, target_dist: f32) -> Vec2 {
        let cx = WORLD_SIZE * 0.5;
        let cy = WORLD_SIZE * 0.5;
        for delta in [0.0_f32, -8.0, 8.0, -14.0, 14.0] {
            let r = (target_dist + delta).clamp(24.0, 62.0);
            let p = Vec2::new(cx + angle.cos() * r, cy + angle.sin() * r);
            if self.is_walkable_world(p) && self.spawn_points.iter().all(|sp| sp.dist(p) > 26.0) {
                return p;
            }
        }
        Vec2::new(cx + angle.cos() * 34.0, cy + angle.sin() * 34.0)
    }

    fn is_deep_open_ocean(&self, p: Vec2, clearance: f32) -> bool {
        if p.x < 16.0 || p.y < 16.0 || p.x > WORLD_SIZE - 16.0 || p.y > WORLD_SIZE - 16.0 {
            return false;
        }
        if self.height_at_world(p) >= WATER_LEVEL - 0.05 {
            return false;
        }
        for ring in [clearance * 0.45, clearance * 0.75, clearance] {
            for i in 0..8 {
                let a = (i as f32 / 8.0) * std::f32::consts::TAU;
                let s = Vec2::new(p.x + a.cos() * ring, p.y + a.sin() * ring);
                // Ignore points outside the map border (ocean continues beyond map edge)
                if s.x < 2.0 || s.y < 2.0 || s.x > WORLD_SIZE - 2.0 || s.y > WORLD_SIZE - 2.0 {
                    continue;
                }
                if self.height_at_world(s) >= WATER_LEVEL - 0.03 {
                    return false;
                }
            }
        }
        true
    }

    fn find_offshore_spot(&self, angle: f32) -> Vec2 {
        let cx = WORLD_SIZE * 0.5;
        let cy = WORLD_SIZE * 0.5;
        // Search deep-ocean corners & requested direction from FURTHEST out inward so the rig sits far offshore!
        let candidate_angles = [
            angle,
            std::f32::consts::FRAC_PI_4,
            3.0 * std::f32::consts::FRAC_PI_4,
            5.0 * std::f32::consts::FRAC_PI_4,
            7.0 * std::f32::consts::FRAC_PI_4,
        ];
        let mut best: Option<(f32, Vec2)> = None;
        for &ang in &candidate_angles {
            for r in (120..=158).rev().step_by(4) {
                let p = Vec2::new(cx + ang.cos() * r as f32, cy + ang.sin() * r as f32);
                if self.is_deep_open_ocean(p, 20.0) {
                    let score = r as f32;
                    if best.map(|(bs, _)| score > bs).unwrap_or(true) {
                        best = Some((score, p));
                    }
                    break;
                }
            }
        }
        best.map(|(_, p)| p).unwrap_or(Vec2::new(22.0, 22.0))
    }

    fn find_coastal_spawn(&self, angle: f32) -> Vec2 {
        let cx = WORLD_SIZE * 0.5;
        let cy = WORLD_SIZE * 0.5;
        let mut best = Vec2::new(cx + angle.cos() * 52.0, cy + angle.sin() * 52.0);
        for step in (34..105).rev() {
            let r = step as f32;
            let p = Vec2::new(cx + angle.cos() * r, cy + angle.sin() * r);
            if self.is_walkable_world(p) {
                let b = self.biome_at_world(p);
                if matches!(b, Biome::Grassland | Biome::Beach) {
                    let inland = Vec2::new(
                        cx + angle.cos() * (r - 10.0).max(36.0),
                        cy + angle.sin() * (r - 10.0).max(36.0),
                    );
                    if self.is_walkable_world(inland) {
                        return inland;
                    }
                    best = p;
                    break;
                }
            }
        }
        best
    }

    pub fn find_nearest_water(&self, from: Vec2) -> Vec2 {
        let (sx, sz) = Self::world_to_grid(from);
        for r in 2..=36_isize {
            let mut best: Option<(f32, Vec2)> = None;
            for step in 0..24 {
                let a = (step as f32 / 24.0) * std::f32::consts::TAU;
                let gx = (sx as isize + (a.cos() * r as f32) as isize)
                    .clamp(2, (self.width - 3) as isize) as usize;
                let gz = (sz as isize + (a.sin() * r as f32) as isize)
                    .clamp(2, (self.height - 3) as isize) as usize;
                if self.height_at_grid(gx, gz) < WATER_LEVEL - 0.03 {
                    let wp = Self::grid_to_world(gx, gz);
                    let d = wp.dist_sq(from);
                    if best.map(|(bd, _)| d < bd).unwrap_or(true) {
                        best = Some((d, wp));
                    }
                }
            }
            if let Some((_, wp)) = best {
                return wp;
            }
        }
        Vec2::new(18.0, 18.0)
    }

    #[inline]
    pub fn world_to_grid(p: Vec2) -> (usize, usize) {
        let gx = ((p.x / TILE_SIZE).floor() as isize).clamp(0, (MAP_GRID - 1) as isize) as usize;
        let gz = ((p.y / TILE_SIZE).floor() as isize).clamp(0, (MAP_GRID - 1) as isize) as usize;
        (gx, gz)
    }

    #[inline]
    pub fn grid_to_world(gx: usize, gz: usize) -> Vec2 {
        Vec2::new((gx as f32 + 0.5) * TILE_SIZE, (gz as f32 + 0.5) * TILE_SIZE)
    }

    #[inline]
    pub fn height_at_grid(&self, gx: usize, gz: usize) -> f32 {
        self.heights[gz * self.width + gx]
    }

    pub fn height_at_world(&self, p: Vec2) -> f32 {
        let fx = (p.x / TILE_SIZE - 0.5).clamp(0.0, (self.width - 2) as f32);
        let fz = (p.y / TILE_SIZE - 0.5).clamp(0.0, (self.height - 2) as f32);
        let x0 = fx.floor() as usize;
        let z0 = fz.floor() as usize;
        let tx = fx - x0 as f32;
        let tz = fz - z0 as f32;

        let h00 = self.height_at_grid(x0, z0);
        let h10 = self.height_at_grid(x0 + 1, z0);
        let h01 = self.height_at_grid(x0, z0 + 1);
        let h11 = self.height_at_grid(x0 + 1, z0 + 1);
        let h0 = h00 + (h10 - h00) * tx;
        let h1 = h01 + (h11 - h01) * tx;
        h0 + (h1 - h0) * tz
    }

    pub fn elevation_3d(&self, p: Vec2) -> f32 {
        let h = self.height_at_world(p);
        ((h - WATER_LEVEL).max(0.0)) * 18.0
    }

    pub fn biome_at_world(&self, p: Vec2) -> Biome {
        let (gx, gz) = Self::world_to_grid(p);
        match self.biomes[gz * self.width + gx] {
            0 => Biome::DeepWater,
            1 => Biome::ShallowWater,
            2 => Biome::Beach,
            3 => Biome::Grassland,
            4 => Biome::Forest,
            5 => Biome::Highland,
            _ => Biome::Monument,
        }
    }

    #[inline]
    pub fn is_walkable_grid(&self, gx: usize, gz: usize) -> bool {
        gx < self.width && gz < self.height && self.height_at_grid(gx, gz) >= WATER_LEVEL
    }

    #[inline]
    pub fn is_water_grid(&self, gx: usize, gz: usize) -> bool {
        gx < self.width && gz < self.height && self.height_at_grid(gx, gz) < WATER_LEVEL + 0.01
    }

    #[inline]
    pub fn is_walkable_world(&self, p: Vec2) -> bool {
        if p.x < 4.0 || p.y < 4.0 || p.x > WORLD_SIZE - 4.0 || p.y > WORLD_SIZE - 4.0 {
            return false;
        }
        self.height_at_world(p) >= WATER_LEVEL
    }

    #[inline]
    pub fn is_water_world(&self, p: Vec2) -> bool {
        if p.x < 4.0 || p.y < 4.0 || p.x > WORLD_SIZE - 4.0 || p.y > WORLD_SIZE - 4.0 {
            return false;
        }
        self.height_at_world(p) < WATER_LEVEL + 0.01
    }

    pub fn is_passable_for(&self, p: Vec2, domain: MoveDomain) -> bool {
        if p.x < 4.0 || p.y < 4.0 || p.x > WORLD_SIZE - 4.0 || p.y > WORLD_SIZE - 4.0 {
            return false;
        }
        match domain {
            MoveDomain::Air => true,
            MoveDomain::Water => self.is_water_world(p),
            MoveDomain::Land => self.is_walkable_world(p),
        }
    }

    pub fn is_buildable_world(&self, p: Vec2) -> bool {
        if !self.is_walkable_world(p) {
            return false;
        }
        if self.monuments.iter().any(|m| m.pos.dist(p) < 13.5) {
            return false;
        }
        let h = self.height_at_world(p);
        h >= WATER_LEVEL + 0.03 && h < 0.85
    }

    pub fn find_path(&self, start: Vec2, goal: Vec2, blocked: &[bool]) -> Vec<Vec2> {
        self.find_path_domain(start, goal, blocked, MoveDomain::Land)
    }

    pub fn find_path_domain(
        &self,
        start: Vec2,
        goal: Vec2,
        blocked: &[bool],
        domain: MoveDomain,
    ) -> Vec<Vec2> {
        if domain == MoveDomain::Air {
            return vec![goal];
        }

        let (sx, sz) = Self::world_to_grid(start);
        let (mut gx, mut gz) = Self::world_to_grid(goal);

        let tile_ok = |x: usize, z: usize| -> bool {
            match domain {
                MoveDomain::Land => self.is_walkable_grid(x, z),
                MoveDomain::Water => self.is_water_grid(x, z),
                MoveDomain::Air => true,
            }
        };

        let goal_blocked = domain == MoveDomain::Land && blocked[gz * self.width + gx];
        if !tile_ok(gx, gz) || goal_blocked {
            if let Some((nx, nz)) = self.nearest_passable_tile(gx, gz, 12, domain, blocked, start) {
                gx = nx;
                gz = nz;
            } else {
                return vec![];
            }
        }

        let target_world = Self::grid_to_world(gx, gz);
        if self.line_clear_domain(start, target_world, blocked, domain) {
            return vec![if domain == MoveDomain::Land
                && !goal_blocked
                && self.is_walkable_world(goal)
            {
                goal
            } else {
                target_world
            }];
        }

        let total = self.width * self.height;
        let mut g_score = vec![u32::MAX; total];
        let mut came_from = vec![u32::MAX; total];
        let mut open = BinaryHeap::new();

        let start_idx = sz * self.width + sx;
        let goal_idx = gz * self.width + gx;
        g_score[start_idx] = 0;
        open.push(AStarNode {
            idx: start_idx,
            f: octile_heuristic(sx, sz, gx, gz),
        });

        let dirs: [(isize, isize, u32); 8] = [
            (1, 0, 10),
            (-1, 0, 10),
            (0, 1, 10),
            (0, -1, 10),
            (1, 1, 14),
            (1, -1, 14),
            (-1, 1, 14),
            (-1, -1, 14),
        ];

        let mut expanded = 0_u32;
        let mut best_idx = start_idx;
        let mut best_h = octile_heuristic(sx, sz, gx, gz);

        while let Some(cur) = open.pop() {
            if cur.idx == goal_idx {
                best_idx = goal_idx;
                break;
            }
            expanded += 1;
            if expanded > 1800 {
                break;
            }
            let cx = cur.idx % self.width;
            let cz = cur.idx / self.width;
            let cur_g = g_score[cur.idx];

            let h = octile_heuristic(cx, cz, gx, gz);
            if h < best_h {
                best_h = h;
                best_idx = cur.idx;
            }

            for &(dx, dz, step_cost) in &dirs {
                let nx = cx as isize + dx;
                let nz = cz as isize + dz;
                if nx < 1
                    || nz < 1
                    || nx >= (self.width - 1) as isize
                    || nz >= (self.height - 1) as isize
                {
                    continue;
                }
                let nux = nx as usize;
                let nuz = nz as usize;
                if !tile_ok(nux, nuz) {
                    continue;
                }
                // Prevent diagonal corner-cutting across water/blocked shoreline tiles so
                // continuous world movement never snags on bilinear water edges!
                if dx != 0 && dz != 0 {
                    let ox = (cx as isize + dx) as usize;
                    let oz = (cz as isize + dz) as usize;
                    if !tile_ok(ox, cz) || !tile_ok(cx, oz) {
                        continue;
                    }
                    if domain == MoveDomain::Land
                        && (blocked[cz * self.width + ox] || blocked[oz * self.width + cx])
                    {
                        continue;
                    }
                }
                let nidx = nuz * self.width + nux;
                if domain == MoveDomain::Land && nidx != goal_idx && blocked[nidx] {
                    continue;
                }
                let ng = cur_g.saturating_add(step_cost);
                if ng < g_score[nidx] {
                    g_score[nidx] = ng;
                    came_from[nidx] = cur.idx as u32;
                    let f = ng + octile_heuristic(nux, nuz, gx, gz);
                    open.push(AStarNode { idx: nidx, f });
                }
            }
        }

        let mut rev = Vec::new();
        let mut cur = best_idx;
        while cur != start_idx && came_from[cur] != u32::MAX {
            let x = cur % self.width;
            let z = cur / self.width;
            rev.push(Self::grid_to_world(x, z));
            cur = came_from[cur] as usize;
        }
        rev.reverse();

        // Safe waypoint thinning: only drop an intermediate point if the chord is completely clear!
        if rev.len() > 2 {
            let mut thinned = Vec::with_capacity(rev.len());
            thinned.push(rev[0]);
            let mut i = 0;
            while i + 2 < rev.len() {
                if self.line_clear_domain(rev[i], rev[i + 2], blocked, domain) {
                    thinned.push(rev[i + 2]);
                    i += 2;
                } else {
                    thinned.push(rev[i + 1]);
                    i += 1;
                }
            }
            if let Some(&last) = rev.last() {
                if thinned.last().copied() != Some(last) {
                    thinned.push(last);
                }
            }
            thinned
        } else {
            rev
        }
    }

    fn line_clear_domain(&self, a: Vec2, b: Vec2, blocked: &[bool], domain: MoveDomain) -> bool {
        let dist = a.dist(b);
        let steps = (dist / 1.0).ceil().max(1.0) as usize;
        for i in 1..steps {
            let t = i as f32 / steps as f32;
            let p = Vec2::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t);
            let (gx, gz) = Self::world_to_grid(p);
            match domain {
                MoveDomain::Land => {
                    if !self.is_walkable_world(p)
                        || !self.is_walkable_grid(gx, gz)
                        || blocked[gz * self.width + gx]
                    {
                        return false;
                    }
                }
                MoveDomain::Water => {
                    if !self.is_water_world(p) || !self.is_water_grid(gx, gz) {
                        return false;
                    }
                }
                MoveDomain::Air => {}
            }
        }
        true
    }

    fn nearest_passable_tile(
        &self,
        gx: usize,
        gz: usize,
        radius: isize,
        domain: MoveDomain,
        blocked: &[bool],
        prefer_toward: Vec2,
    ) -> Option<(usize, usize)> {
        let goal_world = Self::grid_to_world(gx, gz);
        for r in 1..=radius {
            let mut best: Option<(f32, usize, usize)> = None;
            for dz in -r..=r {
                for dx in -r..=r {
                    if dx.abs().max(dz.abs()) != r {
                        continue;
                    }
                    let nx = gx as isize + dx;
                    let nz = gz as isize + dz;
                    if nx >= 1
                        && nz >= 1
                        && (nx as usize) < self.width - 1
                        && (nz as usize) < self.height - 1
                    {
                        let ux = nx as usize;
                        let uz = nz as usize;
                        let wp = Self::grid_to_world(ux, uz);
                        let ok = match domain {
                            MoveDomain::Land => {
                                self.is_walkable_grid(ux, uz)
                                    && self.is_walkable_world(wp)
                                    && !blocked[uz * self.width + ux]
                            }
                            MoveDomain::Water => {
                                self.is_water_grid(ux, uz) && self.is_water_world(wp)
                            }
                            MoveDomain::Air => true,
                        };
                        if ok {
                            // Prefer tiles closest to the goal, breaking ties toward the approaching unit
                            // so returning gatherers approach their own side of a coastal Base!
                            let score = wp.dist(goal_world) + wp.dist(prefer_toward) * 0.15;
                            if best.map(|(bs, _, _)| score < bs).unwrap_or(true) {
                                best = Some((score, ux, uz));
                            }
                        }
                    }
                }
            }
            if let Some((_, bx, bz)) = best {
                return Some((bx, bz));
            }
        }
        None
    }
}

#[derive(Copy, Clone, Eq, PartialEq)]
struct AStarNode {
    idx: usize,
    f: u32,
}

impl Ord for AStarNode {
    fn cmp(&self, other: &Self) -> Ordering {
        other.f.cmp(&self.f).then_with(|| self.idx.cmp(&other.idx))
    }
}

impl PartialOrd for AStarNode {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[inline]
fn octile_heuristic(x1: usize, z1: usize, x2: usize, z2: usize) -> u32 {
    let dx = x1.abs_diff(x2) as u32;
    let dz = z1.abs_diff(z2) as u32;
    let (min_d, max_d) = if dx < dz { (dx, dz) } else { (dz, dx) };
    min_d * 14 + (max_d - min_d) * 10
}

fn hash2d(x: i32, y: i32) -> f32 {
    let mut n = x
        .wrapping_mul(374761393)
        .wrapping_add(y.wrapping_mul(668265263));
    n = (n ^ (n >> 13)).wrapping_mul(1274126177);
    n ^= n >> 16;
    ((n as u32) & 0x00ff_ffff) as f32 / 16777215.0
}

fn value_noise(x: f32, y: f32) -> f32 {
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let fx = x - ix as f32;
    let fy = y - iy as f32;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uy = fy * fy * (3.0 - 2.0 * fy);

    let a = hash2d(ix, iy);
    let b = hash2d(ix + 1, iy);
    let c = hash2d(ix, iy + 1);
    let d = hash2d(ix + 1, iy + 1);

    let top = a + (b - a) * ux;
    let bot = c + (d - c) * ux;
    top + (bot - top) * uy
}
