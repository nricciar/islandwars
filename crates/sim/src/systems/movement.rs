use rand::Rng;

use crate::SimWorld;
use crate::map::WORLD_SIZE;
use crate::types::*;

pub fn step_movement(world: &mut SimWorld) {
    let n = world.units.len();
    if n == 0 {
        return;
    }

    // 1. Update NPC Boss / Wildlife patrol movement & TTL
    let mut expired_ids = Vec::new();
    let launch_pos = world
        .map
        .monument_pos(MonumentKind::LaunchSite)
        .unwrap_or(world.map.monument_center);

    for i in 0..n {
        if let Some(ttl) = world.units[i].ttl_ticks.as_mut() {
            if *ttl == 0 {
                expired_ids.push(world.units[i].id);
                continue;
            }
            *ttl -= 1;
        }

        let kind = world.units[i].kind;
        let upos = world.units[i].pos;

        match kind {
            UnitKind::PatrolHeli => {
                // Patrol Helicopter sweeps across the island in dramatic arcs & hunts geared targets
                if world.tick % 40 == 0 {
                    world.push_ping(upos, PingKind::Boss, BOSS_FACTION, 45);
                }
                if world.units[i].path.is_empty() {
                    // Pick an active clan base or monument to sweep over
                    let target = if world.rng.gen_bool(0.65) {
                        world
                            .buildings
                            .iter()
                            .filter(|b| b.kind == BuildingKind::Base)
                            .nth(world.rng.gen_range(0..world.buildings.len().max(1)))
                            .map(|b| b.pos)
                            .unwrap_or(world.map.monument_center)
                    } else {
                        Vec2::new(
                            world.rng.gen_range(40.0..(WORLD_SIZE - 40.0)),
                            world.rng.gen_range(40.0..(WORLD_SIZE - 40.0)),
                        )
                    };
                    world.units[i].path = vec![target];
                }
            }
            UnitKind::BradleyApc => {
                // Orbit around Launch Site!
                if world.units[i].path.is_empty()
                    && !matches!(world.units[i].order, UnitOrder::AttackEntity(_))
                {
                    let ang: f32 = world.rng.gen_range(0.0..std::f32::consts::TAU);
                    let wp = Vec2::new(
                        launch_pos.x + ang.cos() * 14.0,
                        launch_pos.y + ang.sin() * 14.0,
                    );
                    if world.map.is_walkable_world(wp) {
                        world.units[i].path = vec![wp];
                    }
                }
            }
            UnitKind::Bear => {
                if matches!(world.units[i].order, UnitOrder::None) && world.units[i].repath_cd == 0
                {
                    // Wild forest hazard: mauls careless survivors wandering outside base yards
                    let prey = world
                        .units
                        .iter()
                        .filter(|u| {
                            !u.faction.is_npc_hazard()
                                && u.kind == UnitKind::Survivor
                                && u.pos.dist(upos) < 14.0
                                && !world.buildings.iter().any(|b| {
                                    b.kind == BuildingKind::Base && b.pos.dist(u.pos) < 16.0
                                })
                        })
                        .min_by(|a, b| {
                            a.pos
                                .dist_sq(upos)
                                .partial_cmp(&b.pos.dist_sq(upos))
                                .unwrap_or(std::cmp::Ordering::Equal)
                        })
                        .map(|u| (u.id, u.pos));
                    if let Some((pid, ppos)) = prey {
                        world.units[i].order = UnitOrder::AttackEntity(pid);
                        world.units[i].path = vec![ppos];
                    } else if world.units[i].path.is_empty() {
                        let ang: f32 = world.rng.gen_range(0.0..std::f32::consts::TAU);
                        let wp = Vec2::new(upos.x + ang.cos() * 12.0, upos.y + ang.sin() * 12.0);
                        if world.map.is_walkable_world(wp) {
                            world.units[i].path = vec![wp];
                        }
                    }
                    world.units[i].repath_cd = 20;
                }
            }
            UnitKind::Grub => {
                // Sneaky door-camper relentlessly hunts nearest clan survivor!
                if matches!(world.units[i].order, UnitOrder::None) && world.units[i].repath_cd == 0
                {
                    if let Some(target) = world
                        .units
                        .iter()
                        .filter(|u| !u.faction.is_npc_hazard() && u.kind == UnitKind::Survivor)
                        .min_by(|a, b| {
                            a.pos
                                .dist_sq(upos)
                                .partial_cmp(&b.pos.dist_sq(upos))
                                .unwrap_or(std::cmp::Ordering::Equal)
                        })
                    {
                        let tid = target.id;
                        let tpos = target.pos;
                        world.units[i].order = UnitOrder::AttackEntity(tid);
                        world.units[i].path = world.map.find_path(upos, tpos, &world.blocked_grid);
                    }
                    world.units[i].repath_cd = 20;
                }
            }
            _ => {}
        }
    }

    if !expired_ids.is_empty() {
        for eid in &expired_ids {
            if let Some(u) = world.units.iter().find(|u| u.id == *eid) {
                if u.kind == UnitKind::PatrolHeli {
                    world.push_event(
                        EventSeverity::Info,
                        "Patrol Helicopter departed the island airspace.".into(),
                        None,
                    );
                }
            }
        }
        world.units.retain(|u| !expired_ids.contains(&u.id));
    }

    let n = world.units.len();
    if n == 0 {
        return;
    }

    let positions: Vec<(Vec2, MoveDomain)> = world
        .units
        .iter()
        .map(|u| (u.pos, u.kind.domain()))
        .collect();
    let mut deltas = vec![Vec2::ZERO; n];

    let is_night = world.is_night();

    for i in 0..n {
        let u = &mut world.units[i];
        if u.swing_timer > 0.0 {
            u.swing_timer = (u.swing_timer - TICK_DT * 3.0).max(0.0);
        }
        if u.repath_cd > 0 {
            u.repath_cd -= 1;
        }
        if u.recent_hit_cd > 0 {
            u.recent_hit_cd -= 1;
        }

        let mut desired = Vec2::ZERO;
        while let Some(&wp) = u.path.first() {
            let diff = wp.sub(u.pos);
            let dist = diff.len();
            if dist < 1.1 {
                u.path.remove(0);
            } else {
                desired = diff.scale(1.0 / dist);
                u.yaw = desired.angle();
                break;
            }
        }

        if u.path.is_empty() {
            if let UnitOrder::MoveTo(dest) | UnitOrder::AttackMove(dest) = u.order {
                if u.pos.dist(dest) < 3.5 {
                    u.order = UnitOrder::None;
                    u.attack_move_dest = None;
                }
            }
        }

        let mut sep = Vec2::ZERO;
        let my_domain = positions[i].1;
        for j in 0..n {
            if i == j || positions[j].1 != my_domain {
                continue;
            }
            let diff = positions[i].0.sub(positions[j].0);
            let d2 = diff.len_sq();
            let sep_r = if u.kind.is_vehicle() { 3.0 } else { 1.5 };
            if d2 < sep_r * sep_r && d2 > 1e-5 {
                let d = d2.sqrt();
                let strength = (sep_r - d) / sep_r;
                sep = sep.add(diff.scale(strength / d));
            }
        }

        let night_mult = if is_night && u.kind == UnitKind::Survivor {
            1.15
        } else {
            1.0
        };
        let speed = u.move_speed * night_mult * TICK_DT;
        let step = desired.scale(speed).add(sep.scale(speed * 0.45));
        deltas[i] = step;
    }

    // Apply movement per domain + Armored Car Roadkill ramming!
    let mut roadkills: Vec<(EntityId, FactionId, EntityId, Vec2)> = Vec::new();

    for i in 0..n {
        let step = deltas[i];
        if step.len_sq() < 1e-7 {
            continue;
        }
        let cur = world.units[i].pos;
        let domain = world.units[i].kind.domain();
        let cand = Vec2::new(
            (cur.x + step.x).clamp(6.0, WORLD_SIZE - 6.0),
            (cur.y + step.y).clamp(6.0, WORLD_SIZE - 6.0),
        );
        if world.map.is_passable_for(cand, domain) {
            world.units[i].pos = cand;
        } else if domain != MoveDomain::Air {
            let cx = Vec2::new(cand.x, cur.y);
            let cy = Vec2::new(cur.x, cand.y);
            if world.map.is_passable_for(cx, domain) {
                world.units[i].pos = cx;
            } else if world.map.is_passable_for(cy, domain) {
                world.units[i].pos = cy;
            } else if !world.units[i].path.is_empty() {
                // Snagged on an impassable shoreline/cliff edge: clear path to trigger clean A* detour!
                world.units[i].path.clear();
                world.units[i].repath_cd = world.units[i].repath_cd.min(4);
            }
        }

        // Armored Car roadkill ramming!
        if world.units[i].kind == UnitKind::ArmoredCar && world.tick % 8 == 0 && step.len() > 0.15 {
            let cpos = world.units[i].pos;
            let cfaction = world.units[i].faction;
            let cid = world.units[i].id;
            for j in 0..n {
                if i == j {
                    continue;
                }
                let victim = &world.units[j];
                if victim.faction != cfaction
                    && matches!(
                        victim.kind,
                        UnitKind::Survivor | UnitKind::Grub | UnitKind::Bear
                    )
                    && victim.pos.dist(cpos) <= 2.3
                {
                    roadkills.push((victim.id, cfaction, cid, victim.pos));
                }
            }
        }
    }

    for (vid, cfaction, cid, vpos) in roadkills {
        if let Some(u) = world.units.iter_mut().find(|u| u.id == vid) {
            u.hp -= 45.0;
            u.recent_hit_cd = 120;
            u.last_hit_by = Some((cfaction, Some(cid)));
            if u.hp > 0.0
                && matches!(
                    u.order,
                    UnitOrder::None | UnitOrder::Gather(_) | UnitOrder::ReturnToTc
                )
            {
                u.order = UnitOrder::AttackEntity(cid);
            }
            world.push_fx(FxKind::Roadkill, vpos, 45, cfaction.0);
        }
    }
}
