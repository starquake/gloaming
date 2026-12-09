//! What to do about an update of Gloaming that was installed while it
//! runs, without widgets. Without a window the new version takes over at
//! once; with one, a banner offers to restart, and closing the window also
//! restarts. Changes in the editor are never lost without asking.

/// What just happened.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// The update was noticed.
    Found,
    /// "Restart" on the banner.
    RestartClicked,
    /// The window was closed (after any "Discard Changes?").
    WindowClosed,
}

/// The application as it is at that moment.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Situation {
    /// An update is installed and the new version can still be started.
    pub pending: bool,
    /// A window is on screen.
    pub window: bool,
    /// The editor has changes that are not saved.
    pub dirty: bool,
    /// Gloaming makes the wallpaper, so it stays without a window.
    pub keeps_running: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    /// Nothing to do about the update (now).
    Nothing,
    /// Offer the restart in the window.
    ShowBanner,
    /// Ask "Discard Changes?" first; restart once they are discarded.
    AskFirst,
    /// Start the new version, with a window or in the background, and let
    /// it take over.
    Restart { window: bool },
    /// Quit as the window would without the update.
    Quit,
}

pub fn step(event: Event, now: Situation) -> Step {
    if !now.pending {
        return Step::Nothing;
    }
    match event {
        Event::Found if now.window => Step::ShowBanner,
        // Without a window and without a wallpaper to make, Gloaming is
        // about to quit: the next start is the new version anyway.
        Event::Found if now.keeps_running => Step::Restart { window: false },
        Event::Found => Step::Nothing,
        Event::RestartClicked if now.dirty => Step::AskFirst,
        Event::RestartClicked => Step::Restart { window: true },
        Event::WindowClosed if now.keeps_running => Step::Restart { window: false },
        Event::WindowClosed => Step::Quit,
    }
}

/// The arguments for the new instance after the program's name: it
/// replaces this one on the bus, and opens no window unless asked.
pub fn arguments(window: bool) -> Vec<&'static str> {
    let mut args = vec!["--gapplication-replace"];
    if !window {
        args.push("--background");
    }
    args
}

#[cfg(test)]
mod tests {
    use super::*;

    const PENDING: Situation = Situation {
        pending: true,
        window: false,
        dirty: false,
        keeps_running: true,
    };

    #[test]
    fn without_an_update_nothing_happens() {
        let none = Situation {
            pending: false,
            ..PENDING
        };
        for event in [Event::Found, Event::RestartClicked, Event::WindowClosed] {
            assert_eq!(step(event, none), Step::Nothing);
        }
    }

    #[test]
    fn without_a_window_it_restarts_at_once() {
        assert_eq!(step(Event::Found, PENDING), Step::Restart { window: false });
        let quitting = Situation {
            keeps_running: false,
            ..PENDING
        };
        assert_eq!(step(Event::Found, quitting), Step::Nothing);
    }

    #[test]
    fn with_a_window_the_banner_offers_it() {
        let open = Situation {
            window: true,
            ..PENDING
        };
        assert_eq!(step(Event::Found, open), Step::ShowBanner);
        assert_eq!(
            step(Event::RestartClicked, open),
            Step::Restart { window: true }
        );
    }

    #[test]
    fn changes_are_not_lost_without_asking() {
        let dirty = Situation {
            window: true,
            dirty: true,
            ..PENDING
        };
        assert_eq!(step(Event::RestartClicked, dirty), Step::AskFirst);
    }

    #[test]
    fn closing_the_window_restarts_in_the_background_or_quits() {
        let open = Situation {
            window: true,
            ..PENDING
        };
        assert_eq!(
            step(Event::WindowClosed, open),
            Step::Restart { window: false }
        );
        let quitting = Situation {
            keeps_running: false,
            ..open
        };
        assert_eq!(step(Event::WindowClosed, quitting), Step::Quit);
    }

    #[test]
    fn the_new_instance_replaces_this_one() {
        assert_eq!(arguments(true), ["--gapplication-replace"]);
        assert_eq!(arguments(false), ["--gapplication-replace", "--background"]);
    }
}
