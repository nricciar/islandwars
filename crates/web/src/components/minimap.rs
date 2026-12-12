use std::rc::Rc;

use islandwars_sim::map::{MAP_GRID, WORLD_SIZE};
use islandwars_sim::snapshot::HudSnapshot;
use wasm_bindgen::JsCast;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement, MouseEvent};
use yew::prelude::*;

#[derive(Properties, PartialEq)]
pub struct MinimapProps {
    pub biomes: Rc<Vec<u8>>,
    pub terrain_version: u32,
    pub snap: Rc<HudSnapshot>,
    pub on_pan: Callback<(f32, f32)>,
    pub on_command_move: Callback<(f32, f32)>,
}

const SIZE: f64 = 176.0;

#[function_component(Minimap)]
pub fn minimap(props: &MinimapProps) -> Html {
    let canvas_ref = use_node_ref();

    {
        let canvas_ref = canvas_ref.clone();
        let biomes = props.biomes.clone();
        let snap = props.snap.clone();
        let tv = props.terrain_version;

        use_effect_with((snap.tick, tv), move |_| {
            if let Some(canvas) = canvas_ref.cast::<HtmlCanvasElement>() {
                if let Ok(Some(ctx_obj)) = canvas.get_context("2d") {
                    if let Ok(ctx) = ctx_obj.dyn_into::<CanvasRenderingContext2d>() {
                        draw_minimap(&ctx, &biomes, &snap);
                    }
                }
            }
            || ()
        });
    }

    let on_click = {
        let on_pan = props.on_pan.clone();
        let canvas_ref = canvas_ref.clone();
        Callback::from(move |e: MouseEvent| {
            if let Some(el) = canvas_ref.cast::<HtmlCanvasElement>() {
                let rect = el.get_bounding_client_rect();
                let nx = ((e.client_x() as f64 - rect.left()) / rect.width()).clamp(0.0, 1.0);
                let ny = ((e.client_y() as f64 - rect.top()) / rect.height()).clamp(0.0, 1.0);
                on_pan.emit(((nx as f32) * WORLD_SIZE, (ny as f32) * WORLD_SIZE));
            }
        })
    };

    let on_contextmenu = {
        let on_cmd = props.on_command_move.clone();
        let canvas_ref = canvas_ref.clone();
        Callback::from(move |e: MouseEvent| {
            e.prevent_default();
            if let Some(el) = canvas_ref.cast::<HtmlCanvasElement>() {
                let rect = el.get_bounding_client_rect();
                let nx = ((e.client_x() as f64 - rect.left()) / rect.width()).clamp(0.0, 1.0);
                let ny = ((e.client_y() as f64 - rect.top()) / rect.height()).clamp(0.0, 1.0);
                on_cmd.emit(((nx as f32) * WORLD_SIZE, (ny as f32) * WORLD_SIZE));
            }
        })
    };

    html! {
        <div class="panel minimap-panel">
            <div class="section-title" style="gap:8px;font-size:9px;margin-bottom:2px;">
                <span>{"RADAR"}</span>
                <span>{"L:Pan • R:Move"}</span>
            </div>
            <canvas
                ref={canvas_ref}
                class="minimap-canvas"
                width="176"
                height="176"
                onclick={on_click}
                oncontextmenu={on_contextmenu}
            />
        </div>
    }
}

fn draw_minimap(ctx: &CanvasRenderingContext2d, biomes: &[u8], snap: &HudSnapshot) {
    // Draw terrain at 2x2 grid step (64x64 blocks on 176x176 canvas) — super crisp and fast
    let step = 2usize;
    let cell = SIZE / (MAP_GRID / step) as f64;
    for gz in (0..MAP_GRID).step_by(step) {
        for gx in (0..MAP_GRID).step_by(step) {
            let b = biomes.get(gz * MAP_GRID + gx).copied().unwrap_or(0);
            let col = match b {
                0 => "#0b3149",
                1 => "#145c6e",
                2 => "#c7b07b",
                3 => "#4d783d",
                4 => "#2f572b",
                5 => "#5f656e",
                _ => "#8f7a64", // Monument
            };
            ctx.set_fill_style_str(col);
            ctx.fill_rect(
                (gx / step) as f64 * cell,
                (gz / step) as f64 * cell,
                cell + 0.6,
                cell + 0.6,
            );
        }
    }

    // Fog of War overlay over terrain (before Monuments / Airdrops / Sound Pings so intel glows right through!)
    if snap.minimap_fog.len() == 64 * 64 {
        let fcell = SIZE / 64.0;
        for fz in 0..64 {
            for fx in 0..64 {
                let v = snap.minimap_fog[fz * 64 + fx];
                if v == 0 {
                    ctx.set_fill_style_str("rgba(6, 11, 20, 0.72)");
                    ctx.fill_rect(
                        fx as f64 * fcell,
                        fz as f64 * fcell,
                        fcell + 0.5,
                        fcell + 0.5,
                    );
                } else if v == 1 {
                    ctx.set_fill_style_str("rgba(6, 11, 20, 0.34)");
                    ctx.fill_rect(
                        fx as f64 * fcell,
                        fz as f64 * fcell,
                        fcell + 0.5,
                        fcell + 0.5,
                    );
                }
            }
        }
    }

    // Monuments (0=Dome, 1=Offshore Oil Rig, 2=Launch Site, 3=Gas Station)
    for &(nx, ny, kind) in &snap.minimap_monuments {
        let x = nx as f64 * SIZE;
        let y = ny as f64 * SIZE;
        match kind {
            0 => {
                ctx.set_stroke_style_str("rgba(249, 115, 22, 0.9)");
                ctx.set_line_width(1.4);
                ctx.begin_path();
                let _ = ctx.arc(x, y, 5.5, 0.0, std::f64::consts::TAU);
                ctx.stroke();
            }
            1 => {
                ctx.set_fill_style_str("#06b6d4");
                ctx.fill_rect(x - 4.0, y - 4.0, 8.0, 8.0);
                ctx.set_stroke_style_str("#facc15");
                ctx.set_line_width(1.2);
                ctx.stroke_rect(x - 4.0, y - 4.0, 8.0, 8.0);
            }
            2 => {
                ctx.set_fill_style_str("#e2e8f0");
                ctx.fill_rect(x - 3.5, y - 3.5, 7.0, 7.0);
            }
            _ => {
                ctx.set_fill_style_str("#f87171");
                ctx.fill_rect(x - 2.5, y - 2.5, 5.0, 5.0);
            }
        }
    }

    // Radiation Storms (toxic green pulsing zones)
    for &(nx, ny, nr) in &snap.minimap_rad_zones {
        ctx.set_fill_style_str("rgba(34, 197, 94, 0.25)");
        ctx.set_stroke_style_str("rgba(74, 222, 128, 0.9)");
        ctx.set_line_width(1.2);
        ctx.begin_path();
        let _ = ctx.arc(
            nx as f64 * SIZE,
            ny as f64 * SIZE,
            nr as f64 * SIZE,
            0.0,
            std::f64::consts::TAU,
        );
        ctx.fill();
        ctx.stroke();
    }

    // Territory Circles
    for &(nx, ny, nr, faction) in &snap.minimap_territories {
        let (col, stroke) = match faction {
            0 => ("rgba(45, 212, 191, 0.26)", "rgba(45, 212, 191, 0.85)"),
            1 => ("rgba(239, 68, 68, 0.22)", "rgba(239, 68, 68, 0.8)"),
            2 => ("rgba(245, 158, 11, 0.22)", "rgba(245, 158, 11, 0.8)"),
            3 => ("rgba(168, 85, 247, 0.22)", "rgba(168, 85, 247, 0.8)"),
            _ => ("rgba(132, 204, 22, 0.22)", "rgba(132, 204, 22, 0.8)"),
        };
        ctx.set_fill_style_str(col);
        ctx.set_stroke_style_str(stroke);
        ctx.set_line_width(1.0);
        ctx.begin_path();
        let _ = ctx.arc(
            nx as f64 * SIZE,
            ny as f64 * SIZE,
            nr as f64 * SIZE,
            0.0,
            std::f64::consts::TAU,
        );
        ctx.fill();
        ctx.stroke();
    }

    // Buildings
    for &(nx, ny, faction, is_tc) in &snap.minimap_buildings {
        let col = match faction {
            0 => "#2dd4bf",
            1 => "#ef4444",
            2 => "#f59e0b",
            3 => "#a855f7",
            _ => "#84cc16",
        };
        ctx.set_fill_style_str(col);
        let sz = if is_tc { 5.0 } else { 3.0 };
        ctx.fill_rect(
            nx as f64 * SIZE - sz * 0.5,
            ny as f64 * SIZE - sz * 0.5,
            sz,
            sz,
        );
    }

    // Units
    for &(nx, ny, faction) in &snap.minimap_units {
        let col = match faction {
            0 => "#67e8f9",
            1 => "#fca5a5",
            2 => "#fde047",
            3 => "#d8b4fe",
            _ => "#bef264",
        };
        ctx.set_fill_style_str(col);
        ctx.begin_path();
        let _ = ctx.arc(
            nx as f64 * SIZE,
            ny as f64 * SIZE,
            2.2,
            0.0,
            std::f64::consts::TAU,
        );
        ctx.fill();
    }

    // Bosses (Patrol Heli & Bradley APC)
    for &(nx, ny, kind) in &snap.minimap_bosses {
        ctx.set_fill_style_str(if kind == 6 { "#ef4444" } else { "#a3e635" });
        ctx.set_stroke_style_str("#ffffff");
        ctx.set_line_width(1.2);
        ctx.begin_path();
        let _ = ctx.arc(
            nx as f64 * SIZE,
            ny as f64 * SIZE,
            4.2,
            0.0,
            std::f64::consts::TAU,
        );
        ctx.fill();
        ctx.stroke();
    }

    // Airdrops (bright pulsing golden diamond)
    for &(nx, ny) in &snap.minimap_airdrops {
        ctx.set_fill_style_str("#facc15");
        ctx.begin_path();
        let _ = ctx.arc(
            nx as f64 * SIZE,
            ny as f64 * SIZE,
            4.2,
            0.0,
            std::f64::consts::TAU,
        );
        ctx.fill();
    }

    // Sound Pings (Gunshots / Explosions / Airdrop / Under Attack)
    for &(nx, ny, kind, alpha) in &snap.minimap_pings {
        let radius = 4.0 + (1.0 - alpha as f64) * 14.0;
        let col = match kind {
            0 => format!("rgba(253, 224, 71, {:.2})", alpha),
            1 => format!("rgba(249, 115, 22, {:.2})", alpha),
            2 => format!("rgba(250, 204, 21, {:.2})", alpha),
            _ => format!("rgba(239, 68, 68, {:.2})", alpha),
        };
        ctx.set_stroke_style_str(&col);
        ctx.set_line_width(1.6);
        ctx.begin_path();
        let _ = ctx.arc(
            nx as f64 * SIZE,
            ny as f64 * SIZE,
            radius,
            0.0,
            std::f64::consts::TAU,
        );
        ctx.stroke();
    }
}
