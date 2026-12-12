use islandwars_sim::snapshot::RenderSnapshot;
use js_sys::{Float32Array, Function, Object, Reflect, Uint8Array, Uint32Array};
use wasm_bindgen::prelude::*;

fn renderer_obj() -> Option<JsValue> {
    let win = web_sys::window()?;
    let r = Reflect::get(&win, &JsValue::from_str("IslandRenderer")).ok()?;
    if r.is_undefined() || r.is_null() {
        None
    } else {
        Some(r)
    }
}

pub fn is_renderer_ready() -> bool {
    renderer_obj().is_some()
}

pub fn init_renderer(canvas_id: &str) {
    if let Some(r) = renderer_obj() {
        if let Ok(f) = Reflect::get(&r, &JsValue::from_str("init")) {
            if let Some(func) = f.dyn_ref::<Function>() {
                let _ = func.call1(&r, &JsValue::from_str(canvas_id));
            }
        }
    }
}

pub fn init_terrain(w: usize, h: usize, heights: &[f32], biomes: &[u8], monuments: &[f32]) {
    let Some(r) = renderer_obj() else { return };
    let Ok(f) = Reflect::get(&r, &JsValue::from_str("initTerrain")) else {
        return;
    };
    let Some(func) = f.dyn_ref::<Function>() else {
        return;
    };

    let h_arr = Float32Array::from(heights);
    let b_arr = Uint8Array::from(biomes);
    let m_arr = Float32Array::from(monuments);
    let args = js_sys::Array::of5(
        &JsValue::from_f64(w as f64),
        &JsValue::from_f64(h as f64),
        &h_arr.into(),
        &b_arr.into(),
        &m_arr.into(),
    );
    let _ = func.apply(&r, &args);
}

pub fn sync_frame(snap: &RenderSnapshot, selected_ids: &[u32]) {
    let Some(r) = renderer_obj() else { return };
    let Ok(f) = Reflect::get(&r, &JsValue::from_str("syncFrame")) else {
        return;
    };
    let Some(func) = f.dyn_ref::<Function>() else {
        return;
    };

    let args = js_sys::Array::new();
    args.push(&Float32Array::from(snap.units.as_slice()).into());
    args.push(&Float32Array::from(snap.buildings.as_slice()).into());
    args.push(&Float32Array::from(snap.nodes.as_slice()).into());
    args.push(&Float32Array::from(snap.loot_bags.as_slice()).into());
    args.push(&Float32Array::from(snap.projectiles.as_slice()).into());
    args.push(&Float32Array::from(snap.territories.as_slice()).into());
    args.push(&Float32Array::from(snap.rad_zones.as_slice()).into());
    args.push(&Float32Array::from(snap.fx_events.as_slice()).into());
    args.push(&Uint8Array::from(snap.fog.as_slice()).into());
    args.push(&Uint32Array::from(selected_ids).into());
    args.push(&JsValue::from_f64(snap.time_of_day as f64));
    let _ = func.apply(&r, &args);
}

pub fn set_build_ghost(kind_code: i32, valid: bool) {
    let Some(r) = renderer_obj() else { return };
    if let Ok(f) = Reflect::get(&r, &JsValue::from_str("setBuildGhost")) {
        if let Some(func) = f.dyn_ref::<Function>() {
            let _ = func.call2(
                &r,
                &JsValue::from_f64(kind_code as f64),
                &JsValue::from_bool(valid),
            );
        }
    }
}

pub fn focus_camera(x: f32, z: f32) {
    let Some(r) = renderer_obj() else { return };
    if let Ok(f) = Reflect::get(&r, &JsValue::from_str("focusCamera")) {
        if let Some(func) = f.dyn_ref::<Function>() {
            let _ = func.call2(
                &r,
                &JsValue::from_f64(x as f64),
                &JsValue::from_f64(z as f64),
            );
        }
    }
}

pub fn set_renderer_callbacks(
    on_box_select: &Closure<dyn FnMut(Uint32Array, bool)>,
    on_single_select: &Closure<dyn FnMut(String, u32, u8, bool)>,
    on_right_click: &Closure<dyn FnMut(f32, f32, String, u32, u8)>,
    on_build_click: &Closure<dyn FnMut(f32, f32, bool)>,
    on_build_hover: &Closure<dyn FnMut(f32, f32)>,
    on_cancel_mode: &Closure<dyn FnMut()>,
) {
    let Some(r) = renderer_obj() else { return };
    let Ok(f) = Reflect::get(&r, &JsValue::from_str("setCallbacks")) else {
        return;
    };
    let Some(func) = f.dyn_ref::<Function>() else {
        return;
    };

    let cbs = Object::new();
    let _ = Reflect::set(
        &cbs,
        &JsValue::from_str("onBoxSelect"),
        on_box_select.as_ref(),
    );
    let _ = Reflect::set(
        &cbs,
        &JsValue::from_str("onSingleSelect"),
        on_single_select.as_ref(),
    );
    let _ = Reflect::set(
        &cbs,
        &JsValue::from_str("onRightClick"),
        on_right_click.as_ref(),
    );
    let _ = Reflect::set(
        &cbs,
        &JsValue::from_str("onBuildClick"),
        on_build_click.as_ref(),
    );
    let _ = Reflect::set(
        &cbs,
        &JsValue::from_str("onBuildHover"),
        on_build_hover.as_ref(),
    );
    let _ = Reflect::set(
        &cbs,
        &JsValue::from_str("onCancelMode"),
        on_cancel_mode.as_ref(),
    );
    let _ = func.call1(&r, &cbs);
}

fn audio_obj() -> Option<JsValue> {
    let win = web_sys::window()?;
    let a = Reflect::get(&win, &JsValue::from_str("IslandAudio")).ok()?;
    if a.is_undefined() || a.is_null() {
        None
    } else {
        Some(a)
    }
}

pub fn toggle_audio_mute() -> bool {
    let Some(audio) = audio_obj() else {
        return false;
    };
    let cur = Reflect::get(&audio, &JsValue::from_str("muted"))
        .ok()
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let next = !cur;
    if let Ok(f) = Reflect::get(&audio, &JsValue::from_str("setMuted")) {
        if let Some(func) = f.dyn_ref::<Function>() {
            let _ = func.call1(&audio, &JsValue::from_bool(next));
        }
    }
    next
}

pub fn is_audio_muted() -> bool {
    audio_obj()
        .and_then(|a| Reflect::get(&a, &JsValue::from_str("muted")).ok())
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
}

pub fn get_sfx_volume() -> f32 {
    audio_obj()
        .and_then(|a| Reflect::get(&a, &JsValue::from_str("sfxVolume")).ok())
        .and_then(|v| v.as_f64())
        .map(|v| v as f32)
        .unwrap_or(0.75)
}

pub fn set_sfx_volume(vol: f32) {
    let Some(audio) = audio_obj() else { return };
    if let Ok(f) = Reflect::get(&audio, &JsValue::from_str("setSfxVolume")) {
        if let Some(func) = f.dyn_ref::<Function>() {
            let _ = func.call1(&audio, &JsValue::from_f64(vol as f64));
        }
    }
}

pub fn get_music_volume() -> f32 {
    audio_obj()
        .and_then(|a| Reflect::get(&a, &JsValue::from_str("musicVolume")).ok())
        .and_then(|v| v.as_f64())
        .map(|v| v as f32)
        .unwrap_or(0.50)
}

pub fn set_music_volume(vol: f32) {
    let Some(audio) = audio_obj() else { return };
    if let Ok(f) = Reflect::get(&audio, &JsValue::from_str("setMusicVolume")) {
        if let Some(func) = f.dyn_ref::<Function>() {
            let _ = func.call1(&audio, &JsValue::from_f64(vol as f64));
        }
    }
}

pub fn get_music_track() -> String {
    let Some(audio) = audio_obj() else {
        return "Rust Belt Groove".to_string();
    };
    if let Ok(f) = Reflect::get(&audio, &JsValue::from_str("getTrackName")) {
        if let Some(func) = f.dyn_ref::<Function>() {
            if let Ok(val) = func.call0(&audio) {
                if let Some(s) = val.as_string() {
                    return s;
                }
            }
        }
    }
    "Rust Belt Groove".to_string()
}

pub fn next_music_track() -> String {
    let Some(audio) = audio_obj() else {
        return "Rust Belt Groove".to_string();
    };
    if let Ok(f) = Reflect::get(&audio, &JsValue::from_str("nextTrack")) {
        if let Some(func) = f.dyn_ref::<Function>() {
            if let Ok(val) = func.call0(&audio) {
                if let Some(s) = val.as_string() {
                    return s;
                }
            }
        }
    }
    get_music_track()
}

pub fn set_music_mood(is_night: bool, is_intense: bool) {
    let Some(audio) = audio_obj() else { return };
    if let Ok(f) = Reflect::get(&audio, &JsValue::from_str("setMood")) {
        if let Some(func) = f.dyn_ref::<Function>() {
            let _ = func.call2(
                &audio,
                &JsValue::from_bool(is_night),
                &JsValue::from_bool(is_intense),
            );
        }
    }
}

pub fn play_ui_click() {
    let Some(audio) = audio_obj() else { return };
    if let Ok(f) = Reflect::get(&audio, &JsValue::from_str("click")) {
        if let Some(func) = f.dyn_ref::<Function>() {
            let _ = func.call0(&audio);
        }
    }
}
