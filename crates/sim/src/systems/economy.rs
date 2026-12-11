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
    (wood, stone, metal)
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

    // Radiation damage tick every 1s (20 ticks) to exposed foot soldiers outside vehicles/bases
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
                u.hp = (u.hp - 6.0).max(1.0);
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
            if u.kind != UnitKind::Survivor || u.hp >= u.max_hp {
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
                    .filter(|b| b.faction == f.id && b.kind == BuildingKind::Base)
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
                for b in &mut world.buildings {
                    if b.faction == fid {
                        b.decaying = true;
                        b.hp = (b.hp - 12.0).max(1.0);
                    }
                }
                if fid == PLAYER_FACTION {
                    world.push_event(
                        EventSeverity::Warn,
                        "Base upkeep unpaid! Structures are decaying — gather Wood/Stone/Metal."
                            .into(),
                        None,
                    );
                }
            }
        }
    }

    let chaos_div = world.mutator.chaos_speed_mult();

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
                // RADIATION STORM sweeps a sector of the island!
                let rx = world.rng.gen_range(50.0..(WORLD_SIZE - 50.0));
                let ry = world.rng.gen_range(50.0..(WORLD_SIZE - 50.0));
                let rpos = Vec2::new(rx, ry);
                world.rad_zones.push(RadiationZone {
                    pos: rpos,
                    radius: 26.0,
                    ttl_ticks: 700, // 35s
                });
                world.push_ping(rpos, PingKind::UnderAttack, NEUTRAL_FACTION, 120);
                world.push_event(
                    EventSeverity::Warn,
                    "RADIATION STORM rolling in! Pull exposed infantry into Bases or Vehicles!"
                        .into(),
                    Some(rpos),
                );
            }
            1 => {
                // DOOR-CAMPER DB GRUB AMBUSH near a random clan's Base!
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

    // 10. Faction Elimination & Victory / Defeat Check
    if world.tick > 100 && world.tick % 20 == 0 {
        let mut newly_eliminated = Vec::new();
        for f in &mut world.factions {
            if f.eliminated {
                continue;
            }
            let units_left = world.units.iter().filter(|u| u.faction == f.id).count();
            let bases_left = world
                .buildings
                .iter()
                .filter(|b| b.faction == f.id && b.kind == BuildingKind::Base)
                .count();

            if units_left == 0 && bases_left == 0 {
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
