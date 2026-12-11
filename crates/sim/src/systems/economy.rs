use rand::Rng;

use crate::SimWorld;
use crate::commands::PlayerCommand;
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
    // 1. Decay alert cooldowns & minimap pings
    for f in &mut world.factions {
        if f.tc_alert_cd > 0 {
            f.tc_alert_cd -= 1;
        }
    }
    for p in &mut world.pings {
        p.ttl_ticks = p.ttl_ticks.saturating_sub(1);
    }
    world.pings.retain(|p| p.ttl_ticks > 0);

    // 2. Loot bag TTL
    for bag in &mut world.loot_bags {
        bag.ttl_ticks = bag.ttl_ticks.saturating_sub(1);
    }
    world.loot_bags.retain(|b| b.ttl_ticks > 0);

    // 3. Slow resource node regrowth
    for n in &mut world.nodes {
        if n.amount == 0 && n.respawn_ticks > 0 {
            n.respawn_ticks -= 1;
            if n.respawn_ticks == 0 {
                n.amount = n.max_amount;
            }
        }
    }

    // 4. Slow passive comfort healing near friendly Base or Sleeping Bag (every 1s)
    if world.tick % 20 == 0 {
        let comfort_spots: Vec<(FactionId, Vec2)> = world
            .buildings
            .iter()
            .filter(|b| matches!(b.kind, BuildingKind::Base | BuildingKind::SleepingBag))
            .map(|b| (b.faction, b.pos))
            .collect();
        for u in &mut world.units {
            if u.hp < u.max_hp
                && comfort_spots
                    .iter()
                    .any(|&(f, p)| f == u.faction && p.dist(u.pos) <= 15.0)
            {
                u.hp = (u.hp + 2.5).min(u.max_hp);
            }
        }
    }

    // 5. AUTOMATIC RUST BASE EVOLUTION (every 2s = 40 ticks)
    // When `auto_expand` is ON, bases automatically evolve from Wood 2x1 -> Stone 2x2 -> Roof Peaks
    // -> High-External Compound -> Armored Zerg Fortress as resources accumulate!
    if world.tick > 0 && world.tick % 40 == 0 {
        let candidates: Vec<(FactionId, EntityId)> = world
            .factions
            .iter()
            .filter(|f| !f.eliminated && f.auto_expand)
            .filter_map(|f| {
                // Find lowest-stage Base of this faction that can afford its next evolution
                world
                    .buildings
                    .iter()
                    .filter(|b| b.faction == f.id && b.kind == BuildingKind::Base)
                    .min_by_key(|b| b.base_stage)
                    .and_then(|b| {
                        let cost = b.base_stage.upgrade_cost_to_next()?;
                        // Keep a small 40W buffer on Wood->Stone so player can still recruit/craft bows smoothly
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

    // 6. Base Upkeep & Decay every 30 seconds (600 ticks)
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

    // 7. Contested Timed Airdrops near Central Dome Monument!
    if world.tick >= world.next_airdrop_tick {
        world.next_airdrop_tick = world.tick + 1800;
        let angle: f32 = world.rng.gen_range(0.0..std::f32::consts::TAU);
        let dist: f32 = world.rng.gen_range(4.0..18.0);
        let center = world.map.monument_center;
        let drop_pos = Vec2::new(center.x + angle.cos() * dist, center.y + angle.sin() * dist);
        let final_pos = if world.map.is_walkable_world(drop_pos) {
            drop_pos
        } else {
            center
        };

        let tier_weapon = if world.tick < 2600 {
            WeaponKind::Revolver
        } else if world.tick < 5200 {
            WeaponKind::SemiAutoRifle
        } else {
            WeaponKind::AssaultRifle
        };
        let scrap_bonus = world.rng.gen_range(75..125);
        let metal_bonus = world.rng.gen_range(80..130);
        let bag_id = world.alloc_id();

        world.loot_bags.push(LootBag {
            id: bag_id,
            pos: final_pos,
            resources: ResourceBundle::new(60, 100, metal_bonus, scrap_bonus),
            weapon: Some(tier_weapon),
            has_armor: world.tick >= 2400,
            satchels: if world.tick >= 2400 { 2 } else { 1 },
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

    // 8. Faction Elimination & Victory / Defeat Check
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
