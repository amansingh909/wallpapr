//! The details panel's controls for one wallpaper: its creator's options,
//! hidden while their conditions are off, and its particle speed, size and
//! the size of each particle effect.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use gtk::gdk;
use gtk::prelude::*;
use serde_json::{Value, json};
use wallpapr_ipc::{LibraryEntry, OptionInfo, OptionKind, WallpaperValues};

use crate::condition::shown;
use crate::wheel::scroll_page_not_value;

/// Rounds away float noise, the same way the service stores values.
fn tidy(x: f64, places: i32) -> f64 {
    let m = 10f64.powi(places);
    (x * m).round() / m
}

/// A color as Wallpaper Engine writes it: "r g b", each 0 to 1, at most
/// four decimals.
pub fn color_text(rgb: (f32, f32, f32)) -> String {
    [rgb.0, rgb.1, rgb.2]
        .iter()
        .map(|v| format!("{}", tidy((*v as f64).clamp(0.0, 1.0), 4)))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Reads "r g b"; a missing or bad part reads as 1.
pub fn parse_color(text: &str) -> (f32, f32, f32) {
    let mut parts = text.split_whitespace().map(|p| {
        p.parse::<f32>()
            .ok()
            .filter(|x| x.is_finite())
            .unwrap_or(1.0)
    });
    let mut next = || parts.next().unwrap_or(1.0).clamp(0.0, 1.0);
    (next(), next(), next())
}

/// The option values that differ from the creator's.
pub fn without_defaults(
    infos: &[OptionInfo],
    current: &BTreeMap<String, Value>,
) -> BTreeMap<String, Value> {
    current
        .iter()
        .filter(|(k, v)| {
            infos
                .iter()
                .find(|i| &i.key == *k)
                .is_none_or(|i| &i.default != *v)
        })
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
}

/// A slider's value as the service stores it: clamped, on the step counted
/// from the minimum, six decimals.
fn slider_value(info: &OptionInfo, x: f64) -> f64 {
    let lo = info.min.map(f64::from);
    let mut x = x;
    if let Some(hi) = info.max {
        x = x.min(hi as f64);
    }
    if let Some(lo) = lo {
        x = x.max(lo);
    }
    if let Some(step) = info.step.map(f64::from).filter(|s| *s > 0.0) {
        let base = lo.unwrap_or(0.0);
        x = base + ((x - base) / step).round() * step;
    }
    tidy(x, 6)
}

/// A slider option's range and step as GTK can draw them: finite, the
/// minimum below the maximum. A missing or empty range gets one unit and a
/// bad step a hundredth of the range. `None` when no usable range exists
/// (numbers too large or not numbers), so the option is shown as text.
fn slider_range(info: &OptionInfo) -> Option<(f64, f64, f64)> {
    let lo = info.min.map_or(0.0, f64::from);
    if !lo.is_finite() {
        return None;
    }
    let hi = info
        .max
        .map(f64::from)
        .filter(|h| h.is_finite() && *h > lo)
        .unwrap_or(lo + 1.0);
    let span = hi - lo;
    if !(span.is_finite() && span > 0.0 && hi > lo) {
        return None;
    }
    let step = info
        .step
        .map(f64::from)
        .filter(|s| s.is_finite() && *s > 0.0 && *s <= span)
        .unwrap_or(span / 100.0);
    // GTK refuses a zero step, so one that rounds away is no usable range.
    let step = tidy(step, 6);
    (step > 0.0).then_some((lo, hi, step))
}

/// A slider that the mouse wheel never moves (the page scrolls instead).
fn slider(lo: f64, hi: f64, step: f64, digits: i32) -> gtk::Scale {
    let s = gtk::Scale::with_range(gtk::Orientation::Horizontal, lo, hi, step);
    s.set_digits(digits);
    s.set_draw_value(true);
    s.set_value_pos(gtk::PositionType::Right);
    s.set_hexpand(true);
    scroll_page_not_value(&s);
    s
}

/// A particle slider up to 4, marked at the scene's own value.
fn particle_slider(lo: f64) -> gtk::Scale {
    let s = slider(lo, 4.0, 0.05, 2);
    s.add_mark(1.0, gtk::PositionType::Bottom, Some("normal"));
    s
}

fn digits_for(step: f64) -> i32 {
    let mut d = 0;
    let mut s = step;
    while d < 4 && (s - s.round()).abs() > 1e-6 {
        s *= 10.0;
        d += 1;
    }
    d
}

fn heading(text: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .xalign(0.0)
        .wrap(true)
        .css_classes(["heading"])
        .build()
}

fn name(text: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .xalign(0.0)
        .wrap(true)
        .hexpand(true)
        .build()
}

enum Control {
    Switch(gtk::Switch),
    Slider(gtk::Scale),
    Color(gtk::ColorDialogButton),
    Choice(gtk::DropDown, Vec<String>),
    Text(gtk::Entry),
    /// Labels, headings and options Wallpapr cannot change.
    Static,
}

struct Row {
    info: OptionInfo,
    widget: gtk::Widget,
    control: Control,
}

impl Row {
    /// The control's value as JSON, `None` for rows that hold none.
    fn value(&self) -> Option<Value> {
        Some(match &self.control {
            Control::Switch(s) => json!(s.is_active()),
            Control::Slider(s) => json!(slider_value(&self.info, s.value())),
            Control::Color(b) => {
                let c = b.rgba();
                json!(color_text((c.red(), c.green(), c.blue())))
            }
            Control::Choice(d, values) => json!(values.get(d.selected() as usize)?),
            Control::Text(e) => json!(e.text().to_string()),
            Control::Static => return None,
        })
    }

    fn set(&self, v: &Value) {
        match &self.control {
            Control::Switch(s) => s.set_active(v.as_bool().unwrap_or(false)),
            Control::Slider(s) => s.set_value(v.as_f64().unwrap_or(0.0)),
            Control::Color(b) => {
                let (r, g, bl) = parse_color(v.as_str().unwrap_or(""));
                b.set_rgba(&gdk::RGBA::new(r, g, bl, 1.0));
            }
            Control::Choice(d, values) => {
                let text = match v {
                    Value::String(s) => s.clone(),
                    other => other.to_string(),
                };
                // A value not in the list selects nothing, so no entry is
                // taken as the person's choice.
                let at = values.iter().position(|x| *x == text);
                d.set_selected(at.map_or(gtk::INVALID_LIST_POSITION, |i| i as u32));
            }
            Control::Text(e) => e.set_text(v.as_str().unwrap_or("")),
            Control::Static => {}
        }
    }
}

struct Inner {
    on_change: Rc<dyn Fn()>,
    /// Set while the code fills the controls, so the moves are not edits.
    filling: Cell<bool>,
    infos: RefCell<Vec<OptionInfo>>,
    /// The settings' particle speed and size.
    defaults: Cell<(f32, f32)>,
    options_head: gtk::Label,
    options_box: gtk::Box,
    rows: RefCell<Vec<Row>>,
    speed: gtk::Scale,
    size: gtk::Scale,
    effects_box: gtk::Box,
    effects: RefCell<Vec<(String, gtk::Scale)>>,
}

/// The controls for one wallpaper's own values.
pub struct OptionsBox {
    pub widget: gtk::Widget,
    inner: Rc<Inner>,
}

impl OptionsBox {
    pub fn new(on_change: Rc<dyn Fn()>) -> OptionsBox {
        let options_head = heading("Options");
        let options_box = gtk::Box::new(gtk::Orientation::Vertical, 8);
        let speed = particle_slider(0.05);
        let size = particle_slider(0.1);
        let effects_box = gtk::Box::new(gtk::Orientation::Vertical, 8);
        let widget = gtk::Box::new(gtk::Orientation::Vertical, 10);
        widget.append(&options_head);
        widget.append(&options_box);
        widget.append(&heading("Particles"));
        widget.append(&name("Speed"));
        widget.append(&speed);
        widget.append(&name("Size"));
        widget.append(&size);
        widget.append(&effects_box);
        let inner = Rc::new(Inner {
            on_change,
            filling: Cell::new(false),
            infos: RefCell::new(Vec::new()),
            defaults: Cell::new((1.0, 1.0)),
            options_head,
            options_box,
            rows: RefCell::new(Vec::new()),
            speed,
            size,
            effects_box,
            effects: RefCell::new(Vec::new()),
        });
        for s in [&inner.speed, &inner.size] {
            s.connect_value_changed(changed(&inner));
        }
        OptionsBox {
            widget: widget.upcast(),
            inner,
        }
    }

    /// Shows `entry`'s controls filled with `values`; `defaults` are the
    /// settings' particle speed and size.
    pub fn show(&self, entry: &LibraryEntry, values: &WallpaperValues, defaults: (f32, f32)) {
        let inner = &self.inner;
        inner.filling.set(true);
        inner.defaults.set(defaults);
        *inner.infos.borrow_mut() = entry.options.clone();
        while let Some(c) = inner.options_box.first_child() {
            inner.options_box.remove(&c);
        }
        let mut rows = Vec::new();
        for info in entry.options.iter().filter(|i| i.shown) {
            let row = build_row(inner, info);
            inner.options_box.append(&row.widget);
            row.set(values.options.get(&info.key).unwrap_or(&info.default));
            rows.push(row);
        }
        inner.options_head.set_visible(!rows.is_empty());
        inner.options_box.set_visible(!rows.is_empty());
        *inner.rows.borrow_mut() = rows;
        while let Some(c) = inner.effects_box.first_child() {
            inner.effects_box.remove(&c);
        }
        let mut effects = Vec::new();
        for e in &entry.effects {
            let s = particle_slider(0.1);
            s.set_value(values.effect_sizes.get(e).copied().unwrap_or(1.0) as f64);
            s.connect_value_changed(changed(inner));
            inner.effects_box.append(&name(&format!("{e} size")));
            inner.effects_box.append(&s);
            effects.push((e.clone(), s));
        }
        *inner.effects.borrow_mut() = effects;
        inner
            .speed
            .set_value(values.particle_speed.unwrap_or(defaults.0) as f64);
        inner
            .size
            .set_value(values.particle_size.unwrap_or(defaults.1) as f64);
        update_conditions(inner);
        inner.filling.set(false);
    }

    /// The controls' values, in the form [`normalize`] gives.
    pub fn values(&self) -> WallpaperValues {
        let inner = &self.inner;
        let raw = WallpaperValues {
            particle_speed: Some(inner.speed.value() as f32),
            particle_size: Some(inner.size.value() as f32),
            effect_sizes: inner
                .effects
                .borrow()
                .iter()
                .map(|(n, s)| (n.clone(), s.value() as f32))
                .collect(),
            options: inner
                .rows
                .borrow()
                .iter()
                .filter_map(|r| Some((r.info.key.clone(), r.value()?)))
                .collect(),
        };
        let effects: Vec<String> = inner
            .effects
            .borrow()
            .iter()
            .map(|(n, _)| n.clone())
            .collect();
        normalize_with(&inner.infos.borrow(), &effects, inner.defaults.get(), &raw)
    }
}

/// `values` as the panel holds them for `entry`, so saved values and presets
/// compare equal to what the controls read back: options only for shown
/// controls and different from the creator's, sliders on their step, colors
/// at four decimals, effect sizes only for the scene's effects and other
/// than 1, particle speed and size only when they differ from the settings'
/// `defaults`, all at two decimals.
pub fn normalize(
    entry: &LibraryEntry,
    defaults: (f32, f32),
    values: &WallpaperValues,
) -> WallpaperValues {
    normalize_with(&entry.options, &entry.effects, defaults, values)
}

fn normalize_with(
    infos: &[OptionInfo],
    effects: &[String],
    defaults: (f32, f32),
    values: &WallpaperValues,
) -> WallpaperValues {
    let particle = |v: Option<f32>, default: f32, lo: f32| {
        let x = tidy(
            v.filter(|x| x.is_finite())
                .unwrap_or(default)
                .clamp(lo, 4.0) as f64,
            2,
        ) as f32;
        ((x - default).abs() > 0.004).then_some(x)
    };
    let held: BTreeMap<String, Value> = values
        .options
        .iter()
        .filter_map(|(k, v)| {
            let info = infos.iter().find(|i| &i.key == k && i.shown)?;
            Some((k.clone(), option_value(info, v)?))
        })
        .collect();
    WallpaperValues {
        particle_speed: particle(values.particle_speed, defaults.0, 0.05),
        particle_size: particle(values.particle_size, defaults.1, 0.1),
        effect_sizes: values
            .effect_sizes
            .iter()
            .filter(|(n, _)| effects.contains(n))
            .filter_map(|(n, v)| particle(Some(*v), 1.0, 0.1).map(|v| (n.clone(), v)))
            .collect(),
        options: without_defaults(infos, &held),
    }
}

/// One option value the way its control holds it; `None` when the control
/// could not hold it.
fn option_value(info: &OptionInfo, v: &Value) -> Option<Value> {
    Some(match info.kind {
        OptionKind::Switch => json!(v.as_bool()?),
        OptionKind::Slider => {
            slider_range(info)?;
            json!(slider_value(info, v.as_f64().filter(|x| x.is_finite())?))
        }
        OptionKind::Color => json!(color_text(parse_color(v.as_str()?))),
        OptionKind::Choice => {
            let text = match v {
                Value::String(s) => s.clone(),
                Value::Number(n) => n.to_string(),
                Value::Bool(b) => b.to_string(),
                _ => return None,
            };
            info.choices.iter().any(|c| c.value == text).then_some(())?;
            json!(text)
        }
        OptionKind::TextEntry => json!(v.as_str()?),
        OptionKind::Label | OptionKind::Group | OptionKind::Unsupported => return None,
    })
}

/// A handler that reports a user's edit (not the code filling controls).
fn changed<W>(inner: &Rc<Inner>) -> impl Fn(&W) + 'static {
    let weak = Rc::downgrade(inner);
    move |_| {
        if let Some(inner) = weak.upgrade()
            && !inner.filling.get()
        {
            update_conditions(&inner);
            (inner.on_change)();
        }
    }
}

fn build_row(inner: &Rc<Inner>, info: &OptionInfo) -> Row {
    let control = match info.kind {
        OptionKind::Switch => {
            let s = gtk::Switch::builder().valign(gtk::Align::Center).build();
            let notify = changed::<gtk::Switch>(inner);
            s.connect_active_notify(move |w| notify(w));
            Control::Switch(s)
        }
        OptionKind::Slider => match slider_range(info) {
            Some((lo, hi, step)) => {
                let s = slider(lo, hi, step, digits_for(step));
                s.connect_value_changed(changed(inner));
                Control::Slider(s)
            }
            // A range GTK cannot draw (it would refuse to make the slider).
            None => Control::Static,
        },
        OptionKind::Color => {
            let b = gtk::ColorDialogButton::new(Some(gtk::ColorDialog::new()));
            b.set_valign(gtk::Align::Center);
            let notify = changed::<gtk::ColorDialogButton>(inner);
            b.connect_rgba_notify(move |w| notify(w));
            Control::Color(b)
        }
        OptionKind::Choice => {
            let labels: Vec<&str> = info.choices.iter().map(|c| c.label.as_str()).collect();
            let d = gtk::DropDown::from_strings(&labels);
            d.set_valign(gtk::Align::Center);
            let notify = changed::<gtk::DropDown>(inner);
            d.connect_selected_notify(move |w| notify(w));
            Control::Choice(d, info.choices.iter().map(|c| c.value.clone()).collect())
        }
        OptionKind::TextEntry => {
            let e = gtk::Entry::builder().hexpand(true).max_length(1024).build();
            e.connect_changed(changed(inner));
            Control::Text(e)
        }
        OptionKind::Label | OptionKind::Group | OptionKind::Unsupported => Control::Static,
    };
    let widget: gtk::Widget = match (&control, info.kind) {
        (_, OptionKind::Group) => heading(&info.label).upcast(),
        (_, OptionKind::Label) => {
            let l = name(&info.label);
            l.add_css_class("dim-label");
            l.upcast()
        }
        (_, OptionKind::Unsupported) => {
            let l = name(&info.label);
            l.add_css_class("dim-label");
            l.upcast()
        }
        (Control::Slider(s), _) => {
            let b = gtk::Box::new(gtk::Orientation::Vertical, 2);
            b.append(&name(&info.label));
            b.append(s);
            b.upcast()
        }
        (Control::Text(e), _) => {
            let b = gtk::Box::new(gtk::Orientation::Vertical, 2);
            b.append(&name(&info.label));
            b.append(e);
            b.upcast()
        }
        (c, _) => {
            let b = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            b.append(&name(&info.label));
            match c {
                Control::Switch(w) => b.append(w),
                Control::Color(w) => b.append(w),
                Control::Choice(w, _) => b.append(w),
                _ => {}
            }
            b.upcast()
        }
    };
    Row {
        info: info.clone(),
        widget,
        control,
    }
}

/// Hides rows whose condition is off, reading other options' current
/// values (the creator's value for options not shown).
fn update_conditions(inner: &Inner) {
    let rows = inner.rows.borrow();
    let infos = inner.infos.borrow();
    let value_of = |key: &str| -> Option<Value> {
        rows.iter()
            .find(|r| r.info.key == key)
            .and_then(|r| r.value())
            .or_else(|| {
                infos
                    .iter()
                    .find(|i| i.key == key)
                    .map(|i| i.default.clone())
            })
    };
    for r in rows.iter() {
        let on = r
            .info
            .condition
            .as_deref()
            .is_none_or(|c| shown(c, &value_of));
        r.widget.set_visible(on);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wallpapr_ipc::OptionKind;

    fn entry_with(options: Vec<OptionInfo>, effects: &[&str]) -> LibraryEntry {
        LibraryEntry {
            path: "/w".into(),
            name: "w".into(),
            title: "W".into(),
            kind: "scene".into(),
            playable: true,
            reason: None,
            preview: None,
            screens: Vec::new(),
            own: WallpaperValues::default(),
            options,
            effects: effects.iter().map(|e| e.to_string()).collect(),
            presets: Vec::new(),
        }
    }

    #[test]
    fn normalize_matches_what_the_panel_reads_back() {
        let snow = info("snow", json!(true));
        let mut fog = info("fog", json!(0.6));
        fog.kind = OptionKind::Slider;
        fog.min = Some(0.0);
        fog.max = Some(1.0);
        fog.step = Some(0.1);
        let mut hidden = info("schemecolor", json!("1 1 1"));
        hidden.kind = OptionKind::Color;
        hidden.shown = false;
        let e = entry_with(vec![snow, fog, hidden], &["Smoke cloud"]);
        let raw = WallpaperValues {
            particle_speed: Some(2.0),
            particle_size: Some(1.0),
            effect_sizes: [("Smoke cloud".to_string(), 1.0), ("Old".to_string(), 2.0)].into(),
            options: [
                ("snow".to_string(), json!(false)),
                ("rain".to_string(), json!(true)),
                ("fog".to_string(), json!(0.66)),
                ("schemecolor".to_string(), json!("0 0 0")),
            ]
            .into(),
        };
        let n = normalize(&e, (2.0, 1.0), &raw);
        assert_eq!(n.particle_speed, None, "equal to the settings");
        assert_eq!(n.particle_size, None);
        assert!(
            n.effect_sizes.is_empty(),
            "1.0 and effects the scene lacks drop"
        );
        assert_eq!(
            n.options,
            [
                ("fog".to_string(), json!(0.7)),
                ("snow".to_string(), json!(false))
            ]
            .into(),
            "gone and hidden options drop, sliders snap"
        );
        assert_eq!(
            normalize(&e, (2.0, 1.0), &n),
            n,
            "normalizing twice changes nothing"
        );
    }

    #[test]
    fn slider_ranges_gtk_can_build() {
        let mut i = info("x", json!(0.0));
        i.kind = OptionKind::Slider;
        i.min = Some(0.0);
        i.max = Some(1.0);
        i.step = Some(0.1);
        assert_eq!(slider_range(&i), Some((0.0, 1.0, 0.1)));
        i.step = None;
        assert_eq!(slider_range(&i), Some((0.0, 1.0, 0.01)));
        i.max = None;
        assert_eq!(
            slider_range(&i),
            Some((0.0, 1.0, 0.01)),
            "no maximum: one unit"
        );
        i.min = Some(1e16);
        assert_eq!(slider_range(&i), None, "min + 1 == min");
        i.min = Some(f32::INFINITY);
        assert_eq!(slider_range(&i), None);
        i.min = Some(f32::NAN);
        assert_eq!(slider_range(&i), None);
        i.min = Some(5.0);
        i.max = Some(5.0);
        assert_eq!(
            slider_range(&i),
            Some((5.0, 6.0, 0.01)),
            "an empty range gets one unit"
        );
        i.max = Some(10.0);
        i.step = Some(f32::INFINITY);
        assert_eq!(
            slider_range(&i),
            Some((5.0, 10.0, 0.05)),
            "a bad step falls back"
        );
        i.min = Some(0.0);
        i.max = Some(1e-7);
        i.step = None;
        let r = slider_range(&i);
        assert!(
            r.is_none_or(|(_, _, step)| step > 0.0),
            "a step never rounds to zero: {r:?}"
        );
    }

    #[test]
    fn colors_round_trip() {
        assert_eq!(
            color_text((0.952_941_2, 0.360_784_3, 0.2)),
            "0.9529 0.3608 0.2"
        );
        assert_eq!(color_text((1.0, 0.0, 2.0)), "1 0 1");
        assert_eq!(parse_color("0.5 0.25 1"), (0.5, 0.25, 1.0));
        assert_eq!(parse_color("0.5 x"), (0.5, 1.0, 1.0));
        assert_eq!(
            color_text(parse_color("0.9529 0.3608 0.2")),
            "0.9529 0.3608 0.2"
        );
    }

    fn info(key: &str, default: Value) -> OptionInfo {
        OptionInfo {
            key: key.into(),
            kind: OptionKind::Switch,
            label: key.into(),
            default,
            min: None,
            max: None,
            step: None,
            choices: Vec::new(),
            condition: None,
            shown: true,
        }
    }

    #[test]
    fn values_equal_to_defaults_are_left_out() {
        let infos = [info("snow", json!(true)), info("fog", json!(0.6))];
        let current: BTreeMap<String, Value> =
            [("snow".into(), json!(true)), ("fog".into(), json!(0.7))].into();
        assert_eq!(
            without_defaults(&infos, &current),
            [("fog".to_string(), json!(0.7))].into()
        );
    }

    #[test]
    fn sliders_store_like_the_service() {
        let mut i = info("fog", json!(0.6));
        i.min = Some(0.0);
        i.max = Some(1.0);
        i.step = Some(0.1);
        assert_eq!(slider_value(&i, 0.66), 0.7);
        assert_eq!(slider_value(&i, 7.0), 1.0);
        assert_eq!(digits_for(0.1), 1);
        assert_eq!(digits_for(0.05), 2);
        assert_eq!(digits_for(1.0), 0);
    }
}
