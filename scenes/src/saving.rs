//! What saving the editor's scene does, without widgets: whether there is
//! anything to save, whether to ask first, and which name a new wallpaper
//! gets. One of your own wallpapers is never replaced without asking.

/// Where the scene in the editor came from, which decides where it is
/// saved.
#[derive(Clone, Debug, PartialEq)]
pub enum Origin {
    /// "New": saved as a new wallpaper.
    New,
    /// "Edit" on a built-in favourite, by name: saved as a new wallpaper,
    /// a copy.
    Copy(String),
    /// "Edit" on one of your own, by name: saved over it or as a new one,
    /// as you choose.
    Own(String),
}

impl Origin {
    /// The name of your own wallpaper being edited.
    pub fn own(&self) -> Option<&str> {
        match self {
            Origin::Own(name) => Some(name),
            Origin::New | Origin::Copy(_) => None,
        }
    }
}

/// What "Use as Wallpaper" and "Save to Gallery" do first.
#[derive(Clone, Debug, PartialEq)]
pub enum Plan {
    /// One of your own, unchanged: there is nothing to save.
    Keep(String),
    /// New, or a built-in one's copy: saved as a new wallpaper.
    SaveNew,
    /// One of your own, changed: ask whether to replace it or save the
    /// changes as a new one.
    Ask(String),
}

/// What saving does for a wallpaper opened from `origin`, `changed` or not.
pub fn plan(origin: &Origin, changed: bool) -> Plan {
    match origin {
        Origin::Own(name) if changed => Plan::Ask(name.clone()),
        Origin::Own(name) => Plan::Keep(name.clone()),
        Origin::New | Origin::Copy(_) => Plan::SaveNew,
    }
}

/// The answer to "Save Changes?" (Cancel saves nothing).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Answer {
    /// Overwrite your own wallpaper with the changes.
    Replace,
    /// Keep it, and save the changes under a new name.
    SaveAsNew,
}

/// The name your own wallpaper `name` is saved under for `answer`. After
/// the save, the editor's origin is `Origin::Own` of that name.
/// `old_label` is the label of the scene as it was opened or last saved,
/// `new_label` of the scene now (see [`copy_name`]).
pub fn target(
    answer: Answer,
    taken: &[&str],
    name: &str,
    old_label: &str,
    new_label: &str,
) -> String {
    match answer {
        Answer::Replace => name.to_owned(),
        Answer::SaveAsNew => copy_name(taken, name, old_label, new_label),
    }
}

/// `base`, or `base 2`, `base 3`… when one of `taken` already has that name.
pub fn free_name(taken: &[&str], base: &str) -> String {
    let is_taken = |name: &str| taken.contains(&name);
    if !is_taken(base) {
        return base.to_owned();
    }
    let mut n = 2;
    loop {
        let name = format!("{base} {n}");
        if !is_taken(&name) {
            return name;
        }
        n += 1;
    }
}

/// `name` without a number that [`free_name`] put after it: "Drive 7 2"
/// is a copy of "Drive 7" when that is taken, is the scene's label, or
/// ends in a number itself. A number that belongs to the name, such as the
/// seed in "Synthwave City 7" or the 101 in "Room 101", stays.
fn stem<'a>(taken: &[&str], name: &'a str, label: &str) -> Option<&'a str> {
    let (base, number) = name.rsplit_once(' ')?;
    let numbered = number.parse::<u32>().is_ok_and(|n| n >= 2) && !number.starts_with('0');
    let base_numbered = base.ends_with(|c: char| c.is_ascii_digit());
    (numbered && !base.is_empty() && (taken.contains(&base) || base == label || base_numbered))
        .then_some(base)
}

/// The name for a new wallpaper made from your own `name`, changed or not.
/// A name made from the scene ("Synthwave City 7", or "… 2") follows the
/// scene: the label it has now, numbered when taken. Any other name gets
/// the next free number after its stem: "Evening 2", then "Evening 3";
/// "Drive 7 2" gives "Drive 7 3", never "Drive 7 2 2".
pub fn copy_name(taken: &[&str], name: &str, old_label: &str, new_label: &str) -> String {
    match stem(taken, name, old_label) {
        Some(base) if base == old_label => free_name(taken, new_label),
        Some(base) => {
            let mut n = 2;
            loop {
                let name = format!("{base} {n}");
                if !taken.contains(&name.as_str()) {
                    return name;
                }
                n += 1;
            }
        }
        None if name == old_label => free_name(taken, new_label),
        None => free_name(taken, name),
    }
}

/// The name "Duplicate" gives a tile's copy: a built-in favourite's is named
/// after its scene, as an edited one would be; your own gets the next
/// number.
pub fn duplicate_name(taken: &[&str], name: &str, own: bool, label: &str) -> String {
    if own {
        copy_name(taken, name, label, label)
    } else {
        free_name(taken, label)
    }
}

/// The text of "Discard Changes?".
pub fn discard_body(origin: &Origin) -> String {
    match origin {
        Origin::New => "This wallpaper has not been saved.".to_owned(),
        Origin::Copy(name) | Origin::Own(name) => {
            format!("Your changes to “{name}” will be lost.")
        }
    }
}

/// The text of "Save Changes?".
pub fn save_changes_body(name: &str) -> String {
    format!("“{name}” was changed. Save the changes as a new wallpaper, or replace the original?")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_changed_own_wallpaper_asks() {
        let own = Origin::Own("Evening".into());
        assert_eq!(plan(&own, true), Plan::Ask("Evening".into()));
        assert_eq!(plan(&own, false), Plan::Keep("Evening".into()));
        for origin in [Origin::New, Origin::Copy("City 7".into())] {
            assert_eq!(plan(&origin, true), Plan::SaveNew);
            assert_eq!(plan(&origin, false), Plan::SaveNew);
        }
    }

    #[test]
    fn replace_keeps_the_name_and_save_as_new_finds_one() {
        let taken = ["Evening"];
        let label = "Synthwave City 7";
        assert_eq!(
            target(Answer::Replace, &taken, "Evening", label, label),
            "Evening"
        );
        assert_eq!(
            target(Answer::SaveAsNew, &taken, "Evening", label, label),
            "Evening 2"
        );
    }

    #[test]
    fn copies_of_copies_count_on() {
        let taken = ["Drive 7", "Drive 7 2"];
        let label = "Synthwave Drive 7";
        assert_eq!(copy_name(&taken, "Drive 7", label, label), "Drive 7 3");
        assert_eq!(copy_name(&taken, "Drive 7 2", label, label), "Drive 7 3");
        // Also with the original gone.
        assert_eq!(
            copy_name(&["Drive 7 2"], "Drive 7 2", label, label),
            "Drive 7 3"
        );
    }

    #[test]
    fn a_number_that_belongs_to_the_name_stays() {
        let taken = ["Synthwave City 7"];
        let label = "Synthwave City 7";
        assert_eq!(
            copy_name(&taken, "Synthwave City 7", label, label),
            "Synthwave City 7 2"
        );
        // "Room 101" is not a copy of "Room".
        assert_eq!(
            copy_name(&["Room 101"], "Room 101", label, label),
            "Room 101 2"
        );
        assert_eq!(
            copy_name(&["Take 02"], "Take 02", label, label),
            "Take 02 2"
        );
    }

    #[test]
    fn a_name_made_from_the_scene_follows_the_scene() {
        let taken = ["Synthwave City 7", "Synthwave City 7 2"];
        let (old, new) = ("Synthwave City 7", "Synthwave City 8");
        assert_eq!(
            copy_name(&taken, "Synthwave City 7", old, new),
            "Synthwave City 8"
        );
        assert_eq!(
            copy_name(&taken, "Synthwave City 7 2", old, new),
            "Synthwave City 8"
        );
        let same = "Synthwave City 7";
        assert_eq!(
            copy_name(&taken, "Synthwave City 7 2", same, same),
            "Synthwave City 7 3"
        );
        // A name of your own keeps its name when the scene changes.
        assert_eq!(copy_name(&["Evening"], "Evening", old, new), "Evening 2");
    }

    #[test]
    fn duplicates() {
        let label = "Synthwave City 7";
        assert_eq!(
            duplicate_name(&[], "City 7", false, label),
            "Synthwave City 7"
        );
        assert_eq!(
            duplicate_name(&["Synthwave City 7"], "City 7", false, label),
            "Synthwave City 7 2"
        );
        assert_eq!(
            duplicate_name(&["Evening", "Evening 2"], "Evening", true, label),
            "Evening 3"
        );
    }

    #[test]
    fn texts() {
        assert_eq!(
            discard_body(&Origin::New),
            "This wallpaper has not been saved."
        );
        assert_eq!(
            discard_body(&Origin::Own("Evening".into())),
            "Your changes to “Evening” will be lost."
        );
        assert_eq!(
            save_changes_body("Evening"),
            "“Evening” was changed. Save the changes as a new wallpaper, or replace the original?"
        );
    }
}
