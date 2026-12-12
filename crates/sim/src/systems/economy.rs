use rand::Rng;

use crate::SimWorld;
use crate::commands::PlayerCommand;
use crate::map::WORLD_SIZE;
use crate::types::*;

pub fn compute_upkeep(world: &SimWorld, faction: FactionId) -> (u32, u32, u32) {
    let mut wood = 0_u32;
    let mut stone = 0_u32;
    let mut metal = 0_u32;
    for b in &world.buildings {
        if b.faction != faction {
            continue;
        }
        if b.kind == BuildingKind::Base {
            let u = b.base_stage.upkeep_cost();
            wood += u.wood;
            stone += u.stone;
            metal += u.metal;
        } else {
            match b.tier {
                BuildingTier::Wood => wood += 2,
                BuildingTier::Stone => stone += 2,
                BuildingTier::Metal => metal += 2,
            }
        }
    }
    let mult = if world.difficulty == Difficulty::Brutal {
        1.25
    } else {
        1.0
    };
    (
        (wood as f32 * mult) as u32,
        (stone as f32 * mult) as u32,
        (metal as f32 * mult) as u32,
    )
}

pub fn step_economy_and_events(world: &mut SimWorld) {
    // 1. Decay alert cooldowns, minimap pings, loot bags & radiation zones
    for f in &mut world.factions {
        if f.tc_alert_cd > 0 {
            f.tc_alert_cd -= 1;
        }
    }
    for p in &mut world.pings {
        p.ttl_ticks = p.ttl_ticks.saturating_sub(1);
    }
    world.pings.retain(|p| p.ttl_ticks > 0);

    for bag in &mut world.loot_bags {
        bag.ttl_ticks = bag.ttl_ticks.saturating_sub(1);
    }
    world.loot_bags.retain(|b| b.ttl_ticks > 0);

    for rz in &mut world.rad_zones {
        rz.ttl_ticks = rz.ttl_ticks.saturating_sub(1);
    }
    world.rad_zones.retain(|r| r.ttl_ticks > 0);

    // Lethal Radiation damage tick every 1s (20 ticks) to exposed foot soldiers outside vehicles/bases
    if world.tick % 20 == 0 && !world.rad_zones.is_empty() {
        let zones: Vec<(Vec2, f32)> = world.rad_zones.iter().map(|r| (r.pos, r.radius)).collect();
        let bases: Vec<(FactionId, Vec2)> = world
            .buildings
            .iter()
            .filter(|b| b.kind == BuildingKind::Base)
            .map(|b| (b.faction, b.pos))
            .collect();
        for u in &mut world.units {
            if u.kind != UnitKind::Survivor {
                continue;
            }
            let sheltered = bases
                .iter()
                .any(|&(bf, bp)| bf == u.faction && bp.dist(u.pos) < 8.5);
            if !sheltered && zones.iter().any(|&(rp, rr)| rp.dist(u.pos) <= rr) {
                u.hp -= 7.0;
                u.recent_hit_cd = 60;
                u.last_hit_by = Some((NEUTRAL_FACTION, None));
            }
        }
    }

    // 2. Slow resource node regrowth
    for n in &mut world.nodes {
        if n.amount == 0 && n.respawn_ticks > 0 {
            n.respawn_ticks -= 1;
            if n.respawn_ticks == 0 {
                n.amount = n.max_amount;
            }
        }
    }

    // 3. Comfort healing, Field Medics perk, and Compound Engineers base auto-repair (every 1s)
    if world.tick % 20 == 0 {
        let comfort_spots: Vec<(FactionId, Vec2)> = world
            .buildings
            .iter()
            .filter(|b| matches!(b.kind, BuildingKind::Base | BuildingKind::SleepingBag))
            .map(|b| (b.faction, b.pos))
            .collect();

        let medic_factions: Vec<FactionId> = world
            .factions
            .iter()
            .filter(|f| f.has_perk(ClanPerk::FieldMedics))
            .map(|f| f.id)
            .collect();
        let eng_factions: Vec<FactionId> = world
            .factions
            .iter()
            .filter(|f| f.has_perk(ClanPerk::CompoundEngineers))
            .map(|f| f.id)
            .collect();

        for u in &mut world.units {
            if u.hp >= u.max_hp || u.hp <= 0.0 {
                continue;
            }
            if u.kind.is_vehicle() {
                // Out-of-combat vehicles parked near a friendly Base slowly repair!
                let repair_r = if u.kind == UnitKind::Gunboat {
                    36.0
                } else {
                    24.0
                };
                if u.recent_hit_cd == 0
                    && comfort_spots
                        .iter()
                        .any(|&(f, p)| f == u.faction && p.dist(u.pos) <= repair_r)
                {
                    u.hp = (u.hp + 9.0).min(u.max_hp);
                }
                continue;
            }
            if u.kind != UnitKind::Survivor {
                continue;
            }
            if medic_factions.contains(&u.faction) {
                u.hp = (u.hp + 5.5).min(u.max_hp);
            } else if comfort_spots
                .iter()
                .any(|&(f, p)| f == u.faction && p.dist(u.pos) <= 15.0)
            {
                u.hp = (u.hp + 2.5).min(u.max_hp);
            }
        }

        for b in &mut world.buildings {
            if b.kind == BuildingKind::Base
                && !b.decaying
                && b.raid_block_ticks == 0
                && b.hp < b.max_hp
                && eng_factions.contains(&b.faction)
            {
                b.hp = (b.hp + 12.0).min(b.max_hp);
            }
        }
    }

    // Black Market Boom perk: free Satchel every 40s (800 ticks)
    if world.tick > 0
        && world.tick % 800 == 0
        && world.faction_has_perk(PLAYER_FACTION, ClanPerk::RocketSupply)
    {
        if let Some(raider) = world
            .units
            .iter_mut()
            .find(|u| u.faction == PLAYER_FACTION && u.kind == UnitKind::Survivor && u.satchels < 4)
        {
            raider.satchels += 1;
            let pos = raider.pos;
            let name = raider.name.clone();
            world.push_fx(FxKind::Upgrade, pos, 0, 3);
            world.push_event(
                EventSeverity::Good,
                format!("Black Market Boom: +1 free Satchel delivered to {}!", name),
                Some(pos),
            );
        }
    }

    // 4. AUTOMATIC RUST BASE EVOLUTION (every 2s = 40 ticks)
    if world.tick > 0 && world.tick % 40 == 0 {
        let candidates: Vec<(FactionId, EntityId)> = world
            .factions
            .iter()
            .filter(|f| !f.eliminated && f.auto_expand)
            .filter_map(|f| {
                world
                    .buildings
                    .iter()
                    .filter(|b| {
                        b.faction == f.id && b.kind == BuildingKind::Base && b.is_complete()
                    })
                    .min_by_key(|b| b.base_stage)
                    .and_then(|b| {
                        let cost = b.base_stage.upgrade_cost_to_next()?;
                        let ok = f.resources.can_afford(&cost)
                            && (b.base_stage != BaseStage::Wood2x1
                                || f.resources.wood >= cost.wood + 40);
                        if ok { Some((f.id, b.id)) } else { None }
                    })
            })
            .collect();

        for (fid, bid) in candidates {
            world.apply_command(fid, PlayerCommand::UpgradeBuilding { building_id: bid });
        }
    }

    // 5. Base Upkeep & Decay every 30s
    if world.tick > 0 && world.tick % 600 == 0 {
        let f_ids: Vec<FactionId> = world.factions.iter().map(|f| f.id).collect();
        for fid in f_ids {
            let (uw, us, um) = compute_upkeep(world, fid);
            let cost = ResourceBundle::new(uw, us, um, 0);
            if cost.is_empty() {
                if let Some(fs) = world.faction_state_mut(fid) {
                    fs.upkeep_ok = true;
                }
                continue;
            }
            let paid = world
                .faction_state_mut(fid)
                .map(|fs| fs.resources.subtract(&cost))
                .unwrap_or(false);
            if let Some(fs) = world.faction_state_mut(fid) {
                fs.upkeep_ok = paid;
            }
            if paid {
                for b in &mut world.buildings {
                    if b.faction == fid {
                        b.decaying = false;
                    }
                }
            } else {
                let mut collapsed = false;
                for b in &mut world.buildings {
                    if b.faction == fid {
                        b.decaying = true;
                        // Punishing Rust decay: 6% of max_hp (min 25 HP) per unpaid 30s cycle — can collapse!
                        let decay_dmg = (b.max_hp * 0.06).max(25.0);
                        b.hp -= decay_dmg;
                        if b.hp <= 0.0 {
                            collapsed = true;
                        }
                    }
                }
                if collapsed {
                    world.buildings.retain(|b| b.hp > 0.0);
                    world.blocked_dirty = true;
                    if fid == PLAYER_FACTION {
                        world.push_event(
                            EventSeverity::Danger,
                            "A neglected structure COLLAPSED from unpaid upkeep decay!".into(),
                            None,
                        );
                    }
                } else if fid == PLAYER_FACTION {
                    world.push_event(
                        EventSeverity::Warn,
                        "Base upkeep unpaid! Structures are rapidly decaying — gather Wood/Stone/Metal!"
                            .into(),
                        None,
                    );
                }
            }
        }
    }

    // Late-Game Wipe Climax Escalation (at 9 minutes = 10800 ticks)
    if world.is_wipe_climax() && !world.wipe_climax_announced {
        world.wipe_climax_announced = true;
        world.push_event(
            EventSeverity::Danger,
            "⚡ WIPE CLIMAX! Chaos events, Airdrops & Patrol Helis accelerating — finish the island!"
                .into(),
            None,
        );
    }

    let climax_mult = if world.is_wipe_climax() { 1.55 } else { 1.0 };
    let chaos_div = world.mutator.chaos_speed_mult() * climax_mult;

    // 6. Contested Timed Airdrops near The Dome / Gas Station
    if world.tick >= world.next_airdrop_tick {
        world.next_airdrop_tick = world.tick + (1700.0 / chaos_div) as u64;
        let angle: f32 = world.rng.gen_range(0.0..std::f32::consts::TAU);
        let dist: f32 = world.rng.gen_range(5.0..20.0);
        let center = world.map.monument_center;
        let drop_pos = Vec2::new(center.x + angle.cos() * dist, center.y + angle.sin() * dist);
        let final_pos = if world.map.is_walkable_world(drop_pos) {
            drop_pos
        } else {
            center
        };

        let tier_weapon = if world.tick < 2400 {
            WeaponKind::Revolver
        } else if world.tick < 4800 {
            WeaponKind::SemiAutoRifle
        } else {
            WeaponKind::AssaultRifle
        };
        let scrap_bonus = world.rng.gen_range(80..135);
        let metal_bonus = world.rng.gen_range(85..140);
        let bag_id = world.alloc_id();

        world.loot_bags.push(LootBag {
            id: bag_id,
            pos: final_pos,
            resources: ResourceBundle::new(60, 100, metal_bonus, scrap_bonus),
            weapon: Some(tier_weapon),
            has_armor: world.tick >= 2200,
            satchels: if world.tick >= 2200 { 2 } else { 1 },
            is_airdrop: true,
            ttl_ticks: 4800,
        });

        world.push_fx(FxKind::AirdropLand, final_pos, scrap_bonus as i32, 0);
        world.push_ping(final_pos, PingKind::Airdrop, NEUTRAL_FACTION, 160);
        world.push_event(
            EventSeverity::Warn,
            format!(
                "AIRDROP LANDED at The Dome! Contains {} + {} Scrap + Satchel!",
                tier_weapon.label(),
                scrap_bonus
            ),
            Some(final_pos),
        );
    }

    // 7. OFFSHORE OIL RIG LOCKED MILITARY CRATE (boat / mini / balloon jackpot!)
    if world.tick >= world.next_oil_rig_tick {
        world.next_oil_rig_tick = world.tick + (2100.0 / chaos_div) as u64;
        if let Some(rig_pos) = world.map.monument_pos(MonumentKind::OilRig) {
            let bag_id = world.alloc_id();
            world.loot_bags.push(LootBag {
                id: bag_id,
                pos: rig_pos,
                resources: ResourceBundle::new(0, 100, 180, 160),
                weapon: Some(WeaponKind::AssaultRifle),
                has_armor: true,
                satchels: 2,
                is_airdrop: true,
                ttl_ticks: 5400,
            });
            world.push_fx(FxKind::AirdropLand, rig_pos, 160, 0);
            world.push_ping(rig_pos, PingKind::Airdrop, NEUTRAL_FACTION, 180);
            world.push_event(
                EventSeverity::Warn,
                "OIL RIG CRATE UNLOCKED! Send a Gunboat or Minicopter offshore for 160 Scrap + AK-47!"
                    .into(),
                Some(rig_pos),
            );
        }
    }

    // 8. ATTACK PATROL HELICOPTER BOSS WAVE!
    if world.tick >= world.next_heli_tick {
        world.next_heli_tick = world.tick + (3200.0 / chaos_div) as u64;
        if !world.units.iter().any(|u| u.kind == UnitKind::PatrolHeli) {
            let edge_pos = Vec2::new(14.0, world.rng.gen_range(40.0..(WORLD_SIZE - 40.0)));
            world.spawn_unit_of_kind(
                BOSS_FACTION,
                UnitKind::PatrolHeli,
                edge_pos,
                WeaponKind::AssaultRifle,
                UnitRole::Roamer,
                Some("Attack Patrol Heli".into()),
                Some(1500), // Sweeps island for 75s unless shot down!
            );
            world.push_fx(FxKind::HeliAlert, edge_pos, 0, 0);
            world.push_ping(edge_pos, PingKind::Boss, BOSS_FACTION, 160);
            world.push_event(
                EventSeverity::Danger,
                "PATROL HELICOPTER INBOUND! Focus fire or build a SAM Site to shoot it down for 3 Elite Crates!"
                    .into(),
                Some(edge_pos),
            );
        }
    }

    // 9. CHAOS DIRECTOR: Random "WTF JUST HAPPENED?!" Rust Moments!
    if world.tick >= world.next_chaos_tick {
        world.next_chaos_tick = world.tick + (1150.0 / chaos_div) as u64;
        let roll: u8 = world.rng.gen_range(0..3);
        match roll {
            0 => {
                // RADIATION STORM sweeps a sector of the island — AND drops a high-risk Rad-Zone Crate!
                let rx = world.rng.gen_range(50.0..(WORLD_SIZE - 50.0));
                let ry = world.rng.gen_range(50.0..(WORLD_SIZE - 50.0));
                let rpos = Vec2::new(rx, ry);
                world.rad_zones.push(RadiationZone {
                    pos: rpos,
                    radius: 26.0,
                    ttl_ticks: 700, // 35s
                });
                if world.map.is_walkable_world(rpos) {
                    let bag_id = world.alloc_id();
                    world.loot_bags.push(LootBag {
                        id: bag_id,
                        pos: rpos,
                        resources: ResourceBundle::new(0, 80, 120, 110),
                        weapon: Some(WeaponKind::SemiAutoRifle),
                        has_armor: true,
                        satchels: 1,
                        is_airdrop: true,
                        ttl_ticks: 3600,
                    });
                }
                world.push_ping(rpos, PingKind::UnderAttack, NEUTRAL_FACTION, 120);
                world.push_event(
                    EventSeverity::Warn,
                    "☢️ RADIATION STORM + RAD CRATE! Lethal to foot soldiers — rush it with an Armored Car or Mini!"
                        .into(),
                    Some(rpos),
                );
            }
            1 => {
                // DOOR-CAMPER DB GRUB AMBUSH (only after early wipe once clans have bases & bows!)
                if world.tick < 1600 {
                    // Too early for shotgun ambushes — skip cleanly
                } else {
                    let base_spots: Vec<Vec2> = world
                        .buildings
                        .iter()
                        .filter(|b| b.kind == BuildingKind::Base)
                        .map(|b| b.pos)
                        .collect();
                    if !base_spots.is_empty() {
                        let target_base = base_spots[world.rng.gen_range(0..base_spots.len())];
                        let ang: f32 = world.rng.gen_range(0.0..std::f32::consts::TAU);
                        let gpos = Vec2::new(
                            (target_base.x + ang.cos() * 19.0).clamp(10.0, WORLD_SIZE - 10.0),
                            (target_base.y + ang.sin() * 19.0).clamp(10.0, WORLD_SIZE - 10.0),
                        );
                        if world.map.is_walkable_world(gpos) {
                            world.spawn_unit_of_kind(
                                BOSS_FACTION,
                                UnitKind::Grub,
                                gpos,
                                WeaponKind::Revolver,
                                UnitRole::Roamer,
                                Some("DB Door-Camper".into()),
                                Some(1200),
                            );
                            world.push_event(
                                EventSeverity::Warn,
                                "GRUB AMBUSH! A Double-Barrel door-camper was spotted lurking near a base!"
                                    .into(),
                                Some(gpos),
                            );
                        }
                    }
                }
            }
            _ => {
                // WILDLIFE PACK: Fresh Grizzly Bears enter the woods!
                let bears_alive = world
                    .units
                    .iter()
                    .filter(|u| u.kind == UnitKind::Bear)
                    .count();
                if bears_alive < 5 {
                    let p = Vec2::new(
                        world.rng.gen_range(40.0..(WORLD_SIZE - 40.0)),
                        world.rng.gen_range(40.0..(WORLD_SIZE - 40.0)),
                    );
                    if world.map.is_walkable_world(p) {
                        world.spawn_unit_of_kind(
                            WILDLIFE_FACTION,
                            UnitKind::Bear,
                            p,
                            WeaponKind::Rock,
                            UnitRole::Roamer,
                            Some("Grizzly Bear".into()),
                            None,
                        );
                    }
                }
            }
        }
    }

    // 9.5. PER-BAG / PER-BASE RESPAWN COOLDOWNS (Authentic Rust bag timers!)
    // Each Sleeping Bag (18s) and Base (22s) has its own independent cooldown.
    // Fallen survivors opportunistically claim ANY off-cooldown Bag/Base so having
    // multiple Sleeping Bags lets your clan recover fast without instant single-bag spam.
    for b in &mut world.buildings {
        if b.respawn_cd > 0 {
            b.respawn_cd -= 1;
        }
    }

    let faction_ids: Vec<FactionId> = world
        .factions
        .iter()
        .filter(|f| !f.eliminated)
        .map(|f| f.id)
        .collect();
    for fid in faction_ids {
        let bag_indices: Vec<usize> = world
            .buildings
            .iter()
            .enumerate()
            .filter(|(_, b)| {
                b.faction == fid && b.kind == BuildingKind::SleepingBag && b.is_complete()
            })
            .map(|(idx, _)| idx)
            .collect();
        let base_indices: Vec<usize> = world
            .buildings
            .iter()
            .enumerate()
            .filter(|(_, b)| b.faction == fid && b.kind == BuildingKind::Base && b.is_complete())
            .map(|(idx, _)| idx)
            .collect();

        let has_anchor = !bag_indices.is_empty() || !base_indices.is_empty();
        let living_survivors = world
            .units
            .iter()
            .filter(|u| u.faction == fid && u.kind == UnitKind::Survivor)
            .count();
        let pop = world.faction_pop(fid);
        let pop_cap = world.faction_pop_cap(fid);

        // Guaranteed free respawn floor: 1 with Base, +1 per Sleeping Bag (up to 4, capped by pop_cap).
        // PLUS every fallen clan survivor in `fallen_kits` (killed by Bradley Tank, Patrol Heli,
        // rivals, wildlife, or rad storms) always respawns on your Sleeping Bags / Base!
        let respawn_floor = if has_anchor {
            (1 + bag_indices.len().min(3)).min(pop_cap)
        } else {
            0
        };
        let pending_fallen = world
            .faction_state(fid)
            .map(|fs| fs.fallen_kits.len())
            .unwrap_or(0);

        if !has_anchor
            || pop >= pop_cap
            || (living_survivors >= respawn_floor && pending_fallen == 0)
        {
            if let Some(fs) = world.faction_state_mut(fid) {
                fs.respawn_timer = 0;
            }
            continue;
        }

        // Check if any fallen kit is past its brief 3s death screen (or if no fallen_kits recorded, allow spawn)
        let death_wait_ticks: u16 = world
            .faction_state(fid)
            .and_then(|fs| {
                if fs.fallen_kits.is_empty() {
                    Some(0)
                } else {
                    fs.fallen_kits
                        .iter()
                        .map(|k| {
                            k.ready_tick.saturating_sub(world.tick).min(u16::MAX as u64) as u16
                        })
                        .min()
                }
            })
            .unwrap_or(0);

        // Find ANY off-cooldown Sleeping Bag first, or off-cooldown Base second
        let ready_anchor_idx = bag_indices
            .iter()
            .copied()
            .find(|&idx| world.buildings[idx].respawn_cd == 0)
            .or_else(|| {
                base_indices
                    .iter()
                    .copied()
                    .find(|&idx| world.buildings[idx].respawn_cd == 0)
            });

        if death_wait_ticks == 0 {
            if let Some(anchor_idx) = ready_anchor_idx {
                let anchor_kind = world.buildings[anchor_idx].kind;
                let anchor_pos = world.buildings[anchor_idx].pos;
                // Put THIS specific Bag (18s) or Base (22s) on cooldown!
                world.buildings[anchor_idx].respawn_cd = if anchor_kind == BuildingKind::SleepingBag
                {
                    360
                } else {
                    440
                };

                let ang: f32 = world.rng.gen_range(0.0..std::f32::consts::TAU);
                let spawn_pos = Vec2::new(
                    (anchor_pos.x + ang.cos() * 4.2).clamp(6.0, WORLD_SIZE - 6.0),
                    (anchor_pos.y + ang.sin() * 4.2).clamp(6.0, WORLD_SIZE - 6.0),
                );

                let active_bag_ids: Vec<EntityId> = world.loot_bags.iter().map(|b| b.id).collect();
                let now_tick = world.tick;
                let fallen = world.faction_state_mut(fid).and_then(|fs| {
                    if let Some(idx) = fs.fallen_kits.iter().rposition(|k| {
                        k.ready_tick <= now_tick
                            && k.bag_id
                                .map(|bid| active_bag_ids.contains(&bid))
                                .unwrap_or(false)
                    }) {
                        Some(fs.fallen_kits.remove(idx))
                    } else if let Some(idx) = fs
                        .fallen_kits
                        .iter()
                        .rposition(|k| k.ready_tick <= now_tick)
                    {
                        Some(fs.fallen_kits.remove(idx))
                    } else {
                        None
                    }
                });

                let restored_name = fallen.as_ref().map(|k| k.name.clone());
                let restored_role = fallen.as_ref().map(|k| k.role).unwrap_or_else(|| {
                    if fid == PLAYER_FACTION {
                        UnitRole::Gatherer
                    } else {
                        UnitRole::Idle
                    }
                });
                let restored_pref = fallen.as_ref().and_then(|k| k.preferred_resource);
                let retrieve_bag = fallen.and_then(|k| {
                    k.bag_id
                        .filter(|bid| world.loot_bags.iter().any(|b| b.id == *bid))
                });

                let new_uid = world.spawn_unit(fid, spawn_pos, WeaponKind::Rock, restored_role);
                if let Some(u) = world.units.iter_mut().find(|u| u.id == new_uid) {
                    if let Some(ref nm) = restored_name {
                        u.name = nm.clone();
                    }
                    u.preferred_resource = restored_pref;
                }
                if let Some(bid) = retrieve_bag {
                    world.apply_command(
                        fid,
                        PlayerCommand::LootBag {
                            unit_ids: vec![new_uid],
                            bag_id: bid,
                        },
                    );
                }

                world.push_fx(FxKind::Build, spawn_pos, 0, fid.0);
                if fid == PLAYER_FACTION {
                    let who = restored_name.as_deref().unwrap_or("Survivor");
                    let where_lbl = if anchor_kind == BuildingKind::SleepingBag {
                        "Sleeping Bag"
                    } else {
                        "Base"
                    };
                    let msg = if retrieve_bag.is_some() {
                        format!(
                            "{} respawned at {} — sprinting naked to retrieve dropped kit!",
                            who, where_lbl
                        )
                    } else {
                        format!(
                            "{} respawned at {} — returning to {} duty!",
                            who,
                            where_lbl,
                            restored_role.label()
                        )
                    };
                    world.push_event(EventSeverity::Good, msg, Some(spawn_pos));
                }
            }
        }

        // Update HUD indicator to show soonest remaining Bag/Base cooldown (or death delay)
        let new_living = world
            .units
            .iter()
            .filter(|u| u.faction == fid && u.kind == UnitKind::Survivor)
            .count();
        let new_pop = world.faction_pop(fid);
        let new_pending = world
            .faction_state(fid)
            .map(|fs| fs.fallen_kits.len())
            .unwrap_or(0);
        let still_need = new_pop < pop_cap && (new_living < respawn_floor || new_pending > 0);
        let min_anchor_cd = bag_indices
            .iter()
            .chain(base_indices.iter())
            .map(|&idx| world.buildings[idx].respawn_cd)
            .min()
            .unwrap_or(0);
        if let Some(fs) = world.faction_state_mut(fid) {
            fs.respawn_timer = if still_need {
                min_anchor_cd.max(death_wait_ticks)
            } else {
                0
            };
        }
    }

    // 10. Faction Elimination & Victory / Defeat Check
    if world.tick > 100 && world.tick % 20 == 0 {
        let mut newly_eliminated = Vec::new();
        for f in &mut world.factions {
            if f.eliminated {
                continue;
            }
            let units_left = world.units.iter().filter(|u| u.faction == f.id).count();
            let anchors_left = world
                .buildings
                .iter()
                .filter(|b| {
                    b.faction == f.id
                        && matches!(b.kind, BuildingKind::Base | BuildingKind::SleepingBag)
                })
                .count();

            if units_left == 0 && anchors_left == 0 {
                f.eliminated = true;
                newly_eliminated.push((f.id, f.name.clone()));
            }
        }

        for (fid, fname) in newly_eliminated {
            if fid != PLAYER_FACTION {
                world.push_event(
                    EventSeverity::Good,
                    format!("{} HAS BEEN EVICTED FROM THE ISLAND!", fname),
                    None,
                );
                world.grant_xp(PLAYER_FACTION, 110);
            }
        }

        let player_elim = world
            .faction_state(PLAYER_FACTION)
            .map(|f| f.eliminated)
            .unwrap_or(true);
        let rivals_alive = world
            .factions
            .iter()
            .any(|f| f.id != PLAYER_FACTION && !f.eliminated);

        if player_elim {
            world.outcome = MatchOutcome::Defeat;
            world.push_event(
                EventSeverity::Danger,
                "DEFEAT — Your clan was wiped out!".into(),
                None,
            );
        } else if !rivals_alive {
            world.outcome = MatchOutcome::Victory;
            world.push_event(
                EventSeverity::Good,
                "WIPE VICTORY — You control the entire island!".into(),
                None,
            );
        }
    }
}
