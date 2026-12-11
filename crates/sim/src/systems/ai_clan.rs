use rand::Rng;

use crate::SimWorld;
use crate::commands::PlayerCommand;
use crate::types::*;

pub fn step_ai_clans(world: &mut SimWorld) {
    if world.tick % 10 != 0 {
        return;
    }

    let ai_factions: Vec<(FactionId, AiPersonality, bool, bool)> = world
        .factions
        .iter()
        .filter_map(|f| {
            f.personality
                .map(|p| (f.id, p, f.eliminated, f.ai_started_tc))
        })
        .collect();

    for (fid, personality, eliminated, started_tc) in ai_factions {
        if eliminated {
            continue;
        }
        if (world.tick / 10) % 2 != (fid.0 as u64 % 2) {
            continue;
        }
        run_single_ai(world, fid, personality, started_tc);
    }
}

fn run_single_ai(
    world: &mut SimWorld,
    fid: FactionId,
    personality: AiPersonality,
    started_tc: bool,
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

    // Dramatic Last Stand if AI lost all of its Bases
    if started_tc && my_base.is_none() {
        let target_id = world
            .buildings
            .iter()
            .find(|b| b.faction != fid && b.kind == BuildingKind::Base)
            .map(|b| b.id)
            .or_else(|| world.units.iter().find(|u| u.faction != fid).map(|u| u.id));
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

    // 1. Bootstrap starter Wood 2x1 Base near first survivor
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

    // 2. Assign roles to Idle units
    let gatherer_target = match personality {
        AiPersonality::AggressiveRaider => 3,
        AiPersonality::FortressBuilder => 4,
    };
    let guard_target = match personality {
        AiPersonality::AggressiveRaider => 1,
        AiPersonality::FortressBuilder => 2,
    };
    let cur_gatherers = world
        .units
        .iter()
        .filter(|u| u.faction == fid && u.role == UnitRole::Gatherer)
        .count();
    let cur_guards = world
        .units
        .iter()
        .filter(|u| u.faction == fid && u.role == UnitRole::Guard)
        .count();

    let idle_ids: Vec<EntityId> = world
        .units
        .iter()
        .filter(|u| u.faction == fid && u.role == UnitRole::Idle)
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
    if res.wood > 200 && res.stone > 150 && res.scrap < 40 {
        if let Some(u) = world.units.iter_mut().find(|u| {
            u.faction == fid
                && u.role == UnitRole::Gatherer
                && u.preferred_resource == Some(ResourceKind::Wood)
        }) {
            u.preferred_resource = Some(ResourceKind::Scrap);
        }
    }

    // 3. Sleeping Bags, Recruitment, Workbenches & WatchTowers (Base itself auto-evolves!)
    let pop = world.faction_pop(fid);
    let pop_cap = world.faction_pop_cap(fid);
    let bag_count = count_buildings(world, fid, BuildingKind::SleepingBag);
    let tower_count = count_buildings(world, fid, BuildingKind::WatchTower);
    let wb_tier = world.faction_wb_tier(fid);

    let desired_pop = 8;
    let desired_towers = match personality {
        AiPersonality::AggressiveRaider => 1,
        AiPersonality::FortressBuilder => 2,
    };

    if pop >= pop_cap && pop_cap < desired_pop && bag_count < 3 {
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

    // Upgrade WatchTowers to Stone/Metal
    let upgradable_tower = world
        .buildings
        .iter()
        .find(|b| {
            b.faction == fid
                && b.kind == BuildingKind::WatchTower
                && (b.tier == BuildingTier::Wood
                    || (personality == AiPersonality::FortressBuilder
                        && b.tier == BuildingTier::Stone
                        && wb_tier >= 1))
        })
        .map(|b| b.id);
    if let Some(bid) = upgradable_tower {
        world.apply_command(fid, PlayerCommand::UpgradeBuilding { building_id: bid });
    }

    // 4. Arm combat units
    let combat_ids: Vec<EntityId> = world
        .units
        .iter()
        .filter(|u| u.faction == fid && matches!(u.role, UnitRole::Roamer | UnitRole::Guard))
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
                let raider_needing_satchel: Vec<EntityId> = world
                    .units
                    .iter()
                    .filter(|u| u.faction == fid && u.role == UnitRole::Roamer && u.satchels < 2)
                    .map(|u| u.id)
                    .take(1)
                    .collect();
                if !raider_needing_satchel.is_empty() {
                    world.apply_command(
                        fid,
                        PlayerCommand::CraftSatchel {
                            unit_ids: raider_needing_satchel,
                        },
                    );
                }
            }
        }
    }

    // 5. Contest Airdrops
    let free_roamers: Vec<EntityId> = world
        .units
        .iter()
        .filter(|u| {
            u.faction == fid
                && u.role == UnitRole::Roamer
                && u.weapon >= WeaponKind::Bow
                && matches!(u.order, UnitOrder::None)
        })
        .map(|u| u.id)
        .collect();

    if !free_roamers.is_empty() {
        if let Some(drop_bag) = world.loot_bags.iter().find(|b| b.is_airdrop) {
            let bag_id = drop_bag.id;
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

    // 6. Timed Raids against rival bases
    let ready_to_raid = if let Some(fs) = world.faction_state_mut(fid) {
        if fs.ai_raid_timer > 20 {
            fs.ai_raid_timer -= 20;
            false
        } else {
            true
        }
    } else {
        false
    };

    let min_squad = match personality {
        AiPersonality::AggressiveRaider => 2,
        AiPersonality::FortressBuilder => 3,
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
            let has_satchels = free_roamers.iter().any(|uid| {
                world
                    .units
                    .iter()
                    .find(|u| u.id == *uid)
                    .map(|u| u.satchels > 0)
                    .unwrap_or(false)
            });
            if has_satchels {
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

            if let Some(fs) = world.faction_state_mut(fid) {
                fs.ai_raid_timer = match personality {
                    AiPersonality::AggressiveRaider => 1100,
                    AiPersonality::FortressBuilder => 1500,
                };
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
