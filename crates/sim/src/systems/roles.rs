use crate::SimWorld;
use crate::map::WORLD_SIZE;
use crate::types::*;

pub fn step_roles_and_gathering(world: &mut SimWorld) {
    let unit_count = world.units.len();

    let bases: Vec<(FactionId, Vec2)> = world
        .buildings
        .iter()
        .filter(|b| b.kind == BuildingKind::Base)
        .map(|b| (b.faction, b.pos))
        .collect();

    let bosses: Vec<(UnitKind, Vec2)> = world
        .units
        .iter()
        .filter(|u| u.hp > 0.0 && u.kind.is_boss())
        .map(|u| (u.kind, u.pos))
        .collect();

    let harvest_mult = world.mutator.harvest_mult();

    for i in 0..unit_count {
        if world.units[i].gather_cd > 0 {
            world.units[i].gather_cd -= 1;
        }

        let faction = world.units[i].faction;
        if faction.is_npc_hazard() {
            continue;
        }
        let kind = world.units[i].kind;
        let upos = world.units[i].pos;
        let cur_order = world.units[i].order.clone();
        let role = world.units[i].role;
        let domain = kind.domain();
        let can_hit_air = world.units[i].can_hit_air();
        let is_flying = kind.is_flying();
        let unit_range = world.units[i].combat_range();

        // ---- GATHERER BOSS EVASION (Bradley APC & Patrol Helicopter) ----
        // Gatherers instinctively steer clear of Bradley APC & Patrol Helicopter instead of
        // walking into missile fire or trying to fight them!
        if kind == UnitKind::Survivor
            && role == UnitRole::Gatherer
            && !bosses.is_empty()
            && !matches!(
                cur_order,
                UnitOrder::AttackEntity(_) | UnitOrder::AttackMove(_)
            )
            && world.tick % 5 == (i as u64 % 5)
        {
            let armed_for_heli =
                world.units[i].weapon >= WeaponKind::Bow || world.units[i].has_armor;
            let threat = bosses.iter().find(|&&(bk, bp)| {
                let danger_r = match bk {
                    UnitKind::BradleyApc => 26.0,
                    UnitKind::PatrolHeli => {
                        if armed_for_heli {
                            30.0
                        } else {
                            18.0
                        }
                    }
                    _ => 0.0,
                };
                upos.dist(bp) <= danger_r
            });
            if let Some(&(_, boss_pos)) = threat {
                let already_fleeing_safely = matches!(cur_order, UnitOrder::MoveTo(dest) if dest.dist(boss_pos) > 32.0 && !world.units[i].path.is_empty());
                if !already_fleeing_safely {
                    let friendly_base = bases
                        .iter()
                        .filter(|&&(bf, _)| bf == faction)
                        .min_by(|a, b| {
                            a.1.dist_sq(upos)
                                .partial_cmp(&b.1.dist_sq(upos))
                                .unwrap_or(std::cmp::Ordering::Equal)
                        })
                        .map(|&(_, bp)| bp);
                    let escape = find_escape_point(world, upos, boss_pos, friendly_base);
                    let path = world.map.find_path(upos, escape, &world.blocked_grid);
                    world.units[i].order = UnitOrder::MoveTo(escape);
                    world.units[i].path = path;
                    world.units[i].repath_cd = 18;
                    continue;
                }
            }
        }

        // ---- BASE RADIUS AUTO-DEFEND ----
        let can_auto_defend_base = !matches!(
            cur_order,
            UnitOrder::AttackEntity(_) | UnitOrder::MoveTo(_) | UnitOrder::Build(_)
        );
        if can_auto_defend_base && world.tick % 6 == (i as u64 % 6) {
            if let Some(&(_, base_pos)) = bases
                .iter()
                .find(|&&(bf, bp)| bf == faction && upos.dist(bp) <= TC_TERRITORY_RADIUS)
            {
                if let Some((eid, epos)) = find_nearest_enemy_unit(
                    world,
                    faction,
                    base_pos,
                    TC_TERRITORY_RADIUS,
                    upos,
                    can_hit_air,
                    is_flying,
                    unit_range,
                    role == UnitRole::Gatherer,
                ) {
                    let path = world
                        .map
                        .find_path_domain(upos, epos, &world.blocked_grid, domain);
                    world.units[i].order = UnitOrder::AttackEntity(eid);
                    world.units[i].path = path;
                    world.units[i].repath_cd = 15;
                    continue;
                }
            }
        }

        match cur_order {
            UnitOrder::Gather(node_id) => {
                if kind != UnitKind::Survivor {
                    world.units[i].order = UnitOrder::None;
                    continue;
                }
                // Opportunistically scoop up nearby dropped loot bags while gathering!
                if !world.loot_bags.is_empty() && world.tick % 12 == (i as u64 % 12) {
                    if let Some((bid, bpos)) =
                        find_nearby_loot_bag(world, faction, upos, 22.0, domain, &bosses, true)
                    {
                        let path = world.map.find_path(upos, bpos, &world.blocked_grid);
                        world.units[i].order = UnitOrder::LootBag(bid);
                        world.units[i].path = path;
                        world.units[i].repath_cd = 15;
                        continue;
                    }
                }
                let node_info = world
                    .nodes
                    .iter()
                    .position(|n| n.id == node_id && n.amount > 0);
                let Some(n_idx) = node_info else {
                    world.units[i].order = UnitOrder::None;
                    world.units[i].path.clear();
                    continue;
                };
                let npos = world.nodes[n_idx].pos;
                let nkind = world.nodes[n_idx].kind;

                let dist = upos.dist(npos);
                if dist <= 3.0 {
                    world.units[i].path.clear();
                    world.units[i].yaw = npos.sub(upos).angle();
                    if world.units[i].gather_cd == 0 {
                        let has_jack = world.faction_has_perk(faction, ClanPerk::JackhammerEconomy);
                        world.units[i].gather_cd = if has_jack { 9 } else { 14 };
                        world.units[i].swing_timer = 1.0;

                        let base_yield = match nkind {
                            ResourceKind::Wood => 12.0,
                            ResourceKind::Stone => 10.0,
                            ResourceKind::Metal => 9.0,
                            ResourceKind::Scrap => 8.0,
                        };
                        let ai_mult = if faction == PLAYER_FACTION {
                            1.0
                        } else {
                            world.difficulty.ai_harvest_mult()
                        };
                        let yield_amt = (base_yield * harvest_mult * ai_mult) as u32;
                        let taken = yield_amt.min(world.nodes[n_idx].amount);
                        world.nodes[n_idx].amount -= taken;
                        if world.nodes[n_idx].amount == 0 {
                            world.nodes[n_idx].respawn_ticks = 2000;
                        }

                        let fx_kind = if nkind == ResourceKind::Wood {
                            FxKind::Chop
                        } else {
                            FxKind::Mine
                        };
                        world.push_fx(fx_kind, npos, taken as i32, nkind as u8);

                        let has_base = world.nearest_friendly_base(faction, upos).is_some();
                        if !has_base {
                            if let Some(fs) = world.faction_state_mut(faction) {
                                fs.resources.add_kind(nkind, taken);
                            }
                        } else {
                            world.units[i].carry.add_kind(nkind, taken);
                            if world.units[i].carry.total() >= world.units[i].carry_cap {
                                world.units[i].order = UnitOrder::ReturnToTc;
                                if let Some((_, base_pos)) =
                                    world.nearest_friendly_base(faction, upos)
                                {
                                    let path =
                                        world.map.find_path(upos, base_pos, &world.blocked_grid);
                                    world.units[i].path = path;
                                }
                            }
                        }
                    }
                } else if world.units[i].path.is_empty() && world.units[i].repath_cd == 0 {
                    let path = world.map.find_path(upos, npos, &world.blocked_grid);
                    world.units[i].path = path;
                    world.units[i].repath_cd = 20;
                }
            }

            UnitOrder::ReturnToTc => {
                if let Some((base_id, base_pos)) = world.nearest_friendly_base(faction, upos) {
                    let drop_r = world
                        .buildings
                        .iter()
                        .find(|b| b.id == base_id)
                        .map(|b| {
                            if b.base_stage >= BaseStage::ExternalCompound {
                                9.5
                            } else {
                                7.2
                            }
                        })
                        .unwrap_or(7.2);
                    let dist = upos.dist(base_pos);
                    let mut should_deposit = dist <= drop_r;

                    if !should_deposit
                        && world.units[i].path.is_empty()
                        && world.units[i].repath_cd == 0
                    {
                        let path = world.map.find_path(upos, base_pos, &world.blocked_grid);
                        if path.is_empty() && dist <= drop_r + 4.0 {
                            // Base is tightly boxed by terrain/buildings — deposit from the perimeter instead of deadlocking!
                            should_deposit = true;
                        } else {
                            world.units[i].path = path;
                            world.units[i].repath_cd = 15;
                        }
                    }

                    if should_deposit {
                        let mut delivered = world.units[i].carry;
                        delivered.wood = (delivered.wood as f32 * 1.15) as u32;
                        delivered.stone = (delivered.stone as f32 * 1.15) as u32;
                        delivered.metal = (delivered.metal as f32 * 1.15) as u32;
                        delivered.scrap = (delivered.scrap as f32 * 1.15) as u32;

                        world.units[i].carry = ResourceBundle::ZERO;
                        world.units[i].order = UnitOrder::None;
                        world.units[i].path.clear();

                        let total_del = delivered.total();
                        if let Some(fs) = world.faction_state_mut(faction) {
                            fs.resources.add(&delivered);
                        }
                        if total_del > 0 && faction == PLAYER_FACTION {
                            world.push_fx(FxKind::LootPickup, base_pos, total_del as i32, 0);
                            world.grant_xp(PLAYER_FACTION, 8);
                        }
                    }
                } else {
                    world.units[i].order = UnitOrder::None;
                }
            }

            UnitOrder::LootBag(bag_id) => {
                let Some(b_idx) = world.loot_bags.iter().position(|b| b.id == bag_id) else {
                    world.units[i].order = UnitOrder::None;
                    world.units[i].path.clear();
                    continue;
                };
                let bpos = world.loot_bags[b_idx].pos;
                let pickup_r = if kind.is_vehicle() { 5.2 } else { 3.0 };
                if upos.dist(bpos) <= pickup_r {
                    let bag = world.loot_bags.remove(b_idx);
                    let mut desc_parts = Vec::new();
                    if !bag.resources.is_empty() {
                        if let Some(fs) = world.faction_state_mut(faction) {
                            fs.resources.add(&bag.resources);
                        }
                        desc_parts.push(format!("{} res", bag.resources.total()));
                    }
                    if kind == UnitKind::Survivor {
                        if let Some(w) = bag.weapon {
                            if w > world.units[i].weapon {
                                world.units[i].weapon = w;
                                desc_parts.push(w.label().to_string());
                            }
                        }
                        if bag.has_armor && !world.units[i].has_armor {
                            world.units[i].has_armor = true;
                            world.units[i].max_hp = world.units[i].effective_max_hp();
                            world.units[i].hp =
                                (world.units[i].hp + 75.0).min(world.units[i].max_hp);
                            desc_parts.push("Armor".to_string());
                        }
                        if bag.satchels > 0 {
                            world.units[i].satchels =
                                (world.units[i].satchels + bag.satchels).min(5);
                            desc_parts.push(format!("{} Satchel(s)", bag.satchels));
                        }
                    } else if let Some(w) = bag.weapon {
                        // Vehicles looting an Oil Rig/Heli Crate pass weapon value as bonus Scrap!
                        if let Some(fs) = world.faction_state_mut(faction) {
                            fs.resources.scrap += 45;
                        }
                        desc_parts.push(format!("{} (+45Sc)", w.label()));
                    }

                    world.units[i].order = UnitOrder::None;
                    world.units[i].path.clear();
                    world.push_fx(FxKind::LootPickup, bpos, bag.resources.total() as i32, 3);

                    if faction == PLAYER_FACTION {
                        world.grant_xp(PLAYER_FACTION, if bag.is_airdrop { 65 } else { 20 });
                    }

                    if bag.is_airdrop {
                        let fname = world
                            .faction_state(faction)
                            .map(|f| f.name.clone())
                            .unwrap_or_default();
                        let sev = if faction == PLAYER_FACTION {
                            EventSeverity::Good
                        } else {
                            EventSeverity::Warn
                        };
                        world.push_event(
                            sev,
                            format!(
                                "{} secured an Elite Crate! ({})",
                                fname,
                                desc_parts.join(", ")
                            ),
                            Some(bpos),
                        );
                    } else if faction == PLAYER_FACTION && !desc_parts.is_empty() {
                        world.push_event(
                            EventSeverity::Good,
                            format!("Looted bag: {}", desc_parts.join(", ")),
                            Some(bpos),
                        );
                    }
                } else if world.units[i].path.is_empty() && world.units[i].repath_cd == 0 {
                    let path = world
                        .map
                        .find_path_domain(upos, bpos, &world.blocked_grid, domain);
                    world.units[i].path = path;
                    world.units[i].repath_cd = 20;
                }
            }

            UnitOrder::None => {
                // Persistent Attack-Move: resume marching toward destination after killing an enemy en route!
                if let Some(dest) = world.units[i].attack_move_dest {
                    if upos.dist(dest) > 4.0 {
                        let path =
                            world
                                .map
                                .find_path_domain(upos, dest, &world.blocked_grid, domain);
                        world.units[i].order = UnitOrder::AttackMove(dest);
                        world.units[i].path = path;
                        continue;
                    } else {
                        world.units[i].attack_move_dest = None;
                    }
                }

                if kind.is_vehicle() {
                    if world.units[i].repath_cd == 0 {
                        let aggro = unit_range + 4.0;
                        if let Some((eid, epos)) = find_nearest_enemy_unit(
                            world,
                            faction,
                            upos,
                            aggro,
                            upos,
                            can_hit_air,
                            is_flying,
                            unit_range,
                            false,
                        ) {
                            world.units[i].order = UnitOrder::AttackEntity(eid);
                            world.units[i].path =
                                world
                                    .map
                                    .find_path_domain(upos, epos, &world.blocked_grid, domain);
                        } else if let Some((bid, bpos)) =
                            find_nearby_loot_bag(world, faction, upos, 24.0, domain, &bosses, false)
                        {
                            world.units[i].order = UnitOrder::LootBag(bid);
                            world.units[i].path =
                                world
                                    .map
                                    .find_path_domain(upos, bpos, &world.blocked_grid, domain);
                        }
                        world.units[i].repath_cd = 15;
                    }
                    continue;
                }

                if kind == UnitKind::Survivor && world.units[i].repath_cd == 0 {
                    // Auto-resume any abandoned nearby unfinished Base construction site!
                    if let Some((ubid, ubpos)) = world
                        .buildings
                        .iter()
                        .find(|b| {
                            b.faction == faction
                                && !b.is_complete()
                                && b.pos.dist(upos) <= BASE_BUILD_PROXIMITY
                                && !world.units.iter().any(|u| {
                                    u.faction == faction && u.order == UnitOrder::Build(b.id)
                                })
                        })
                        .map(|b| (b.id, b.pos))
                    {
                        let path = world.map.find_path(upos, ubpos, &world.blocked_grid);
                        world.units[i].order = UnitOrder::Build(ubid);
                        world.units[i].path = path;
                        world.units[i].repath_cd = 15;
                        continue;
                    }
                }

                match world.units[i].role {
                    UnitRole::Gatherer => {
                        if world.units[i].carry.total() >= world.units[i].carry_cap {
                            if let Some((_, base_pos)) = world.nearest_friendly_base(faction, upos)
                            {
                                world.units[i].order = UnitOrder::ReturnToTc;
                                world.units[i].path =
                                    world.map.find_path(upos, base_pos, &world.blocked_grid);
                                continue;
                            }
                        }
                        if world.units[i].repath_cd == 0 {
                            if let Some((bid, bpos)) = find_nearby_loot_bag(
                                world, faction, upos, 26.0, domain, &bosses, true,
                            ) {
                                world.units[i].order = UnitOrder::LootBag(bid);
                                world.units[i].path =
                                    world.map.find_path(upos, bpos, &world.blocked_grid);
                                world.units[i].repath_cd = 15;
                                continue;
                            }
                            let pref = world.units[i].preferred_resource;
                            let priorities = world
                                .faction_state(faction)
                                .map(|f| f.gather_priorities)
                                .unwrap_or([true; 4]);
                            if let Some((nid, npos)) =
                                find_best_node(world, upos, pref, priorities, &bosses)
                            {
                                world.units[i].order = UnitOrder::Gather(nid);
                                world.units[i].path =
                                    world.map.find_path(upos, npos, &world.blocked_grid);
                            }
                            world.units[i].repath_cd = 30;
                        }
                    }
                    UnitRole::Guard => {
                        if world.units[i].repath_cd == 0 {
                            let guard_anchor = world
                                .nearest_friendly_base(faction, upos)
                                .map(|(_, p)| p)
                                .unwrap_or(upos);
                            if let Some((eid, epos)) = find_nearest_enemy_unit(
                                world,
                                faction,
                                guard_anchor,
                                TC_TERRITORY_RADIUS + 4.0,
                                upos,
                                can_hit_air,
                                is_flying,
                                unit_range,
                                false,
                            ) {
                                world.units[i].order = UnitOrder::AttackEntity(eid);
                                world.units[i].path =
                                    world.map.find_path(upos, epos, &world.blocked_grid);
                            } else if let Some((bid, bpos)) = find_nearby_loot_bag(
                                world,
                                faction,
                                guard_anchor,
                                TC_TERRITORY_RADIUS + 4.0,
                                domain,
                                &bosses,
                                false,
                            ) {
                                world.units[i].order = UnitOrder::LootBag(bid);
                                world.units[i].path =
                                    world.map.find_path(upos, bpos, &world.blocked_grid);
                            } else if upos.dist(guard_anchor) > 13.0 {
                                world.units[i].path =
                                    world.map.find_path(upos, guard_anchor, &world.blocked_grid);
                            }
                            world.units[i].repath_cd = 20;
                        }
                    }
                    UnitRole::Idle | UnitRole::Roamer => {
                        if world.units[i].repath_cd == 0 {
                            let aggro = world.units[i].weapon.range().max(12.0);
                            if let Some((eid, epos)) = find_nearest_enemy_unit(
                                world,
                                faction,
                                upos,
                                aggro,
                                upos,
                                can_hit_air,
                                is_flying,
                                unit_range,
                                false,
                            ) {
                                world.units[i].order = UnitOrder::AttackEntity(eid);
                                world.units[i].path =
                                    world.map.find_path(upos, epos, &world.blocked_grid);
                            } else if let Some((bid, bpos)) = find_nearby_loot_bag(
                                world, faction, upos, 22.0, domain, &bosses, false,
                            ) {
                                world.units[i].order = UnitOrder::LootBag(bid);
                                world.units[i].path =
                                    world.map.find_path(upos, bpos, &world.blocked_grid);
                            }
                            world.units[i].repath_cd = 15;
                        }
                    }
                }
            }

            UnitOrder::AttackMove(dest) => {
                if world.units[i].repath_cd % 6 == 0 {
                    let aggro = (unit_range + 5.0).max(16.0);
                    if let Some((eid, epos)) = find_nearest_enemy_unit(
                        world,
                        faction,
                        upos,
                        aggro,
                        upos,
                        can_hit_air,
                        is_flying,
                        unit_range,
                        false,
                    ) {
                        world.units[i].attack_move_dest = Some(dest);
                        world.units[i].order = UnitOrder::AttackEntity(eid);
                        world.units[i].path =
                            world
                                .map
                                .find_path_domain(upos, epos, &world.blocked_grid, domain);
                    } else if let Some((bid, bpos)) =
                        find_nearest_enemy_building(world, faction, upos, aggro)
                    {
                        world.units[i].attack_move_dest = Some(dest);
                        world.units[i].order = UnitOrder::AttackEntity(bid);
                        world.units[i].path =
                            world
                                .map
                                .find_path_domain(upos, bpos, &world.blocked_grid, domain);
                    }
                }
            }

            UnitOrder::Build(building_id) => {
                if kind != UnitKind::Survivor {
                    world.units[i].order = UnitOrder::None;
                    continue;
                }
                let Some(b_idx) = world
                    .buildings
                    .iter()
                    .position(|b| b.id == building_id && b.faction == faction && !b.is_complete())
                else {
                    world.units[i].order = UnitOrder::None;
                    world.units[i].path.clear();
                    continue;
                };
                let bpos = world.buildings[b_idx].pos;
                let reach = world.buildings[b_idx].kind.footprint_radius() + 3.2;
                if upos.dist(bpos) <= reach {
                    world.units[i].path.clear();
                    world.units[i].yaw = bpos.sub(upos).angle();
                    // Build time scales per deployable (3s Bag, 5s WB1, 5.5s Tower, 7s Base/WB2, 8s Turret/SAM);
                    // multiple survivors hammering together build proportionally faster!
                    let bkind = world.buildings[b_idx].kind;
                    let step = 1.0 / bkind.build_ticks();
                    let max_hp = world.buildings[b_idx].max_hp;
                    world.buildings[b_idx].build_progress =
                        (world.buildings[b_idx].build_progress + step).min(1.0);
                    world.buildings[b_idx].hp =
                        (world.buildings[b_idx].hp + max_hp * 0.85 * step).min(max_hp);

                    if world.tick % 12 == (i as u64 % 12) {
                        world.units[i].swing_timer = 1.0;
                        world.push_fx(FxKind::Build, bpos, 0, faction.0);
                    }
                    // Hammering noise periodically aggros nearby rival fighters & Grubs to contest it!
                    if world.tick % 28 == (i as u64 % 28) {
                        world.aggro_nearby_hostiles_to_construction(faction, building_id, bpos);
                    }

                    if world.buildings[b_idx].is_complete() {
                        world.buildings[b_idx].build_progress = 1.0;
                        world.units[i].order = UnitOrder::None;
                        world.units[i].path.clear();
                        world.push_fx(FxKind::Upgrade, bpos, 0, 0);
                        if faction == PLAYER_FACTION {
                            let msg = match bkind {
                                BuildingKind::Base => {
                                    "Wood 2x1 Base completed! Spawns, crafting & territory active!"
                                        .to_string()
                                }
                                BuildingKind::WorkbenchT1 => {
                                    "Workbench T1 online! Guns, Boats, Cars, Balloons & Turrets unlocked!"
                                        .to_string()
                                }
                                BuildingKind::WorkbenchT2 => {
                                    "Workbench T2 online! SAR, AK-47 & Minicopters unlocked!"
                                        .to_string()
                                }
                                BuildingKind::SamSite => {
                                    "SAM Site completed & armed! Anti-air defense online."
                                        .to_string()
                                }
                                BuildingKind::AutoTurret => {
                                    "Auto-Turret completed & armed! Ground defense online."
                                        .to_string()
                                }
                                _ => format!("{} completed!", bkind.label()),
                            };
                            world.push_event(EventSeverity::Good, msg, Some(bpos));
                            world.grant_xp(
                                PLAYER_FACTION,
                                if bkind == BuildingKind::Base { 25 } else { 20 },
                            );
                        }
                    }
                } else if world.units[i].path.is_empty() && world.units[i].repath_cd == 0 {
                    let path = world.map.find_path(upos, bpos, &world.blocked_grid);
                    world.units[i].path = path;
                    world.units[i].repath_cd = 16;
                }
            }

            UnitOrder::MoveTo(_) | UnitOrder::AttackEntity(_) => {}
        }
    }
}

pub fn find_escape_point(
    world: &SimWorld,
    from: Vec2,
    threat_pos: Vec2,
    friendly_base: Option<Vec2>,
) -> Vec2 {
    let mut away = from.sub(threat_pos).normalize();
    if away.len_sq() < 1e-4 {
        away = Vec2::new(1.0, 0.0);
    }
    let dir = if let Some(bp) = friendly_base {
        if bp.dist(threat_pos) > from.dist(threat_pos) + 4.0 {
            let to_base = bp.sub(from).normalize();
            away.scale(0.65).add(to_base.scale(0.35)).normalize()
        } else {
            away
        }
    } else {
        away
    };

    let base_angle = dir.y.atan2(dir.x);
    for deg in [0.0_f32, 35.0, -35.0, 75.0, -75.0, 120.0, -120.0] {
        let ang = base_angle + deg.to_radians();
        for dist in [20.0_f32, 14.0] {
            let cand = Vec2::new(
                (from.x + ang.cos() * dist).clamp(8.0, WORLD_SIZE - 8.0),
                (from.y + ang.sin() * dist).clamp(8.0, WORLD_SIZE - 8.0),
            );
            if world.map.is_walkable_world(cand) && cand.dist(threat_pos) > from.dist(threat_pos) {
                return cand;
            }
        }
    }
    friendly_base.unwrap_or_else(|| {
        Vec2::new(
            (from.x + away.x * 14.0).clamp(8.0, WORLD_SIZE - 8.0),
            (from.y + away.y * 14.0).clamp(8.0, WORLD_SIZE - 8.0),
        )
    })
}

fn find_nearby_loot_bag(
    world: &SimWorld,
    faction: FactionId,
    center: Vec2,
    max_dist: f32,
    domain: MoveDomain,
    bosses: &[(UnitKind, Vec2)],
    avoid_bosses: bool,
) -> Option<(EntityId, Vec2)> {
    if world.loot_bags.is_empty() {
        return None;
    }
    let max_d2 = max_dist * max_dist;
    world
        .loot_bags
        .iter()
        .filter(|b| {
            if b.pos.dist_sq(center) > max_d2 {
                return false;
            }
            // Domain reachability: land units don't chase offshore crates; boats don't beach!
            match domain {
                MoveDomain::Land => {
                    if !world.map.is_walkable_world(b.pos) {
                        return false;
                    }
                }
                MoveDomain::Water => {
                    if !world.map.is_water_world(b.pos) {
                        return false;
                    }
                }
                MoveDomain::Air => {}
            }
            if avoid_bosses && node_near_boss(b.pos, bosses) {
                return false;
            }
            // Don't dogpile a bag an ally is already running to loot!
            let already_claimed = world
                .units
                .iter()
                .any(|u| u.faction == faction && u.order == UnitOrder::LootBag(b.id));
            !already_claimed
        })
        .min_by(|a, b| {
            // Prioritize Elite Crates & weapon/armor kits first, then closest bag!
            let prio = |bag: &LootBag| -> u8 {
                if bag.is_airdrop {
                    0
                } else if bag.weapon.is_some() || bag.has_armor || bag.satchels > 0 {
                    1
                } else {
                    2
                }
            };
            prio(a).cmp(&prio(b)).then_with(|| {
                a.pos
                    .dist_sq(center)
                    .partial_cmp(&b.pos.dist_sq(center))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
        })
        .map(|b| (b.id, b.pos))
}

fn node_near_boss(pos: Vec2, bosses: &[(UnitKind, Vec2)]) -> bool {
    bosses.iter().any(|&(bk, bp)| {
        let r = match bk {
            UnitKind::BradleyApc => 28.0,
            UnitKind::PatrolHeli => 26.0,
            _ => 0.0,
        };
        pos.dist(bp) <= r
    })
}

fn find_best_node(
    world: &SimWorld,
    from: Vec2,
    preferred: Option<ResourceKind>,
    priorities: [bool; 4],
    bosses: &[(UnitKind, Vec2)],
) -> Option<(EntityId, Vec2)> {
    // Dedicated specialist (Wood / Stone / Metal / Scrap): search island-wide, preferring
    // nodes outside Bradley APC / Patrol Helicopter danger zones!
    if let Some(pref) = preferred {
        let best_safe = world
            .nodes
            .iter()
            .filter(|n| n.amount > 0 && n.kind == pref && !node_near_boss(n.pos, bosses))
            .min_by(|a, b| {
                a.pos
                    .dist_sq(from)
                    .partial_cmp(&b.pos.dist_sq(from))
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
        if let Some(n) = best_safe {
            return Some((n.id, n.pos));
        }
        let best_any = world
            .nodes
            .iter()
            .filter(|n| n.amount > 0 && n.kind == pref)
            .min_by(|a, b| {
                a.pos
                    .dist_sq(from)
                    .partial_cmp(&b.pos.dist_sq(from))
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
        if let Some(n) = best_any {
            return Some((n.id, n.pos));
        }
    }
    // Auto-Gatherer: only harvest resources enabled in clan Gather Priority toggles,
    // steering clear of Bradley APC / Patrol Helicopter!
    world
        .nodes
        .iter()
        .filter(|n| n.amount > 0 && priorities[n.kind.index()] && !node_near_boss(n.pos, bosses))
        .min_by(|a, b| {
            a.pos
                .dist_sq(from)
                .partial_cmp(&b.pos.dist_sq(from))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .or_else(|| {
            world
                .nodes
                .iter()
                .filter(|n| n.amount > 0 && priorities[n.kind.index()])
                .min_by(|a, b| {
                    a.pos
                        .dist_sq(from)
                        .partial_cmp(&b.pos.dist_sq(from))
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
        })
        .map(|n| (n.id, n.pos))
}

fn find_nearest_enemy_unit(
    world: &SimWorld,
    faction: FactionId,
    center: Vec2,
    max_dist: f32,
    unit_pos: Vec2,
    can_hit_air: bool,
    is_flying: bool,
    unit_range: f32,
    avoid_bosses: bool,
) -> Option<(EntityId, Vec2)> {
    let max_d2 = max_dist * max_dist;
    world
        .units
        .iter()
        .filter(|u| {
            if u.faction == faction || u.pos.dist_sq(center) > max_d2 {
                return false;
            }
            if avoid_bosses && u.kind.is_boss() {
                return false;
            }
            // Don't suicide-charge passive wild Bears wandering outside your base/personal space!
            // Only auto-engage a Bear if it is actively attacking one of your clanmates OR within 9 tiles!
            if u.kind == UnitKind::Bear {
                let bear_hunting_ally = matches!(u.order, UnitOrder::AttackEntity(tid) if world.units.iter().any(|ally| ally.id == tid && ally.faction == faction));
                if !bear_hunting_ally && u.pos.dist(unit_pos) > 9.0 {
                    return false;
                }
            }
            if u.kind.is_flying() && !can_hit_air {
                return false;
            }
            // Ground units don't run off chasing a fast flying Patrol Heli beyond weapon range
            if u.kind == UnitKind::PatrolHeli
                && !is_flying
                && u.pos.dist(unit_pos) > unit_range + 2.0
            {
                return false;
            }
            true
        })
        .min_by(|a, b| {
            // Prioritize rival clan/ground threats over an overhead Patrol Helicopter so warring
            // teams never ignore each other to hold hands chasing the heli!
            let prio = |u: &Unit| -> u8 {
                if u.kind == UnitKind::PatrolHeli && !is_flying {
                    1
                } else {
                    0
                }
            };
            prio(a).cmp(&prio(b)).then_with(|| {
                a.pos
                    .dist_sq(unit_pos)
                    .partial_cmp(&b.pos.dist_sq(unit_pos))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
        })
        .map(|u| (u.id, u.pos))
}

fn find_nearest_enemy_building(
    world: &SimWorld,
    faction: FactionId,
    center: Vec2,
    max_dist: f32,
) -> Option<(EntityId, Vec2)> {
    let max_d2 = max_dist * max_dist;
    world
        .buildings
        .iter()
        .filter(|b| b.faction != faction && b.pos.dist_sq(center) <= max_d2)
        .min_by(|a, b| {
            // Prioritize clearing Auto-Turrets, WatchTowers, and Sleeping Bags before soaking turret fire!
            let prio = |k: BuildingKind| -> u8 {
                match k {
                    BuildingKind::AutoTurret | BuildingKind::WatchTower => 0,
                    BuildingKind::SleepingBag => 1,
                    BuildingKind::Base => 2,
                    _ => 3,
                }
            };
            prio(a.kind).cmp(&prio(b.kind)).then_with(|| {
                a.pos
                    .dist_sq(center)
                    .partial_cmp(&b.pos.dist_sq(center))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
        })
        .map(|b| (b.id, b.pos))
}
