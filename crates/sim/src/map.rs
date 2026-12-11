use std::cmp::Ordering;
use std::collections::BinaryHeap;

use rand::Rng;
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};

use crate::types::{EntityId, ResourceKind, ResourceNode, Vec2};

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
    pub spawn_points: Vec<Vec2>,
}

impl IslandMap {
    pub fn generate(rng: &mut ChaCha8Rng) -> (Self, Vec<ResourceNode>, u32) {
        let w = MAP_GRID;
        let h = MAP_GRID;
        let mut heights = vec![0.0_f32; w * h];
        let mut biomes = vec![0_u8; w * h];

        // Random phase offsets for multi-octave deterministic value noise
        let ox1: f32 = rng.gen_range(0.0..1000.0);
        let oy1: f32 = rng.gen_range(0.0..1000.0);
        let ox2: f32 = rng.gen_range(0.0..1000.0);
        let oy2: f32 = rng.gen_range(0.0..1000.0);
        let ox3: f32 = rng.gen_range(0.0..1000.0);
        let oy3: f32 = rng.gen_range(0.0..1000.0);

        let cx = (w as f32) * 0.5;
        let cy = (h as f32) * 0.5;
        let max_r = cx * 0.88;

        for gz in 0..h {
            for gx in 0..w {
                let dx = (gx as f32 - cx) / max_r;
                let dy = (gz as f32 - cy) / max_r;
                let dist = (dx * dx + dy * dy).sqrt();

                // Radial island silhouette with slight organic warp
                let warp = (value_noise(gx as f32 * 0.045 + ox1, gz as f32 * 0.045 + oy1) - 0.5) * 0.24;
                let radial = (1.0 - (dist + warp).max(0.0).powf(1.85)).clamp(0.0, 1.0);

                let n1 = value_noise(gx as f32 * 0.055 + ox1, gz as f32 * 0.055 + oy1);
                let n2 = value_noise(gx as f32 * 0.12 + ox2, gz as f32 * 0.12 + oy2);
                let n3 = value_noise(gx as f32 * 0.26 + ox3, gz as f32 * 0.26 + oy3);
                let fbm = n1 * 0.55 + n2 * 0.30 + n3 * 0.15;

                let mut elev = (radial * (0.48 + fbm * 0.62)).clamp(0.0, 1.0);

                // Carve a clean central plateau for "The Dome" monument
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
            spawn_points: Vec::new(),
        };

        // Pick 3 well-separated coastal/grassland spawn points around the island
        // Player: South-West, Red Raiders: North-East, Iron Syndicate: North-West / South-East
        let base_angle: f32 = rng.gen_range(0.0..std::f32::consts::TAU);
        let angles = [
            base_angle,
            base_angle + std::f32::consts::TAU / 3.0,
            base_angle + 2.0 * std::f32::consts::TAU / 3.0,
        ];
        for &ang in &angles {
            let sp = map.find_coastal_spawn(ang);
            map.spawn_points.push(sp);
        }

        // Populate resource nodes across the island
        let mut nodes = Vec::new();
        let mut next_id = 100_u32;

        // Guarantee starter Wood + Stone right near each spawn point so early wipe feels snappy
        for &sp in &map.spawn_points {
            for i in 0..5 {
                let a = (i as f32) * 1.25 + 0.3;
                let d = 7.5 + (i % 2) as f32 * 3.0;
                let p = Vec2::new(sp.x + a.cos() * d, sp.y + a.sin() * d);
                if map.is_walkable_world(p) {
                    nodes.push(ResourceNode {
                        id: EntityId(next_id),
                        kind: ResourceKind::Wood,
                        pos: p,
                        amount: 160,
                        max_amount: 160,
                        scale: rng.gen_range(0.9..1.2),
                        respawn_ticks: 0,
                    });
                    next_id += 1;
                }
            }
            for i in 0..3 {
                let a = (i as f32) * 2.1 + 1.0;
                let d = 9.5;
                let p = Vec2::new(sp.x + a.cos() * d, sp.y + a.sin() * d);
                if map.is_walkable_world(p) {
                    nodes.push(ResourceNode {
                        id: EntityId(next_id),
                        kind: ResourceKind::Stone,
                        pos: p,
                        amount: 140,
                        max_amount: 140,
                        scale: rng.gen_range(0.9..1.15),
                        respawn_ticks: 0,
                    });
                    next_id += 1;
                }
            }
        }

        // Rich Scrap + Metal ring around the central Dome Monument (high-stakes hotspot!)
        for i in 0..10 {
            let a = (i as f32 / 10.0) * std::f32::consts::TAU;
            let d = if i % 2 == 0 { 11.0 } else { 15.0 };
            let p = Vec2::new(
                monument_center.x + a.cos() * d,
                monument_center.y + a.sin() * d,
            );
            let kind = if i % 3 == 0 {
                ResourceKind::Metal
            } else {
                ResourceKind::Scrap
            };
            nodes.push(ResourceNode {
                id: EntityId(next_id),
                kind,
                pos: p,
                amount: if kind == ResourceKind::Scrap { 130 } else { 150 },
                max_amount: if kind == ResourceKind::Scrap { 130 } else { 150 },
                scale: 1.1,
                respawn_ticks: 0,
            });
            next_id += 1;
        }

        // Scatter natural forests, stone/metal boulders, and roadside scrap across the island
        let mut attempts = 0;
        while nodes.len() < 210 && attempts < 2400 {
            attempts += 1;
            let x = rng.gen_range(16.0..(WORLD_SIZE - 16.0));
            let y = rng.gen_range(16.0..(WORLD_SIZE - 16.0));
            let p = Vec2::new(x, y);
            if !map.is_walkable_world(p) {
                continue;
            }
            // Keep immediate spawn clearings & monument center clear
            if map.spawn_points.iter().any(|sp| sp.dist(p) < 6.0) {
                continue;
            }
            if p.dist(monument_center) < 9.5 {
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
                    if roll < 0.45 {
                        ResourceKind::Metal
                    } else if roll < 0.85 {
                        ResourceKind::Stone
                    } else {
                        ResourceKind::Scrap
                    }
                }
                Biome::Grassland => {
                    if roll < 0.50 {
                        ResourceKind::Wood
                    } else if roll < 0.74 {
                        ResourceKind::Stone
                    } else if roll < 0.88 {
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

            let amt = match kind {
                ResourceKind::Wood => 180,
                ResourceKind::Stone => 150,
                ResourceKind::Metal => 140,
                ResourceKind::Scrap => 95,
            };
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

    fn find_coastal_spawn(&self, angle: f32) -> Vec2 {
        let cx = WORLD_SIZE * 0.5;
        let cy = WORLD_SIZE * 0.5;
        // Walk inward from ocean until we hit comfortable beach/grassland
        let mut best = Vec2::new(cx + angle.cos() * 48.0, cy + angle.sin() * 48.0);
        for step in (28..105).rev() {
            let r = step as f32;
            let p = Vec2::new(cx + angle.cos() * r, cy + angle.sin() * r);
            if self.is_walkable_world(p) {
                let b = self.biome_at_world(p);
                if matches!(b, Biome::Grassland | Biome::Beach) {
                    // Step slightly further inland so there's room for a base
                    let inland = Vec2::new(
                        cx + angle.cos() * (r - 12.0).max(32.0),
                        cy + angle.sin() * (r - 12.0).max(32.0),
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

    #[inline]
    pub fn world_to_grid(p: Vec2) -> (usize, usize) {
        let gx = ((p.x / TILE_SIZE).floor() as isize).clamp(0, (MAP_GRID - 1) as isize) as usize;
        let gz = ((p.y / TILE_SIZE).floor() as isize).clamp(0, (MAP_GRID - 1) as isize) as usize;
        (gx, gz)
    }

    #[inline]
    pub fn grid_to_world(gx: usize, gz: usize) -> Vec2 {
        Vec2::new(
            (gx as f32 + 0.5) * TILE_SIZE,
            (gz as f32 + 0.5) * TILE_SIZE,
        )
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

    /// World Y coordinate in 3D space (matching Three.js terrain displacement).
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
    pub fn is_walkable_world(&self, p: Vec2) -> bool {
        if p.x < 4.0 || p.y < 4.0 || p.x > WORLD_SIZE - 4.0 || p.y > WORLD_SIZE - 4.0 {
            return false;
        }
        self.height_at_world(p) >= WATER_LEVEL
    }

    pub fn is_buildable_world(&self, p: Vec2) -> bool {
        if !self.is_walkable_world(p) {
            return false;
        }
        // Cannot build directly inside the central Monument Dome ring
        if p.dist(self.monument_center) < 13.5 {
            return false;
        }
        let h = self.height_at_world(p);
        h >= WATER_LEVEL + 0.03 && h < 0.85
    }

    /// Fast bounded A* pathfinder avoiding water and blocked cells.
    pub fn find_path(&self, start: Vec2, goal: Vec2, blocked: &[bool]) -> Vec<Vec2> {
        let (sx, sz) = Self::world_to_grid(start);
        let (mut gx, mut gz) = Self::world_to_grid(goal);

        // If goal tile is unwalkable, snap to nearest walkable neighbor
        if !self.is_walkable_grid(gx, gz) {
            if let Some((nx, nz)) = self.nearest_walkable_tile(gx, gz, 8) {
                gx = nx;
                gz = nz;
            } else {
                return vec![];
            }
        }

        // Quick line-of-sight check: if straight line is completely clear, skip A*!
        if self.line_clear(start, Self::grid_to_world(gx, gz), blocked) {
            return vec![goal];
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
            if expanded > 1600 {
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
                if nx < 1 || nz < 1 || nx >= (self.width - 1) as isize || nz >= (self.height - 1) as isize {
                    continue;
                }
                let nux = nx as usize;
                let nuz = nz as usize;
                if !self.is_walkable_grid(nux, nuz) {
                    continue;
                }
                let nidx = nuz * self.width + nux;
                if nidx != goal_idx && blocked[nidx] {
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

        // Thin waypoints slightly so unit steering feels organic
        if rev.len() > 2 {
            let mut thinned = Vec::with_capacity(rev.len() / 2 + 2);
            for (i, &wp) in rev.iter().enumerate() {
                if i % 2 == 0 || i == rev.len() - 1 {
                    thinned.push(wp);
                }
            }
            thinned
        } else {
            rev
        }
    }

    fn line_clear(&self, a: Vec2, b: Vec2, blocked: &[bool]) -> bool {
        let dist = a.dist(b);
        let steps = (dist / 1.2).ceil().max(1.0) as usize;
        for i in 1..steps {
            let t = i as f32 / steps as f32;
            let p = Vec2::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t);
            let (gx, gz) = Self::world_to_grid(p);
            if !self.is_walkable_grid(gx, gz) || blocked[gz * self.width + gx] {
                return false;
            }
        }
        true
    }

    fn nearest_walkable_tile(&self, gx: usize, gz: usize, radius: isize) -> Option<(usize, usize)> {
        for r in 1..=radius {
            for dz in -r..=r {
                for dx in -r..=r {
                    let nx = gx as isize + dx;
                    let nz = gz as isize + dz;
                    if nx >= 0 && nz >= 0 && (nx as usize) < self.width && (nz as usize) < self.height {
                        if self.is_walkable_grid(nx as usize, nz as usize) {
                            return Some((nx as usize, nz as usize));
                        }
                    }
                }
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
    let mut n = x.wrapping_mul(374761393).wrapping_add(y.wrapping_mul(668265263));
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
