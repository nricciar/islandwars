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
    assert!(world.apply_command(
        PLAYER_FACTION,
        PlayerCommand::PlaceBuilding {
            kind: BuildingKind::WorkbenchT1,
            pos: Vec2::new(sp.x + 6.0, sp.y)
        }
    ));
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
    assert!(
        elite_crates >= 3,
        "Patrol Helicopter crash should drop 3 Elite Crates! got {}",
        elite_crates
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
