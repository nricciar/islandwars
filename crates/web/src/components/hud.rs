use std::cell::RefCell;
use std::rc::Rc;

use islandwars_sim::commands::PlayerCommand;
use islandwars_sim::snapshot::HudSnapshot;
use islandwars_sim::types::*;
use wasm_bindgen::JsCast;
use web_sys::HtmlInputElement;
use yew::prelude::*;

use crate::bridge;
use crate::components::minimap::Minimap;
use crate::engine::{GameEngine, UiMode};

#[derive(Properties)]
pub struct HudProps {
    pub engine: Rc<RefCell<GameEngine>>,
    pub snap: Rc<HudSnapshot>,
    pub biomes: Rc<Vec<u8>>,
    pub terrain_version: u32,
    pub mode: UiMode,
    pub paused: bool,
    pub speed_mult: u8,
    pub muted: bool,
    pub on_refresh: Callback<()>,
}

impl PartialEq for HudProps {
    fn eq(&self, other: &Self) -> bool {
        self.snap == other.snap
            && self.terrain_version == other.terrain_version
            && self.mode == other.mode
            && self.paused == other.paused
            && self.speed_mult == other.speed_mult
            && self.muted == other.muted
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DockTab {
    Build,
    Armory,
    Vehicles,
}

#[function_component(Hud)]
pub fn hud(props: &HudProps) -> Html {
    let tab = use_state(|| DockTab::Build);
    let audio_open = use_state(|| false);
    let sfx_vol = use_state(|| (bridge::get_sfx_volume() * 100.0).round() as u32);
    let music_vol = use_state(|| (bridge::get_music_volume() * 100.0).round() as u32);
    let track_name = use_state(bridge::get_music_track);
    let snap = &props.snap;
    let res = snap.player_resources;
    let wb = snap.player_wb_tier;
    let has_tc = snap.player_tc_count > 0;
    let selected_unit_ids: Vec<EntityId> = snap.selected_units.iter().map(|u| u.id).collect();

    let mins = snap.match_seconds / 60;
    let secs = snap.match_seconds % 60;
    let drop_m = snap.next_airdrop_secs / 60;
    let drop_s = snap.next_airdrop_secs % 60;
    let day_label = if snap.time_of_day > 0.22 && snap.time_of_day < 0.72 {
        "☀\u{fe0f} DAY"
    } else if snap.time_of_day >= 0.72 && snap.time_of_day < 0.84 {
        "🌇 DUSK"
    } else {
        "🌙 NIGHT"
    };

    let on_toggle_speed = {
        let eng = props.engine.clone();
        let refresh = props.on_refresh.clone();
        Callback::from(move |_| {
            let mut e = eng.borrow_mut();
            e.speed_mult = if e.speed_mult == 1 { 2 } else { 1 };
            e.hud_dirty = true;
            drop(e);
            refresh.emit(());
        })
    };

    let on_toggle_pause = {
        let eng = props.engine.clone();
        let refresh = props.on_refresh.clone();
        Callback::from(move |_| {
            let mut e = eng.borrow_mut();
            e.paused = !e.paused;
            e.hud_dirty = true;
            drop(e);
            refresh.emit(());
        })
    };

    let on_toggle_audio_menu = {
        let audio_open = audio_open.clone();
        let sfx_vol = sfx_vol.clone();
        let music_vol = music_vol.clone();
        let track_name = track_name.clone();
        Callback::from(move |_| {
            let next = !*audio_open;
            if next {
                sfx_vol.set((bridge::get_sfx_volume() * 100.0).round() as u32);
                music_vol.set((bridge::get_music_volume() * 100.0).round() as u32);
                track_name.set(bridge::get_music_track());
            }
            audio_open.set(next);
        })
    };

    let on_sfx_input = {
        let sfx_vol = sfx_vol.clone();
        let eng = props.engine.clone();
        let refresh = props.on_refresh.clone();
        Callback::from(move |e: InputEvent| {
            if let Some(input) = e
                .target()
                .and_then(|t| t.dyn_into::<HtmlInputElement>().ok())
            {
                if let Ok(pct) = input.value().parse::<u32>() {
                    let clamped = pct.min(100);
                    sfx_vol.set(clamped);
                    bridge::set_sfx_volume(clamped as f32 / 100.0);
                    bridge::play_ui_click();
                    let muted = bridge::is_audio_muted();
                    let mut eg = eng.borrow_mut();
                    if eg.muted != muted {
                        eg.muted = muted;
                        drop(eg);
                        refresh.emit(());
                    }
                }
            }
        })
    };

    let on_music_input = {
        let music_vol = music_vol.clone();
        let eng = props.engine.clone();
        let refresh = props.on_refresh.clone();
        Callback::from(move |e: InputEvent| {
            if let Some(input) = e
                .target()
                .and_then(|t| t.dyn_into::<HtmlInputElement>().ok())
            {
                if let Ok(pct) = input.value().parse::<u32>() {
                    let clamped = pct.min(100);
                    music_vol.set(clamped);
                    bridge::set_music_volume(clamped as f32 / 100.0);
                    let muted = bridge::is_audio_muted();
                    let mut eg = eng.borrow_mut();
                    if eg.muted != muted {
                        eg.muted = muted;
                        drop(eg);
                        refresh.emit(());
                    }
                }
            }
        })
    };

    let on_next_track = {
        let track_name = track_name.clone();
        Callback::from(move |_| {
            track_name.set(bridge::next_music_track());
        })
    };

    let on_toggle_mute = {
        let eng = props.engine.clone();
        let refresh = props.on_refresh.clone();
        Callback::from(move |_| {
            let muted = bridge::toggle_audio_mute();
            let mut e = eng.borrow_mut();
            e.muted = muted;
            e.hud_dirty = true;
            drop(e);
            refresh.emit(());
        })
    };

    let cur_diff = snap.difficulty;
    let on_new_wipe = {
        let eng = props.engine.clone();
        let refresh = props.on_refresh.clone();
        Callback::from(move |_| {
            let seed = (js_sys::Date::now() as u64) ^ 0x5EED_CAFE;
            eng.borrow_mut().restart(seed, cur_diff);
            refresh.emit(());
        })
    };

    let on_toggle_difficulty = {
        let eng = props.engine.clone();
        let refresh = props.on_refresh.clone();
        Callback::from(move |_| {
            let next_diff = if cur_diff == Difficulty::Normal {
                Difficulty::Brutal
            } else {
                Difficulty::Normal
            };
            let seed = (js_sys::Date::now() as u64) ^ 0xB407_A111;
            eng.borrow_mut().restart(seed, next_diff);
            refresh.emit(());
        })
    };

    let on_focus_tc = {
        let eng = props.engine.clone();
        Callback::from(move |_| {
            eng.borrow_mut().focus_tc_or_unit();
        })
    };

    let on_select_all = {
        let eng = props.engine.clone();
        let refresh = props.on_refresh.clone();
        Callback::from(move |_| {
            eng.borrow_mut().select_all_player_units();
            refresh.emit(());
        })
    };

    let on_minimap_pan = Callback::from(move |(wx, wz): (f32, f32)| {
        bridge::focus_camera(wx, wz);
    });

    let on_minimap_move = {
        let eng = props.engine.clone();
        let refresh = props.on_refresh.clone();
        Callback::from(move |(wx, wz): (f32, f32)| {
            eng.borrow_mut().on_right_click(wx, wz, "ground", 0, 255);
            refresh.emit(());
        })
    };

    let on_recruit = {
        let eng = props.engine.clone();
        let refresh = props.on_refresh.clone();
        Callback::from(move |_| {
            let mut e = eng.borrow_mut();
            let near_building_id = e.selected_building;
            e.world.apply_command(
                PLAYER_FACTION,
                PlayerCommand::RecruitSurvivor { near_building_id },
            );
            e.hud_dirty = true;
            drop(e);
            refresh.emit(());
        })
    };

    let make_place_cb = |kind: BuildingKind| {
        let eng = props.engine.clone();
        let refresh = props.on_refresh.clone();
        Callback::from(move |_| {
            let mut e = eng.borrow_mut();
            let next = if e.mode == UiMode::Placing(kind) {
                UiMode::Normal
            } else {
                UiMode::Placing(kind)
            };
            e.set_mode(next);
            drop(e);
            refresh.emit(());
        })
    };

    let make_vehicle_cb = |kind: UnitKind| {
        let eng = props.engine.clone();
        let refresh = props.on_refresh.clone();
        Callback::from(move |_| {
            let mut e = eng.borrow_mut();
            e.world
                .apply_command(PLAYER_FACTION, PlayerCommand::BuildVehicle { kind });
            e.hud_dirty = true;
            drop(e);
            refresh.emit(());
        })
    };

    let make_role_cb = |role: UnitRole, pref: Option<ResourceKind>| {
        let eng = props.engine.clone();
        let refresh = props.on_refresh.clone();
        let ids = selected_unit_ids.clone();
        Callback::from(move |_| {
            if ids.is_empty() {
                return;
            }
            let mut e = eng.borrow_mut();
            e.world.apply_command(
                PLAYER_FACTION,
                PlayerCommand::SetUnitRole {
                    unit_ids: ids.clone(),
                    role,
                    preferred_resource: pref,
                },
            );
            e.hud_dirty = true;
            drop(e);
            refresh.emit(());
        })
    };

    let make_toggle_gather_cb = |resource: ResourceKind| {
        let eng = props.engine.clone();
        let refresh = props.on_refresh.clone();
        Callback::from(move |_| {
            let mut e = eng.borrow_mut();
            e.world.apply_command(
                PLAYER_FACTION,
                PlayerCommand::ToggleGatherPriority { resource },
            );
            e.hud_dirty = true;
            drop(e);
            refresh.emit(());
        })
    };

    let on_attack_move = {
        let eng = props.engine.clone();
        let refresh = props.on_refresh.clone();
        Callback::from(move |_| {
            let mut e = eng.borrow_mut();
            let next = if e.mode == UiMode::AttackMove {
                UiMode::Normal
            } else {
                UiMode::AttackMove
            };
            e.set_mode(next);
            drop(e);
            refresh.emit(());
        })
    };

    let make_weapon_cb = |weapon: WeaponKind| {
        let eng = props.engine.clone();
        let refresh = props.on_refresh.clone();
        let ids = selected_unit_ids.clone();
        Callback::from(move |_| {
            if ids.is_empty() {
                return;
            }
            let mut e = eng.borrow_mut();
            e.world.apply_command(
                PLAYER_FACTION,
                PlayerCommand::CraftWeapon {
                    unit_ids: ids.clone(),
                    weapon,
                },
            );
            e.hud_dirty = true;
            drop(e);
            refresh.emit(());
        })
    };

    let on_craft_armor = {
        let eng = props.engine.clone();
        let refresh = props.on_refresh.clone();
        let ids = selected_unit_ids.clone();
        Callback::from(move |_| {
            let mut e = eng.borrow_mut();
            e.world.apply_command(
                PLAYER_FACTION,
                PlayerCommand::CraftArmor {
                    unit_ids: ids.clone(),
                },
            );
            e.hud_dirty = true;
            drop(e);
            refresh.emit(());
        })
    };

    let on_craft_satchel = {
        let eng = props.engine.clone();
        let refresh = props.on_refresh.clone();
        let ids = selected_unit_ids.clone();
        Callback::from(move |_| {
            let mut e = eng.borrow_mut();
            e.world.apply_command(
                PLAYER_FACTION,
                PlayerCommand::CraftSatchel {
                    unit_ids: ids.clone(),
                },
            );
            e.hud_dirty = true;
            drop(e);
            refresh.emit(());
        })
    };

    let on_cancel_mode = {
        let eng = props.engine.clone();
        let refresh = props.on_refresh.clone();
        Callback::from(move |_| {
            eng.borrow_mut().set_mode(UiMode::Normal);
            refresh.emit(());
        })
    };

    let on_toggle_auto_expand = {
        let eng = props.engine.clone();
        let refresh = props.on_refresh.clone();
        Callback::from(move |_| {
            let mut e = eng.borrow_mut();
            e.world
                .apply_command(PLAYER_FACTION, PlayerCommand::ToggleAutoExpand);
            e.hud_dirty = true;
            drop(e);
            refresh.emit(());
        })
    };

    let build_options: &[(BuildingKind, &str, bool)] = &[
        (BuildingKind::Base, "100W • 7s • Needs survivor", true),
        (
            BuildingKind::SleepingBag,
            "60W • 3s • +2 Pop & Spawn",
            has_tc,
        ),
        (BuildingKind::WatchTower, "90W 60S • 5.5s Lookout", has_tc),
        (
            BuildingKind::AutoTurret,
            "130M 55Sc • 8s Turret (T1)",
            has_tc && wb >= 1,
        ),
        (
            BuildingKind::SamSite,
            "40S 130M 55Sc • 8s AA (T1)",
            has_tc && wb >= 1,
        ),
        (BuildingKind::WorkbenchT1, "120W 60S 40M 25Sc • 5s", has_tc),
        (
            BuildingKind::WorkbenchT2,
            "150W 120S 140M 90Sc • 7s",
            has_tc && wb >= 1,
        ),
    ];

    let has_pop_room = has_tc && snap.player_pop < snap.player_pop_cap;
    let can_recruit = has_tc
        && (snap.player_pop + snap.player_respawn_queue) < snap.player_pop_cap
        && res.can_afford(&RECRUIT_COST);

    let next_base_hint = match (&snap.player_next_base_label, &snap.player_next_base_cost) {
        (Some(lbl), Some(c)) => format!("Next: {} ({})", lbl, c.short_label()),
        _ if has_tc => "Max Armored Fortress!".to_string(),
        _ => "Drop Base first".to_string(),
    };

    html! {
        <div class="hud-shell">
            // ---- TOP RESOURCE & STATUS BAR ----
            <div class="top-bar">
                <div class="panel res-strip">
                    <span class="brand-tag">{"ISLAND WARS"}</span>
                    {for [
                        (ResourceKind::Wood, res.wood, "dot-wood", "Wood"),
                        (ResourceKind::Stone, res.stone, "dot-stone", "Stone"),
                        (ResourceKind::Metal, res.metal, "dot-metal", "Metal Ore"),
                        (ResourceKind::Scrap, res.scrap, "dot-scrap", "Scrap"),
                    ].into_iter().map(|(rk, amt, dot_cls, name)| {
                        let on = snap.player_gather_priorities[rk.index()];
                        let tip = if on {
                            format!("{} — Auto-Gather ON (Click to pause Auto-Gatherers on {})", name, name)
                        } else {
                            format!("{} — Auto-Gather OFF (Click to enable Auto-Gatherers on {})", name, name)
                        };
                        html! {
                            <button
                                class={classes!("res-pill", on.then_some("on"), (!on).then_some("off"))}
                                onclick={make_toggle_gather_cb(rk)}
                                title={tip}
                            >
                                <span class={classes!("res-dot", dot_cls)} />
                                <span>{amt}</span>
                                <span class="res-prio-tag">{if on { "⛏\u{fe0f}" } else { "×" }}</span>
                            </button>
                        }
                    })}
                    <span class="stat-pill" title="Clan Population / Cap">
                        {format!("👥 {}/{}", snap.player_pop, snap.player_pop_cap)}
                    </span>
                    <span class={classes!("stat-pill", (!snap.player_upkeep_ok).then_some("warn"))} title="Base Upkeep per 30s">
                        {format!("🏠 {}W {}S", snap.player_upkeep_wood, snap.player_upkeep_stone)}
                    </span>
                    <span class="stat-pill" title="Highest Workbench Tier">{format!("T{}", wb)}</span>
                    <span class="stat-pill mutator" title={snap.mutator.description()}>
                        {format!("🎲 {}", snap.mutator.label())}
                    </span>
                    <span class="stat-pill airdrop" title="Next Contested Airdrop">
                        {format!("📦 {}:{:02}", drop_m, drop_s)}
                    </span>
                    {if let Some(rsecs) = snap.player_respawn_secs {
                        let q_txt = if snap.player_respawn_queue > 1 {
                            format!("🛏\u{fe0f} {}s ×{}", rsecs, snap.player_respawn_queue)
                        } else {
                            format!("🛏\u{fe0f} {}s", rsecs)
                        };
                        html! {
                            <span class="stat-pill" style="border-color:var(--cyan);color:#67e8f9;" title="Dead clanmates waiting on Sleeping Bag / Base cooldowns">
                                {q_txt}
                            </span>
                        }
                    } else if snap.player_respawn_queue > 0 {
                        html! {
                            <span class="stat-pill" style="border-color:var(--cyan);color:#67e8f9;" title="Dead clanmates respawning at available Sleeping Bag / Base">
                                {format!("🛏\u{fe0f} ×{}", snap.player_respawn_queue)}
                            </span>
                        }
                    } else {
                        html! {}
                    }}
                </div>

                <div class="panel top-actions">
                    <span class="stat-pill" title="Wipe XP towards next Clan Doctrine perk">
                        {format!("XP {}/{}", snap.perk_xp, snap.next_perk_xp)}
                    </span>
                    <span
                        class={classes!("stat-pill", snap.is_night.then_some("mutator"))}
                        title={if snap.is_night {
                            "Night Raid Active: -30% enemy turret/tower range & +15% infantry ambush speed/damage!"
                        } else {
                            "Day/Night Cycle (Night gives -30% enemy turret range & +15% ambush bonus)"
                        }}
                    >
                        {if snap.is_night {
                            format!("🌙 {:02}:{:02}", mins, secs)
                        } else {
                            let icon = if day_label.starts_with('☀') { "☀\u{fe0f}" } else { "🌇" };
                            format!("{} {:02}:{:02}", icon, mins, secs)
                        }}
                    </span>
                    {if snap.wipe_climax {
                        html! { <span class="stat-pill warn" title="Wipe Climax: Accelerated Chaos Director events!">{"⚡"}</span> }
                    } else {
                        html! {}
                    }}
                    <button
                        class={classes!("btn", (snap.difficulty == Difficulty::Brutal).then_some("rust active"))}
                        onclick={on_toggle_difficulty}
                        title="Toggle Normal vs Brutal Rust difficulty (starts new Wipe)"
                    >
                        {if snap.difficulty == Difficulty::Brutal { "💀 Brutal" } else { "Normal" }}
                    </button>
                    <button class="btn" onclick={on_focus_tc} title="Center on Base (Space)">{"Base"}</button>
                    <button class="btn" onclick={on_select_all} title="Select All Units">{"All"}</button>
                    <button class={classes!("btn", (props.speed_mult == 2).then_some("active"))} onclick={on_toggle_speed} title="Toggle 1x / 2x Speed">
                        {format!("{}x", props.speed_mult)}
                    </button>
                    <button class={classes!("btn", props.paused.then_some("active"))} onclick={on_toggle_pause} title="Pause / Resume">
                        {if props.paused { "▶\u{fe0f}" } else { "⏸\u{fe0f}" }}
                    </button>
                    <div class="audio-anchor">
                        <button
                            class={classes!("btn", (*audio_open).then_some("active"))}
                            onclick={on_toggle_audio_menu}
                            title="Audio Mixer (Music & SFX Volume)"
                        >
                            {if props.muted || (*sfx_vol == 0 && *music_vol == 0) { "🔇" } else { "🔊" }}
                        </button>
                        {if *audio_open {
                            html! {
                                <div class="panel audio-popover">
                                    <div class="section-title" style="margin-bottom:4px;">
                                        <span>{"AUDIO MIXER"}</span>
                                        <button class="btn btn-xs" onclick={on_toggle_mute}>
                                            {if props.muted { "🔊 Unmute" } else { "🔇 Mute" }}
                                        </button>
                                    </div>
                                    <div class="audio-row">
                                        <div class="audio-lbl-row">
                                            <span>{"🎵 Music"}</span>
                                            <span class="audio-pct">{format!("{}%", if props.muted { 0 } else { *music_vol })}</span>
                                        </div>
                                        <input
                                            type="range"
                                            min="0"
                                            max="100"
                                            value={music_vol.to_string()}
                                            oninput={on_music_input}
                                            class="audio-slider"
                                        />
                                    </div>
                                    <div class="audio-row">
                                        <div class="audio-lbl-row">
                                            <span>{"💥 SFX"}</span>
                                            <span class="audio-pct">{format!("{}%", if props.muted { 0 } else { *sfx_vol })}</span>
                                        </div>
                                        <input
                                            type="range"
                                            min="0"
                                            max="100"
                                            value={sfx_vol.to_string()}
                                            oninput={on_sfx_input}
                                            class="audio-slider"
                                        />
                                    </div>
                                    <div class="audio-track-row">
                                        <span class="audio-track-name" title="Current procedural synth track">
                                            {format!("♪ {}", *track_name)}
                                        </span>
                                        <button class="btn btn-xs" onclick={on_next_track} title="Next Soundtrack Track">
                                            {"⏭\u{fe0f}"}
                                        </button>
                                    </div>
                                </div>
                            }
                        } else {
                            html! {}
                        }}
                    </div>
                    <button class="btn rust" onclick={on_new_wipe.clone()} title="Roll New Island & Mutator">{"↻ Wipe"}</button>
                </div>
            </div>

            // ---- PATROL HELICOPTER / MODE BANNER ----
            {match props.mode {
                UiMode::Placing(kind) => html! {
                    <div class="mode-banner">
                        {format!("PLACING: {} — Left-Click to Build • Right-Click/ESC to Cancel", kind.label())}
                        <button class="btn" style="margin-left:10px;" onclick={on_cancel_mode.clone()}>{"Cancel"}</button>
                    </div>
                },
                UiMode::AttackMove => html! {
                    <div class="mode-banner">
                        {"ATTACK-MOVE MODE — Right-Click anywhere to sweep & engage hostiles"}
                        <button class="btn" style="margin-left:10px;" onclick={on_cancel_mode}>{"Cancel"}</button>
                    </div>
                },
                UiMode::Normal if snap.patrol_heli_active => html! {
                    <div class="heli-banner">
                        {"🚁 ATTACK PATROL HELICOPTER IN AIRSPACE — SHOOT IT DOWN FOR 3 ELITE CRATES!"}
                    </div>
                },
                UiMode::Normal => html! {},
            }}

            // ---- 3-CARD CLAN DOCTRINE PICKER MODAL ----
            {if !snap.pending_perk_choices.is_empty() && snap.outcome == MatchOutcome::Ongoing {
                html! {
                    <div class="perk-modal">
                        <div class="perk-header">
                            <h2>{"⚡ CLAN DOCTRINE UNLOCKED"}</h2>
                            <p>{"Choose 1 permanent perk to shape your Wipe strategy:"}</p>
                        </div>
                        <div class="perk-cards">
                            {for snap.pending_perk_choices.iter().map(|&perk| {
                                let eng = props.engine.clone();
                                let refresh = props.on_refresh.clone();
                                let onclick = Callback::from(move |_| {
                                    let mut e = eng.borrow_mut();
                                    e.world.apply_command(PLAYER_FACTION, PlayerCommand::ChoosePerk { perk });
                                    e.hud_dirty = true;
                                    drop(e);
                                    refresh.emit(());
                                });
                                html! {
                                    <button class="perk-card" onclick={onclick}>
                                        <span class="perk-icon">{perk.icon()}</span>
                                        <span class="perk-name">{perk.label()}</span>
                                        <span class="perk-desc">{perk.description()}</span>
                                    </button>
                                }
                            })}
                        </div>
                    </div>
                }
            } else {
                html! {}
            }}

            // ---- RIGHT SIDEBAR ----
            <div class="right-col">
                <div class="panel clan-board">
                    <div class="section-title">
                        <span>{"WIPE STANDINGS"}</span>
                        <span>{"Evict All Rivals"}</span>
                    </div>
                    {for snap.factions.iter().map(|f| {
                        let col = match f.id.0 {
                            0 => "#2dd4bf",
                            1 => "#ef4444",
                            2 => "#f59e0b",
                            3 => "#a855f7",
                            _ => "#84cc16",
                        };
                        html! {
                            <div class={classes!("faction-row", f.eliminated.then_some("eliminated"))}>
                                <span>
                                    <span class="faction-swatch" style={format!("background:{}", col)} />
                                    {&f.name}
                                </span>
                                <span style="font-family:var(--font-mono);font-size:11px;color:var(--muted);">
                                    {if f.eliminated {
                                        "WIPED".to_string()
                                    } else {
                                        let b_lbl = f
                                            .max_base_stage
                                            .map(|s| s.short_label())
                                            .unwrap_or("No Base");
                                        format!("{} • {}u • {}K", b_lbl, f.unit_count, f.kills)
                                    }}
                                </span>
                            </div>
                        }
                    })}
                    {if !snap.player_perks.is_empty() {
                        html! {
                            <div class="perk-badges">
                                {for snap.player_perks.iter().map(|p| html! {
                                    <span class="perk-badge" title={p.description()}>
                                        {format!("{} {}", p.icon(), p.label())}
                                    </span>
                                })}
                            </div>
                        }
                    } else {
                        html! {}
                    }}
                </div>

                <div class="panel roster-strip">
                    <div class="section-title">
                        <span>{if snap.respawning_roster.is_empty() {
                            format!("CLAN ROSTER ({})", snap.clan_roster.len())
                        } else {
                            format!("CLAN ROSTER ({} + {} 🛏\u{fe0f})", snap.clan_roster.len(), snap.respawning_roster.len())
                        }}</span>
                        <span>{"Ctrl+Click Multi"}</span>
                    </div>
                    <div class="roster-grid">
                        {for snap.clan_roster.iter().map(|u| {
                            let is_sel = selected_unit_ids.contains(&u.id);
                            let uid = u.id;
                            let eng = props.engine.clone();
                            let refresh = props.on_refresh.clone();
                            let onclick = Callback::from(move |e: MouseEvent| {
                                let additive = e.ctrl_key() || e.shift_key() || e.meta_key();
                                eng.borrow_mut().select_roster_unit(uid, !additive, additive);
                                refresh.emit(());
                            });
                            let icon = match u.kind {
                                UnitKind::Gunboat => "🚤",
                                UnitKind::ArmoredCar => "🚗",
                                UnitKind::Minicopter => "🚁",
                                UnitKind::HotAirBalloon => "🎈",
                                _ => match u.role {
                                    UnitRole::Gatherer => u
                                        .preferred_resource
                                        .map(|r| r.icon())
                                        .unwrap_or("⛏\u{fe0f}"),
                                    UnitRole::Guard => "🛡\u{fe0f}",
                                    UnitRole::Roamer => "⚔\u{fe0f}",
                                    UnitRole::Idle => "•",
                                },
                            };
                            html! {
                                <div
                                    class={classes!("roster-chip", is_sel.then_some("selected"))}
                                    onclick={onclick}
                                    title="Click to select & focus • Ctrl/Shift+Click to add/remove from selection"
                                >
                                    <span>{icon}</span>
                                    <span>{&u.name}</span>
                                </div>
                            }
                        })}
                        {for snap.respawning_roster.iter().map(|r| {
                            let jump_pos = r.bag_pos.or(snap.player_tc_pos);
                            let onclick = Callback::from(move |_| {
                                if let Some(p) = jump_pos {
                                    bridge::focus_camera(p.x, p.y);
                                }
                            });
                            let eta_txt = match r.eta_secs {
                                Some(0) => "now".to_string(),
                                Some(s) => format!("{}s", s),
                                None => "no bag".to_string(),
                            };
                            let tip = if r.bag_pos.is_some() {
                                format!("{} is respawning ({}) — click to view dropped kit", r.name, eta_txt)
                            } else {
                                format!("{} is respawning ({})", r.name, eta_txt)
                            };
                            html! {
                                <div class="roster-chip respawning" onclick={onclick} title={tip}>
                                    <span>{"🛏\u{fe0f}"}</span>
                                    <span>{&r.name}</span>
                                    <span class="respawn-eta">{eta_txt}</span>
                                </div>
                            }
                        })}
                    </div>
                </div>

                <div class="panel event-feed">
                    <div class="section-title">
                        <span>{"ISLAND LOG"}</span>
                        <span>{"Click to Jump"}</span>
                    </div>
                    {for snap.events.iter().map(|ev| {
                        let cls = match ev.severity {
                            EventSeverity::Good => "good",
                            EventSeverity::Warn => "warn",
                            EventSeverity::Danger => "danger",
                            EventSeverity::Info => "",
                        };
                        let pos = ev.pos;
                        let onclick = Callback::from(move |_| {
                            if let Some(p) = pos {
                                bridge::focus_camera(p.x, p.y);
                            }
                        });
                        html! {
                            <div class={classes!("event-item", cls)} onclick={onclick}>
                                {&ev.text}
                            </div>
                        }
                    })}
                </div>
            </div>

            // ---- CONTROLS QUICK HINT ----
            <div class="hint-strip">
                {"WASD Pan • Scroll Zoom • Q/E Orbit • Box Select • Right-Click Move/Gather/Raid • Space Base • Cyan Square = Offshore Oil Rig"}
            </div>

            // ---- BOTTOM BAR: MINIMAP + COMMAND DOCK ----
            <div class="bottom-bar">
                <Minimap
                    biomes={props.biomes.clone()}
                    terrain_version={props.terrain_version}
                    snap={props.snap.clone()}
                    on_pan={on_minimap_pan}
                    on_command_move={on_minimap_move}
                />

                <div class="panel command-dock">
                    // LEFT: SELECTED UNITS OR BUILDING INSPECTOR
                    <div class="sel-panel">
                        {if !snap.selected_units.is_empty() {
                            html! {
                                <>
                                    <div class="section-title">
                                        <span>{format!("SQUAD SELECTED ({})", snap.selected_units.len())}</span>
                                        <span>{"Right-Click World to Order"}</span>
                                    </div>
                                    <div class="sel-cards">
                                        {for snap.selected_units.iter().take(6).map(|u| {
                                            let pct = ((u.hp / u.max_hp) * 100.0).clamp(0.0, 100.0);
                                            let badge = if u.kind.is_vehicle() {
                                                u.kind.label()
                                            } else {
                                                u.weapon.label()
                                            };
                                            html! {
                                                <div class="unit-card">
                                                    <div style="display:flex;justify-content:space-between;font-weight:700;">
                                                        <span>{&u.name}</span>
                                                        <span style="color:var(--cyan);">{badge}</span>
                                                    </div>
                                                    <div class="unit-hp-track">
                                                        <div class="unit-hp-fill" style={format!("width:{:.0}%", pct)} />
                                                    </div>
                                                    <div style="font-size:10px;color:var(--muted);display:flex;justify-content:space-between;">
                                                        <span>{&u.status_label}</span>
                                                        <span>{format!("{}{}", if u.has_armor { "🛡\u{fe0f} " } else { "" }, if u.satchels > 0 { format!("💣x{}", u.satchels) } else { String::new() })}</span>
                                                    </div>
                                                </div>
                                            }
                                        })}
                                    </div>
                                    {{
                                        let has_survivors = snap
                                            .selected_units
                                            .iter()
                                            .any(|u| u.kind == UnitKind::Survivor);
                                        let all_role = |r: UnitRole, pref: Option<ResourceKind>| {
                                            has_survivors
                                                && snap
                                                    .selected_units
                                                    .iter()
                                                    .filter(|u| u.kind == UnitKind::Survivor)
                                                    .all(|u| {
                                                        u.role == r
                                                            && (r != UnitRole::Gatherer
                                                                || u.preferred_resource == pref)
                                                    })
                                        };
                                        html! {
                                            <>
                                                <div class="btn-row">
                                                    {if has_survivors {
                                                        html! {
                                                            <>
                                                                <button
                                                                    class={classes!("btn", all_role(UnitRole::Gatherer, None).then_some("active"))}
                                                                    onclick={make_role_cb(UnitRole::Gatherer, None)}
                                                                    title="Auto-Gather using the enabled resources in the top bar"
                                                                >
                                                                    <span class="btn-icon">{"⛏\u{fe0f}"}</span>
                                                                    <span>{"Auto"}</span>
                                                                </button>
                                                                <button
                                                                    class={classes!("btn", all_role(UnitRole::Guard, None).then_some("active"))}
                                                                    onclick={make_role_cb(UnitRole::Guard, None)}
                                                                >
                                                                    <span class="btn-icon">{"🛡\u{fe0f}"}</span>
                                                                    <span>{"Guard"}</span>
                                                                </button>
                                                                <button
                                                                    class={classes!("btn", all_role(UnitRole::Roamer, None).then_some("active"))}
                                                                    onclick={make_role_cb(UnitRole::Roamer, None)}
                                                                >
                                                                    <span class="btn-icon">{"⚔\u{fe0f}"}</span>
                                                                    <span>{"Roamer"}</span>
                                                                </button>
                                                            </>
                                                        }
                                                    } else {
                                                        html! {}
                                                    }}
                                                    <button class={classes!("btn", "rust", (props.mode == UiMode::AttackMove).then_some("active"))} onclick={on_attack_move} title="Attack-Move (F)">
                                                        <span class="btn-icon">{"🎯"}</span>
                                                        <span>{"Atk-Move"}</span>
                                                    </button>
                                                </div>
                                                {if has_survivors {
                                                    html! {
                                                        <div class="btn-row gather-focus-row">
                                                            <span class="gather-focus-lbl">{"GATHER:"}</span>
                                                            {for [
                                                                (ResourceKind::Wood, "🪵", "Wood"),
                                                                (ResourceKind::Stone, "🪨", "Stone"),
                                                                (ResourceKind::Metal, "⛓\u{fe0f}", "Metal"),
                                                                (ResourceKind::Scrap, "⚙\u{fe0f}", "Scrap"),
                                                            ].into_iter().map(|(rk, icon, lbl)| {
                                                                let active = all_role(UnitRole::Gatherer, Some(rk));
                                                                html! {
                                                                    <button
                                                                        class={classes!("btn", "btn-xs", active.then_some("active"))}
                                                                        onclick={make_role_cb(UnitRole::Gatherer, Some(rk))}
                                                                        title={format!("Send selected survivors specifically to gather {}", rk.label())}
                                                                    >
                                                                        <span class="btn-icon">{icon}</span>
                                                                        <span>{lbl}</span>
                                                                    </button>
                                                                }
                                                            })}
                                                        </div>
                                                    }
                                                } else {
                                                    html! {}
                                                }}
                                            </>
                                        }
                                    }}
                                </>
                            }
                        } else if let Some(b) = &snap.selected_building {
                            let bid = b.id;
                            let is_mine = b.faction == PLAYER_FACTION;
                            let pct = ((b.hp / b.max_hp) * 100.0).clamp(0.0, 100.0);
                            let can_afford_up = b
                                .next_tier_cost
                                .as_ref()
                                .map(|c| {
                                    res.can_afford(c)
                                        && (b.kind == BuildingKind::Base
                                            || b.tier != BuildingTier::Stone
                                            || wb >= 1)
                                })
                                .unwrap_or(false);
                            let on_upgrade = {
                                let eng = props.engine.clone();
                                let refresh = props.on_refresh.clone();
                                Callback::from(move |_| {
                                    let mut e = eng.borrow_mut();
                                    e.world.apply_command(
                                        PLAYER_FACTION,
                                        PlayerCommand::UpgradeBuilding { building_id: bid },
                                    );
                                    e.hud_dirty = true;
                                    drop(e);
                                    refresh.emit(());
                                })
                            };
                            let on_repair = {
                                let eng = props.engine.clone();
                                let refresh = props.on_refresh.clone();
                                Callback::from(move |_| {
                                    let mut e = eng.borrow_mut();
                                    e.world.apply_command(
                                        PLAYER_FACTION,
                                        PlayerCommand::RepairBuilding { building_id: bid },
                                    );
                                    e.hud_dirty = true;
                                    drop(e);
                                    refresh.emit(());
                                })
                            };
                            let has_peaks = b.kind == BuildingKind::Base
                                && b.base_stage.defense_stats().is_some();
                            html! {
                                <>
                                    <div class="section-title">
                                        <span>{format!("{} — {}", b.kind.label(), b.tier_label)}</span>
                                        <span>{if is_mine { "YOUR BASE" } else { "RIVAL BASE" }}</span>
                                    </div>
                                    <div class="unit-card">
                                        <div style="display:flex;justify-content:space-between;">
                                            <span>{format!("HP: {:.0} / {:.0}", b.hp, b.max_hp)}</span>
                                            {if b.build_pct < 100 {
                                                html! { <span style="color:var(--amber);">{format!("🔨 BUILDING {}%", b.build_pct)}</span> }
                                            } else if b.decaying {
                                                html! { <span style="color:var(--red);">{"DECAYING!"}</span> }
                                            } else if matches!(b.kind, BuildingKind::Base | BuildingKind::SleepingBag) && is_mine {
                                                if b.respawn_cd_secs > 0 {
                                                    html! { <span style="color:var(--amber);">{format!("🛏\u{fe0f} BAG CD: {}s", b.respawn_cd_secs)}</span> }
                                                } else if has_peaks {
                                                    html! { <span style="color:var(--cyan);">{"ROOF PEAKS • SPAWN READY"}</span> }
                                                } else {
                                                    html! { <span style="color:var(--green);">{"🛏\u{fe0f} SPAWN READY"}</span> }
                                                }
                                            } else if has_peaks {
                                                html! { <span style="color:var(--cyan);">{"ROOF PEAKS ACTIVE"}</span> }
                                            } else {
                                                html! {}
                                            }}
                                        </div>
                                        <div class="unit-hp-track">
                                            <div class="unit-hp-fill" style={format!("width:{:.0}%", pct)} />
                                        </div>
                                    </div>
                                    {if is_mine {
                                        html! {
                                            <div class="btn-row">
                                                {if let (Some(next_lbl), Some(cost)) = (&b.next_upgrade_label, &b.next_tier_cost) {
                                                    html! {
                                                        <button class="btn" disabled={!can_afford_up} onclick={on_upgrade}>
                                                            {format!("⬆\u{fe0f} Evolve {} ({})", next_lbl, cost.short_label())}
                                                        </button>
                                                    }
                                                } else {
                                                    html! {}
                                                }}
                                                <button
                                                    class="btn"
                                                    disabled={b.hp >= b.max_hp - 1.0 || b.raid_block_secs > 0}
                                                    onclick={on_repair}
                                                    title="Repairs +260 HP (blocked for 10s when under raid)"
                                                >
                                                    {if b.raid_block_secs > 0 {
                                                        format!("🔥 Raid Blocked ({}s)", b.raid_block_secs)
                                                    } else {
                                                        "🔧 Repair (+260)".to_string()
                                                    }}
                                                </button>
                                            </div>
                                        }
                                    } else {
                                        html! {
                                            <div style="font-size:11px;color:var(--muted);">
                                                {"Use Satchel Charges, Hot Air Balloons, or Armored Cars to breach rival bases!"}
                                            </div>
                                        }
                                    }}
                                </>
                            }
                        } else {
                            html! {
                                <div style="display:flex;flex-direction:column;justify-content:center;height:100%;color:var(--muted);font-size:11px;gap:5px;">
                                    <div style="font-weight:700;color:var(--text);">{"Command Ready"}</div>
                                    <div>{"• Click Wood / Stone / Metal / Scrap in the top bar to toggle Auto-Gather priority."}</div>
                                    <div>{"• Select survivors to assign dedicated Wood, Stone, Metal, or Scrap specialists."}</div>
                                    <div>{"• Drop a Base (B) — auto-evolves from 2x1 up to an Armored Compound."}</div>
                                </div>
                            }
                        }}
                    </div>

                    // RIGHT: BUILD / ARMORY / VEHICLES DOCK
                    <div class="build-panel">
                        <div style="display:flex;justify-content:space-between;align-items:center;gap:6px;">
                            <div class="tabs">
                                <button
                                    class={classes!("btn", (*tab == DockTab::Build).then_some("active"))}
                                    onclick={{
                                        let tab = tab.clone();
                                        Callback::from(move |_| tab.set(DockTab::Build))
                                    }}
                                >
                                    {"🏗\u{fe0f} Base"}
                                </button>
                                <button
                                    class={classes!("btn", (*tab == DockTab::Armory).then_some("active"))}
                                    onclick={{
                                        let tab = tab.clone();
                                        Callback::from(move |_| tab.set(DockTab::Armory))
                                    }}
                                >
                                    {"🔫 Gear"}
                                </button>
                                <button
                                    class={classes!("btn", (*tab == DockTab::Vehicles).then_some("active"))}
                                    onclick={{
                                        let tab = tab.clone();
                                        Callback::from(move |_| tab.set(DockTab::Vehicles))
                                    }}
                                >
                                    {"🚁 Vehicles"}
                                </button>
                            </div>
                            <div style="display:flex;gap:5px;">
                                <button
                                    class={classes!("btn", snap.player_auto_expand.then_some("active"))}
                                    onclick={on_toggle_auto_expand}
                                    title={next_base_hint.clone()}
                                >
                                    {if snap.player_auto_expand { "⚡ Auto" } else { "⏸\u{fe0f} Manual" }}
                                </button>
                                <button
                                    class="btn rust"
                                    disabled={!can_recruit}
                                    onclick={on_recruit}
                                    title="Recruit new clan member (80W 40S)"
                                >
                                    {"+ Recruit"}
                                </button>
                            </div>
                        </div>

                        {match *tab {
                            DockTab::Build => html! {
                                <div class="build-grid" style="grid-template-columns: repeat(4, 1fr);">
                                    {for build_options.iter().map(|&(kind, cost_txt, prereq)| {
                                        let affordable = prereq && res.can_afford(&kind.cost());
                                        let active = props.mode == UiMode::Placing(kind);
                                        html! {
                                            <button
                                                class={classes!("btn", "build-btn", active.then_some("active"))}
                                                disabled={!affordable}
                                                onclick={make_place_cb(kind)}
                                            >
                                                <span class="b-title">{kind.label()}</span>
                                                <span class="b-cost">{cost_txt}</span>
                                            </button>
                                        }
                                    })}
                                </div>
                            },
                            DockTab::Armory => {
                                let has_sel = !selected_unit_ids.is_empty();
                                let can_station = has_sel && snap.selected_can_craft;
                                html! {
                                    <>
                                        {if has_sel && !snap.selected_can_craft {
                                            html! {
                                                <div style="font-size:10px;color:var(--amber);margin-bottom:-2px;">
                                                    {"⚠\u{fe0f} Move selected squad near a friendly Base or Armored Car to craft Guns, Armor & Satchels (Bows craft anywhere)."}
                                                </div>
                                            }
                                        } else {
                                            html! {}
                                        }}
                                        <div class="build-grid">
                                            <button class="btn build-btn" disabled={!has_sel || !res.can_afford(&WeaponKind::Bow.craft_cost())} onclick={make_weapon_cb(WeaponKind::Bow)}>
                                                <span class="b-title">{"🏹 Hunting Bow"}</span>
                                                <span class="b-cost">{"50W • Craft Anywhere"}</span>
                                            </button>
                                            <button class="btn build-btn" disabled={!can_station || wb < 1 || !res.can_afford(&WeaponKind::Revolver.craft_cost())} onclick={make_weapon_cb(WeaponKind::Revolver)}>
                                                <span class="b-title">{"🔫 Revolver (T1)"}</span>
                                                <span class="b-cost">{"40W 50M 25Sc"}</span>
                                            </button>
                                            <button class="btn build-btn rust" disabled={!can_station || wb < 1 || !res.can_afford(&SATCHEL_COST)} onclick={on_craft_satchel}>
                                                <span class="b-title">{"💣 Satchel / C4 (T1)"}</span>
                                                <span class="b-cost">{"30W 60S 45M 25Sc"}</span>
                                            </button>
                                            <button class="btn build-btn" disabled={!can_station || wb < 1 || !res.can_afford(&ARMOR_COST)} onclick={on_craft_armor}>
                                                <span class="b-title">{"🛡\u{fe0f} Road Armor (T1)"}</span>
                                                <span class="b-cost">{"75M 30Sc • +75 HP"}</span>
                                            </button>
                                            <button class="btn build-btn" disabled={!can_station || wb < 2 || !res.can_afford(&WeaponKind::SemiAutoRifle.craft_cost())} onclick={make_weapon_cb(WeaponKind::SemiAutoRifle)}>
                                                <span class="b-title">{"🎯 SAR Rifle (T2)"}</span>
                                                <span class="b-cost">{"120M 65Sc"}</span>
                                            </button>
                                            <button class="btn build-btn rust" disabled={!can_station || wb < 2 || !res.can_afford(&WeaponKind::AssaultRifle.craft_cost())} onclick={make_weapon_cb(WeaponKind::AssaultRifle)}>
                                                <span class="b-title">{"🔥 AK-47 (T2)"}</span>
                                                <span class="b-cost">{"220M 140Sc"}</span>
                                            </button>
                                        </div>
                                    </>
                                }
                            }
                            DockTab::Vehicles => {
                                let vehicles: &[(UnitKind, &str, &str)] = &[
                                    (UnitKind::Gunboat, "🚤 Gunboat RHIB (T1)", "Ocean + Oil Rig Raider"),
                                    (UnitKind::ArmoredCar, "🚗 Armored Car (T1)", "Roadkill + Heavy Cover"),
                                    (UnitKind::HotAirBalloon, "🎈 Hot Air Balloon (T1)", "Flying Siege Bomber"),
                                    (UnitKind::Minicopter, "🚁 Minicopter (T2)", "Fast Air Striker"),
                                ];
                                html! {
                                    <div class="build-grid" style="grid-template-columns: repeat(2, 1fr);">
                                        {for vehicles.iter().map(|&(vk, title, role_txt)| {
                                            let cost = vk.craft_cost(snap.mutator);
                                            let ok = has_pop_room
                                                && wb >= vk.required_wb_tier()
                                                && res.can_afford(&cost);
                                            html! {
                                                <button class="btn build-btn" disabled={!ok} onclick={make_vehicle_cb(vk)}>
                                                    <span class="b-title">{title}</span>
                                                    <span class="b-cost">{format!("{} • {}", cost.short_label(), role_txt)}</span>
                                                </button>
                                            }
                                        })}
                                    </div>
                                }
                            }
                        }}
                    </div>
                </div>
            </div>

            // ---- VICTORY / DEFEAT MODAL ----
            {if snap.outcome != MatchOutcome::Ongoing {
                let is_win = snap.outcome == MatchOutcome::Victory;
                let pf = snap.factions.first();
                html! {
                    <div class="outcome-overlay">
                        <div class={classes!("outcome-card", (!is_win).then_some("defeat"))}>
                            <h1 style={if is_win { "color:var(--cyan);" } else { "color:var(--red);" }}>
                                {if is_win { "WIPE VICTORY!" } else { "CLAN WIPED" }}
                            </h1>
                            <p>
                                {if is_win {
                                    "You evicted every rival clan and conquered the island!"
                                } else {
                                    "Your clan fell to the island chaos. Roll a fresh Wipe Mutator for revenge!"
                                }}
                            </p>
                            {if let Some(f) = pf {
                                html! {
                                    <div style="display:flex;justify-content:center;gap:12px;margin-bottom:20px;">
                                        <span class="stat-pill">{format!("Time {:02}:{:02}", mins, secs)}</span>
                                        <span class="stat-pill">{format!("Kills {}", f.kills)}</span>
                                        <span class="stat-pill">{format!("Razed {}", f.buildings_razed)}</span>
                                    </div>
                                }
                            } else {
                                html! {}
                            }}
                            <button class="btn rust" style="padding:10px 24px;font-size:14px;" onclick={on_new_wipe}>
                                {"Roll Fresh Wipe & Mutator"}
                            </button>
                        </div>
                    </div>
                }
            } else {
                html! {}
            }}
        </div>
    }
}
