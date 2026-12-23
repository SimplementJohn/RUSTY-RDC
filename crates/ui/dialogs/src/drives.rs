//! Which drives are ticked, between the list of a dialog and the [`Drives`] of a file.

use rdpfile::Drives;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tick {
    None,
    Some,
    All,
}

pub struct DriveChoice {
    /// Letter, label, ticked.
    pub present: Vec<(char, String, bool)>,
    /// Drives plugged in later.
    pub later: bool,
    /// Chosen before, not plugged in now: kept as they are.
    absent: Vec<char>,
}

impl DriveChoice {
    pub fn new(current: &Drives, present: Vec<(char, String)>) -> Self {
        let absent = current
            .letters
            .iter()
            .copied()
            .filter(|letter| !present.iter().any(|(other, _)| other.eq_ignore_ascii_case(letter)))
            .collect();
        let chosen = |letter: char| current.letters.iter().any(|other| other.eq_ignore_ascii_case(&letter));
        Self {
            present: present
                .into_iter()
                .map(|(letter, label)| (letter, label, current.all || chosen(letter)))
                .collect(),
            later: current.all || current.dynamic,
            absent,
        }
    }

    pub fn tick(&self) -> Tick {
        let any = self.later || self.present.iter().any(|drive| drive.2);
        let all = self.later && self.present.iter().all(|drive| drive.2);
        match (any, all) {
            (_, true) => Tick::All,
            (true, false) => Tick::Some,
            (false, false) => Tick::None,
        }
    }

    /// The box of the whole group.
    pub fn set_all(&mut self, ticked: bool) {
        self.later = ticked;
        for drive in &mut self.present {
            drive.2 = ticked;
        }
        if !ticked {
            self.absent.clear();
        }
    }

    pub fn into_drives(self) -> Drives {
        if self.tick() == Tick::All {
            return Drives {
                all: true,
                ..Drives::default()
            };
        }
        let ticked = self.present.iter().filter(|drive| drive.2).map(|drive| drive.0);
        let mut letters: Vec<char> = ticked.chain(self.absent).collect();
        letters.sort_unstable();
        Drives {
            all: false,
            dynamic: self.later,
            letters,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn choice(current: &Drives) -> DriveChoice {
        DriveChoice::new(current, vec![('C', "Windows".into()), ('D', String::new())])
    }

    fn letters(letters: &str) -> Drives {
        Drives {
            letters: letters.chars().collect(),
            ..Drives::default()
        }
    }

    #[test]
    fn nothing_changes_without_a_click() {
        let all = Drives {
            all: true,
            ..Drives::default()
        };
        let dynamic = Drives {
            dynamic: true,
            ..letters("C")
        };
        for current in [Drives::default(), all, dynamic, letters("C"), letters("CD")] {
            assert_eq!(choice(&current).into_drives(), current);
        }
    }

    #[test]
    fn group_box_follows_its_drives() {
        assert_eq!(choice(&Drives::default()).tick(), Tick::None);
        let mut choice = choice(&letters("cd"));
        // Drives plugged in later are still missing.
        assert_eq!(choice.tick(), Tick::Some);
        choice.later = true;
        assert_eq!(choice.tick(), Tick::All);
        assert!(choice.into_drives().all);
    }

    #[test]
    fn unticking_one_drive_of_all_keeps_the_others() {
        let mut choice = choice(&Drives {
            all: true,
            ..Drives::default()
        });
        choice.present[0].2 = false;
        assert_eq!(
            choice.into_drives(),
            Drives {
                all: false,
                dynamic: true,
                letters: vec!['D']
            }
        );
    }

    #[test]
    fn an_absent_drive_stays_until_the_group_is_unticked() {
        let mut kept = choice(&letters("CX"));
        kept.present[0].2 = false;
        assert_eq!(kept.into_drives(), letters("X"));
        let mut cleared = choice(&letters("CX"));
        cleared.set_all(false);
        assert_eq!(cleared.into_drives(), Drives::default());
    }
}
