use crate::SimWorld;
use crate::types::*;

pub fn step_roles_and_gathering(world: &mut SimWorld) {
    let unit_count = world.units.len();

    let bases: Vec<(FactionId, Vec2)> = world
        .buildings
        .iter()
        .filter(|b| b.kind == BuildingKind::Base)
        .map(|b| (b.faction, b.pos))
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
        let domain = kind.domain();

        // ---- BASE RADIUS AUTO-DEFEND ----
        let can_auto_defend_base =
            !matches!(cur_order, UnitOrder::AttackEntity(_) | UnitOrder::MoveTo(_));
        if can_auto_defend_base && world.tick % 6 == (i as u64 % 6) {
            if let Some(&(_, base_pos)) = bases
                .iter()
                .find(|&&(bf, bp)| bf == faction && upos.dist(bp) <= TC_TERRITORY_RADIUS + 2.0)
            {
                if let Some((eid, epos)) =
                    find_nearest_enemy_unit(world, faction, base_pos, TC_TERRITORY_RADIUS + 4.0)
                {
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
                        let yield_amt = (base_yield * harvest_mult) as u32;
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
                if let Some((_, base_pos)) = world.nearest_friendly_base(faction, upos) {
                    if upos.dist(base_pos) <= 5.2 {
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
                    } else if world.units[i].path.is_empty() && world.units[i].repath_cd == 0 {
                        let path = world.map.find_path(upos, base_pos, &world.blocked_grid);
                        world.units[i].path = path;
                        world.units[i].repath_cd = 20;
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
                if kind.is_vehicle() {
                    if world.units[i].repath_cd == 0 {
                        let aggro = world.units[i].combat_range() + 4.0;
                        if let Some((eid, epos)) =
                            find_nearest_enemy_unit(world, faction, upos, aggro)
                        {
                            world.units[i].order = UnitOrder::AttackEntity(eid);
                            world.units[i].path =
                                world
                                    .map
                                    .find_path_domain(upos, epos, &world.blocked_grid, domain);
                        }
                        world.units[i].repath_cd = 15;
                    }
                    continue;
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
                            let pref = world.units[i].preferred_resource;
                            if let Some((nid, npos)) = find_best_node(world, upos, pref) {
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
                            ) {
                                world.units[i].order = UnitOrder::AttackEntity(eid);
                                world.units[i].path =
                                    world.map.find_path(upos, epos, &world.blocked_grid);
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
                            if let Some((eid, epos)) =
                                find_nearest_enemy_unit(world, faction, upos, aggro)
                            {
                                world.units[i].order = UnitOrder::AttackEntity(eid);
                                world.units[i].path =
                                    world.map.find_path(upos, epos, &world.blocked_grid);
                            }
                            world.units[i].repath_cd = 15;
                        }
                    }
                }
            }

            UnitOrder::AttackMove(_) => {
                if world.units[i].repath_cd % 6 == 0 {
                    let aggro = (world.units[i].combat_range() + 4.0).max(15.0);
                    if let Some((eid, epos)) = find_nearest_enemy_unit(world, faction, upos, aggro)
                    {
                        world.units[i].order = UnitOrder::AttackEntity(eid);
                        world.units[i].path =
                            world
                                .map
                                .find_path_domain(upos, epos, &world.blocked_grid, domain);
                    }
                }
            }

            UnitOrder::MoveTo(_) | UnitOrder::AttackEntity(_) => {}
        }
    }
}

fn find_best_node(
    world: &SimWorld,
    from: Vec2,
    preferred: Option<ResourceKind>,
) -> Option<(EntityId, Vec2)> {
    if let Some(pref) = preferred {
        let best = world
            .nodes
            .iter()
            .filter(|n| n.amount > 0 && n.kind == pref && n.pos.dist(from) <= 65.0)
            .min_by(|a, b| {
                a.pos
                    .dist_sq(from)
                    .partial_cmp(&b.pos.dist_sq(from))
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
        if let Some(n) = best {
            return Some((n.id, n.pos));
        }
    }
    world
        .nodes
        .iter()
        .filter(|n| n.amount > 0)
        .min_by(|a, b| {
            a.pos
                .dist_sq(from)
                .partial_cmp(&b.pos.dist_sq(from))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|n| (n.id, n.pos))
}

fn find_nearest_enemy_unit(
    world: &SimWorld,
    faction: FactionId,
    center: Vec2,
    max_dist: f32,
) -> Option<(EntityId, Vec2)> {
    let max_d2 = max_dist * max_dist;
    world
        .units
        .iter()
        .filter(|u| u.faction != faction && u.pos.dist_sq(center) <= max_d2)
        .min_by(|a, b| {
            a.pos
                .dist_sq(center)
                .partial_cmp(&b.pos.dist_sq(center))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|u| (u.id, u.pos))
}
