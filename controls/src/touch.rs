//! garden project, Copyright (c) 2027 Leonid Moiseichuk under MIT License
//!
//! **A finger on a touch screen**: a tap, a hold or a swipe. The firmware reads the touch panel every few
//! milliseconds and hands over where the finger is, or that there is none.
//!
//! **A swipe acts while the finger is still on its way**, as soon as it has gone far enough, and a hold while
//! it still rests: nobody waits for what is clear already. A tap is known when the finger has left. What is
//! neither, a finger that strayed a little and left, is nothing: it may have been on its way anywhere.

use crate::gesture::Way;

/// A place on the panel, in its own points: from the left, and from the top down.
pub type Point = (i32, i32);

/// What a finger did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Touch {
    /// It touched this place and left.
    Tap(Point),
    /// It rests there.
    Hold(Point),
    /// It went that way.
    Swipe(Way),
}

/// What is a movement and what is none, in the panel's points.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Not farther than this from where it came down, a finger rests: its tip rolls a little as it presses.
    pub rest: i32,
    /// So far is a swipe.
    pub swipe: i32,
    /// So long is a hold.
    pub hold_ms: u64,
}

impl Limits {
    /// For a panel with so many points to the centimetre: fingers are as large on every panel. They rest
    /// within 2.5 mm, and swipe 7.
    pub fn of_a_finger(points_a_cm: i32) -> Limits {
        Limits { rest: points_a_cm / 4, swipe: points_a_cm * 7 / 10, hold_ms: 600 }
    }
}

/// A panel loses a finger for a reading now and then. It has left when it is away for longer than this.
const GAP_MS: u64 = 25;

/// The finger, from one reading to the next.
#[derive(Clone, Debug)]
pub struct Finger {
    limits: Limits,
    /// While it is there.
    visit: Option<Visit>,
}

/// From the moment that it came down.
#[derive(Clone, Copy, Debug)]
struct Visit {
    from: Point,
    since_ms: u64,
    seen_ms: u64,
    /// It is no tap and no hold any more.
    has_strayed: bool,
    /// What it did was told already, and all that it does until it leaves belongs to that.
    is_told: bool,
}

impl Finger {
    pub fn new(limits: Limits) -> Finger {
        Finger { limits, visit: None }
    }

    /// Hand over a reading: where the finger is, `None` while there is none.
    pub fn update(&mut self, place: Option<Point>, now_ms: u64) -> Option<Touch> {
        match place {
            Some(place) => self.is_at(place, now_ms),
            None => self.is_away(now_ms),
        }
    }

    fn is_at(&mut self, place: Point, now_ms: u64) -> Option<Touch> {
        let new = Visit { from: place, since_ms: now_ms, seen_ms: now_ms, has_strayed: false, is_told: false };
        let visit = self.visit.get_or_insert(new);
        visit.seen_ms = now_ms;
        if visit.is_told {
            return None;
        }
        let (right, down) = (place.0 - visit.from.0, place.1 - visit.from.1);
        let far = right.abs().max(down.abs());
        visit.has_strayed |= far > self.limits.rest;
        let did = match (far >= self.limits.swipe, right.abs() > down.abs()) {
            (true, true) if right > 0 => Touch::Swipe(Way::Right),
            (true, true) => Touch::Swipe(Way::Left),
            (true, false) if down > 0 => Touch::Swipe(Way::Down),
            (true, false) => Touch::Swipe(Way::Up),
            (false, _) if !visit.has_strayed && now_ms - visit.since_ms >= self.limits.hold_ms => Touch::Hold(visit.from),
            (false, _) => return None,
        };
        visit.is_told = true;
        Some(did)
    }

    fn is_away(&mut self, now_ms: u64) -> Option<Touch> {
        let visit = self.visit?;
        if now_ms - visit.seen_ms <= GAP_MS {
            return None;
        }
        self.visit = None;
        match visit.is_told || visit.has_strayed {
            true => None,
            false => Some(Touch::Tap(visit.from)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIMITS: Limits = Limits { rest: 14, swipe: 39, hold_ms: 600 };

    /// What a finger does that is at these places, a reading every 20 ms, and then leaves. Each with its time.
    fn does(places: &[Option<Point>]) -> Vec<(u64, Touch)> {
        let mut finger = Finger::new(LIMITS);
        let leaves = [None; 5];
        let readings = places.iter().chain(&leaves).enumerate();
        readings.filter_map(|(number, place)| {
            let now_ms = 1_000 + number as u64 * 20;
            finger.update(*place, now_ms).map(|touch| (now_ms - 1_000, touch))
        }).collect()
    }

    /// From one place to another in so many readings.
    fn way(from: Point, to: Point, readings: i32) -> Vec<Option<Point>> {
        let at = |part: i32| Some((from.0 + (to.0 - from.0) * part / readings, from.1 + (to.1 - from.1) * part / readings));
        (0..=readings).map(at).collect()
    }

    #[test]
    fn a_tap_is_where_the_finger_came_down() {
        assert_eq!(does(&[Some((100, 50)), Some((103, 55)), Some((106, 60))]), [(80, Touch::Tap((100, 50)))]);
        assert_eq!(does(&[Some((7, 9))]), [(40, Touch::Tap((7, 9)))], "a short one too");
    }

    #[test]
    fn a_reading_without_the_finger_is_a_gap() {
        assert_eq!(does(&[Some((5, 5)), None, Some((5, 5)), None, Some((6, 5))]), [(120, Touch::Tap((5, 5)))]);
        let (here, there) = (Some((5, 5)), Some((90, 90)));
        assert_eq!(does(&[here, here, None, None, there]), [(60, Touch::Tap((5, 5))), (120, Touch::Tap((90, 90)))], "two fast ones are two");
    }

    #[test]
    fn a_hold_is_told_while_it_rests() {
        let rests = vec![Some((30, 40)); 60];
        assert_eq!(does(&rests), [(600, Touch::Hold((30, 40)))], "once, and it is no tap afterwards");
        // It may roll a little, but no farther.
        assert_eq!(does(&way((30, 40), (44, 40), 40)), [(600, Touch::Hold((30, 40)))]);
        assert_eq!(does(&way((30, 40), (46, 40), 29)), []);
    }

    #[test]
    fn a_swipe_goes_four_ways() {
        for (to, towards) in [((200, 110), Way::Right), ((10, 90), Way::Left), ((90, 180), Way::Down), ((120, 20), Way::Up)] {
            let does = does(&way((100, 100), to, 10));
            assert_eq!(does.len(), 1, "{towards:?}: {does:?}");
            assert_eq!(does[0].1, Touch::Swipe(towards));
            assert!(does[0].0 < 200, "before the finger has arrived: {does:?}");
        }
    }

    #[test]
    fn neither_a_tap_nor_a_swipe_is_nothing() {
        assert_eq!(does(&way((100, 100), (130, 100), 5)), []);
        // Nor is one that came back.
        let mut there_and_back = way((100, 100), (130, 100), 5);
        there_and_back.extend(way((130, 100), (100, 100), 5));
        assert_eq!(does(&there_and_back), []);
    }

    #[test]
    fn a_finger_has_the_same_size_on_every_panel() {
        assert_eq!(Limits::of_a_finger(56), LIMITS, "240 points on 43.2 mm");
        assert_eq!(Limits::of_a_finger(100), Limits { rest: 25, swipe: 70, hold_ms: 600 });
    }
}
