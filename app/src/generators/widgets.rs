//! Small pieces the generators' settings share.

use adw::prelude::*;

/// "ridges" -> "Ridges".
pub fn title_case(name: &str) -> String {
    let mut chars = name.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// What a list shows for "let the seed choose".
pub const SEED_PICKS: &str = "The Seed Picks";

/// A row with a slider on the right.
pub fn scale_row(
    title: &str,
    min: f64,
    max: f64,
    step: f64,
    page: f64,
) -> (adw::ActionRow, gtk::Scale) {
    let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, min, max, step);
    scale.set_increments(step, page);
    scale.set_draw_value(true);
    scale.set_value_pos(gtk::PositionType::Left);
    scale.set_digits(2);
    scale.set_hexpand(true);
    scale.set_width_request(190);
    scale.set_valign(gtk::Align::Center);
    let row = adw::ActionRow::builder().title(title).build();
    row.add_suffix(&scale);
    row.set_activatable_widget(Some(&scale));
    (row, scale)
}

/// A row to choose one of `names`, shown with a capital. `first` is an
/// extra entry before them (such as [`SEED_PICKS`]).
pub fn choice_row(title: &str, first: Option<&str>, names: &[&str]) -> adw::ComboRow {
    let mut titles: Vec<String> = first.iter().map(|s| (*s).to_owned()).collect();
    titles.extend(names.iter().map(|n| title_case(n)));
    let titles: Vec<&str> = titles.iter().map(String::as_str).collect();
    adw::ComboRow::builder()
        .title(title)
        .model(&gtk::StringList::new(&titles))
        .build()
}

/// A row for a whole number.
pub fn number_row(title: &str, min: u32, max: u32, value: u32) -> adw::SpinRow {
    let row = adw::SpinRow::with_range(f64::from(min), f64::from(max), 1.0);
    row.set_title(title);
    row.set_numeric(true);
    row.set_value(f64::from(value));
    row
}

/// A group of switches with "All" and "None" in its header. `items` are
/// titles with an optional explanation.
pub fn switch_group(
    title: &str,
    items: &[(String, &str)],
) -> (adw::PreferencesGroup, Vec<adw::SwitchRow>) {
    let group = adw::PreferencesGroup::builder().title(title).build();
    let rows: Vec<adw::SwitchRow> = items
        .iter()
        .map(|(title, subtitle)| {
            let row = adw::SwitchRow::builder()
                .title(title)
                .subtitle(*subtitle)
                .build();
            group.add(&row);
            row
        })
        .collect();
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    for (label, on) in [("All", true), ("None", false)] {
        let button = gtk::Button::builder()
            .label(label)
            .css_classes(["flat"])
            .build();
        let rows = rows.clone();
        button.connect_clicked(move |_| {
            for row in &rows {
                row.set_active(on);
            }
        });
        buttons.append(&button);
    }
    group.set_header_suffix(Some(&buttons));
    (group, rows)
}

/// Calls every listener; what a generator's controls report changes to.
#[derive(Default)]
pub struct Listeners(std::cell::RefCell<Vec<std::rc::Rc<dyn Fn()>>>);

impl Listeners {
    pub fn add(&self, f: std::rc::Rc<dyn Fn()>) {
        self.0.borrow_mut().push(f);
    }

    pub fn emit(&self) {
        let listeners = self.0.borrow().clone();
        for f in listeners {
            f();
        }
    }
}
