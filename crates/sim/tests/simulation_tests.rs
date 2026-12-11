use islandwars_sim::commands::PlayerCommand;
use islandwars_sim::types::*;
use islandwars_sim::SimWorld;

#[test]
fn test_determinism() {
    let mut w1 = SimWorld::new(424242);
    let mut w2 = SimWorld::new(424242);

    let u1 = w1.units.iter().find(|u| u.faction == PLAYER_FACTION).unwrap().id;
    let u2 = w2.units.iter().find(|u| u.faction == PLAYER_FACTION).unwrap().id;
    assert_eq!(u1, u2);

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
fn test_island_generation_and_pathfinding() {
    let world = SimWorld::new(1337);
    assert_eq!(world.map.spawn_points.len(), 3);
    for &sp in &world.map.spawn_points {
        assert!(world.map.is_walkable_world(sp), "Spawn point {:?} is not walkable", sp);
    }
    assert!(world.nodes.len() >= 100, "Expected plentiful resource nodes");

    let path = world.map.find_path(
        world.map.spawn_points[0],
        world.map.monument_center,
        &world.blocked_grid,
    );
    assert!(!path.is_empty(), "Path from spawn to central Dome should exist");
    for wp in &path {
        assert!(world.map.is_walkable_world(*wp), "Waypoint {:?} landed in water", wp);
    }
}

#[test]
fn test_base_auto_evolution_and_upkeep() {
    let mut world = SimWorld::new(77);
    let sp = world.map.spawn_points[0];

    // Place starter Wood 2x1 Base
    let placed = world.apply_command(
        PLAYER_FACTION,
        PlayerCommand::PlaceBuilding {
            kind: BuildingKind::Base,
            pos: sp,
        },
    );
    assert!(placed, "Player should afford and place starter Base");

    // Rival cannot place a Base inside player's build radius
    let nearby = Vec2::new(sp.x + 8.0, sp.y + 4.0);
    assert!(
        !world.is_build_valid(RED_RAIDERS_FACTION, BuildingKind::Base, nearby),
        "Rival must not place Base inside player build radius"
    );

    // Give plenty of resources so Base auto-evolves from Wood 2x1 -> Stone 2x2 -> ShootingFloor -> Compound!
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

    // Drain resources to 0 and advance to upkeep tick to verify decay triggers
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
fn test_auto_defend_when_shot_and_in_base_radius() {
    let mut world = SimWorld::new(555);
    let sp = world.map.spawn_points[0];

    // 1. Test gatherer in the wild auto-defends when shot
    let p = world.map.monument_center;
    let gatherer_id = world.spawn_unit(
        PLAYER_FACTION,
        Vec2::new(p.x - 5.0, p.y),
        WeaponKind::Bow,
        UnitRole::Gatherer,
    );
    let node_id = world.nodes.first().unwrap().id;
    world.units.iter_mut().find(|u| u.id == gatherer_id).unwrap().order = UnitOrder::Gather(node_id);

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
        "Gatherer shot in the wild should auto-switch to defending against attacker!"
    );

    // 2. Test gatherer inside Base build radius auto-defends when bot enters build radius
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
fn test_combat_loot_bag_and_recovery() {
    let mut world = SimWorld::new(999);
    let p = world.map.monument_center;

    let ally_id = world.spawn_unit(
        PLAYER_FACTION,
        Vec2::new(p.x - 4.0, p.y),
        WeaponKind::SemiAutoRifle,
        UnitRole::Roamer,
    );
    let enemy_id = world.spawn_unit(
        RED_RAIDERS_FACTION,
        Vec2::new(p.x + 2.0, p.y),
        WeaponKind::Revolver,
        UnitRole::Idle,
    );
    if let Some(eu) = world.units.iter_mut().find(|u| u.id == enemy_id) {
        eu.hp = 20.0;
        eu.carry = ResourceBundle::new(40, 30, 20, 15);
    }

    world.apply_command(
        PLAYER_FACTION,
        PlayerCommand::AttackEntity {
            unit_ids: vec![ally_id],
            target_id: enemy_id,
        },
    );

    for _ in 0..40 {
        world.tick();
    }

    assert!(
        !world.units.iter().any(|u| u.id == enemy_id),
        "Enemy unit should be eliminated"
    );
    let bag_id = world
        .loot_bags
        .iter()
        .find(|b| !b.is_airdrop)
        .expect("Eliminated enemy should drop a LootBag")
        .id;

    let scrap_before = world.faction_state(PLAYER_FACTION).unwrap().resources.scrap;
    world.apply_command(
        PLAYER_FACTION,
        PlayerCommand::LootBag {
            unit_ids: vec![ally_id],
            bag_id,
        },
    );
    for _ in 0..80 {
        world.tick();
    }

    let scrap_after = world.faction_state(PLAYER_FACTION).unwrap().resources.scrap;
    assert!(
        scrap_after > scrap_before,
        "Looting enemy bag should grant their scrap & resources"
    );
}

#[test]
fn test_ai_clan_progression_and_airdrop() {
    let mut world = SimWorld::new(2026);
    for _ in 0..2400 {
        world.tick();
    }

    let red_bases = world
        .buildings
        .iter()
        .filter(|b| b.faction == RED_RAIDERS_FACTION && b.kind == BuildingKind::Base)
        .count();
    let iron_bases = world
        .buildings
        .iter()
        .filter(|b| b.faction == IRON_SYNDICATE_FACTION && b.kind == BuildingKind::Base)
        .count();

    assert!(red_bases >= 1, "Red Raiders should have built a Base");
    assert!(iron_bases >= 1, "Iron Syndicate should have built a Base");
    assert!(
        world.faction_pop(RED_RAIDERS_FACTION) >= 2
            || world.faction_pop(IRON_SYNDICATE_FACTION) >= 2,
        "AI clans should recruit additional members"
    );
    assert!(
        world.next_airdrop_tick > 1100,
        "First timed Airdrop should have triggered by tick 2400"
    );
}
