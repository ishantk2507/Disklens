use serde_json::{Value, json};
use tauri::{PhysicalPosition, PhysicalSize, WebviewWindow};
use windows::Win32::UI::WindowsAndMessaging::{
    SWP_NOACTIVATE, SWP_NOOWNERZORDER, SWP_NOZORDER, SetWindowPos,
};

fn fraction(v: &Value, fallback: f64) -> f64 {
    v.as_f64().unwrap_or(fallback).clamp(0., 1.)
}
// Fractions measure travel within the usable desktop after subtracting the panel.
// Keeping them fixed across resizes anchors the compact rectangle inside the larger one.
fn drop_position(x: f64, y: f64, dx: f64, dy: f64, snap: f64) -> (f64, f64, &'static str) {
    let distances = [y, dy - y, x, dx - x];
    let names = ["top", "bottom", "left", "right"];
    let nearest = (0..4)
        .min_by(|&a, &b| distances[a].total_cmp(&distances[b]))
        .unwrap();
    let edge = if distances[nearest] <= snap {
        names[nearest]
    } else {
        "float"
    };
    let axis = |p: f64, length: f64| {
        if length <= 0. {
            0.5
        } else {
            (p / length).clamp(0., 1.)
        }
    };
    let mut fx = axis(x, dx);
    let mut fy = axis(y, dy);
    match edge {
        "top" => fy = 0.,
        "bottom" => fy = 1.,
        "left" => fx = 0.,
        "right" => fx = 1.,
        _ => {}
    }
    (fx, fy, edge)
}

#[tauri::command]
pub async fn notch(
    window: WebviewWindow,
    action: String,
    height: u32,
    compact: bool,
    place: Value,
) -> Result<Value, String> {
    let update = || -> tauri::Result<Value> {
        match action.as_str() {
            "canFold" => return Ok(json!(!window.is_minimized()? && !window.is_focused()?)),
            "exit" => {
                window.close()?;
                return Ok(Value::Null);
            }
            "minimize" => {
                window.minimize()?;
                return Ok(Value::Null);
            }
            "layout" | "move" | "drop" => {}
            _ => return Ok(Value::Null),
        }
        let moving = action != "layout";
        let cursor = window.cursor_position()?;
        let chosen = if moving {
            window.monitor_from_point(cursor.x, cursor.y)?
        } else {
            window
                .available_monitors()?
                .into_iter()
                .find(|m| m.name().map(String::as_str) == place["monitor"].as_str())
        };
        let Some(monitor) = chosen.or(window.primary_monitor()?) else {
            window.show()?;
            return Ok(Value::Null);
        };
        let work = monitor.work_area();
        let scale = monitor.scale_factor();
        let mut x = fraction(&place["x"], 0.5);
        let mut y = fraction(&place["y"], 0.);
        let mut edge = place["edge"].as_str().unwrap_or("top");
        let size = |edge: &str| {
            let (w, h) = if compact {
                if matches!(edge, "left" | "right") {
                    (38, 336)
                } else {
                    (336, 38)
                }
            } else {
                (600, height.clamp(80, 540))
            };
            PhysicalSize::new(
                ((w as f64 * scale).round() as u32).min(work.size.width),
                ((h as f64 * scale).ceil() as u32).min(work.size.height),
            )
        };
        if moving {
            let actual = window.outer_size()?;
            let px = cursor.x
                - work.position.x as f64
                - fraction(&place["gx"], 0.5) * actual.width as f64;
            let py = cursor.y
                - work.position.y as f64
                - fraction(&place["gy"], 0.5) * actual.height as f64;
            (x, y, edge) = drop_position(
                px,
                py,
                work.size.width as f64 - actual.width as f64,
                work.size.height as f64 - actual.height as f64,
                if action == "drop" { 16. * scale } else { 0. },
            );
        }
        let bounds = if action == "move" {
            window.outer_size()?
        } else {
            size(edge)
        };
        if action != "move" {
            window.set_always_on_top(compact)?;
        }
        let target = PhysicalPosition::new(
            work.position.x
                + (work.size.width.saturating_sub(bounds.width) as f64 * x).round() as i32,
            work.position.y
                + (work.size.height.saturating_sub(bounds.height) as f64 * y).round() as i32,
        );
        if window.outer_size()? != bounds || window.outer_position()? != target {
            // Commit bounds in one operation, without reclaiming focus from the outside click.
            let hwnd = windows::Win32::Foundation::HWND(window.hwnd()?.0);
            unsafe {
                SetWindowPos(
                    hwnd,
                    None,
                    target.x,
                    target.y,
                    bounds.width as i32,
                    bounds.height as i32,
                    SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOOWNERZORDER,
                )
            }
            .map_err(|e| std::io::Error::other(e.to_string()))?;
        }
        if !window.is_visible()? {
            window.show()?;
            window.set_focus()?;
        }
        Ok(json!({"monitor":monitor.name(),"x":x,"y":y,"edge":edge}))
    };
    update().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn free_position_and_edges() {
        assert_eq!(
            drop_position(300., 100., 600., 400., 16.),
            (0.5, 0.25, "float")
        );
        for (x, y, edge) in [
            (250., 10., "top"),
            (230., 390., "bottom"),
            (-2., 200., "left"),
            (597., 150., "right"),
        ] {
            let (a, b, d) = drop_position(x, y, 600., 400., 16.);
            assert_eq!(d, edge);
            assert!((0.0..=1.).contains(&a) && (0.0..=1.).contains(&b))
        }
        assert_eq!(drop_position(-30., -5., 0., 0., 16.).2, "left");
    }
}
