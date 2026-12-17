//! The mouse wheel over a slider scrolls the page instead of changing the
//! value, so scrolling past a control never changes a setting. (GTK's
//! choice lists already ignore the wheel.)

use gtk::prelude::*;

/// How far a scroll of `delta` moves a page `page_size` pixels tall.
/// Wheel clicks use GTK's own step; touchpads already give pixels.
pub fn scroll_step(delta: f64, wheel: bool, page_size: f64) -> f64 {
    if wheel {
        delta * page_size.max(0.0).powf(2.0 / 3.0)
    } else {
        delta
    }
}

/// Makes the mouse wheel over `control` scroll the page it sits in and
/// leave the control's value alone. Dragging and the keyboard still work.
pub fn scroll_page_not_value(control: &impl IsA<gtk::Widget>) {
    let c = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::BOTH_AXES);
    // Capture runs before the control's own wheel handling, so stopping
    // here keeps the value as it is.
    c.set_propagation_phase(gtk::PropagationPhase::Capture);
    c.connect_scroll(|c, _dx, dy| {
        let page = c
            .widget()
            .and_then(|w| w.ancestor(gtk::ScrolledWindow::static_type()))
            .and_downcast::<gtk::ScrolledWindow>();
        if let Some(page) = page {
            let adj = page.vadjustment();
            let wheel = c.unit() == gtk::gdk::ScrollUnit::Wheel;
            let to = adj.value() + scroll_step(dy, wheel, adj.page_size());
            adj.set_value(to.clamp(
                adj.lower(),
                (adj.upper() - adj.page_size()).max(adj.lower()),
            ));
        }
        gtk::glib::Propagation::Stop
    });
    control.add_controller(c);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wheel_clicks_scroll_by_gtk_step() {
        // GTK scrolls a wheel click by page_size^(2/3).
        let step = scroll_step(1.0, true, 1000.0);
        assert!((step - 100.0).abs() < 1e-6, "{step}");
        assert!((scroll_step(-2.0, true, 1000.0) + 200.0).abs() < 1e-6);
    }

    #[test]
    fn touchpad_deltas_are_pixels() {
        assert_eq!(scroll_step(12.5, false, 1000.0), 12.5);
        assert_eq!(scroll_step(-3.0, false, 400.0), -3.0);
    }

    #[test]
    fn empty_page_does_not_move() {
        assert_eq!(scroll_step(1.0, true, 0.0), 0.0);
    }
}
