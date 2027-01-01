//! garden project, Copyright (c) 2026, 2027 Leonid Moiseichuk under MIT License
//!
//! **Buttons, knobs with two contacts, a hand over a gesture sensor** ([`gesture`]) **and a finger on a
//! touch screen** ([`touch`]). What the pins did becomes what the hand did: a short press, a long one, a
//! step to the right. The firmware reads the pins every few milliseconds and hands over what it found;
//! nothing here knows any hardware.
//!
//! Grown in lab_thermometer, moved here for plane_radar.

pub mod gesture;
pub mod touch;

/// A contact has to stay the same this long to count: they bounce for a few milliseconds.
const STEADY_MS: u64 = 15;

/// What a button did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    /// Let go before the button's time for a long one.
    Short,
    /// Held for that time. Told at once, while the finger is still down.
    Long,
}

/// One button.
#[derive(Clone, Debug)]
pub struct Button {
    /// A press of this length is a long one.
    long_ms: u64,
    /// The settled state, `true` for pressed.
    pressed: bool,
    /// The last raw state, and since when it is that.
    raw: bool,
    raw_since_ms: u64,
    pressed_since_ms: u64,
    /// The long press was told already: letting go says no more.
    told: bool,
}

impl Button {
    /// Let go. A press of `long_ms` will be a long one: 700 for a second meaning of the same button,
    /// a few thousand for something that nobody should do by chance.
    pub fn new(long_ms: u64) -> Button {
        Button { long_ms, pressed: false, raw: false, raw_since_ms: 0, pressed_since_ms: 0, told: false }
    }

    /// Whether it is held down now, bounces left out.
    pub fn is_pressed(&self) -> bool {
        self.pressed
    }

    /// Hand over the contact's state now, `true` for closed.
    pub fn update(&mut self, closed: bool, now_ms: u64) -> Option<Press> {
        if closed != self.raw {
            self.raw = closed;
            self.raw_since_ms = now_ms;
        }
        let steady = now_ms - self.raw_since_ms >= STEADY_MS;
        if steady && self.raw != self.pressed {
            self.pressed = self.raw;
            match self.pressed {
                true => {
                    self.pressed_since_ms = now_ms;
                    self.told = false;
                }
                false if !self.told => return Some(Press::Short),
                false => {}
            }
        }
        if self.pressed && !self.told && now_ms - self.pressed_since_ms >= self.long_ms {
            self.told = true;
            return Some(Press::Long);
        }
        None
    }
}

/// The knob. Turning it closes and opens its two contacts one after the other; which one goes first
/// is the direction.
#[derive(Clone, Debug)]
pub struct Knob {
    /// The two contacts as two bits, A the higher one; both open, 3, at rest.
    state: u8,
    /// Changes in one direction since the last step.
    moved: i32,
    /// How many changes the knob makes from one click to the next: 4, or 2 for one that rests with
    /// both contacts closed at every other click.
    changes_a_click: i32,
}

/// What each change of the two contacts means, by the old state times 4 plus the new one: a step
/// one way, the other way, or nothing -- the same state, or both contacts at once, which only a
/// bounce or a missed change can be.
const CHANGES: [i32; 16] = [0, -1, 1, 0, 1, 0, 0, -1, -1, 0, 0, 1, 0, 1, -1, 0];

impl Knob {
    pub fn new(changes_a_click: i32) -> Knob {
        Knob { state: 3, moved: 0, changes_a_click: changes_a_click.max(1) }
    }

    /// Hand over both contacts, `true` for closed. A click to the right is 1, to the left -1.
    ///
    /// Bounces need no waiting here: a contact that bounces goes forth and back, one change up and
    /// one down, and adds up to nothing.
    pub fn update(&mut self, a_closed: bool, b_closed: bool) -> i32 {
        // Open is 1 and closed 0, as the pins read.
        let state = u8::from(!a_closed) << 1 | u8::from(!b_closed);
        self.moved += CHANGES[usize::from(self.state << 2 | state)];
        self.state = state;
        // A click ends where the knob rests, with both contacts the same.
        let at_rest = state == 3 || (self.changes_a_click == 2 && state == 0);
        if !at_rest {
            return 0;
        }
        // Three of four changes are enough: one missed at a fast turn does not lose the click.
        let enough = self.changes_a_click - self.changes_a_click / 4;
        let step = match self.moved {
            moved if moved >= enough => 1,
            moved if moved <= -enough => -1,
            _ => 0,
        };
        self.moved = 0;
        step
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Feed a button a list of (time, closed) and collect what it says.
    fn presses(moments: &[(u64, bool)]) -> Vec<(u64, Press)> {
        let mut button = Button::new(700);
        let mut said = Vec::new();
        let last = moments[moments.len() - 1].0;
        for now_ms in 0..=last {
            // The state of the last moment at or before now.
            let closed = moments.iter().rev().find(|moment| moment.0 <= now_ms).map(|moment| moment.1);
            if let Some(press) = button.update(closed.unwrap_or(false), now_ms) {
                said.push((now_ms, press));
            }
        }
        said
    }

    #[test]
    fn a_short_press_with_bounces() {
        let moments = [(10, true), (12, false), (13, true), (16, false), (17, true), (200, false), (203, true), (205, false), (400, false)];
        assert_eq!(presses(&moments), [(220, Press::Short)]);
    }

    #[test]
    fn a_long_press_is_told_once_and_while_held() {
        assert_eq!(presses(&[(10, true), (2000, false), (2100, false)]), [(725, Press::Long)]);
    }

    #[test]
    fn a_glitch_is_nothing() {
        assert_eq!(presses(&[(10, true), (20, false), (500, false)]), []);
    }

    /// One click to the right: A closes first, then B, then A opens, then B.
    const RIGHT: [(bool, bool); 4] = [(true, false), (true, true), (false, true), (false, false)];

    #[test]
    fn a_click_each_way() {
        let mut knob = Knob::new(4);
        let right: i32 = RIGHT.iter().map(|(a, b)| knob.update(*a, *b)).sum();
        // The same with the two contacts exchanged is a click to the left.
        let left: i32 = RIGHT.iter().map(|(a, b)| knob.update(*b, *a)).sum();
        assert_eq!((right, left), (-left, -right));
        assert_eq!(right.abs(), 1);
    }

    #[test]
    fn bounces_and_a_turn_back_are_no_click() {
        let mut knob = Knob::new(4);
        let steps = [(true, false), (false, false), (true, false), (true, true), (true, false), (false, false)];
        let sum: i32 = steps.iter().map(|(a, b)| knob.update(*a, *b)).sum();
        assert_eq!(sum, 0);
    }

    #[test]
    fn a_missed_change_does_not_lose_the_click() {
        let mut knob = Knob::new(4);
        // The first change was not seen: both contacts are found closed.
        knob.update(true, true);
        knob.update(false, true);
        knob.update(false, false);
        // Two changes of four are not enough ...
        let mut knob_seen = Knob::new(4);
        knob_seen.update(true, false);
        knob_seen.update(true, true);
        // ... three are: the last two came as one.
        let step = knob_seen.update(false, true) + knob_seen.update(false, false);
        assert_eq!(step.abs(), 1);
    }

    #[test]
    fn a_knob_with_two_changes_a_click() {
        let mut knob = Knob::new(2);
        let steps: Vec<i32> = RIGHT.iter().map(|(a, b)| knob.update(*a, *b)).collect();
        assert_eq!(steps.iter().map(|step| step.abs()).sum::<i32>(), 2, "{steps:?}");
    }
}
