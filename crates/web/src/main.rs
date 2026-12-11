mod bridge;
mod components;
mod engine;

use std::cell::RefCell;
use std::rc::Rc;

use gloo::events::EventListener;
use gloo::render::{AnimationFrame, request_animation_frame};
use islandwars_sim::types::BuildingKind;
use js_sys::Uint32Array;
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::KeyboardEvent;
use yew::prelude::*;

use crate::components::hud::Hud;
use crate::engine::{GameEngine, UiMode};

#[function_component(App)]
fn app() -> Html {
    let engine = use_mut_ref(|| {
        let seed = (js_sys::Date::now() as u64) ^ 0x151A_AD20;
        GameEngine::new(seed)
    });

    let snap = use_state(|| Rc::new(engine.borrow().hud_snapshot()));
    let biomes = use_state(|| Rc::new(engine.borrow().world.map.biomes.clone()));
    let terrain_ver = use_state(|| 1_u32);
    let ui_mode = use_state(|| UiMode::Normal);
    let paused = use_state(|| false);
    let speed_mult = use_state(|| 1_u8);
    let muted = use_state(|| false);

    let trigger_refresh = {
        let engine = engine.clone();
        let snap = snap.clone();
        let biomes = biomes.clone();
        let terrain_ver = terrain_ver.clone();
        let ui_mode = ui_mode.clone();
        let paused = paused.clone();
        let speed_mult = speed_mult.clone();
        let muted = muted.clone();

        Callback::from(move |_: ()| {
            let e = engine.borrow();
            if e.terrain_version != *terrain_ver {
                biomes.set(Rc::new(e.world.map.biomes.clone()));
                terrain_ver.set(e.terrain_version);
            }
            snap.set(Rc::new(e.hud_snapshot()));
            ui_mode.set(e.mode);
            paused.set(e.paused);
            speed_mult.set(e.speed_mult);
            muted.set(e.muted);
        })
    };

    // Main 60 FPS Animation Loop + One-Time Renderer Callback Wiring + Global Hotkeys
    {
        let engine = engine.clone();
        let refresh = trigger_refresh.clone();

        use_effect_with((), move |_| {
            // Prepare JS callbacks for Three.js pointer interactions
            let cb_box = {
                let eng = engine.clone();
                let rf = refresh.clone();
                Closure::<dyn FnMut(Uint32Array, bool)>::new(move |arr: Uint32Array, add: bool| {
                    eng.borrow_mut().on_box_select(arr.to_vec(), add);
                    rf.emit(());
                })
            };
            let cb_single = {
                let eng = engine.clone();
                let rf = refresh.clone();
                Closure::<dyn FnMut(String, u32, u8, bool)>::new(
                    move |hit_type: String, id: u32, faction: u8, add: bool| {
                        eng.borrow_mut()
                            .on_single_select(&hit_type, id, faction, add);
                        rf.emit(());
                    },
                )
            };
            let cb_right = {
                let eng = engine.clone();
                let rf = refresh.clone();
                Closure::<dyn FnMut(f32, f32, String, u32, u8)>::new(
                    move |wx: f32, wz: f32, hit_type: String, id: u32, faction: u8| {
                        eng.borrow_mut()
                            .on_right_click(wx, wz, &hit_type, id, faction);
                        rf.emit(());
                    },
                )
            };
            let cb_build_click = {
                let eng = engine.clone();
                let rf = refresh.clone();
                Closure::<dyn FnMut(f32, f32, bool)>::new(move |wx: f32, wz: f32, keep: bool| {
                    eng.borrow_mut().on_build_click(wx, wz, keep);
                    rf.emit(());
                })
            };
            let cb_build_hover = {
                let eng = engine.clone();
                Closure::<dyn FnMut(f32, f32)>::new(move |wx: f32, wz: f32| {
                    eng.borrow_mut().on_build_hover(wx, wz);
                })
            };
            let cb_cancel = {
                let eng = engine.clone();
                let rf = refresh.clone();
                Closure::<dyn FnMut()>::new(move || {
                    eng.borrow_mut().set_mode(UiMode::Normal);
                    rf.emit(());
                })
            };

            let callbacks_wired = Rc::new(RefCell::new(false));
            let raf_handle: Rc<RefCell<Option<AnimationFrame>>> = Rc::new(RefCell::new(None));
            let raf_handle_loop = raf_handle.clone();

            // Store closures in an Rc so they stay alive for the lifetime of the app
            let closures = Rc::new((
                cb_box,
                cb_single,
                cb_right,
                cb_build_click,
                cb_build_hover,
                cb_cancel,
            ));

            fn schedule_next(
                raf_slot: Rc<RefCell<Option<AnimationFrame>>>,
                engine: Rc<RefCell<GameEngine>>,
                refresh: Callback<()>,
                wired: Rc<RefCell<bool>>,
                closures: Rc<(
                    Closure<dyn FnMut(Uint32Array, bool)>,
                    Closure<dyn FnMut(String, u32, u8, bool)>,
                    Closure<dyn FnMut(f32, f32, String, u32, u8)>,
                    Closure<dyn FnMut(f32, f32, bool)>,
                    Closure<dyn FnMut(f32, f32)>,
                    Closure<dyn FnMut()>,
                )>,
            ) {
                let raf_slot_inner = raf_slot.clone();
                let handle = request_animation_frame(move |ts| {
                    let should_hud = {
                        let mut eng = engine.borrow_mut();
                        let res = eng.step_frame(ts);
                        if eng.renderer_booted && !*wired.borrow() {
                            bridge::set_renderer_callbacks(
                                &closures.0,
                                &closures.1,
                                &closures.2,
                                &closures.3,
                                &closures.4,
                                &closures.5,
                            );
                            *wired.borrow_mut() = true;
                        }
                        res
                    };
                    if should_hud {
                        refresh.emit(());
                    }
                    schedule_next(raf_slot_inner, engine, refresh, wired, closures);
                });
                *raf_slot.borrow_mut() = Some(handle);
            }

            schedule_next(
                raf_handle_loop,
                engine.clone(),
                refresh.clone(),
                callbacks_wired,
                closures,
            );

            // Global RTS Hotkeys (Space = Base, Escape = Cancel, B = TC, F = Attack-Move)
            let key_listener = {
                let eng = engine.clone();
                let rf = refresh.clone();
                let win = web_sys::window().unwrap();
                EventListener::new(&win, "keydown", move |ev| {
                    let Some(kev) = ev.dyn_ref::<KeyboardEvent>() else {
                        return;
                    };
                    match kev.code().as_str() {
                        "Escape" => {
                            eng.borrow_mut().set_mode(UiMode::Normal);
                            rf.emit(());
                        }
                        "Space" => {
                            kev.prevent_default();
                            eng.borrow_mut().focus_tc_or_unit();
                        }
                        "KeyB" => {
                            let mut e = eng.borrow_mut();
                            let next = if e.mode == UiMode::Placing(BuildingKind::Base) {
                                UiMode::Normal
                            } else {
                                UiMode::Placing(BuildingKind::Base)
                            };
                            e.set_mode(next);
                            drop(e);
                            rf.emit(());
                        }
                        "KeyF" => {
                            let mut e = eng.borrow_mut();
                            let next = if e.mode == UiMode::AttackMove {
                                UiMode::Normal
                            } else {
                                UiMode::AttackMove
                            };
                            e.set_mode(next);
                            drop(e);
                            rf.emit(());
                        }
                        _ => {}
                    }
                })
            };

            move || {
                *raf_handle.borrow_mut() = None;
                drop(key_listener);
            }
        });
    }

    html! {
        <Hud
            engine={engine.clone()}
            snap={(*snap).clone()}
            biomes={(*biomes).clone()}
            terrain_version={*terrain_ver}
            mode={*ui_mode}
            paused={*paused}
            speed_mult={*speed_mult}
            muted={*muted}
            on_refresh={trigger_refresh}
        />
    }
}

fn main() {
    console_error_panic_hook::set_once();
    let doc = web_sys::window()
        .expect("window")
        .document()
        .expect("document");
    let root = doc
        .get_element_by_id("hud-root")
        .expect("#hud-root element");
    yew::Renderer::<App>::with_root(root).render();
}
