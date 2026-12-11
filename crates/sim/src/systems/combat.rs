use rand::Rng;

use crate::SimWorld;
use crate::types::*;

pub fn step_combat_and_projectiles(world: &mut SimWorld) {
    let mut pending_damage_units: Vec<(EntityId, FactionId, Option<EntityId>, f32)> = Vec::new();
    let mut pending_damage_buildings: Vec<(EntityId, FactionId, f32)> = Vec::new();

    // 1. Units, Vehicles & Bosses attacking
    let unit_count = world.units.len();
    for i in 0..unit_count {
        if world.units[i].attack_cd > 0 {
            world.units[i].attack_cd -= 1;
        }

        let unit_id = world.units[i].id;
        let faction = world.units[i].faction;
        let kind = world.units[i].kind;
        let upos = world.units[i].pos;

        // ---- PATROL HELI & BRADLEY APC BOSS AUTO-TARGETING ----
        if kind == UnitKind::PatrolHeli {
            if world.units[i].attack_cd == 0 {
                // Hunts armed/geared clan units or evolved bases (classic Rust Heli aggro!)
                let target_u = world
                    .units
                    .iter()
                    .filter(|u| {
                        !u.faction.is_npc_hazard()
                            && (u.weapon >= WeaponKind::Bow || u.has_armor || u.kind.is_vehicle())
                            && u.pos.dist(upos) <= 28.0
                    })
                    .min_by(|a, b| {
                        a.pos
                            .dist_sq(upos)
                            .partial_cmp(&b.pos.dist_sq(upos))
                            .unwrap_or(std::cmp::Ordering::Equal)
                    })
                    .map(|u| (u.id, u.pos));

                if let Some((tid, tpos)) = target_u {
                    world.units[i].attack_cd = 16;
                    world.units[i].yaw = tpos.sub(upos).angle();
                    let dir = tpos.sub(upos).normalize();
                    let pid = world.alloc_id();
                    world.projectiles.push(Projectile {
                        id: pid,
                        faction: BOSS_FACTION,
                        attacker_unit_id: Some(unit_id),
                        kind: ProjectileKind::Missile,
                        pos: upos,
                        altitude: 13.0,
                        vel: dir.scale(34.0),
                        target_pos: tpos,
                        target_id: Some(tid),
                        damage: 34.0,
                        building_damage: 45.0,
                        splash_radius: 4.5,
                        ttl_ticks: 40,
                    });
                    world.push_fx(FxKind::MissileLaunch, upos, 0, BOSS_FACTION.0);
                }
            }
            continue;
        }

        if kind == UnitKind::BradleyApc {
            if world.units[i].attack_cd == 0 {
                let target_u = world
                    .units
                    .iter()
                    .filter(|u| !u.faction.is_npc_hazard() && u.pos.dist(upos) <= 24.0)
                    .min_by(|a, b| {
                        a.pos
                            .dist_sq(upos)
                            .partial_cmp(&b.pos.dist_sq(upos))
                            .unwrap_or(std::cmp::Ordering::Equal)
                    })
                    .map(|u| (u.id, u.pos));
                if let Some((tid, tpos)) = target_u {
                    world.units[i].attack_cd = 22;
                    world.units[i].yaw = tpos.sub(upos).angle();
                    let dir = tpos.sub(upos).normalize();
                    let pid = world.alloc_id();
                    world.projectiles.push(Projectile {
                        id: pid,
                        faction: BOSS_FACTION,
                        attacker_unit_id: Some(unit_id),
                        kind: ProjectileKind::Missile,
                        pos: upos,
                        altitude: 1.8,
                        vel: dir.scale(38.0),
                        target_pos: tpos,
                        target_id: Some(tid),
                        damage: 42.0,
                        building_damage: 60.0,
                        splash_radius: 4.0,
                        ttl_ticks: 35,
                    });
                    world.push_fx(FxKind::MissileLaunch, upos, 0, BOSS_FACTION.0);
                }
            }
            continue;
        }

        let UnitOrder::AttackEntity(target_id) = world.units[i].order else {
            continue;
        };

        let weapon = world.units[i].weapon;
        let satchels = world.units[i].satchels;
        let dmg_mult = if world.faction_has_perk(faction, ClanPerk::IncendiaryAmmo) {
            1.30
        } else {
            1.0
        };

        let unit_target = world
            .units
            .iter()
            .find(|u| u.id == target_id && u.faction != faction)
            .map(|u| (u.pos, 0.9_f32, false, u.kind.hover_altitude()));
        let target_info = unit_target.or_else(|| {
            world
                .buildings
                .iter()
                .find(|b| b.id == target_id && b.faction != faction)
                .map(|b| (b.pos, b.kind.footprint_radius(), true, 1.5))
        });

        let Some((tpos, target_rad, is_building, _target_alt)) = target_info else {
            world.units[i].order = UnitOrder::None;
            world.units[i].path.clear();
            continue;
        };

        let dist = upos.dist(tpos);
        let use_satchel = kind == UnitKind::Survivor && is_building && satchels > 0;
        let base_range = world.units[i].combat_range();
        let effective_range = if use_satchel {
            10.5 + target_rad
        } else {
            base_range + target_rad
        };

        if dist <= effective_range {
            world.units[i].path.clear();
            world.units[i].yaw = tpos.sub(upos).angle();

            if world.units[i].attack_cd == 0 {
                world.units[i].swing_timer = 1.0;

                if use_satchel {
                    let has_c4 = world.faction_has_perk(faction, ClanPerk::C4Mastery);
                    world.units[i].satchels -= 1;
                    world.units[i].attack_cd = 26;
                    let dir = tpos.sub(upos).normalize();
                    let pid = world.alloc_id();
                    world.projectiles.push(Projectile {
                        id: pid,
                        faction,
                        attacker_unit_id: Some(unit_id),
                        kind: ProjectileKind::Satchel,
                        pos: upos,
                        altitude: 1.5,
                        vel: dir.scale(16.0),
                        target_pos: tpos,
                        target_id: Some(target_id),
                        damage: (if has_c4 { 85.0 } else { 55.0 }) * dmg_mult,
                        building_damage: (if has_c4 { 360.0 } else { 220.0 }) * dmg_mult,
                        splash_radius: if has_c4 { 9.0 } else { 6.5 },
                        ttl_ticks: 45,
                    });
                    world.push_fx(FxKind::Muzzle, upos, 0, 3);
                } else if kind == UnitKind::HotAirBalloon {
                    // Hot Air Balloon drops explosive siege bombs!
                    world.units[i].attack_cd = 26;
                    let dir = tpos.sub(upos).normalize();
                    let pid = world.alloc_id();
                    world.projectiles.push(Projectile {
                        id: pid,
                        faction,
                        attacker_unit_id: Some(unit_id),
                        kind: ProjectileKind::Bomb,
                        pos: upos,
                        altitude: 12.5,
                        vel: dir.scale(18.0),
                        target_pos: tpos,
                        target_id: Some(target_id),
                        damage: 45.0 * dmg_mult,
                        building_damage: 145.0 * dmg_mult,
                        splash_radius: 5.8,
                        ttl_ticks: 35,
                    });
                    world.push_fx(FxKind::Muzzle, upos, 3, faction.0);
                } else if kind == UnitKind::Minicopter {
                    world.units[i].attack_cd = 10;
                    let dir = tpos.sub(upos).normalize();
                    let pid = world.alloc_id();
                    world.projectiles.push(Projectile {
                        id: pid,
                        faction,
                        attacker_unit_id: Some(unit_id),
                        kind: ProjectileKind::Bullet,
                        pos: upos,
                        altitude: 8.0,
                        vel: dir.scale(56.0),
                        target_pos: tpos,
                        target_id: Some(target_id),
                        damage: 34.0 * dmg_mult,
                        building_damage: 26.0 * dmg_mult,
                        splash_radius: 0.0,
                        ttl_ticks: 30,
                    });
                    world.push_fx(FxKind::Muzzle, upos, 4, faction.0);
                    if world.tick % 4 == 0 {
                        world.push_ping(upos, PingKind::Gunshot, faction, 50);
                    }
                } else if kind == UnitKind::Gunboat || kind == UnitKind::ArmoredCar {
                    world.units[i].attack_cd = if kind == UnitKind::Gunboat { 13 } else { 11 };
                    let dir = tpos.sub(upos).normalize();
                    let pid = world.alloc_id();
                    world.projectiles.push(Projectile {
                        id: pid,
                        faction,
                        attacker_unit_id: Some(unit_id),
                        kind: ProjectileKind::Bullet,
                        pos: upos,
                        altitude: 1.6,
                        vel: dir.scale(52.0),
                        target_pos: tpos,
                        target_id: Some(target_id),
                        damage: (if kind == UnitKind::Gunboat {
                            34.0
                        } else {
                            26.0
                        }) * dmg_mult,
                        building_damage: (if kind == UnitKind::Gunboat {
                            32.0
                        } else {
                            22.0
                        }) * dmg_mult,
                        splash_radius: 0.0,
                        ttl_ticks: 32,
                    });
                    world.push_fx(FxKind::Muzzle, upos, 3, faction.0);
                } else if kind == UnitKind::Bear {
                    world.units[i].attack_cd = 18;
                    if !is_building {
                        pending_damage_units.push((target_id, faction, Some(unit_id), 28.0));
                        world.push_fx(FxKind::Hit, tpos, 28, 0);
                    }
                } else if kind == UnitKind::Grub {
                    // DB Shotgun ambush burst!
                    world.units[i].attack_cd = 26;
                    let dir = tpos.sub(upos).normalize();
                    let pid = world.alloc_id();
                    world.projectiles.push(Projectile {
                        id: pid,
                        faction,
                        attacker_unit_id: Some(unit_id),
                        kind: ProjectileKind::Bullet,
                        pos: upos,
                        altitude: 1.3,
                        vel: dir.scale(46.0),
                        target_pos: tpos,
                        target_id: Some(target_id),
                        damage: 54.0,
                        building_damage: 14.0,
                        splash_radius: 0.0,
                        ttl_ticks: 18,
                    });
                    world.push_fx(FxKind::Muzzle, upos, 3, BOSS_FACTION.0);
                    world.push_ping(upos, PingKind::Gunshot, BOSS_FACTION, 60);
                } else if weapon == WeaponKind::Rock {
                    world.units[i].attack_cd = weapon.cooldown_ticks();
                    if is_building {
                        pending_damage_buildings.push((
                            target_id,
                            faction,
                            weapon.building_damage() * dmg_mult,
                        ));
                    } else {
                        pending_damage_units.push((
                            target_id,
                            faction,
                            Some(unit_id),
                            weapon.damage() * dmg_mult,
                        ));
                    }
                    world.push_fx(FxKind::Hit, tpos, (weapon.damage() * dmg_mult) as i32, 0);
                } else {
                    world.units[i].attack_cd = weapon.cooldown_ticks();
                    let dir = tpos.sub(upos).normalize();
                    let speed = weapon.projectile_speed();
                    let pkind = if weapon == WeaponKind::Bow {
                        ProjectileKind::Arrow
                    } else {
                        ProjectileKind::Bullet
                    };
                    let pid = world.alloc_id();
                    world.projectiles.push(Projectile {
                        id: pid,
                        faction,
                        attacker_unit_id: Some(unit_id),
                        kind: pkind,
                        pos: upos,
                        altitude: 1.4,
                        vel: dir.scale(speed),
                        target_pos: tpos,
                        target_id: Some(target_id),
                        damage: weapon.damage() * dmg_mult,
                        building_damage: weapon.building_damage() * dmg_mult,
                        splash_radius: 0.0,
                        ttl_ticks: 35,
                    });
                    world.push_fx(FxKind::Muzzle, upos, weapon as i32, faction.0);
                    if weapon >= WeaponKind::Revolver && world.tick % 4 == 0 {
                        world.push_ping(upos, PingKind::Gunshot, faction, 55);
                    }
                }
            }
        } else if world.units[i].path.is_empty() || world.units[i].repath_cd == 0 {
            let domain = kind.domain();
            let path = world
                .map
                .find_path_domain(upos, tpos, &world.blocked_grid, domain);
            world.units[i].path = path;
            world.units[i].repath_cd = 16;
        }
    }

    // 2. Automated Building Defenses: WatchTowers, Evolved Base Roof Peaks, AND SAM SITES!
    let b_count = world.buildings.len();
    for bi in 0..b_count {
        if world.buildings[bi].attack_cd > 0 {
            world.buildings[bi].attack_cd -= 1;
        }
        if world.buildings[bi].attack_cd > 0 {
            continue;
        }

        let bkind = world.buildings[bi].kind;
        let bpos = world.buildings[bi].pos;
        let bfaction = world.buildings[bi].faction;

        // SAM SITE: Long-range homing missiles against enemy Minicopters, Balloons & Patrol Heli!
        if bkind == BuildingKind::SamSite {
            let air_target = world
                .units
                .iter()
                .filter(|u| u.faction != bfaction && u.kind.is_flying() && u.pos.dist(bpos) <= 38.0)
                .min_by(|a, b| {
                    a.pos
                        .dist_sq(bpos)
                        .partial_cmp(&b.pos.dist_sq(bpos))
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .map(|u| (u.id, u.pos, u.kind.hover_altitude()));

            if let Some((tid, tpos, talt)) = air_target {
                world.buildings[bi].attack_cd = 20;
                let dir = tpos.sub(bpos).normalize();
                let pid = world.alloc_id();
                world.projectiles.push(Projectile {
                    id: pid,
                    faction: bfaction,
                    attacker_unit_id: None,
                    kind: ProjectileKind::Missile,
                    pos: bpos,
                    altitude: (talt * 0.7).max(4.0),
                    vel: dir.scale(48.0),
                    target_pos: tpos,
                    target_id: Some(tid),
                    damage: 72.0,
                    building_damage: 10.0,
                    splash_radius: 0.0,
                    ttl_ticks: 40,
                });
                world.push_fx(FxKind::MissileLaunch, bpos, 0, bfaction.0);
            }
            continue;
        }

        let defense_params: Option<(f32, f32, u16)> = match bkind {
            BuildingKind::WatchTower => {
                let btier = world.buildings[bi].tier;
                Some((19.5, 18.0 + (btier as u8 as f32) * 7.0, 14))
            }
            BuildingKind::Base => {
                world.buildings[bi]
                    .base_stage
                    .defense_stats()
                    .map(|(r, d, c)| {
                        let fast_cd =
                            if world.faction_has_perk(bfaction, ClanPerk::CompoundEngineers) {
                                ((c as f32) * 0.7) as u16
                            } else {
                                c
                            };
                        (r, d, fast_cd.max(6))
                    })
            }
            _ => None,
        };

        let Some((range, dmg, cd)) = defense_params else {
            continue;
        };

        let target = world
            .units
            .iter()
            .filter(|u| u.faction != bfaction && u.pos.dist(bpos) <= range)
            .min_by(|a, b| {
                a.pos
                    .dist_sq(bpos)
                    .partial_cmp(&b.pos.dist_sq(bpos))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .map(|u| (u.id, u.pos));

        if let Some((tid, tpos)) = target {
            world.buildings[bi].attack_cd = cd;
            let dir = tpos.sub(bpos).normalize();
            let pid = world.alloc_id();
            world.projectiles.push(Projectile {
                id: pid,
                faction: bfaction,
                attacker_unit_id: None,
                kind: ProjectileKind::TurretBolt,
                pos: bpos,
                altitude: 4.5,
                vel: dir.scale(50.0),
                target_pos: tpos,
                target_id: Some(tid),
                damage: dmg,
                building_damage: 10.0,
                splash_radius: 0.0,
                ttl_ticks: 30,
            });
            world.push_fx(FxKind::Muzzle, bpos, 2, bfaction.0);
        }
    }

    // 3. Advance projectiles & resolve impacts
    let mut surviving_proj = Vec::with_capacity(world.projectiles.len());
    let projectiles = std::mem::take(&mut world.projectiles);

    for mut p in projectiles {
        if !matches!(p.kind, ProjectileKind::Satchel | ProjectileKind::Bomb) {
            if let Some(tid) = p.target_id {
                if let Some(u) = world.units.iter().find(|u| u.id == tid) {
                    p.target_pos = u.pos;
                    let spd = p.vel.len();
                    p.vel = p.target_pos.sub(p.pos).normalize().scale(spd);
                }
            }
        }
        if p.kind == ProjectileKind::Bomb {
            p.altitude = (p.altitude - 0.55).max(0.5);
        }

        let step = p.vel.scale(TICK_DT);
        let dist_to_target = p.pos.dist(p.target_pos);
        p.pos = p.pos.add(step);
        p.ttl_ticks = p.ttl_ticks.saturating_sub(1);

        let hit = dist_to_target <= step.len() + 1.0 || p.ttl_ticks == 0;
        if hit {
            if p.splash_radius > 0.1 {
                world.push_fx(FxKind::Explosion, p.target_pos, p.building_damage as i32, 0);
                world.push_ping(p.target_pos, PingKind::Explosion, p.faction, 110);
                for u in &world.units {
                    if u.faction != p.faction && u.pos.dist(p.target_pos) <= p.splash_radius {
                        pending_damage_units.push((u.id, p.faction, p.attacker_unit_id, p.damage));
                    }
                }
                for b in &world.buildings {
                    if b.faction != p.faction
                        && b.pos.dist(p.target_pos) <= p.splash_radius + b.kind.footprint_radius()
                    {
                        pending_damage_buildings.push((b.id, p.faction, p.building_damage));
                    }
                }
            } else if let Some(tid) = p.target_id {
                if world
                    .units
                    .iter()
                    .any(|u| u.id == tid && u.faction != p.faction)
                {
                    pending_damage_units.push((tid, p.faction, p.attacker_unit_id, p.damage));
                    let fx = if p.kind == ProjectileKind::Missile {
                        FxKind::Explosion
                    } else {
                        FxKind::Hit
                    };
                    world.push_fx(fx, p.target_pos, p.damage as i32, 1);
                } else if world
                    .buildings
                    .iter()
                    .any(|b| b.id == tid && b.faction != p.faction)
                {
                    pending_damage_buildings.push((tid, p.faction, p.building_damage));
                    world.push_fx(FxKind::Hit, p.target_pos, p.building_damage as i32, 2);
                }
            }
        } else {
            surviving_proj.push(p);
        }
    }
    world.projectiles = surviving_proj;

    // 4. Apply unit damage, AUTO-DEFEND ON HIT, & handle deaths / Boss Jackpots!
    let mut dead_units: Vec<(Unit, FactionId)> = Vec::new();
    let mut retaliations: Vec<(EntityId, FactionId, Vec2, EntityId)> = Vec::new();

    // Check any units killed by Armored Car roadkill during movement
    let roadkill_dead: Vec<Unit> = world
        .units
        .iter()
        .filter(|u| u.hp <= 0.0)
        .cloned()
        .collect();
    for u in roadkill_dead {
        dead_units.push((u, NEUTRAL_FACTION));
    }

    for (uid, attacker_faction, attacker_unit_id, dmg) in pending_damage_units {
        if let Some(u) = world.units.iter_mut().find(|u| u.id == uid) {
            if u.hp <= 0.0 {
                continue;
            }
            u.hp -= dmg;
            if u.hp <= 0.0 {
                dead_units.push((u.clone(), attacker_faction));
            } else if let Some(aid) = attacker_unit_id {
                let should_retaliate = matches!(
                    u.order,
                    UnitOrder::None | UnitOrder::Gather(_) | UnitOrder::ReturnToTc
                );
                if should_retaliate {
                    retaliations.push((u.id, u.faction, u.pos, aid));
                }
            }
        }
    }

    for (victim_id, vfaction, vpos, attacker_id) in retaliations {
        let Some(apos) = world
            .units
            .iter()
            .find(|u| u.id == attacker_id && u.hp > 0.0)
            .map(|u| u.pos)
        else {
            continue;
        };

        let unit_indices: Vec<usize> = world
            .units
            .iter()
            .enumerate()
            .filter(|(_, u)| {
                u.faction == vfaction
                    && (u.id == victim_id
                        || (u.pos.dist(vpos) <= 16.0
                            && matches!(
                                u.order,
                                UnitOrder::None | UnitOrder::Gather(_) | UnitOrder::ReturnToTc
                            )))
            })
            .map(|(idx, _)| idx)
            .collect();

        for idx in unit_indices {
            let start = world.units[idx].pos;
            let domain = world.units[idx].kind.domain();
            let path = world
                .map
                .find_path_domain(start, apos, &world.blocked_grid, domain);
            world.units[idx].order = UnitOrder::AttackEntity(attacker_id);
            world.units[idx].path = path;
            world.units[idx].repath_cd = 15;
        }
    }

    if !dead_units.is_empty() {
        let dead_ids: Vec<EntityId> = dead_units.iter().map(|(u, _)| u.id).collect();
        world.units.retain(|u| !dead_ids.contains(&u.id));

        for (u, attacker_faction) in dead_units {
            let fx = if u.kind.is_vehicle() || u.kind.is_boss() {
                FxKind::Explosion
            } else {
                FxKind::UnitDeath
            };
            world.push_fx(fx, u.pos, 0, u.faction.0);

            if !attacker_faction.is_npc_hazard() {
                let blood_bonus = if world.mutator == WipeMutator::BloodMoon {
                    25
                } else {
                    0
                };
                let counter_bonus =
                    if world.faction_has_perk(attacker_faction, ClanPerk::CounterRaider) {
                        25
                    } else {
                        0
                    };
                if let Some(af) = world.faction_state_mut(attacker_faction) {
                    af.kills += 1;
                    af.resources.scrap += blood_bonus + counter_bonus;
                }
            }
            if let Some(vf) = world.faction_state_mut(u.faction) {
                vf.deaths += 1;
            }

            // ---- BOSS JACKPOTS: PATROL HELI CRASH & BRADLEY APC ----
            if u.kind == UnitKind::PatrolHeli {
                world.push_ping(u.pos, PingKind::Airdrop, NEUTRAL_FACTION, 180);
                for c in 0..3 {
                    let ang = (c as f32 / 3.0) * std::f32::consts::TAU + 0.5;
                    let cpos = Vec2::new(u.pos.x + ang.cos() * 4.5, u.pos.y + ang.sin() * 4.5);
                    let bag_id = world.alloc_id();
                    world.loot_bags.push(LootBag {
                        id: bag_id,
                        pos: if world.map.is_walkable_world(cpos) {
                            cpos
                        } else {
                            u.pos
                        },
                        resources: ResourceBundle::new(100, 140, 180, 140),
                        weapon: Some(WeaponKind::AssaultRifle),
                        has_armor: true,
                        satchels: 2,
                        is_airdrop: true,
                        ttl_ticks: 5400,
                    });
                }
                let killer_name = world
                    .faction_state(attacker_faction)
                    .map(|f| f.name.clone())
                    .unwrap_or_else(|| "Island Forces".into());
                world.push_event(
                    EventSeverity::Warn,
                    format!(
                        "PATROL HELICOPTER SHOT DOWN by {}! 3 ELITE CRATES DROPPED!",
                        killer_name
                    ),
                    Some(u.pos),
                );
                if attacker_faction == PLAYER_FACTION {
                    world.grant_xp(PLAYER_FACTION, 130);
                }
                continue;
            }

            if u.kind == UnitKind::BradleyApc {
                world.push_ping(u.pos, PingKind::Airdrop, NEUTRAL_FACTION, 160);
                for c in 0..2 {
                    let cpos = Vec2::new(u.pos.x + (c as f32 * 4.0 - 2.0), u.pos.y);
                    let bag_id = world.alloc_id();
                    world.loot_bags.push(LootBag {
                        id: bag_id,
                        pos: cpos,
                        resources: ResourceBundle::new(60, 120, 160, 120),
                        weapon: Some(WeaponKind::SemiAutoRifle),
                        has_armor: true,
                        satchels: 2,
                        is_airdrop: true,
                        ttl_ticks: 5000,
                    });
                }
                world.push_event(
                    EventSeverity::Good,
                    "BRADLEY APC DESTROYED at Launch Site! 2 Elite Crates dropped!".into(),
                    Some(u.pos),
                );
                if attacker_faction == PLAYER_FACTION {
                    world.grant_xp(PLAYER_FACTION, 100);
                }
                continue;
            }

            if u.kind == UnitKind::Bear {
                let bag_id = world.alloc_id();
                world.loot_bags.push(LootBag {
                    id: bag_id,
                    pos: u.pos,
                    resources: ResourceBundle::new(45, 0, 20, 25),
                    weapon: None,
                    has_armor: false,
                    satchels: 0,
                    is_airdrop: false,
                    ttl_ticks: 2400,
                });
                if attacker_faction == PLAYER_FACTION {
                    world.grant_xp(PLAYER_FACTION, 25);
                }
                continue;
            }

            if u.kind == UnitKind::Grub {
                let bag_id = world.alloc_id();
                world.loot_bags.push(LootBag {
                    id: bag_id,
                    pos: u.pos,
                    resources: ResourceBundle::new(20, 20, 30, 35),
                    weapon: Some(WeaponKind::Revolver),
                    has_armor: false,
                    satchels: 0,
                    is_airdrop: false,
                    ttl_ticks: 2400,
                });
                if attacker_faction == PLAYER_FACTION {
                    world.grant_xp(PLAYER_FACTION, 30);
                }
                continue;
            }

            // Standard survivor or vehicle death loot bag
            let mut drop_res = u.carry;
            if u.faction != PLAYER_FACTION {
                drop_res.scrap += if u.kind.is_vehicle() { 45 } else { 15 };
                if u.kind.is_vehicle() {
                    drop_res.metal += 60;
                }
            }
            let drop_weapon = if u.kind == UnitKind::Survivor && u.weapon > WeaponKind::Rock {
                Some(u.weapon)
            } else {
                None
            };
            if !drop_res.is_empty() || drop_weapon.is_some() || u.has_armor || u.satchels > 0 {
                let bag_id = world.alloc_id();
                world.loot_bags.push(LootBag {
                    id: bag_id,
                    pos: u.pos,
                    resources: drop_res,
                    weapon: drop_weapon,
                    has_armor: u.has_armor,
                    satchels: u.satchels,
                    is_airdrop: false,
                    ttl_ticks: 3600,
                });
            }

            if u.faction == PLAYER_FACTION {
                world.push_event(
                    EventSeverity::Danger,
                    format!("{} was destroyed! Recover the loot!", u.name),
                    Some(u.pos),
                );
            } else if attacker_faction == PLAYER_FACTION {
                world.grant_xp(PLAYER_FACTION, if u.kind.is_vehicle() { 45 } else { 25 });
                world.push_event(
                    EventSeverity::Good,
                    format!("Eliminated enemy {}!", u.name),
                    Some(u.pos),
                );
            }
        }
    }

    // 5. Apply building damage & handle razed bases
    let mut dead_buildings: Vec<(Building, FactionId)> = Vec::new();
    let mut player_base_alert_pos: Option<Vec2> = None;

    for (bid, attacker_faction, dmg) in pending_damage_buildings {
        if let Some(b) = world.buildings.iter_mut().find(|b| b.id == bid) {
            if b.hp <= 0.0 {
                continue;
            }
            b.hp -= dmg;
            if b.faction == PLAYER_FACTION {
                player_base_alert_pos = Some(b.pos);
            }
            if b.hp <= 0.0 {
                dead_buildings.push((b.clone(), attacker_faction));
            }
        }
    }

    if let Some(apos) = player_base_alert_pos {
        let should_alert = world
            .faction_state(PLAYER_FACTION)
            .map(|f| f.tc_alert_cd == 0)
            .unwrap_or(false);
        if should_alert {
            if let Some(pf) = world.faction_state_mut(PLAYER_FACTION) {
                pf.tc_alert_cd = 160;
            }
            world.push_ping(apos, PingKind::UnderAttack, PLAYER_FACTION, 100);
            world.push_event(
                EventSeverity::Danger,
                "WARNING: Your Base is under raid!".into(),
                Some(apos),
            );
        }
    }

    if !dead_buildings.is_empty() {
        let dead_ids: Vec<EntityId> = dead_buildings.iter().map(|(b, _)| b.id).collect();
        world.buildings.retain(|b| !dead_ids.contains(&b.id));
        world.blocked_dirty = true;

        for (b, attacker_faction) in dead_buildings {
            world.push_fx(FxKind::Explosion, b.pos, 0, b.faction.0);
            world.push_ping(b.pos, PingKind::Explosion, attacker_faction, 120);
            if let Some(af) = world.faction_state_mut(attacker_faction) {
                af.buildings_razed += 1;
            }
            if attacker_faction == PLAYER_FACTION {
                world.grant_xp(
                    PLAYER_FACTION,
                    if b.kind == BuildingKind::Base { 90 } else { 30 },
                );
            }

            if b.kind == BuildingKind::Base {
                let stolen = if let Some(vf) = world.faction_state_mut(b.faction) {
                    let loot = ResourceBundle::new(
                        vf.resources.wood / 2,
                        vf.resources.stone / 2,
                        vf.resources.metal / 2,
                        vf.resources.scrap / 2 + 50,
                    );
                    vf.resources.wood /= 2;
                    vf.resources.stone /= 2;
                    vf.resources.metal /= 2;
                    vf.resources.scrap /= 2;
                    loot
                } else {
                    ResourceBundle::new(100, 100, 50, 50)
                };
                let bag_id = world.alloc_id();
                world.loot_bags.push(LootBag {
                    id: bag_id,
                    pos: b.pos,
                    resources: stolen,
                    weapon: Some(WeaponKind::SemiAutoRifle),
                    has_armor: true,
                    satchels: 2,
                    is_airdrop: false,
                    ttl_ticks: 4800,
                });

                let vname = world
                    .faction_state(b.faction)
                    .map(|f| f.name.clone())
                    .unwrap_or_default();
                let sev = if b.faction == PLAYER_FACTION {
                    EventSeverity::Danger
                } else {
                    EventSeverity::Good
                };
                world.push_event(
                    sev,
                    format!(
                        "{} {} DESTROYED! Raid loot dropped!",
                        vname,
                        b.base_stage.short_label()
                    ),
                    Some(b.pos),
                );
            }
        }
    }
    let _ = world.rng.r#gen::<u8>(); // keep rng import cleanly used if needed
}
