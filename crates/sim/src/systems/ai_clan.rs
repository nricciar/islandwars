use rand::Rng;

use crate::SimWorld;
use crate::commands::PlayerCommand;
use crate::types::*;

pub fn step_ai_clans(world: &mut SimWorld) {
    if world.tick % 10 != 0 {
        return;
    }

    let ai_factions: Vec<(FactionId, AiPersonality, bool, bool, bool)> = world
        .factions
        .iter()
        .filter_map(|f| {
            f.personality
                .map(|p| (f.id, p, f.eliminated, f.ai_started_tc, f.ai_fob_built))
        })
        .collect();

    for (idx, (fid, personality, eliminated, started_tc, fob_built)) in
        ai_factions.into_iter().enumerate()
    {
        if eliminated {
            continue;
        }
        if (world.tick / 10) % 3 != (idx as u64 % 3) {
            continue;
        }
        run_single_ai(world, fid, personality, started_tc, fob_built);
    }
}

fn run_single_ai(
    world: &mut SimWorld,
    fid: FactionId,
    personality: AiPersonality,
    started_tc: bool,
    fob_built: bool,
) {
    let my_units: Vec<EntityId> = world
        .units
        .iter()
        .filter(|u| u.faction == fid)
        .map(|u| u.id)
        .collect();
    if my_units.is_empty() {
        return;
    }

    let my_base = world
        .buildings
        .iter()
        .find(|b| b.faction == fid && b.kind == BuildingKind::Base)
        .map(|b| (b.id, b.pos));

    if started_tc && my_base.is_none() {
        let target_id = world
            .buildings
            .iter()
            .find(|b| b.faction != fid && b.kind == BuildingKind::Base)
            .map(|b| b.id)
            .or_else(|| {
                world
                    .units
                    .iter()
                    .find(|u| !u.faction.is_npc_hazard() && u.faction != fid)
                    .map(|u| u.id)
            });
        if let Some(tid) = target_id {
            world.apply_command(
                fid,
                PlayerCommand::AttackEntity {
                    unit_ids: my_units,
                    target_id: tid,
                },
            );
        }
        return;
    }

    // 1. Bootstrap starter Wood 2x1 Base
    let Some((_base_id, base_pos)) = my_base else {
        let u_pos = world.units.iter().find(|u| u.faction == fid).unwrap().pos;
        if let Some(spot) = find_build_spot(world, fid, BuildingKind::Base, u_pos, 3.5, 12.0) {
            world.apply_command(
                fid,
                PlayerCommand::PlaceBuilding {
                    kind: BuildingKind::Base,
                    pos: spot,
                },
            );
        } else {
            world.apply_command(
                fid,
                PlayerCommand::SetUnitRole {
                    unit_ids: my_units,
                    role: UnitRole::Gatherer,
                    preferred_resource: Some(ResourceKind::Wood),
                },
            );
        }
        return;
    };

    // 1.5. AI Archetype Doctrines & Out-of-Combat Base Repairs!
    let (perk1, perk2) = match personality {
        AiPersonality::AggressiveRaider => (ClanPerk::IncendiaryAmmo, ClanPerk::C4Mastery),
        AiPersonality::FortressBuilder => (ClanPerk::CompoundEngineers, ClanPerk::IncendiaryAmmo),
        AiPersonality::SkyPirate => (ClanPerk::AcePilots, ClanPerk::CounterRaider),
        AiPersonality::GrubSwarm => (ClanPerk::JackhammerEconomy, ClanPerk::CounterRaider),
    };
    if world.tick >= 3600 && !world.faction_has_perk(fid, perk1) {
        if let Some(fs) = world.faction_state_mut(fid) {
            fs.perks.push(perk1);
        }
    }
    if world.tick >= 7200 && !world.faction_has_perk(fid, perk2) {
        if let Some(fs) = world.faction_state_mut(fid) {
            fs.perks.push(perk2);
        }
    }
    // Repair own damaged Base when Raid Block expires
    let needs_repair = world
        .buildings
        .iter()
        .find(|b| {
            b.faction == fid
                && b.kind == BuildingKind::Base
                && b.raid_block_ticks == 0
                && b.hp < b.max_hp * 0.88
        })
        .map(|b| b.id);
    if let Some(rbid) = needs_repair {
        world.apply_command(fid, PlayerCommand::RepairBuilding { building_id: rbid });
    }

    // 2. Role assignment tailored per AI archetype!
    let gatherer_target = match personality {
        AiPersonality::AggressiveRaider => 3,
        AiPersonality::FortressBuilder => 4,
        AiPersonality::SkyPirate => 3,
        AiPersonality::GrubSwarm => 3,
    };
    let guard_target = match personality {
        AiPersonality::FortressBuilder => 2,
        AiPersonality::AggressiveRaider => 1,
        AiPersonality::SkyPirate => 1,
        AiPersonality::GrubSwarm => 0,
    };

    let cur_gatherers = world
        .units
        .iter()
        .filter(|u| {
            u.faction == fid && u.kind == UnitKind::Survivor && u.role == UnitRole::Gatherer
        })
        .count();
    let cur_guards = world
        .units
        .iter()
        .filter(|u| u.faction == fid && u.kind == UnitKind::Survivor && u.role == UnitRole::Guard)
        .count();

    let idle_ids: Vec<EntityId> = world
        .units
        .iter()
        .filter(|u| u.faction == fid && u.kind == UnitKind::Survivor && u.role == UnitRole::Idle)
        .map(|u| u.id)
        .collect();

    let mut g_count = cur_gatherers;
    let mut d_count = cur_guards;
    for uid in idle_ids {
        if g_count < gatherer_target {
            let pref = match g_count % 4 {
                0 => Some(ResourceKind::Wood),
                1 => Some(ResourceKind::Stone),
                2 => Some(ResourceKind::Metal),
                _ => Some(ResourceKind::Scrap),
            };
            world.apply_command(
                fid,
                PlayerCommand::SetUnitRole {
                    unit_ids: vec![uid],
                    role: UnitRole::Gatherer,
                    preferred_resource: pref,
                },
            );
            g_count += 1;
        } else if d_count < guard_target {
            world.apply_command(
                fid,
                PlayerCommand::SetUnitRole {
                    unit_ids: vec![uid],
                    role: UnitRole::Guard,
                    preferred_resource: None,
                },
            );
            d_count += 1;
        } else {
            world.apply_command(
                fid,
                PlayerCommand::SetUnitRole {
                    unit_ids: vec![uid],
                    role: UnitRole::Roamer,
                    preferred_resource: None,
                },
            );
        }
    }

    let res = world
        .faction_state(fid)
        .map(|f| f.resources)
        .unwrap_or_default();
    if res.wood > 200 && res.stone > 150 && res.scrap < 45 {
        if let Some(u) = world.units.iter_mut().find(|u| {
            u.faction == fid
                && u.kind == UnitKind::Survivor
                && u.role == UnitRole::Gatherer
                && u.preferred_resource == Some(ResourceKind::Wood)
        }) {
            u.preferred_resource = Some(ResourceKind::Scrap);
        }
    }

    // 3. Base Expansion, Recruitment, Workbenches, SAM Sites & Vehicles!
    let pop = world.faction_pop(fid);
    let pop_cap = world.faction_pop_cap(fid);
    let bag_count = count_buildings(world, fid, BuildingKind::SleepingBag);
    let tower_count = count_buildings(world, fid, BuildingKind::WatchTower);
    let sam_count = count_buildings(world, fid, BuildingKind::SamSite);
    let wb_tier = world.faction_wb_tier(fid);
    let desired_pop = match personality {
        AiPersonality::GrubSwarm => 11,
        _ => 9,
    };

    if pop >= pop_cap && pop_cap < desired_pop && bag_count < 4 {
        if let Some(spot) =
            find_build_spot(world, fid, BuildingKind::SleepingBag, base_pos, 5.0, 10.5)
        {
            world.apply_command(
                fid,
                PlayerCommand::PlaceBuilding {
                    kind: BuildingKind::SleepingBag,
                    pos: spot,
                },
            );
        }
    }

    // Vehicles per archetype!
    let my_vehicles = world
        .units
        .iter()
        .filter(|u| u.faction == fid && u.kind.is_vehicle())
        .count();

    if wb_tier >= 1 && pop < pop_cap && my_vehicles < 3 {
        let wanted_vehicle = match personality {
            AiPersonality::SkyPirate => {
                if wb_tier >= 2 && world.rng.gen_bool(0.5) {
                    Some(UnitKind::Minicopter)
                } else if !world
                    .units
                    .iter()
                    .any(|u| u.faction == fid && u.kind == UnitKind::Gunboat)
                {
                    Some(UnitKind::Gunboat)
                } else {
                    Some(UnitKind::HotAirBalloon)
                }
            }
            AiPersonality::AggressiveRaider => Some(UnitKind::ArmoredCar),
            AiPersonality::FortressBuilder => {
                if wb_tier >= 2 {
                    Some(UnitKind::Minicopter)
                } else {
                    Some(UnitKind::ArmoredCar)
                }
            }
            AiPersonality::GrubSwarm => {
                if world.mutator == WipeMutator::SkyWarfare {
                    Some(UnitKind::HotAirBalloon)
                } else {
                    None
                }
            }
        };
        if let Some(vk) = wanted_vehicle {
            if res.can_afford(&vk.craft_cost(world.mutator)) {
                world.apply_command(fid, PlayerCommand::BuildVehicle { kind: vk });
            }
        }
    }

    if pop < pop_cap && pop < desired_pop {
        world.apply_command(
            fid,
            PlayerCommand::RecruitSurvivor {
                near_building_id: None,
            },
        );
    }

    if wb_tier == 0 && res.can_afford(&BuildingKind::WorkbenchT1.cost()) {
        if let Some(spot) =
            find_build_spot(world, fid, BuildingKind::WorkbenchT1, base_pos, 5.0, 9.5)
        {
            world.apply_command(
                fid,
                PlayerCommand::PlaceBuilding {
                    kind: BuildingKind::WorkbenchT1,
                    pos: spot,
                },
            );
        }
    } else if wb_tier == 1 && res.can_afford(&BuildingKind::WorkbenchT2.cost()) {
        if let Some(spot) =
            find_build_spot(world, fid, BuildingKind::WorkbenchT2, base_pos, 5.5, 10.5)
        {
            world.apply_command(
                fid,
                PlayerCommand::PlaceBuilding {
                    kind: BuildingKind::WorkbenchT2,
                    pos: spot,
                },
            );
        }
    }

    // Iron Syndicate & Sky Pirates build SAM Sites, and Iron Syndicate / Red Raiders deploy Auto-Turrets!
    let wants_sam = matches!(
        personality,
        AiPersonality::FortressBuilder | AiPersonality::SkyPirate
    ) || world.mutator == WipeMutator::SkyWarfare;
    if wants_sam && wb_tier >= 1 && sam_count == 0 && res.can_afford(&BuildingKind::SamSite.cost())
    {
        if let Some(spot) = find_build_spot(world, fid, BuildingKind::SamSite, base_pos, 8.0, 14.0)
        {
            world.apply_command(
                fid,
                PlayerCommand::PlaceBuilding {
                    kind: BuildingKind::SamSite,
                    pos: spot,
                },
            );
        }
    }

    let turret_count = count_buildings(world, fid, BuildingKind::AutoTurret);
    let desired_turrets = match personality {
        AiPersonality::FortressBuilder => 2,
        AiPersonality::AggressiveRaider | AiPersonality::SkyPirate => 1,
        AiPersonality::GrubSwarm => 0,
    };
    if wb_tier >= 1
        && turret_count < desired_turrets
        && res.can_afford(&BuildingKind::AutoTurret.cost())
    {
        if let Some(spot) =
            find_build_spot(world, fid, BuildingKind::AutoTurret, base_pos, 9.0, 15.0)
        {
            world.apply_command(
                fid,
                PlayerCommand::PlaceBuilding {
                    kind: BuildingKind::AutoTurret,
                    pos: spot,
                },
            );
        }
    }

    let desired_towers = match personality {
        AiPersonality::FortressBuilder => 2,
        AiPersonality::AggressiveRaider | AiPersonality::SkyPirate => 1,
        AiPersonality::GrubSwarm => 0,
    };
    if tower_count < desired_towers && res.can_afford(&BuildingKind::WatchTower.cost()) {
        if let Some(spot) =
            find_build_spot(world, fid, BuildingKind::WatchTower, base_pos, 11.0, 17.5)
        {
            world.apply_command(
                fid,
                PlayerCommand::PlaceBuilding {
                    kind: BuildingKind::WatchTower,
                    pos: spot,
                },
            );
        }
    }

    // AggressiveRaider mid-game WTF moment: sends a raider forward to build a Raid FOB near a neighbor!
    if personality == AiPersonality::AggressiveRaider
        && !fob_built
        && world.tick > 2200
        && res.wood >= 260
    {
        let rival_base = world
            .buildings
            .iter()
            .find(|b| b.faction != fid && b.kind == BuildingKind::Base && b.is_complete())
            .map(|b| b.pos);
        if let Some(rpos) = rival_base {
            let dir = base_pos.sub(rpos).normalize();
            let fob_guess = rpos.add(dir.scale(42.0));
            if let Some(spot) =
                find_build_spot(world, fid, BuildingKind::Base, fob_guess, 0.0, 10.0)
            {
                if world.apply_command(
                    fid,
                    PlayerCommand::PlaceBuilding {
                        kind: BuildingKind::Base,
                        pos: spot,
                    },
                ) {
                    if let Some(fs) = world.faction_state_mut(fid) {
                        fs.ai_fob_built = true;
                    }
                    let fname = world
                        .faction_state(fid)
                        .map(|f| f.name.clone())
                        .unwrap_or_default();
                    world.push_event(
                        EventSeverity::Danger,
                        format!(
                            "{} started building a RAID FOB forward base! Attack it before it finishes!",
                            fname
                        ),
                        Some(spot),
                    );
                }
            } else {
                // Send an idle Roamer toward fob_guess so they can lay the FOB foundation once nearby!
                if let Some(builder_id) = world
                    .units
                    .iter()
                    .find(|u| {
                        u.faction == fid
                            && u.kind == UnitKind::Survivor
                            && u.role == UnitRole::Roamer
                            && matches!(u.order, UnitOrder::None)
                    })
                    .map(|u| u.id)
                {
                    world.apply_command(
                        fid,
                        PlayerCommand::MoveUnits {
                            unit_ids: vec![builder_id],
                            target: fob_guess,
                            attack_move: true,
                        },
                    );
                }
            }
        }
    }

    // 4. Arm infantry
    let combat_ids: Vec<EntityId> = world
        .units
        .iter()
        .filter(|u| {
            u.faction == fid
                && u.kind == UnitKind::Survivor
                && matches!(u.role, UnitRole::Roamer | UnitRole::Guard)
        })
        .map(|u| u.id)
        .collect();

    if !combat_ids.is_empty() {
        let best_weapon = if wb_tier >= 2 && res.can_afford(&WeaponKind::AssaultRifle.craft_cost())
        {
            Some(WeaponKind::AssaultRifle)
        } else if wb_tier >= 2 && res.can_afford(&WeaponKind::SemiAutoRifle.craft_cost()) {
            Some(WeaponKind::SemiAutoRifle)
        } else if wb_tier >= 1 && res.can_afford(&WeaponKind::Revolver.craft_cost()) {
            Some(WeaponKind::Revolver)
        } else if res.can_afford(&WeaponKind::Bow.craft_cost()) {
            Some(WeaponKind::Bow)
        } else {
            None
        };
        if let Some(w) = best_weapon {
            world.apply_command(
                fid,
                PlayerCommand::CraftWeapon {
                    unit_ids: combat_ids.clone(),
                    weapon: w,
                },
            );
        }
        if wb_tier >= 1 {
            if res.can_afford(&ARMOR_COST) {
                world.apply_command(
                    fid,
                    PlayerCommand::CraftArmor {
                        unit_ids: combat_ids.clone(),
                    },
                );
            }
            if res.can_afford(&SATCHEL_COST) {
                let raider: Vec<EntityId> = world
                    .units
                    .iter()
                    .filter(|u| {
                        u.faction == fid
                            && u.kind == UnitKind::Survivor
                            && u.role == UnitRole::Roamer
                            && u.satchels < 2
                    })
                    .map(|u| u.id)
                    .take(1)
                    .collect();
                if !raider.is_empty() {
                    world.apply_command(fid, PlayerCommand::CraftSatchel { unit_ids: raider });
                }
            }
        }
    }

    // 5. Boats ONLY chase Offshore Water Crates; Minicopters chase any Elite Crate!
    let free_boats: Vec<EntityId> = world
        .units
        .iter()
        .filter(|u| {
            u.faction == fid && u.kind == UnitKind::Gunboat && matches!(u.order, UnitOrder::None)
        })
        .map(|u| u.id)
        .collect();
    if !free_boats.is_empty() {
        if let Some(water_drop) = world
            .loot_bags
            .iter()
            .find(|b| b.is_airdrop && world.map.is_water_world(b.pos))
        {
            let bid = water_drop.id;
            world.apply_command(
                fid,
                PlayerCommand::LootBag {
                    unit_ids: free_boats,
                    bag_id: bid,
                },
            );
        }
    }

    let free_minis: Vec<EntityId> = world
        .units
        .iter()
        .filter(|u| {
            u.faction == fid && u.kind == UnitKind::Minicopter && matches!(u.order, UnitOrder::None)
        })
        .map(|u| u.id)
        .collect();
    if !free_minis.is_empty() {
        if let Some(any_drop) = world.loot_bags.iter().find(|b| b.is_airdrop) {
            let bid = any_drop.id;
            world.apply_command(
                fid,
                PlayerCommand::LootBag {
                    unit_ids: free_minis,
                    bag_id: bid,
                },
            );
        }
    }

    let free_roamers: Vec<EntityId> = world
        .units
        .iter()
        .filter(|u| {
            u.faction == fid
                && ((u.kind == UnitKind::Survivor
                    && u.role == UnitRole::Roamer
                    && u.weapon >= WeaponKind::Bow)
                    || matches!(
                        u.kind,
                        UnitKind::ArmoredCar | UnitKind::HotAirBalloon | UnitKind::Minicopter
                    ))
                && matches!(u.order, UnitOrder::None)
        })
        .map(|u| u.id)
        .collect();

    if !free_roamers.is_empty() {
        if let Some(land_drop) = world
            .loot_bags
            .iter()
            .find(|b| b.is_airdrop && world.map.is_walkable_world(b.pos))
        {
            let bag_id = land_drop.id;
            world.apply_command(
                fid,
                PlayerCommand::LootBag {
                    unit_ids: free_roamers,
                    bag_id,
                },
            );
            return;
        }
    }

    // 6. Timed Raids
    let ready_to_raid = if let Some(fs) = world.faction_state_mut(fid) {
        if fs.ai_raid_timer > 30 {
            fs.ai_raid_timer -= 30;
            false
        } else {
            true
        }
    } else {
        false
    };

    let min_squad = match personality {
        AiPersonality::GrubSwarm => 3,
        AiPersonality::FortressBuilder => 3,
        _ => 2,
    };

    if ready_to_raid && free_roamers.len() >= min_squad {
        let target_base = world
            .buildings
            .iter()
            .filter(|b| b.faction != fid && b.kind == BuildingKind::Base)
            .min_by(|a, b| {
                a.pos
                    .dist_sq(base_pos)
                    .partial_cmp(&b.pos.dist_sq(base_pos))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .map(|b| (b.id, b.pos));

        if let Some((tid, tpos)) = target_base {
            let has_siege = free_roamers.iter().any(|uid| {
                world
                    .units
                    .iter()
                    .find(|u| u.id == *uid)
                    .map(|u| u.satchels > 0 || u.kind == UnitKind::HotAirBalloon)
                    .unwrap_or(false)
            });
            if has_siege {
                world.apply_command(
                    fid,
                    PlayerCommand::AttackEntity {
                        unit_ids: free_roamers,
                        target_id: tid,
                    },
                );
            } else {
                world.apply_command(
                    fid,
                    PlayerCommand::MoveUnits {
                        unit_ids: free_roamers,
                        target: tpos,
                        attack_move: true,
                    },
                );
            }

            let cd_mult = world.difficulty.ai_raid_cd_mult();
            if let Some(fs) = world.faction_state_mut(fid) {
                let base_cd = match personality {
                    AiPersonality::GrubSwarm => 900.0,
                    AiPersonality::AggressiveRaider | AiPersonality::SkyPirate => 1100.0,
                    AiPersonality::FortressBuilder => 1500.0,
                };
                fs.ai_raid_timer = (base_cd * cd_mult) as u32;
            }
        }
    }
}

fn count_buildings(world: &SimWorld, fid: FactionId, kind: BuildingKind) -> usize {
    world
        .buildings
        .iter()
        .filter(|b| b.faction == fid && b.kind == kind)
        .count()
}

fn find_build_spot(
    world: &mut SimWorld,
    fid: FactionId,
    kind: BuildingKind,
    center: Vec2,
    min_r: f32,
    max_r: f32,
) -> Option<Vec2> {
    for _ in 0..18 {
        let ang: f32 = world.rng.gen_range(0.0..std::f32::consts::TAU);
        let r: f32 = world.rng.gen_range(min_r..max_r);
        let cand = Vec2::new(center.x + ang.cos() * r, center.y + ang.sin() * r);
        if world.is_build_valid(fid, kind, cand) {
            return Some(cand);
        }
    }
    None
}
