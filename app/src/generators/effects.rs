//! The shared effects in the editor: a slider for each of the finishes that
//! suit a generator (`Kind::finishes`), added to its own controls. The
//! generators themselves know nothing of them.

use super::widgets::{Listeners, amount_row, title_case};
use super::{Generator, Kind};
use adw::prelude::*;
use gloaming_core::finish::{Finish, MOST};
use serde_json::Value;
use std::rc::Rc;

/// What the amounts mean, under the title of a group of effects.
pub(crate) const EFFECTS_HINT: &str = "0 is off, 1 the usual amount";

/// A generator's controls with the shared effects among them.
pub(crate) struct WithEffects {
    own: Rc<dyn Generator>,
    /// The Effects group, unless the generator has a group for them.
    group: Option<adw::PreferencesGroup>,
    sliders: Vec<(Finish, gtk::Scale)>,
    listeners: Rc<Listeners>,
}

impl WithEffects {
    pub(crate) fn new(own: Rc<dyn Generator>) -> WithEffects {
        let extras = own.extras();
        let group = extras.clone().unwrap_or_else(|| {
            adw::PreferencesGroup::builder()
                .title("Effects")
                .description(EFFECTS_HINT)
                .build()
        });
        let listeners = Rc::new(Listeners::default());
        let sliders = own
            .kind()
            .finishes
            .iter()
            .map(|&finish| {
                let (row, scale) =
                    amount_row(&title_case(finish.name()), finish.description(), MOST);
                group.add(&row);
                let weak = Rc::downgrade(&listeners);
                scale.connect_value_changed(move |_| {
                    if let Some(listeners) = weak.upgrade() {
                        listeners.emit();
                    }
                });
                (finish, scale)
            })
            .collect();
        WithEffects {
            own,
            group: extras.is_none().then_some(group),
            sliders,
            listeners,
        }
    }
}

impl Generator for WithEffects {
    fn kind(&self) -> &'static Kind {
        self.own.kind()
    }

    fn uses_seed(&self) -> bool {
        self.own.uses_seed()
    }

    fn has_draft(&self) -> bool {
        self.own.has_draft()
    }

    fn groups(&self) -> Vec<adw::PreferencesGroup> {
        let mut groups = self.own.groups();
        groups.extend(self.group.clone());
        groups
    }

    fn connect_changed(&self, f: Rc<dyn Fn()>) {
        self.own.connect_changed(f.clone());
        self.listeners.add(f);
    }

    fn settings(&self) -> Value {
        let set: Vec<(Finish, f64)> = self.sliders.iter().map(|(f, s)| (*f, s.value())).collect();
        self.kind().with_finishes(self.own.settings(), &set)
    }

    fn apply_settings(&self, settings: &Value) {
        let set = self.kind().finishes_of(settings);
        for (finish, scale) in &self.sliders {
            let amount = set.iter().find(|(f, _)| f == finish).map_or(0.0, |s| s.1);
            scale.set_value(amount);
        }
        self.own.apply_settings(settings);
    }
}
