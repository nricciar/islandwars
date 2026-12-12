use rand::Rng;

use crate::SimWorld;
use crate::types::*;

pub fn step_combat_and_projectiles(world: &mut SimWorld) {
    let mut pending_damage_units: Vec<(EntityId, FactionId, Option<EntityId>, f32)> = Vec::new();
    let mut pending_damage_buildings: Vec<(EntityId, FactionId, f32)> = Vec::new();

    let is_night = world.is_night();
    let brutal_boss_mult = if world.difficulty == Difficulty::Brutal {
        1.25
    } else {
        1.0
    };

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
                        damage: 34.0 * brutal_boss_mult,
                        building_damage: 45.0 * brutal_boss_mult,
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
        let night_ambush = if is_night && kind == UnitKind::Survivor {
            1.15
        } else {
            1.0
        };
        let dmg_mult = (if world.faction_has_perk(faction, ClanPerk::IncendiaryAmmo) {
            1.30
        } else {
            1.0
        }) * night_ambush;

        let unit_target = world
            .units
            .iter()
            .find(|u| u.id == target_id && u.faction != faction)
            .map(|u| (u.pos, 0.9_f32, false, Some(u.kind)));
        let target_info = unit_target.or_else(|| {
            world
                .buildings
                .iter()
                .find(|b| b.id == target_id && b.faction != faction)
                .map(|b| (b.pos, b.kind.footprint_radius(), true, None))
        });

        let Some((tpos, target_rad, is_building, target_unit_kind)) = target_info else {
            world.units[i].order = UnitOrder::None;
            world.units[i].path.clear();
            continue;
        };

        // Melee / non-AA units cannot chase flying aircraft
        if target_unit_kind.is_some_and(|tk| tk.is_flying()) && !world.units[i].can_hit_air() {
            world.units[i].order = UnitOrder::None;
            world.units[i].path.clear();
            continue;
        }

        let dist = upos.dist(tpos);
        let use_satchel = kind == UnitKind::Survivor && is_building && satchels > 0;
        let base_range = world.units[i].combat_range();
        let effective_range = if use_satchel {
            10.5 + target_rad
        } else {
            base_range + target_rad
        };

        // Ground units break off chasing the fast Patrol Helicopter once it flies out of firing range
        // (Minicopters can still dogfight & pursue it across the sky!).
        if target_unit_kind == Some(UnitKind::PatrolHeli)
            && !kind.is_flying()
            && dist > effective_range + 4.5
        {
            world.units[i].order = UnitOrder::None;
            world.units[i].path.clear();
            continue;
        }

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

    // 2. Automated Building Defenses: WatchTowers, Evolved Base Roof Peaks, Auto-Turrets & SAM Sites!
    // Night Raid Stealth: At night, ground turrets/watchtowers/roof peaks suffer -30% detection range!
    let night_turret_mult = if is_night { 0.70 } else { 1.0 };
    let b_count = world.buildings.len();
    for bi in 0..b_count {
        if world.buildings[bi].raid_block_ticks > 0 {
            world.buildings[bi].raid_block_ticks -= 1;
        }
        if world.buildings[bi].attack_cd > 0 {
            world.buildings[bi].attack_cd -= 1;
        }
        if world.buildings[bi].attack_cd > 0 || !world.buildings[bi].is_complete() {
            continue;
        }

        let bkind = world.buildings[bi].kind;
        let bpos = world.buildings[bi].pos;
        let bfaction = world.buildings[bi].faction;

        // SAM SITE: Balanced anti-air deterrent vs Minicopters, Balloons & Patrol Heli!
        if bkind == BuildingKind::SamSite {
            let air_target = world
                .units
                .iter()
                .filter(|u| u.faction != bfaction && u.kind.is_flying() && u.pos.dist(bpos) <= 28.0)
                .min_by(|a, b| {
                    a.pos
                        .dist_sq(bpos)
                        .partial_cmp(&b.pos.dist_sq(bpos))
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .map(|u| (u.id, u.pos, u.kind.hover_altitude()));

            if let Some((tid, tpos, talt)) = air_target {
                world.buildings[bi].attack_cd = 34;
                let dir = tpos.sub(bpos).normalize();
                let pid = world.alloc_id();
                world.projectiles.push(Projectile {
                    id: pid,
                    faction: bfaction,
                    attacker_unit_id: None,
                    kind: ProjectileKind::Missile,
                    pos: bpos,
                    altitude: (talt * 0.7).max(4.0),
                    vel: dir.scale(44.0),
                    target_pos: tpos,
                    target_id: Some(tid),
                    damage: 38.0,
                    building_damage: 10.0,
                    splash_radius: 0.0,
                    ttl_ticks: 40,
                });
                world.push_fx(FxKind::MissileLaunch, bpos, 0, bfaction.0);
            }
            continue;
        }

        // AUTO-TURRET: Ground counterpart to the SAM Site! Rapid-fire suppressive defense vs ground threats!
        if bkind == BuildingKind::AutoTurret {
            let eff_range = 19.0 * night_turret_mult;
            let ground_target = world
                .units
                .iter()
                .filter(|u| {
                    u.faction != bfaction && !u.kind.is_flying() && u.pos.dist(bpos) <= eff_range
                })
                .min_by(|a, b| {
                    a.pos
                        .dist_sq(bpos)
                        .partial_cmp(&b.pos.dist_sq(bpos))
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .map(|u| (u.id, u.pos));

            if let Some((tid, tpos)) = ground_target {
                world.buildings[bi].attack_cd = 10;
                let dir = tpos.sub(bpos).normalize();
                let pid = world.alloc_id();
                world.projectiles.push(Projectile {
                    id: pid,
                    faction: bfaction,
                    attacker_unit_id: None,
                    kind: ProjectileKind::Bullet,
                    pos: bpos,
                    altitude: 1.8,
                    vel: dir.scale(56.0),
                    target_pos: tpos,
                    target_id: Some(tid),
                    damage: 14.0,
                    building_damage: 8.0,
                    splash_radius: 0.0,
                    ttl_ticks: 26,
                });
                world.push_fx(FxKind::Muzzle, bpos, 3, bfaction.0);
            }
            continue;
        }

        let defense_params: Option<(f32, f32, u16)> = match bkind {
            BuildingKind::WatchTower => {
                let btier = world.buildings[bi].tier;
                let dmg = match btier {
                    BuildingTier::Wood => 12.0,
                    BuildingTier::Stone => 16.0,
                    BuildingTier::Metal => 21.0,
                };
                Some((17.0 * night_turret_mult, dmg, 24))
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
                        (r * night_turret_mult, d, fast_cd.max(8))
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

    // Check any units killed by Armored Car roadkill during movement or lethal radiation
    let pre_dead: Vec<Unit> = world
        .units
        .iter()
        .filter(|u| u.hp <= 0.0)
        .cloned()
        .collect();
    for u in pre_dead {
        let killer = u.last_hit_by.map(|(f, _)| f).unwrap_or(NEUTRAL_FACTION);
        dead_units.push((u, killer));
    }

    let heli_ids: Vec<EntityId> = world
        .units
        .iter()
        .filter(|u| u.kind == UnitKind::PatrolHeli)
        .map(|u| u.id)
        .collect();

    for (uid, attacker_faction, attacker_unit_id, dmg) in pending_damage_units {
        if let Some(u) = world.units.iter_mut().find(|u| u.id == uid) {
            if u.hp <= 0.0 {
                continue;
            }
            u.hp -= dmg;
            u.recent_hit_cd = 120;
            u.last_hit_by = Some((attacker_faction, attacker_unit_id));
            if u.hp <= 0.0 {
                dead_units.push((u.clone(), attacker_faction));
            } else if let Some(aid) = attacker_unit_id {
                let attacking_heli =
                    matches!(u.order, UnitOrder::AttackEntity(tid) if heli_ids.contains(&tid));
                let should_retaliate = matches!(
                    u.order,
                    UnitOrder::None
                        | UnitOrder::Gather(_)
                        | UnitOrder::ReturnToTc
                        | UnitOrder::Build(_)
                ) || (attacking_heli && !attacker_faction.is_npc_hazard());
                if should_retaliate {
                    retaliations.push((u.id, u.faction, u.pos, aid));
                }
            }
        }
    }

    for (victim_id, vfaction, vpos, attacker_id) in retaliations {
        let Some((apos, attacker_kind)) = world
            .units
            .iter()
            .find(|u| u.id == attacker_id && u.hp > 0.0)
            .map(|u| (u.pos, u.kind))
        else {
            continue;
        };

        let is_heli_attacker = attacker_kind == UnitKind::PatrolHeli;
        let is_boss_attacker = attacker_kind.is_boss();
        let is_air_attacker = attacker_kind.is_flying();

        // Gatherers hit by Bradley APC or Patrol Helicopter instinctively FLEE instead of fighting!
        if is_boss_attacker {
            if let Some(v_idx) = world.units.iter().position(|u| {
                u.id == victim_id
                    && u.hp > 0.0
                    && u.kind == UnitKind::Survivor
                    && u.role == UnitRole::Gatherer
            }) {
                let start = world.units[v_idx].pos;
                let base_pos = world.nearest_friendly_base(vfaction, start).map(|(_, p)| p);
                let escape = crate::systems::roles::find_escape_point(world, start, apos, base_pos);
                let path = world.map.find_path(start, escape, &world.blocked_grid);
                world.units[v_idx].order = UnitOrder::MoveTo(escape);
                world.units[v_idx].path = path;
                world.units[v_idx].repath_cd = 18;
            }
        }

        let unit_indices: Vec<usize> = world
            .units
            .iter()
            .enumerate()
            .filter(|(_, u)| {
                if u.faction != vfaction {
                    return false;
                }
                if is_boss_attacker && u.kind == UnitKind::Survivor && u.role == UnitRole::Gatherer
                {
                    return false;
                }
                if is_air_attacker && !u.can_hit_air() {
                    return false;
                }
                if is_heli_attacker && !u.kind.is_flying() {
                    // Ground units only shoot back at Patrol Heli if it's overhead in range
                    // AND no rival clan fighters are right in their face!
                    if u.pos.dist(apos) > u.combat_range() + 2.0 {
                        return false;
                    }
                    let rival_nearby = world.units.iter().any(|other| {
                        other.hp > 0.0
                            && other.faction != vfaction
                            && !other.faction.is_npc_hazard()
                            && other.pos.dist(u.pos) <= 16.0
                    });
                    if rival_nearby {
                        return false;
                    }
                }
                u.id == victim_id
                    || (!is_heli_attacker
                        && u.pos.dist(vpos) <= 16.0
                        && matches!(
                            u.order,
                            UnitOrder::None | UnitOrder::Gather(_) | UnitOrder::ReturnToTc
                        ))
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
            let mut spawned_bag_id = None;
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
                spawned_bag_id = Some(bag_id);
            }

            // Record fallen survivor's kit & original task so their respawn runs out to retrieve it!
            if u.kind == UnitKind::Survivor && !u.faction.is_npc_hazard() {
                let ready_tick = world.tick + 60; // 3s death screen before claiming an available Bag/Base
                if let Some(vf) = world.faction_state_mut(u.faction) {
                    vf.fallen_kits.push(FallenKit {
                        name: u.name.clone(),
                        bag_id: spawned_bag_id,
                        role: u.role,
                        preferred_resource: u.preferred_resource,
                        ready_tick,
                    });
                    if vf.fallen_kits.len() > MAX_CLAN_POP {
                        vf.fallen_kits.remove(0);
                    }
                }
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
            b.raid_block_ticks = 200; // 10s Raid Block — prevents infinite repair spam!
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
