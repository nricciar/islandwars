use crate::SimWorld;
use crate::map::WORLD_SIZE;
use crate::types::{TICK_DT, UnitOrder, Vec2};

pub fn step_movement(world: &mut SimWorld) {
    let n = world.units.len();
    if n == 0 {
        return;
    }

    // Snapshot positions for clean symmetric separation forces
    let positions: Vec<Vec2> = world.units.iter().map(|u| u.pos).collect();
    let mut deltas = vec![Vec2::ZERO; n];

    for i in 0..n {
        let u = &mut world.units[i];
        if u.swing_timer > 0.0 {
            u.swing_timer = (u.swing_timer - TICK_DT * 3.0).max(0.0);
        }
        if u.repath_cd > 0 {
            u.repath_cd -= 1;
        }

        // Follow path waypoints
        let mut desired = Vec2::ZERO;
        while let Some(&wp) = u.path.first() {
            let diff = wp.sub(u.pos);
            let dist = diff.len();
            if dist < 0.9 {
                u.path.remove(0);
            } else {
                desired = diff.scale(1.0 / dist);
                u.yaw = desired.angle();
                break;
            }
        }

        // If arrived at MoveTo / AttackMove destination, clear order
        if u.path.is_empty() {
            if let UnitOrder::MoveTo(dest) | UnitOrder::AttackMove(dest) = u.order {
                if u.pos.dist(dest) < 2.5 {
                    u.order = UnitOrder::None;
                }
            }
        }

        // Soft separation from nearby units
        let mut sep = Vec2::ZERO;
        for j in 0..n {
            if i == j {
                continue;
            }
            let diff = positions[i].sub(positions[j]);
            let d2 = diff.len_sq();
            if d2 < 2.25 && d2 > 1e-5 {
                let d = d2.sqrt();
                let strength = (1.5 - d) / 1.5;
                sep = sep.add(diff.scale(strength / d));
            }
        }

        let speed = u.move_speed * TICK_DT;
        let step = desired.scale(speed).add(sep.scale(speed * 0.45));
        deltas[i] = step;
    }

    for i in 0..n {
        let step = deltas[i];
        if step.len_sq() < 1e-7 {
            continue;
        }
        let cur = world.units[i].pos;
        let cand = Vec2::new(
            (cur.x + step.x).clamp(4.0, WORLD_SIZE - 4.0),
            (cur.y + step.y).clamp(4.0, WORLD_SIZE - 4.0),
        );
        if world.map.is_walkable_world(cand) {
            world.units[i].pos = cand;
        } else {
            // Try sliding along X or Y individually along shoreline
            let cx = Vec2::new(cand.x, cur.y);
            let cy = Vec2::new(cur.x, cand.y);
            if world.map.is_walkable_world(cx) {
                world.units[i].pos = cx;
            } else if world.map.is_walkable_world(cy) {
                world.units[i].pos = cy;
            }
        }
    }
}
