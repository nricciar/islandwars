use islandwars_sim::SimWorld;
use islandwars_sim::commands::PlayerCommand;
use islandwars_sim::types::*;

#[test]
fn test_determinism() {
    let mut w1 = SimWorld::new(424242);
    let mut w2 = SimWorld::new(424242);

    let u1 = w1
        .units
        .iter()
        .find(|u| u.faction == PLAYER_FACTION)
        .unwrap()
        .id;
    let u2 = w2
        .units
        .iter()
        .find(|u| u.faction == PLAYER_FACTION)
        .unwrap()
        .id;
    assert_eq!(u1, u2);
    assert_eq!(w1.mutator, w2.mutator);

    let cmd = PlayerCommand::SetUnitRole {
        unit_ids: vec![u1],
        role: UnitRole::Gatherer,
        preferred_resource: Some(ResourceKind::Wood),
    };
    w1.apply_command(PLAYER_FACTION, cmd.clone());
    w2.apply_command(PLAYER_FACTION, cmd);

    for _ in 0..800 {
        w1.tick();
        w2.tick();
    }

    assert_eq!(w1.state_hash(), w2.state_hash(), "Simulations diverged!");
}

#[test]
fn test_island_monuments_and_pathfinding() {
    let world = SimWorld::new(1337);
    assert_eq!(world.map.spawn_points.len(), 4);
    assert_eq!(
        world.map.monuments.len(),
        4,
        "Expected Dome, LaunchSite, GasStation, OilRig"
    );
    for &sp in &world.map.spawn_points {
        assert!(
            world.map.is_walkable_world(sp),
            "Spawn point {:?} is not walkable",
            sp
        );
    }

    for seed in [1337_u64, 42, 999, 2026, 77777, 123456] {
        let w = SimWorld::new(seed);
        let rig = w.map.monument_pos(MonumentKind::OilRig).unwrap();
        assert!(w.map.is_water_world(rig), "Oil Rig must be in ocean water");
        for i in 0..8 {
            let a = (i as f32 / 8.0) * std::f32::consts::TAU;
            let around = Vec2::new(rig.x + a.cos() * 19.0, rig.y + a.sin() * 19.0);
            if around.x > 4.0 && around.y > 4.0 && around.x < 252.0 && around.y < 252.0 {
                assert!(
                    w.map.is_water_world(around),
                    "Oil Rig on seed {} must sit far out in deep ocean!",
                    seed
                );
            }
        }
    }

    // Verify Bradley APC spawned at Launch Site
    assert!(
        world.units.iter().any(|u| u.kind == UnitKind::BradleyApc),
        "Bradley APC should patrol Launch Site"
    );

    let path = world.map.find_path(
        world.map.spawn_points[0],
        world.map.monument_center,
        &world.blocked_grid,
    );
    assert!(
        !path.is_empty(),
        "Path from spawn to central Dome should exist"
    );
}

#[test]
fn test_base_auto_evolution_and_upkeep() {
    let mut world = SimWorld::new_with_mutator(77, WipeMutator::Standard);
    let sp = world.map.spawn_points[0];

    let placed = world.apply_command(
        PLAYER_FACTION,
        PlayerCommand::PlaceBuilding {
            kind: BuildingKind::Base,
            pos: sp,
        },
    );
    assert!(placed, "Player should afford and place starter Base");
    world.complete_all_buildings();

    world.faction_state_mut(PLAYER_FACTION).unwrap().resources =
        ResourceBundle::new(500, 1000, 600, 200);
    for _ in 0..160 {
        world.tick();
    }
    let base = world
        .buildings
        .iter()
        .find(|b| b.faction == PLAYER_FACTION && b.kind == BuildingKind::Base)
        .expect("Base should exist");
    assert!(
        base.base_stage >= BaseStage::ExternalCompound,
        "Base should have auto-evolved up to High-External Compound, got {:?}",
        base.base_stage
    );

    world.faction_state_mut(PLAYER_FACTION).unwrap().resources = ResourceBundle::ZERO;
    for _ in 0..600 {
        world.tick();
    }
    let base = world
        .buildings
        .iter()
        .find(|b| b.faction == PLAYER_FACTION && b.kind == BuildingKind::Base)
        .expect("Base should still exist");
    assert!(base.decaying, "Unpaid upkeep should mark Base as decaying");
    assert!(base.hp < base.max_hp, "Decaying Base should lose HP");
}

#[test]
fn test_vehicles_sam_site_and_patrol_heli_jackpot() {
    let mut world = SimWorld::new_with_mutator(321, WipeMutator::SkyWarfare);
    let sp = world.map.spawn_points[0];

    // Give resources, place Base + WB T1 + WB T2 + SAM Site
    world.faction_state_mut(PLAYER_FACTION).unwrap().resources =
        ResourceBundle::new(800, 800, 1200, 600);
    assert!(world.apply_command(
        PLAYER_FACTION,
        PlayerCommand::PlaceBuilding {
            kind: BuildingKind::Base,
            pos: sp
        }
    ));
    world.complete_all_buildings();
    assert!(world.apply_command(
        PLAYER_FACTION,
        PlayerCommand::PlaceBuilding {
            kind: BuildingKind::WorkbenchT1,
            pos: Vec2::new(sp.x + 6.0, sp.y)
        }
    ));
    world.complete_all_buildings();
    assert!(world.apply_command(
        PLAYER_FACTION,
        PlayerCommand::PlaceBuilding {
            kind: BuildingKind::WorkbenchT2,
            pos: Vec2::new(sp.x - 6.0, sp.y)
        }
    ));
    assert!(world.apply_command(
        PLAYER_FACTION,
        PlayerCommand::PlaceBuilding {
            kind: BuildingKind::SamSite,
            pos: Vec2::new(sp.x, sp.y + 6.0)
        }
    ));
    assert!(world.apply_command(
        PLAYER_FACTION,
        PlayerCommand::PlaceBuilding {
            kind: BuildingKind::SleepingBag,
            pos: Vec2::new(sp.x, sp.y - 6.0)
        }
    ));
    world.complete_all_buildings();

    // Build a Gunboat (spawns in water) and a Minicopter (flying!)
    assert!(world.apply_command(
        PLAYER_FACTION,
        PlayerCommand::BuildVehicle {
            kind: UnitKind::Gunboat
        }
    ));
    assert!(world.apply_command(
        PLAYER_FACTION,
        PlayerCommand::BuildVehicle {
            kind: UnitKind::Minicopter
        }
    ));
    let boat = world
        .units
        .iter()
        .find(|u| u.faction == PLAYER_FACTION && u.kind == UnitKind::Gunboat)
        .expect("Gunboat should spawn");
    assert!(
        world.map.is_water_world(boat.pos),
        "Gunboat must spawn on water"
    );

    // Spawn a low-HP Patrol Helicopter right over our SAM Site and verify SAM shoots it down & drops 3 Elite Crates!
    let scrap_before_heli = world.faction_state(PLAYER_FACTION).unwrap().resources.scrap;
    let heli_id = world.spawn_unit_of_kind(
        BOSS_FACTION,
        UnitKind::PatrolHeli,
        Vec2::new(sp.x + 8.0, sp.y + 6.0),
        WeaponKind::AssaultRifle,
        UnitRole::Roamer,
        None,
        Some(500),
    );
    world.units.iter_mut().find(|u| u.id == heli_id).unwrap().hp = 60.0;

    for _ in 0..45 {
        world.tick();
    }

    assert!(
        !world.units.iter().any(|u| u.id == heli_id),
        "SAM Site should shoot down the low-HP Patrol Helicopter"
    );
    let elite_crates = world.loot_bags.iter().filter(|b| b.is_airdrop).count();
    let scrap_gained = world
        .faction_state(PLAYER_FACTION)
        .unwrap()
        .resources
        .scrap
        .saturating_sub(scrap_before_heli);
    assert!(
        elite_crates >= 3 || (elite_crates >= 1 && scrap_gained >= 140),
        "Patrol Helicopter crash should drop 3 Elite Crates (some may already be auto-looted by player units)! on_ground={} scrap_gained={}",
        elite_crates,
        scrap_gained
    );

    // Killing Patrol Heli grants 130 XP -> should trigger 3-card Clan Doctrine choices!
    let choices = world
        .faction_state(PLAYER_FACTION)
        .unwrap()
        .pending_perk_choices
        .clone();
    assert_eq!(choices.len(), 3, "Expected 3 Clan Doctrine perk cards");
    assert!(world.apply_command(
        PLAYER_FACTION,
        PlayerCommand::ChoosePerk { perk: choices[0] }
    ));
    assert!(world.faction_has_perk(PLAYER_FACTION, choices[0]));
}

#[test]
fn test_auto_defend_when_shot_and_in_base_radius() {
    let mut world = SimWorld::new_with_mutator(555, WipeMutator::Standard);
    let sp = world.map.spawn_points[0];

    let p = world.map.monument_center;
    let gatherer_id = world.spawn_unit(
        PLAYER_FACTION,
        Vec2::new(p.x - 5.0, p.y),
        WeaponKind::Bow,
        UnitRole::Gatherer,
    );
    let node_id = world.nodes.first().unwrap().id;
    world
        .units
        .iter_mut()
        .find(|u| u.id == gatherer_id)
        .unwrap()
        .order = UnitOrder::Gather(node_id);

    let raider_id = world.spawn_unit(
        RED_RAIDERS_FACTION,
        Vec2::new(p.x + 2.0, p.y),
        WeaponKind::Revolver,
        UnitRole::Roamer,
    );
    world.apply_command(
        RED_RAIDERS_FACTION,
        PlayerCommand::AttackEntity {
            unit_ids: vec![raider_id],
            target_id: gatherer_id,
        },
    );

    for _ in 0..25 {
        world.tick();
    }
    let g = world.units.iter().find(|u| u.id == gatherer_id).unwrap();
    assert_eq!(
        g.order,
        UnitOrder::AttackEntity(raider_id),
        "Gatherer shot in the wild should auto-switch to defending!"
    );

    world.apply_command(
        PLAYER_FACTION,
        PlayerCommand::PlaceBuilding {
            kind: BuildingKind::Base,
            pos: sp,
        },
    );
    let home_gatherer = world.spawn_unit(
        PLAYER_FACTION,
        Vec2::new(sp.x + 5.0, sp.y),
        WeaponKind::Bow,
        UnitRole::Gatherer,
    );
    world
        .units
        .iter_mut()
        .find(|u| u.id == home_gatherer)
        .unwrap()
        .order = UnitOrder::Gather(node_id);

    let intruder = world.spawn_unit(
        IRON_SYNDICATE_FACTION,
        Vec2::new(sp.x - 10.0, sp.y),
        WeaponKind::Rock,
        UnitRole::Idle,
    );

    for _ in 0..12 {
        world.tick();
    }
    let hg = world.units.iter().find(|u| u.id == home_gatherer).unwrap();
    assert_eq!(
        hg.order,
        UnitOrder::AttackEntity(intruder),
        "Unit inside Base build radius should auto-defend when enemy bot enters!"
    );
}

#[test]
fn test_ai_clans_and_chaos_director_progression() {
    let mut world = SimWorld::new_with_mutator(2026, WipeMutator::DoubleChaos);
    for _ in 0..2400 {
        world.tick();
    }

    let rival_bases = world
        .buildings
        .iter()
        .filter(|b| b.faction != PLAYER_FACTION && b.kind == BuildingKind::Base)
        .count();
    assert!(rival_bases >= 2, "Rival AI clans should establish bases");
    assert!(
        world.next_airdrop_tick > 1000,
        "Timed Airdrops should have triggered"
    );
}

#[test]
fn test_respawn_prevents_soft_lock_and_auto_turret_vs_sam() {
    let mut world = SimWorld::new_with_mutator(888, WipeMutator::Standard);
    let sp = world.map.spawn_points[0];

    // Place Base + Sleeping Bag + WB T1 + AutoTurret, then drain ALL resources to 0 and kill player's only survivor!
    world.faction_state_mut(PLAYER_FACTION).unwrap().resources =
        ResourceBundle::new(600, 600, 600, 400);
    assert!(world.apply_command(
        PLAYER_FACTION,
        PlayerCommand::PlaceBuilding {
            kind: BuildingKind::Base,
            pos: sp,
        }
    ));
    world.complete_all_buildings();
    assert!(world.apply_command(
        PLAYER_FACTION,
        PlayerCommand::PlaceBuilding {
            kind: BuildingKind::SleepingBag,
            pos: Vec2::new(sp.x + 6.5, sp.y),
        }
    ));
    assert!(world.apply_command(
        PLAYER_FACTION,
        PlayerCommand::PlaceBuilding {
            kind: BuildingKind::WorkbenchT1,
            pos: Vec2::new(sp.x - 6.5, sp.y),
        }
    ));
    world.complete_all_buildings();
    assert!(world.apply_command(
        PLAYER_FACTION,
        PlayerCommand::PlaceBuilding {
            kind: BuildingKind::AutoTurret,
            pos: Vec2::new(sp.x, sp.y + 6.5),
        }
    ));
    world.complete_all_buildings();

    // Remove all player units & drain resources to 0 (classic soft-lock scenario!)
    world.units.retain(|u| u.faction != PLAYER_FACTION);
    world.faction_state_mut(PLAYER_FACTION).unwrap().resources = ResourceBundle::ZERO;

    // Spawn a ground enemy near Auto-Turret and verify Auto-Turret kills it
    let enemy_ground = world.spawn_unit(
        RED_RAIDERS_FACTION,
        Vec2::new(sp.x, sp.y + 12.0),
        WeaponKind::Rock,
        UnitRole::Idle,
    );
    world
        .units
        .iter_mut()
        .find(|u| u.id == enemy_ground)
        .unwrap()
        .hp = 25.0;

    // Advance 250 ticks (~12.5s): Auto-Turret should eliminate ground enemy AND player should respawn for free!
    for _ in 0..250 {
        world.tick();
    }

    assert!(
        !world.units.iter().any(|u| u.id == enemy_ground),
        "Auto-Turret should eliminate nearby ground enemy"
    );
    assert_eq!(
        world.outcome,
        MatchOutcome::Ongoing,
        "Player with a Base/Sleeping Bag must NOT be wiped or soft-locked!"
    );
    assert!(
        world
            .units
            .iter()
            .any(|u| u.faction == PLAYER_FACTION && u.kind == UnitKind::Survivor),
        "Player survivor should automatically respawn for free from Sleeping Bag / Base!"
    );
}

#[test]
fn test_respawn_retrieves_dropped_kit_and_resumes_role() {
    let mut world = SimWorld::new_with_mutator(777, WipeMutator::Standard);
    let sp = world.map.spawn_points[0];

    // Place Base & Sleeping Bag
    world.faction_state_mut(PLAYER_FACTION).unwrap().resources =
        ResourceBundle::new(300, 100, 0, 0);
    assert!(world.apply_command(
        PLAYER_FACTION,
        PlayerCommand::PlaceBuilding {
            kind: BuildingKind::Base,
            pos: sp,
        }
    ));
    world.complete_all_buildings();
    assert!(world.apply_command(
        PLAYER_FACTION,
        PlayerCommand::PlaceBuilding {
            kind: BuildingKind::SleepingBag,
            pos: Vec2::new(sp.x + 6.5, sp.y),
        }
    ));

    // Equip starter survivor with SAR + Armor + 2 Satchels and role = Guard, then have an enemy eliminate them!
    let victim_id = world
        .units
        .iter()
        .find(|u| u.faction == PLAYER_FACTION)
        .unwrap()
        .id;
    let death_pos = Vec2::new(sp.x + 12.0, sp.y + 4.0);
    if let Some(u) = world.units.iter_mut().find(|u| u.id == victim_id) {
        u.pos = death_pos;
        u.weapon = WeaponKind::SemiAutoRifle;
        u.has_armor = true;
        u.satchels = 2;
        u.role = UnitRole::Guard;
        u.hp = 5.0;
    }

    let killer_id = world.spawn_unit(
        RED_RAIDERS_FACTION,
        Vec2::new(death_pos.x + 2.0, death_pos.y),
        WeaponKind::Revolver,
        UnitRole::Roamer,
    );
    world.apply_command(
        RED_RAIDERS_FACTION,
        PlayerCommand::AttackEntity {
            unit_ids: vec![killer_id],
            target_id: victim_id,
        },
    );

    // Let enemy kill the survivor, then remove the enemy immediately on death so they don't loot the kit
    for _ in 0..30 {
        world.tick();
        if !world.units.iter().any(|u| u.id == victim_id) {
            break;
        }
    }
    assert!(
        !world.units.iter().any(|u| u.id == victim_id),
        "Geared survivor should have been eliminated"
    );
    world.units.retain(|u| u.id != killer_id);

    // Advance enough ticks for Sleeping Bag respawn (200 ticks) + running 10 units to retrieve the dropped bag
    for _ in 0..320 {
        world.tick();
    }

    let respawned = world
        .units
        .iter()
        .find(|u| u.faction == PLAYER_FACTION && u.kind == UnitKind::Survivor)
        .expect("Survivor should have respawned at Sleeping Bag");
    assert_eq!(
        respawned.weapon,
        WeaponKind::SemiAutoRifle,
        "Respawned survivor should have run out and recovered their SAR!"
    );
    assert!(
        respawned.has_armor,
        "Respawned survivor should have recovered their Road Sign Armor!"
    );
    assert_eq!(
        respawned.satchels, 2,
        "Respawned survivor should have recovered their 2 Satchels!"
    );
    assert_eq!(
        respawned.role,
        UnitRole::Guard,
        "Respawned survivor should resume their original role!"
    );
}

#[test]
fn test_per_bag_cooldown_opportunistic_spawning() {
    let mut world = SimWorld::new_with_mutator(31415, WipeMutator::Standard);
    let sp = world.map.spawn_points[0];

    world.faction_state_mut(PLAYER_FACTION).unwrap().resources =
        ResourceBundle::new(500, 100, 0, 0);
    assert!(world.apply_command(
        PLAYER_FACTION,
        PlayerCommand::PlaceBuilding {
            kind: BuildingKind::Base,
            pos: sp,
        }
    ));
    world.complete_all_buildings();
    assert!(world.apply_command(
        PLAYER_FACTION,
        PlayerCommand::PlaceBuilding {
            kind: BuildingKind::SleepingBag,
            pos: Vec2::new(sp.x + 6.5, sp.y),
        }
    ));
    assert!(world.apply_command(
        PLAYER_FACTION,
        PlayerCommand::PlaceBuilding {
            kind: BuildingKind::SleepingBag,
            pos: Vec2::new(sp.x - 6.5, sp.y),
        }
    ));
    world.complete_all_buildings();

    // Wipe all player units; with 2 fresh Bags + 1 fresh Base (3 off-cooldown anchors),
    // 3 survivors should spawn quickly across those 3 separate anchors and put all 3 on cooldown!
    world.units.retain(|u| u.faction != PLAYER_FACTION);
    for _ in 0..5 {
        world.tick();
    }
    let alive_after_wave1 = world
        .units
        .iter()
        .filter(|u| u.faction == PLAYER_FACTION && u.kind == UnitKind::Survivor)
        .count();
    assert_eq!(
        alive_after_wave1, 3,
        "All 3 off-cooldown anchors (2 Bags + 1 Base) should opportunistically spawn 3 survivors!"
    );

    // Every single Bag/Base should now be on its own cooldown
    for b in world
        .buildings
        .iter()
        .filter(|b| b.faction == PLAYER_FACTION)
    {
        assert!(
            b.respawn_cd > 300,
            "Used spawn anchor {:?} must now be on cooldown!",
            b.kind
        );
    }

    // Wipe all 3 again immediately -> NOBODY should respawn while all bags/base are on timer!
    world.units.retain(|u| u.faction != PLAYER_FACTION);
    for _ in 0..100 {
        world.tick();
    }
    let alive_while_on_cd = world
        .units
        .iter()
        .filter(|u| u.faction == PLAYER_FACTION && u.kind == UnitKind::Survivor)
        .count();
    assert_eq!(
        alive_while_on_cd, 0,
        "Cannot spawn while all Bags & Base are still on cooldown!"
    );

    // Once the 18s (360-tick) Sleeping Bag cooldown expires, survivors spawn again!
    for _ in 0..270 {
        world.tick();
    }
    let alive_after_cd = world
        .units
        .iter()
        .filter(|u| u.faction == PLAYER_FACTION && u.kind == UnitKind::Survivor)
        .count();
    assert!(
        alive_after_cd >= 2,
        "Sleeping Bags coming off cooldown should respawn survivors again!"
    );
}

#[test]
fn test_raid_block_craft_logistics_attack_move_and_fog() {
    let mut world = SimWorld::new_configured(2027, WipeMutator::Standard, Difficulty::Brutal);
    let sp = world.map.spawn_points[0];

    // Fog of war: player spawn is visible (2), far opposite corner is unexplored (0)
    assert_eq!(world.fog_at(sp), 2, "Spawn should be visible in Fog of War");
    let far_pos = Vec2::new(256.0 - sp.x, 256.0 - sp.y);
    assert_eq!(
        world.fog_at(far_pos),
        0,
        "Far opposite side should start unexplored"
    );

    // Place Base + Workbench T1 (turn off auto_expand so we test Repair cleanly on Wood 2x1)
    world.faction_state_mut(PLAYER_FACTION).unwrap().auto_expand = false;
    world.faction_state_mut(PLAYER_FACTION).unwrap().resources =
        ResourceBundle::new(600, 600, 600, 400);
    assert!(world.apply_command(
        PLAYER_FACTION,
        PlayerCommand::PlaceBuilding {
            kind: BuildingKind::Base,
            pos: sp,
        }
    ));
    world.complete_all_buildings();
    assert!(world.apply_command(
        PLAYER_FACTION,
        PlayerCommand::PlaceBuilding {
            kind: BuildingKind::WorkbenchT1,
            pos: Vec2::new(sp.x + 6.5, sp.y),
        }
    ));
    world.complete_all_buildings();
    let base_id = world
        .buildings
        .iter()
        .find(|b| b.faction == PLAYER_FACTION && b.kind == BuildingKind::Base)
        .unwrap()
        .id;

    // 1. Raid-blocked repair test
    if let Some(b) = world.buildings.iter_mut().find(|b| b.id == base_id) {
        b.hp = 100.0;
        b.raid_block_ticks = 200;
    }
    assert!(
        !world.apply_command(
            PLAYER_FACTION,
            PlayerCommand::RepairBuilding {
                building_id: base_id
            }
        ),
        "Repair must be blocked while Raid Block is active!"
    );
    for _ in 0..201 {
        world.tick();
    }
    assert!(
        world.apply_command(
            PLAYER_FACTION,
            PlayerCommand::RepairBuilding {
                building_id: base_id
            }
        ),
        "Repair should succeed once Raid Block expires!"
    );
    let repaired_hp = world.buildings.iter().find(|b| b.id == base_id).unwrap().hp;
    assert!(
        repaired_hp > 300.0 && repaired_hp < 490.0,
        "Chunk repair should heal +260 HP, not instant full HP (got {})",
        repaired_hp
    );

    // 2. Crafting logistics test: far roamer cannot craft Revolver, but CAN near Base!
    let far_u = world.spawn_unit(
        PLAYER_FACTION,
        world.map.monument_center,
        WeaponKind::Rock,
        UnitRole::Roamer,
    );
    assert!(
        !world.apply_command(
            PLAYER_FACTION,
            PlayerCommand::CraftWeapon {
                unit_ids: vec![far_u],
                weapon: WeaponKind::Revolver,
            }
        ),
        "Far-away roamer must NOT craft guns outside Base/Armored Car range!"
    );
    // Move near Base -> crafting Revolver succeeds!
    world.units.iter_mut().find(|u| u.id == far_u).unwrap().pos = Vec2::new(sp.x + 4.0, sp.y);
    assert!(
        world.apply_command(
            PLAYER_FACTION,
            PlayerCommand::CraftWeapon {
                unit_ids: vec![far_u],
                weapon: WeaponKind::Revolver,
            }
        ),
        "Survivor near Base should craft Revolver!"
    );

    // 3. Persistent Attack-Move: kill an enemy en route and keep marching toward dest!
    let dest = world.map.monument_center;
    world.apply_command(
        PLAYER_FACTION,
        PlayerCommand::MoveUnits {
            unit_ids: vec![far_u],
            target: dest,
            attack_move: true,
        },
    );
    let u_pos = world.units.iter().find(|u| u.id == far_u).unwrap().pos;
    let ambusher = world.spawn_unit(
        RED_RAIDERS_FACTION,
        Vec2::new(u_pos.x + 5.0, u_pos.y),
        WeaponKind::Rock,
        UnitRole::Idle,
    );
    world
        .units
        .iter_mut()
        .find(|u| u.id == ambusher)
        .unwrap()
        .hp = 10.0;
    for _ in 0..80 {
        world.tick();
    }
    assert!(
        !world.units.iter().any(|u| u.id == ambusher),
        "Attack-Move unit should kill enemy en route"
    );
    let u_after = world.units.iter().find(|u| u.id == far_u).unwrap();
    assert!(
        u_after.attack_move_dest.is_some() || u_after.pos.dist(dest) < 8.0,
        "Unit should retain AttackMove destination and keep advancing after killing enemy!"
    );
}

#[test]
fn test_no_conga_line_chasing_patrol_heli() {
    let mut world = SimWorld::new_with_mutator(7777, WipeMutator::Standard);
    let sp = world.map.spawn_points[0];

    // 1. A naked Rock survivor must NEVER target a flying Patrol Helicopter
    let rock_id = world.spawn_unit(PLAYER_FACTION, sp, WeaponKind::Rock, UnitRole::Roamer);
    let heli_id = world.spawn_unit_of_kind(
        BOSS_FACTION,
        UnitKind::PatrolHeli,
        Vec2::new(sp.x + 8.0, sp.y),
        WeaponKind::AssaultRifle,
        UnitRole::Roamer,
        None,
        Some(1000),
    );
    world
        .units
        .iter_mut()
        .find(|u| u.id == rock_id)
        .unwrap()
        .order = UnitOrder::AttackEntity(heli_id);
    world.tick();
    assert_eq!(
        world.units.iter().find(|u| u.id == rock_id).unwrap().order,
        UnitOrder::None,
        "Rock melee survivor must immediately drop flying PatrolHeli target!"
    );

    // 2. Armed player & rival fighting each other while Patrol Heli flies overhead & leaves:
    // neither side should abandon the fight to chase the Heli across the map!
    let p_id = world.spawn_unit(
        PLAYER_FACTION,
        Vec2::new(sp.x, sp.y + 4.0),
        WeaponKind::Revolver,
        UnitRole::Roamer,
    );
    let e_id = world.spawn_unit(
        RED_RAIDERS_FACTION,
        Vec2::new(sp.x + 7.0, sp.y + 4.0),
        WeaponKind::Revolver,
        UnitRole::Roamer,
    );
    // Give both high HP so we can observe targeting even after Heli missiles
    world.units.iter_mut().find(|u| u.id == p_id).unwrap().hp = 500.0;
    world.units.iter_mut().find(|u| u.id == e_id).unwrap().hp = 500.0;

    // Move Heli 30 tiles away (out of Revolver range) and try to order player onto Heli:
    // ground survivor must break off chase immediately!
    world
        .units
        .iter_mut()
        .find(|u| u.id == heli_id)
        .unwrap()
        .pos = Vec2::new(sp.x + 34.0, sp.y + 4.0);
    world.units.iter_mut().find(|u| u.id == p_id).unwrap().order = UnitOrder::AttackEntity(heli_id);
    for _ in 0..25 {
        world.tick();
    }
    let p_order = &world.units.iter().find(|u| u.id == p_id).unwrap().order;
    assert_ne!(
        *p_order,
        UnitOrder::AttackEntity(heli_id),
        "Ground survivor must break off chasing an out-of-range Patrol Heli and fight nearby rivals!"
    );

    // 3. Flying Minicopter CAN still pursue Patrol Heli across the sky!
    let mini_id = world.spawn_unit_of_kind(
        PLAYER_FACTION,
        UnitKind::Minicopter,
        Vec2::new(sp.x, sp.y),
        WeaponKind::AssaultRifle,
        UnitRole::Roamer,
        None,
        None,
    );
    world
        .units
        .iter_mut()
        .find(|u| u.id == mini_id)
        .unwrap()
        .order = UnitOrder::AttackEntity(heli_id);
    world.tick();
    assert_eq!(
        world.units.iter().find(|u| u.id == mini_id).unwrap().order,
        UnitOrder::AttackEntity(heli_id),
        "Minicopter should still be able to pursue the Patrol Helicopter across the sky!"
    );
}

#[test]
fn test_gather_priorities_and_specialist_assignment() {
    let mut world = SimWorld::new_with_mutator(4242, WipeMutator::Standard);
    let sp = world.map.spawn_points[0];

    // Default player gather priorities: Wood & Stone ON, Metal & Scrap OFF
    assert_eq!(
        world
            .faction_state(PLAYER_FACTION)
            .unwrap()
            .gather_priorities,
        [true, true, false, false]
    );

    // Place a Metal node right on top of the survivor; Auto-Gatherer must skip it!
    let metal_id = world.alloc_id();
    world.nodes.push(ResourceNode {
        id: metal_id,
        kind: ResourceKind::Metal,
        pos: Vec2::new(sp.x + 1.0, sp.y),
        amount: 200,
        max_amount: 200,
        respawn_ticks: 0,
        scale: 1.0,
    });
    let uid = world
        .units
        .iter()
        .find(|u| u.faction == PLAYER_FACTION)
        .unwrap()
        .id;
    world.apply_command(
        PLAYER_FACTION,
        PlayerCommand::SetUnitRole {
            unit_ids: vec![uid],
            role: UnitRole::Gatherer,
            preferred_resource: None,
        },
    );
    world.tick();
    if let UnitOrder::Gather(nid) = world.units.iter().find(|u| u.id == uid).unwrap().order {
        let kind = world.nodes.iter().find(|n| n.id == nid).unwrap().kind;
        assert!(
            matches!(kind, ResourceKind::Wood | ResourceKind::Stone),
            "Auto-Gatherer should only gather Wood/Stone by default, got {:?}",
            kind
        );
    } else {
        panic!("Expected Auto-Gatherer to pick a Wood/Stone node");
    }

    // Assigning Scrap specialist sends survivor specifically to a Scrap node anywhere on the island
    // even while Scrap Auto-Gather is OFF!
    assert!(world.apply_command(
        PLAYER_FACTION,
        PlayerCommand::SetUnitRole {
            unit_ids: vec![uid],
            role: UnitRole::Gatherer,
            preferred_resource: Some(ResourceKind::Scrap),
        }
    ));
    world.tick();
    let u = world.units.iter().find(|u| u.id == uid).unwrap();
    assert_eq!(u.preferred_resource, Some(ResourceKind::Scrap));
    if let UnitOrder::Gather(nid) = u.order {
        let kind = world.nodes.iter().find(|n| n.id == nid).unwrap().kind;
        assert_eq!(
            kind,
            ResourceKind::Scrap,
            "Dedicated Scrap gatherer must target a Scrap node!"
        );
    } else {
        panic!("Expected dedicated Scrap gatherer to pick a Scrap node");
    }

    // Switching back to Auto properly clears preferred_resource to None
    assert!(world.apply_command(
        PLAYER_FACTION,
        PlayerCommand::SetUnitRole {
            unit_ids: vec![uid],
            role: UnitRole::Gatherer,
            preferred_resource: None,
        }
    ));
    assert_eq!(
        world
            .units
            .iter()
            .find(|u| u.id == uid)
            .unwrap()
            .preferred_resource,
        None
    );

    // Toggling Metal ON lets Auto-Gatherer pick the nearby Metal node, and toggling OFF pivots them off it!
    assert!(world.apply_command(
        PLAYER_FACTION,
        PlayerCommand::ToggleGatherPriority {
            resource: ResourceKind::Metal
        }
    ));
    world.tick();
    assert_eq!(
        world.units.iter().find(|u| u.id == uid).unwrap().order,
        UnitOrder::Gather(metal_id),
        "Enabling Metal priority should allow Auto-Gatherer to harvest adjacent Metal node"
    );

    assert!(world.apply_command(
        PLAYER_FACTION,
        PlayerCommand::ToggleGatherPriority {
            resource: ResourceKind::Metal
        }
    ));
    assert_eq!(
        world.units.iter().find(|u| u.id == uid).unwrap().order,
        UnitOrder::None,
        "Disabling Metal priority should immediately pivot Auto-Gatherer off the Metal node"
    );
}

#[test]
fn test_bradley_and_heli_kills_respawn_all_recruited_members() {
    let mut world = SimWorld::new_with_mutator(9090, WipeMutator::Standard);
    let sp = world.map.spawn_points[0];

    // 1 Base (pop_cap = 3, old respawn_floor = 1) + 3 total clan survivors!
    world.faction_state_mut(PLAYER_FACTION).unwrap().auto_expand = false;
    world.faction_state_mut(PLAYER_FACTION).unwrap().resources =
        ResourceBundle::new(500, 300, 0, 0);
    assert!(world.apply_command(
        PLAYER_FACTION,
        PlayerCommand::PlaceBuilding {
            kind: BuildingKind::Base,
            pos: sp,
        }
    ));
    world.complete_all_buildings();
    let fighter1 = world.spawn_unit(
        PLAYER_FACTION,
        Vec2::new(sp.x + 40.0, sp.y),
        WeaponKind::Revolver,
        UnitRole::Roamer,
    );
    let fighter2 = world.spawn_unit(
        PLAYER_FACTION,
        Vec2::new(sp.x + 44.0, sp.y),
        WeaponKind::AssaultRifle,
        UnitRole::Roamer,
    );
    world
        .units
        .iter_mut()
        .find(|u| u.id == fighter1)
        .unwrap()
        .name = "TankVictim".into();
    world
        .units
        .iter_mut()
        .find(|u| u.id == fighter2)
        .unwrap()
        .name = "HeliVictim".into();
    // Low HP so Bradley Tank & Patrol Heli each score a lethal missile kill
    world
        .units
        .iter_mut()
        .find(|u| u.id == fighter1)
        .unwrap()
        .hp = 15.0;
    world
        .units
        .iter_mut()
        .find(|u| u.id == fighter2)
        .unwrap()
        .hp = 15.0;

    let bradley_id = world.spawn_unit_of_kind(
        BOSS_FACTION,
        UnitKind::BradleyApc,
        Vec2::new(sp.x + 36.0, sp.y),
        WeaponKind::AssaultRifle,
        UnitRole::Roamer,
        Some("Bradley APC".into()),
        None,
    );
    let heli_id = world.spawn_unit_of_kind(
        BOSS_FACTION,
        UnitKind::PatrolHeli,
        Vec2::new(sp.x + 48.0, sp.y),
        WeaponKind::AssaultRifle,
        UnitRole::Roamer,
        Some("Patrol Helicopter".into()),
        Some(1200),
    );
    let _ = (bradley_id, heli_id);

    // Let Bradley & Patrol Heli kill both fighters while starter survivor remains alive at Base!
    for _ in 0..40 {
        world.tick();
    }
    // Remove bosses so respawned naked runners aren't immediately killed again during test
    world.units.retain(|u| !u.kind.is_boss());

    let alive_after_boss_wipe = world
        .units
        .iter()
        .filter(|u| u.faction == PLAYER_FACTION && u.kind == UnitKind::Survivor)
        .count();
    assert_eq!(
        alive_after_boss_wipe, 1,
        "Both away fighters should be dead while 1 survivor remains at Base"
    );
    assert_eq!(
        world
            .faction_state(PLAYER_FACTION)
            .unwrap()
            .fallen_kits
            .len(),
        2,
        "Both Bradley & Patrol Heli victims must be queued in fallen_kits!"
    );

    // Wait through 3s death delay (60 ticks) -> 1st victim respawns at Base!
    for _ in 0..70 {
        world.tick();
    }
    let alive_wave1 = world
        .units
        .iter()
        .filter(|u| u.faction == PLAYER_FACTION && u.kind == UnitKind::Survivor)
        .count();
    assert_eq!(
        alive_wave1, 2,
        "First boss-killed clan member must respawn at Base even with 1 survivor still alive!"
    );

    // Wait through Base 22s cooldown (440 ticks) -> 2nd victim ALSO respawns!
    for _ in 0..450 {
        world.tick();
    }
    let alive_wave2 = world
        .units
        .iter()
        .filter(|u| u.faction == PLAYER_FACTION && u.kind == UnitKind::Survivor)
        .count();
    assert_eq!(
        alive_wave2, 3,
        "Second boss-killed clan member must ALSO respawn after Base cooldown — zero permanent deletions!"
    );
    assert!(
        world
            .units
            .iter()
            .any(|u| u.faction == PLAYER_FACTION && u.name == "TankVictim")
            && world
                .units
                .iter()
                .any(|u| u.faction == PLAYER_FACTION && u.name == "HeliVictim"),
        "Respawned clan members should retain their identities!"
    );
}

#[test]
fn test_gatherers_evade_bradley_and_patrol_heli() {
    let mut world = SimWorld::new_with_mutator(3030, WipeMutator::Standard);
    let sp = world.map.spawn_points[0];
    let center = world.map.monument_center;

    // 1. Armed Gatherer encounters Bradley APC -> must instinctively flee away, NOT engage!
    let gatherer_id = world.spawn_unit(
        PLAYER_FACTION,
        Vec2::new(center.x - 10.0, center.y),
        WeaponKind::Revolver,
        UnitRole::Gatherer,
    );
    world
        .units
        .iter_mut()
        .find(|u| u.id == gatherer_id)
        .unwrap()
        .hp = 400.0;

    let bradley_id = world.spawn_unit_of_kind(
        BOSS_FACTION,
        UnitKind::BradleyApc,
        center,
        WeaponKind::AssaultRifle,
        UnitRole::Roamer,
        Some("Bradley APC".into()),
        None,
    );
    let initial_dist = world
        .units
        .iter()
        .find(|u| u.id == gatherer_id)
        .unwrap()
        .pos
        .dist(center);

    for _ in 0..40 {
        world.tick();
    }
    let g = world.units.iter().find(|u| u.id == gatherer_id).unwrap();
    assert_ne!(
        g.order,
        UnitOrder::AttackEntity(bradley_id),
        "Gatherer must NOT attack Bradley APC!"
    );
    let b_pos = world.units.iter().find(|u| u.id == bradley_id).unwrap().pos;
    assert!(
        g.pos.dist(b_pos) > initial_dist + 4.0,
        "Gatherer should instinctively flee away from Bradley APC! initial={:.1} now={:.1}",
        initial_dist,
        g.pos.dist(b_pos)
    );

    // 2. Gatherer choosing a Scrap node avoids Scrap nodes sitting right next to Bradley APC!
    let near_bradley_scrap = world.alloc_id();
    world.nodes.push(ResourceNode {
        id: near_bradley_scrap,
        kind: ResourceKind::Scrap,
        pos: Vec2::new(b_pos.x + 2.0, b_pos.y),
        amount: 200,
        max_amount: 200,
        respawn_ticks: 0,
        scale: 1.0,
    });
    let safe_gatherer = world.spawn_unit(
        PLAYER_FACTION,
        Vec2::new(b_pos.x - 32.0, b_pos.y),
        WeaponKind::Bow,
        UnitRole::Gatherer,
    );
    world.apply_command(
        PLAYER_FACTION,
        PlayerCommand::SetUnitRole {
            unit_ids: vec![safe_gatherer],
            role: UnitRole::Gatherer,
            preferred_resource: Some(ResourceKind::Scrap),
        },
    );
    world.tick();
    if let UnitOrder::Gather(nid) = world
        .units
        .iter()
        .find(|u| u.id == safe_gatherer)
        .unwrap()
        .order
    {
        assert_ne!(
            nid, near_bradley_scrap,
            "Gatherer should skip Scrap nodes parked right next to Bradley APC!"
        );
    }
    let _ = sp;
}

#[test]
fn test_return_to_base_never_stucks_on_coastal_or_crowded_bases() {
    // Test across 5 distinct map seeds (different coastal terrain shapes) with crowded bases!
    for seed in [101_u64, 202, 303, 404, 505] {
        let mut world = SimWorld::new_with_mutator(seed, WipeMutator::Standard);
        let sp = world.map.spawn_points[0];
        world.faction_state_mut(PLAYER_FACTION).unwrap().auto_expand = false;
        world.faction_state_mut(PLAYER_FACTION).unwrap().resources =
            ResourceBundle::new(800, 800, 400, 200);

        assert!(world.apply_command(
            PLAYER_FACTION,
            PlayerCommand::PlaceBuilding {
                kind: BuildingKind::Base,
                pos: sp,
            }
        ));
        // Crowd the Base with nearby Workbench + WatchTower to create tight approach corridors
        for offset in [(6.0, 0.0), (-6.0, 0.0), (0.0, 6.0)] {
            let p = Vec2::new(sp.x + offset.0, sp.y + offset.1);
            world.apply_command(
                PLAYER_FACTION,
                PlayerCommand::PlaceBuilding {
                    kind: BuildingKind::WatchTower,
                    pos: p,
                },
            );
        }
        world.rebuild_blocked_grid();

        // Spawn 2 gatherers with full backpacks ~24 tiles inland/along-coast & send them to ReturnToTc
        let start_wood = world.faction_state(PLAYER_FACTION).unwrap().resources.wood;
        let center = world.map.monument_center;
        let dir = center.sub(sp).normalize();
        let mut g_ids = Vec::new();
        for side in [-1.0_f32, 1.0] {
            let perp = Vec2::new(-dir.y * side, dir.x * side);
            let mut pos = sp.add(dir.scale(22.0)).add(perp.scale(8.0));
            if !world.map.is_walkable_world(pos) {
                pos = sp.add(dir.scale(18.0));
            }
            let gid = world.spawn_unit(PLAYER_FACTION, pos, WeaponKind::Rock, UnitRole::Gatherer);
            if let Some(u) = world.units.iter_mut().find(|u| u.id == gid) {
                u.carry.wood = 40;
                u.order = UnitOrder::ReturnToTc;
            }
            g_ids.push(gid);
        }

        // Remove bosses/enemies so we test pure pathing & drop-off cleanly
        world.units.retain(|u| u.faction == PLAYER_FACTION);

        for _ in 0..220 {
            world.tick();
        }

        for gid in g_ids {
            let u = world.units.iter().find(|u| u.id == gid).unwrap();
            assert_ne!(
                u.order,
                UnitOrder::ReturnToTc,
                "Seed {}: Gatherer got stuck returning to Base at pos {:?} (base {:?}, dist {:.2})!",
                seed,
                u.pos,
                sp,
                u.pos.dist(sp)
            );
        }
        let end_wood = world.faction_state(PLAYER_FACTION).unwrap().resources.wood;
        assert!(
            end_wood >= start_wood + 80,
            "Seed {}: Both gatherers must deposit their full backpacks! start={} end={}",
            seed,
            start_wood,
            end_wood
        );
    }
}

#[test]
fn test_both_sides_auto_loot_nearby_dropped_bags() {
    let mut world = SimWorld::new_with_mutator(6060, WipeMutator::Standard);
    let sp = world.map.spawn_points[0];
    let rival_sp = world.map.spawn_points[1];

    // 1. Player Gatherer automatically scoops up a nearby dropped loot bag while gathering!
    let p_uid = world
        .units
        .iter()
        .find(|u| u.faction == PLAYER_FACTION)
        .unwrap()
        .id;
    let p_bag_id = world.alloc_id();
    world.loot_bags.push(LootBag {
        id: p_bag_id,
        pos: Vec2::new(sp.x + 8.0, sp.y),
        resources: ResourceBundle::new(0, 0, 0, 75),
        weapon: Some(WeaponKind::Revolver),
        has_armor: true,
        satchels: 1,
        is_airdrop: false,
        ttl_ticks: 2000,
    });
    let start_p_scrap = world.faction_state(PLAYER_FACTION).unwrap().resources.scrap;

    // 2. Rival AI Roamer automatically scoops up a nearby dropped loot bag too!
    let ai_uid = world.spawn_unit(
        RED_RAIDERS_FACTION,
        rival_sp,
        WeaponKind::Rock,
        UnitRole::Roamer,
    );
    let ai_bag_id = world.alloc_id();
    world.loot_bags.push(LootBag {
        id: ai_bag_id,
        pos: Vec2::new(rival_sp.x + 8.0, rival_sp.y),
        resources: ResourceBundle::new(0, 0, 0, 50),
        weapon: Some(WeaponKind::Bow),
        has_armor: false,
        satchels: 0,
        is_airdrop: false,
        ttl_ticks: 2000,
    });

    for _ in 0..80 {
        world.tick();
    }

    assert!(
        !world.loot_bags.iter().any(|b| b.id == p_bag_id),
        "Player Gatherer should have auto-looted the nearby dropped bag!"
    );
    let p_u = world.units.iter().find(|u| u.id == p_uid).unwrap();
    assert_eq!(p_u.weapon, WeaponKind::Revolver);
    assert!(p_u.has_armor);
    assert!(
        world.faction_state(PLAYER_FACTION).unwrap().resources.scrap >= start_p_scrap + 75,
        "Auto-looted bag Scrap should be added to clan stockpile!"
    );

    assert!(
        !world.loot_bags.iter().any(|b| b.id == ai_bag_id),
        "Rival AI unit should also auto-loot nearby dropped bags!"
    );
    let ai_u = world.units.iter().find(|u| u.id == ai_uid).unwrap();
    assert!(
        ai_u.weapon >= WeaponKind::Bow,
        "Rival AI unit should equip weapon from auto-looted bag!"
    );
}

#[test]
fn test_base_requires_nearby_builder_takes_time_and_aggros_npcs() {
    let mut world = SimWorld::new_with_mutator(8080, WipeMutator::Standard);
    let sp = world.map.spawn_points[0];
    let center = world.map.monument_center;
    world.faction_state_mut(PLAYER_FACTION).unwrap().resources =
        ResourceBundle::new(500, 300, 0, 0);

    // 1. Cannot plop a Base far away where no friendly survivor is nearby!
    let far_spot = Vec2::new(center.x + 18.0, center.y + 18.0);
    assert!(
        !world.apply_command(
            PLAYER_FACTION,
            PlayerCommand::PlaceBuilding {
                kind: BuildingKind::Base,
                pos: far_spot,
            }
        ),
        "Should NOT be able to place a Clan Base without a friendly survivor nearby!"
    );

    // 2. Spawn a nearby hostile NPC (Red Raider Roamer) within aggro range of our planned Base
    let hostile_id = world.spawn_unit(
        RED_RAIDERS_FACTION,
        Vec2::new(sp.x + 20.0, sp.y),
        WeaponKind::Bow,
        UnitRole::Roamer,
    );

    // 3. Place Base near our starter survivor -> starts incomplete, dispatches survivor, aggros hostile!
    assert!(world.apply_command(
        PLAYER_FACTION,
        PlayerCommand::PlaceBuilding {
            kind: BuildingKind::Base,
            pos: sp,
        }
    ));
    let base = world
        .buildings
        .iter()
        .find(|b| b.faction == PLAYER_FACTION && b.kind == BuildingKind::Base)
        .expect("Base construction site should exist");
    let base_id = base.id;
    assert!(
        !base.is_complete() && base.build_progress < 0.05 && base.hp < base.max_hp * 0.25,
        "Newly placed Base should start as a fragile incomplete construction site!"
    );

    // Cannot place Sleeping Bag before Base finishes construction
    assert!(
        !world.apply_command(
            PLAYER_FACTION,
            PlayerCommand::PlaceBuilding {
                kind: BuildingKind::SleepingBag,
                pos: Vec2::new(sp.x + 6.5, sp.y),
            }
        ),
        "Sleeping Bag should not be placeable until Clan Base finishes construction!"
    );

    // Nearby hostile NPC must immediately aggro onto the Base construction site!
    let hostile_order = &world
        .units
        .iter()
        .find(|u| u.id == hostile_id)
        .unwrap()
        .order;
    assert_eq!(
        *hostile_order,
        UnitOrder::AttackEntity(base_id),
        "Placing a Clan Base must aggro nearby hostile NPCs to contest it!"
    );

    // Friendly survivor should have been assigned UnitOrder::Build(base_id)
    assert!(
        world
            .units
            .iter()
            .any(|u| u.faction == PLAYER_FACTION && u.order == UnitOrder::Build(base_id)),
        "Friendly nearby survivor should be dispatched to build the Base!"
    );

    // 4. Remove the spawned hostile & wildlife (keeping distant rival clans alive so match continues)
    world
        .units
        .retain(|u| u.id != hostile_id && u.faction != WILDLIFE_FACTION);
    for _ in 0..200 {
        world.tick();
    }
    let finished = world
        .buildings
        .iter()
        .find(|b| b.id == base_id)
        .expect("Base should still exist");
    assert!(
        finished.is_complete() && finished.hp >= finished.max_hp - 1.0,
        "Survivor should finish building the Base to 100%! progress={}",
        finished.build_progress
    );

    // Now Sleeping Bag placement inside territory succeeds!
    assert!(
        world.apply_command(
            PLAYER_FACTION,
            PlayerCommand::PlaceBuilding {
                kind: BuildingKind::SleepingBag,
                pos: Vec2::new(sp.x + 6.5, sp.y),
            }
        ),
        "Completed Base should unlock Sleeping Bag placement!"
    );
}

#[test]
fn test_deployables_require_construction_and_builders_ignore_outside_bears() {
    let mut world = SimWorld::new_with_mutator(5150, WipeMutator::Standard);
    let sp = world.map.spawn_points[0];
    world.faction_state_mut(PLAYER_FACTION).unwrap().resources =
        ResourceBundle::new(600, 600, 600, 400);

    // 1. Place a wild Bear 24 tiles away (outside the 22-tile build radius) while constructing starter Base:
    // our builder must NOT drop the hammer and chase the Bear!
    let bear_id = world.spawn_unit_of_kind(
        WILDLIFE_FACTION,
        UnitKind::Bear,
        Vec2::new(sp.x + 24.0, sp.y),
        WeaponKind::Rock,
        UnitRole::Roamer,
        Some("Grizzly Bear".into()),
        None,
    );
    assert!(world.apply_command(
        PLAYER_FACTION,
        PlayerCommand::PlaceBuilding {
            kind: BuildingKind::Base,
            pos: sp,
        }
    ));
    let base_id = world
        .buildings
        .iter()
        .find(|b| b.faction == PLAYER_FACTION && b.kind == BuildingKind::Base)
        .unwrap()
        .id;

    for _ in 0..40 {
        world.tick();
    }
    let builder = world
        .units
        .iter()
        .find(|u| u.faction == PLAYER_FACTION)
        .expect("Starter builder should still be alive and building!");
    assert_ne!(
        builder.order,
        UnitOrder::AttackEntity(bear_id),
        "Builder must NOT run outside build radius to fight a wandering Bear!"
    );
    assert_eq!(
        builder.order,
        UnitOrder::Build(base_id),
        "Builder should stay focused on finishing the Base!"
    );

    // 2. Complete Base + Workbench T1, then place an Auto-Turret:
    // Auto-Turret starts incomplete (fragile, cannot shoot yet!) and requires survivor to build it!
    world.complete_all_buildings();
    assert!(world.apply_command(
        PLAYER_FACTION,
        PlayerCommand::PlaceBuilding {
            kind: BuildingKind::WorkbenchT1,
            pos: Vec2::new(sp.x - 6.5, sp.y),
        }
    ));
    world.complete_all_buildings();

    assert!(world.apply_command(
        PLAYER_FACTION,
        PlayerCommand::PlaceBuilding {
            kind: BuildingKind::AutoTurret,
            pos: Vec2::new(sp.x + 6.5, sp.y),
        }
    ));
    let turret = world
        .buildings
        .iter()
        .find(|b| b.faction == PLAYER_FACTION && b.kind == BuildingKind::AutoTurret)
        .expect("Auto-Turret construction site should exist");
    let turret_id = turret.id;
    assert!(
        !turret.is_complete() && turret.hp < turret.max_hp * 0.25,
        "Auto-Turret must start fragile & incomplete (no instant mid-raid turret spam!)"
    );

    // Unfinished Auto-Turret MUST NOT fire at an enemy standing right next to it!
    let target_id = world.spawn_unit(
        RED_RAIDERS_FACTION,
        Vec2::new(sp.x + 12.0, sp.y),
        WeaponKind::Rock,
        UnitRole::Idle,
    );
    // Freeze builder far away so turret stays incomplete while we check firing
    world.units.iter_mut().for_each(|u| {
        if u.faction == PLAYER_FACTION {
            u.order = UnitOrder::MoveTo(Vec2::new(sp.x - 12.0, sp.y));
            u.path.clear();
        }
    });
    let hp_before = world.units.iter().find(|u| u.id == target_id).unwrap().hp;
    for _ in 0..25 {
        world.tick();
    }
    let hp_after = world.units.iter().find(|u| u.id == target_id).unwrap().hp;
    assert!(
        (hp_after - hp_before).abs() < 0.01,
        "Unfinished Auto-Turret must NOT shoot before construction completes! before={} after={}",
        hp_before,
        hp_after
    );

    // Once survivor finishes hammering the Auto-Turret, it activates!
    world.complete_all_buildings();
    assert!(
        world
            .buildings
            .iter()
            .find(|b| b.id == turret_id)
            .unwrap()
            .is_complete()
    );
    for _ in 0..30 {
        world.tick();
    }
    let hp_online = world
        .units
        .iter()
        .find(|u| u.id == target_id)
        .map(|u| u.hp)
        .unwrap_or(0.0);
    assert!(
        hp_online < hp_before,
        "Completed Auto-Turret should immediately open fire on enemy!"
    );
}
