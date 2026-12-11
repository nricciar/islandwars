use crate::SimWorld;
use crate::types::*;

pub fn step_combat_and_projectiles(world: &mut SimWorld) {
    // (victim_unit_id, attacker_faction, attacker_unit_id, damage)
    let mut pending_damage_units: Vec<(EntityId, FactionId, Option<EntityId>, f32)> = Vec::new();
    let mut pending_damage_buildings: Vec<(EntityId, FactionId, f32)> = Vec::new();

    // 1. Units attacking their targets
    let unit_count = world.units.len();
    for i in 0..unit_count {
        if world.units[i].attack_cd > 0 {
            world.units[i].attack_cd -= 1;
        }

        let UnitOrder::AttackEntity(target_id) = world.units[i].order else {
            continue;
        };

        let unit_id = world.units[i].id;
        let faction = world.units[i].faction;
        let upos = world.units[i].pos;
        let weapon = world.units[i].weapon;
        let satchels = world.units[i].satchels;

        let unit_target = world
            .units
            .iter()
            .find(|u| u.id == target_id && u.faction != faction)
            .map(|u| (u.pos, 0.8_f32, false));
        let target_info = unit_target.or_else(|| {
            world
                .buildings
                .iter()
                .find(|b| b.id == target_id && b.faction != faction)
                .map(|b| (b.pos, b.kind.footprint_radius(), true))
        });

        let Some((tpos, target_rad, is_building)) = target_info else {
            world.units[i].order = UnitOrder::None;
            world.units[i].path.clear();
            continue;
        };

        let dist = upos.dist(tpos);
        let use_satchel = is_building && satchels > 0;
        let effective_range = if use_satchel {
            10.5 + target_rad
        } else {
            weapon.range() + target_rad
        };

        if dist <= effective_range {
            world.units[i].path.clear();
            world.units[i].yaw = tpos.sub(upos).angle();

            if world.units[i].attack_cd == 0 {
                world.units[i].swing_timer = 1.0;

                if use_satchel {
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
                        vel: dir.scale(16.0),
                        target_pos: tpos,
                        target_id: Some(target_id),
                        damage: 55.0,
                        building_damage: 220.0,
                        splash_radius: 6.5,
                        ttl_ticks: 45,
                    });
                    world.push_fx(FxKind::Muzzle, upos, 0, 3);
                } else if weapon == WeaponKind::Rock {
                    world.units[i].attack_cd = weapon.cooldown_ticks();
                    if is_building {
                        pending_damage_buildings.push((target_id, faction, weapon.building_damage()));
                    } else {
                        pending_damage_units.push((
                            target_id,
                            faction,
                            Some(unit_id),
                            weapon.damage(),
                        ));
                    }
                    world.push_fx(FxKind::Hit, tpos, weapon.damage() as i32, 0);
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
                        vel: dir.scale(speed),
                        target_pos: tpos,
                        target_id: Some(target_id),
                        damage: weapon.damage(),
                        building_damage: weapon.building_damage(),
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
            let path = world.map.find_path(upos, tpos, &world.blocked_grid);
            world.units[i].path = path;
            world.units[i].repath_cd = 16;
        }
    }

    // 2. Automated Building Defenses: WatchTowers AND Evolved Base Roof Peaks / Compounds (Stage >= 2)!
    let b_count = world.buildings.len();
    for bi in 0..b_count {
        if world.buildings[bi].attack_cd > 0 {
            world.buildings[bi].attack_cd -= 1;
        }
        if world.buildings[bi].attack_cd > 0 {
            continue;
        }

        let bkind = world.buildings[bi].kind;
        let defense_params: Option<(f32, f32, u16)> = match bkind {
            BuildingKind::WatchTower => {
                let btier = world.buildings[bi].tier;
                Some((19.5, 18.0 + (btier as u8 as f32) * 7.0, 14))
            }
            BuildingKind::Base => world.buildings[bi].base_stage.defense_stats(),
            _ => None,
        };

        let Some((range, dmg, cd)) = defense_params else {
            continue;
        };

        let bpos = world.buildings[bi].pos;
        let bfaction = world.buildings[bi].faction;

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
        if p.kind != ProjectileKind::Satchel {
            if let Some(tid) = p.target_id {
                if let Some(u) = world.units.iter().find(|u| u.id == tid) {
                    p.target_pos = u.pos;
                    let spd = p.vel.len();
                    p.vel = p.target_pos.sub(p.pos).normalize().scale(spd);
                }
            }
        }

        let step = p.vel.scale(TICK_DT);
        let dist_to_target = p.pos.dist(p.target_pos);
        p.pos = p.pos.add(step);
        p.ttl_ticks = p.ttl_ticks.saturating_sub(1);

        let hit = dist_to_target <= step.len() + 0.9 || p.ttl_ticks == 0;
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
                if world.units.iter().any(|u| u.id == tid && u.faction != p.faction) {
                    pending_damage_units.push((tid, p.faction, p.attacker_unit_id, p.damage));
                    world.push_fx(FxKind::Hit, p.target_pos, p.damage as i32, 1);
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

    // 4. Apply unit damage, AUTO-DEFEND ON HIT, & spawn Loot Bags on death
    let mut dead_units: Vec<(Unit, FactionId)> = Vec::new();
    let mut retaliations: Vec<(EntityId, FactionId, Vec2, EntityId)> = Vec::new();

    for (uid, attacker_faction, attacker_unit_id, dmg) in pending_damage_units {
        if let Some(u) = world.units.iter_mut().find(|u| u.id == uid) {
            if u.hp <= 0.0 {
                continue;
            }
            u.hp -= dmg;
            if u.hp <= 0.0 {
                dead_units.push((u.clone(), attacker_faction));
            } else if let Some(aid) = attacker_unit_id {
                // If gatherer or idle unit gets shot/hit in the wild, immediately switch to defend!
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

    // Apply auto-defend retaliation + rally nearby teammates within 16 units!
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
            let path = world.map.find_path(start, apos, &world.blocked_grid);
            world.units[idx].order = UnitOrder::AttackEntity(attacker_id);
            world.units[idx].path = path;
            world.units[idx].repath_cd = 15;
        }
    }

    if !dead_units.is_empty() {
        let dead_ids: Vec<EntityId> = dead_units.iter().map(|(u, _)| u.id).collect();
        world.units.retain(|u| !dead_ids.contains(&u.id));

        for (u, attacker_faction) in dead_units {
            world.push_fx(FxKind::UnitDeath, u.pos, 0, u.faction.0);
            if let Some(af) = world.faction_state_mut(attacker_faction) {
                af.kills += 1;
            }
            if let Some(vf) = world.faction_state_mut(u.faction) {
                vf.deaths += 1;
            }

            let mut drop_res = u.carry;
            if u.faction != PLAYER_FACTION {
                drop_res.scrap += 12;
            }
            let drop_weapon = if u.weapon > WeaponKind::Rock {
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
                    format!("{} was killed! Recover their loot bag!", u.name),
                    Some(u.pos),
                );
            } else if attacker_faction == PLAYER_FACTION {
                world.push_event(
                    EventSeverity::Good,
                    format!("Eliminated enemy {} ({})!", u.name, u.weapon.label()),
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

            if b.kind == BuildingKind::Base {
                let stolen = if let Some(vf) = world.faction_state_mut(b.faction) {
                    let loot = ResourceBundle::new(
                        vf.resources.wood / 2,
                        vf.resources.stone / 2,
                        vf.resources.metal / 2,
                        vf.resources.scrap / 2 + 40,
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
                    weapon: Some(WeaponKind::Revolver),
                    has_armor: false,
                    satchels: 1,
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
}
