//! The Surprise Me choices: which generators a random scene may use, and per
//! generator which themes, palettes or styles. Changes go to the background
//! service as they are made; the scene on the desktop stays.

use crate::config::{RandomChoice, RandomChoices};
use crate::generators::{self, widgets::title_case};
use crate::service::Service;
use adw::prelude::*;
use std::rc::Rc;

/// A tick box for one name of a list of options.
struct Tick {
    generator: &'static str,
    key: &'static str,
    name: &'static str,
    button: gtk::CheckButton,
}

/// One list of options (a generator's themes, say).
struct OptionRow {
    generator: &'static str,
    key: &'static str,
    count: usize,
    /// Names and what to call them.
    titles: Vec<(&'static str, String)>,
    row: adw::ActionRow,
}

struct Choices {
    service: Rc<Service>,
    generators: Vec<(&'static str, adw::ExpanderRow)>,
    options: Vec<OptionRow>,
    ticks: Vec<Tick>,
}

/// "All", or the ticked names.
fn ticked_text(ticked: &[String], count: usize, title: impl Fn(&str) -> String) -> String {
    if ticked.is_empty() || ticked.len() >= count {
        "All".to_owned()
    } else {
        let names: Vec<String> = ticked.iter().map(|n| title(n)).collect();
        names.join(", ")
    }
}

/// Show the choices over `parent`.
pub(crate) fn present(parent: &impl IsA<gtk::Widget>, service: &Rc<Service>) {
    let group = adw::PreferencesGroup::builder()
        .description("When it is its turn, Surprise Me makes a new scene with a generator and a seed of its own choosing. Its other settings are the ones last used in the editor.")
        .build();
    let mut generator_rows = Vec::new();
    let mut options = Vec::new();
    let mut ticks = Vec::new();
    for kind in generators::kinds() {
        let expander = adw::ExpanderRow::builder()
            .title(kind.title)
            .show_enable_switch(true)
            .build();
        for list in (kind.options)() {
            let names = gtk::Box::builder()
                .orientation(gtk::Orientation::Vertical)
                .margin_top(6)
                .margin_bottom(6)
                .margin_start(6)
                .margin_end(6)
                .build();
            for name in &list.names {
                let button = gtk::CheckButton::with_label(&list.title_of(name));
                names.append(&button);
                ticks.push(Tick {
                    generator: kind.id,
                    key: list.key,
                    name,
                    button,
                });
            }
            let choose = gtk::MenuButton::builder()
                .icon_name("view-more-symbolic")
                .tooltip_text(format!("Choose {}", list.title))
                .valign(gtk::Align::Center)
                .css_classes(["flat"])
                .popover(&gtk::Popover::builder().child(&names).build())
                .build();
            let row = adw::ActionRow::builder().title(list.title).build();
            row.add_css_class("property");
            row.add_suffix(&choose);
            row.set_activatable_widget(Some(&choose));
            expander.add_row(&row);
            options.push(OptionRow {
                generator: kind.id,
                key: list.key,
                count: list.names.len(),
                titles: list.names.iter().map(|n| (*n, list.title_of(n))).collect(),
                row,
            });
        }
        group.add(&expander);
        generator_rows.push((kind.id, expander));
    }
    let page = adw::PreferencesPage::new();
    page.add(&group);
    let dialog = adw::PreferencesDialog::builder()
        .title("Surprise Me")
        .content_width(520)
        .build();
    dialog.add(&page);

    let this = Rc::new(Choices {
        service: service.clone(),
        generators: generator_rows,
        options,
        ticks,
    });
    this.fill();
    for (_, expander) in &this.generators {
        let weak = Rc::downgrade(&this);
        expander.connect_enable_expansion_notify(move |_| {
            if let Some(this) = weak.upgrade() {
                this.changed();
            }
        });
    }
    for tick in &this.ticks {
        let weak = Rc::downgrade(&this);
        tick.button.connect_toggled(move |_| {
            if let Some(this) = weak.upgrade() {
                this.changed();
            }
        });
    }
    // The dialog keeps the choices alive while it is open.
    dialog.connect_closed(move |_| {
        let _ = &this;
    });
    dialog.present(Some(parent));
}

impl Choices {
    /// The controls as the settings have them.
    fn fill(&self) {
        let random = self.service.config().random;
        for (id, expander) in &self.generators {
            expander.set_enable_expansion(random.get(*id).is_none_or(|c| c.enabled));
        }
        for tick in &self.ticks {
            let list = allowed(&random, tick.generator, tick.key);
            tick.button.set_active(list.iter().any(|n| n == tick.name));
        }
        self.show_ticked();
    }

    /// Each list's row says what is ticked in it.
    fn show_ticked(&self) {
        let random = self.read();
        for option in &self.options {
            let list = allowed(&random, option.generator, option.key);
            let title = |name: &str| {
                option
                    .titles
                    .iter()
                    .find(|(n, _)| *n == name)
                    .map_or_else(|| title_case(name), |(_, t)| t.clone())
            };
            option
                .row
                .set_subtitle(&ticked_text(list, option.count, title));
        }
    }

    /// The choices as the controls have them.
    fn read(&self) -> RandomChoices {
        let mut random = RandomChoices::new();
        for (id, expander) in &self.generators {
            let mut choice = RandomChoice {
                enabled: expander.enables_expansion(),
                ..RandomChoice::default()
            };
            for tick in self.ticks.iter().filter(|t| t.generator == *id) {
                let list = choice.allowed.entry(tick.key.to_owned()).or_default();
                if tick.button.is_active() {
                    list.push(tick.name.to_owned());
                }
            }
            random.insert((*id).to_owned(), choice);
        }
        random
    }

    fn changed(&self) {
        let random = self.read();
        if random != self.service.config().random {
            self.show_ticked();
            self.service.set_random_choices(random);
        }
    }
}

/// The names allowed in one list; empty means all.
fn allowed<'a>(random: &'a RandomChoices, generator: &str, key: &str) -> &'a [String] {
    random
        .get(generator)
        .and_then(|c| c.allowed.get(key))
        .map_or(&[], Vec::as_slice)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ticked_names_read_as_a_list_or_all() {
        let names =
            |list: &[&str]| -> Vec<String> { list.iter().map(|s| (*s).to_owned()).collect() };
        let tc = |n: &str| title_case(n);
        assert_eq!(ticked_text(&[], 4, tc), "All");
        assert_eq!(
            ticked_text(&names(&["city", "drive"]), 4, tc),
            "City, Drive"
        );
        assert_eq!(ticked_text(&names(&["a", "b"]), 2, tc), "All");
    }
}
