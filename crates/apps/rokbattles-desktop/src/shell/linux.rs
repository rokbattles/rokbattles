//! Edge resizing for the undecorated Linux launcher. Tauri handles child webview
//! positioning, but only installs its resize handler for single-webview windows.

use gtk::prelude::*;

pub(super) fn attach_resize_handler(webview: &tauri::Webview) -> Result<(), String> {
    webview
        .with_webview(|platform| {
            install_resize_events(platform.inner().upcast_ref::<gtk::Widget>());
        })
        .map_err(|error| error.to_string())
}

fn resize_edge(x: f64, y: f64, width: i32, height: i32) -> Option<gtk::gdk::WindowEdge> {
    use gtk::gdk::WindowEdge;

    let left = x < 6.0;
    let right = x >= f64::from(width) - 6.0;
    let top = y < 6.0;
    let bottom = y >= f64::from(height) - 6.0;

    match (left, right, top, bottom) {
        (true, _, true, _) => Some(WindowEdge::NorthWest),
        (_, true, true, _) => Some(WindowEdge::NorthEast),
        (true, _, _, true) => Some(WindowEdge::SouthWest),
        (_, true, _, true) => Some(WindowEdge::SouthEast),
        (true, _, _, _) => Some(WindowEdge::West),
        (_, true, _, _) => Some(WindowEdge::East),
        (_, _, true, _) => Some(WindowEdge::North),
        (_, _, _, true) => Some(WindowEdge::South),
        _ => None,
    }
}

fn resizable_window(widget: &gtk::Widget) -> Option<gtk::Window> {
    let window = widget.toplevel()?.downcast::<gtk::Window>().ok()?;

    (window.is_resizable() && !window.is_maximized()).then_some(window)
}

fn install_resize_events(widget: &gtk::Widget) {
    use gtk::{gdk, glib::Propagation};

    widget.add_events(gdk::EventMask::POINTER_MOTION_MASK | gdk::EventMask::BUTTON_PRESS_MASK);

    widget.connect_motion_notify_event(|widget, event| {
        if resizable_window(widget).is_none() {
            return Propagation::Proceed;
        }

        let (x, y) = event.position();
        let Some(edge) = resize_edge(x, y, widget.allocated_width(), widget.allocated_height())
        else {
            return Propagation::Proceed;
        };

        let name = match edge {
            gdk::WindowEdge::NorthWest | gdk::WindowEdge::SouthEast => "nwse-resize",
            gdk::WindowEdge::NorthEast | gdk::WindowEdge::SouthWest => "nesw-resize",
            gdk::WindowEdge::North | gdk::WindowEdge::South => "ns-resize",
            _ => "ew-resize",
        };
        if let Some(window) = widget.window() {
            window.set_cursor(gdk::Cursor::from_name(&window.display(), name).as_ref());
        }

        Propagation::Stop
    });

    widget.connect_button_press_event(|widget, event| {
        if event.button() != 1 {
            return Propagation::Proceed;
        }

        let Some(window) = resizable_window(widget) else {
            return Propagation::Proceed;
        };

        let (x, y) = event.position();
        let Some(edge) = resize_edge(x, y, widget.allocated_width(), widget.allocated_height())
        else {
            return Propagation::Proceed;
        };

        let (root_x, root_y) = event.root();
        window.begin_resize_drag(edge, 1, root_x as i32, root_y as i32, event.time());

        Propagation::Stop
    });
}

#[cfg(test)]
mod tests {
    use gtk::gdk::WindowEdge;

    use super::*;

    #[test]
    fn all_edges_and_corners_resize_without_stealing_content_clicks() {
        for (x, y, edge) in [
            (1.0, 1.0, WindowEdge::NorthWest),
            (799.0, 1.0, WindowEdge::NorthEast),
            (1.0, 599.0, WindowEdge::SouthWest),
            (799.0, 599.0, WindowEdge::SouthEast),
            (1.0, 300.0, WindowEdge::West),
            (799.0, 300.0, WindowEdge::East),
            (400.0, 1.0, WindowEdge::North),
            (400.0, 599.0, WindowEdge::South),
        ] {
            assert_eq!(resize_edge(x, y, 800, 600), Some(edge));
        }

        assert_eq!(resize_edge(9.0, 49.0, 800, 600), None);
        assert_eq!(resize_edge(400.0, 580.0, 800, 600), None);
    }
}
