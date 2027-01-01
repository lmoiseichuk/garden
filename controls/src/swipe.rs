//! garden project, Copyright (c) 2027 Leonid Moiseichuk under MIT License
//!
//! **A hand that passes over a gesture sensor**, as the APDS-9960 sees it: four light meters side by
//! side, called up, down, left and right, and a lamp whose light the hand throws back. All four see the
//! hand, one after the other, and the last one to see it is where it goes.
//!
//! So each side's light has its middle in time: the moment before and after which it gets half of it, or
//! nearly. What counts is how far apart the middles of two opposite sides are. The middle needs no clear
//! view of the hand's edges: it is right as well when a side is dazzled, when one sees less than the
//! others, and when one is never in the dark because the sensor's own glass throws light back.
//!
//! A first try compared only the first and the last reading, as others do. With a real sensor, whose sides
//! differ much, it told the wrong way half of the time.

/// Where a hand went: with the print of the usual small board upright.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Up,
    Down,
    Left,
    Right,
}

impl Way {
    /// The same way as somebody sees it before whom the sensor is turned clockwise by so many quarters.
    pub fn turned(self, quarters: u32) -> Way {
        const ROUND: [Way; 4] = [Way::Up, Way::Right, Way::Down, Way::Left];
        let place = ROUND.iter().position(|way| *way == self).unwrap_or(0);
        ROUND[(place + quarters as usize) % ROUND.len()]
    }
}

/// One reading: the light of the sides up, down, left and right.
pub type Light = [u8; 4];

/// Fewer readings than this are no hand, but a shadow or a fly.
const LEAST: u32 = 8;
/// What stays for so many readings is no swipe. With more, the sums below would become too large.
const LONGEST: u32 = 4_000;
/// The middles of two sides have to be so far apart, in thousandths of the time that the hand was there.
/// With a hand that goes straight down and up again they are not.
const APART: i32 = 50;

/// What is kept of the light of one side.
#[derive(Clone, Copy, Debug)]
struct Side {
    /// The least of all readings: so much it sees without a hand.
    least: u8,
    sum: u32,
    /// The same with each reading times its number.
    moment: u32,
}

impl Default for Side {
    fn default() -> Side {
        Side { least: u8::MAX, sum: 0, moment: 0 }
    }
}

/// A hand on its way: the readings go in, and when it has gone the way comes out.
#[derive(Clone, Debug, Default)]
pub struct Swipe {
    readings: u32,
    sides: [Side; 4],
}

impl Swipe {
    /// A reading of the sensor.
    pub fn add(&mut self, light: Light) {
        if self.readings == LONGEST {
            return;
        }
        for (side, light) in self.sides.iter_mut().zip(light) {
            side.least = side.least.min(light);
            side.sum += u32::from(light);
            side.moment += self.readings * u32::from(light);
        }
        self.readings += 1;
    }

    /// How many readings there are of this hand, up to the longest that it can be.
    pub fn readings(&self) -> u32 {
        self.readings
    }

    /// Whether it has been there for too long to be a swipe.
    pub fn is_too_long(&self) -> bool {
        self.readings == LONGEST
    }

    /// The hand has gone. `None` when it only came near, or went back to where it came from.
    pub fn end(&mut self) -> Option<Way> {
        // The next hand begins with nothing, whatever becomes of this one.
        let swipe = std::mem::take(self);
        if swipe.readings < LEAST || swipe.is_too_long() {
            return None;
        }
        let [up, down, left, right] = swipe.sides.map(|side| swipe.middle(&side));
        let apart = |one: Option<i32>, other: Option<i32>| Some(one? - other?);
        let (right, up) = (apart(right, left).unwrap_or(0), apart(up, down).unwrap_or(0));
        match (right.abs() >= up.abs(), right, up) {
            (true, right, _) if right >= APART => Some(Way::Right),
            (true, right, _) if right <= -APART => Some(Way::Left),
            (false, _, up) if up >= APART => Some(Way::Up),
            (false, _, up) if up <= -APART => Some(Way::Down),
            _ => None,
        }
    }

    /// When a side had half of its light, from 0 to 1000 for the whole time; `None` for one that saw
    /// nothing.
    fn middle(&self, side: &Side) -> Option<i32> {
        let (readings, least) = (u64::from(self.readings), u64::from(side.least));
        // The light that it always sees goes off both sums.
        let light = u64::from(side.sum) - least * readings;
        let moment = u64::from(side.moment) - least * (readings * (readings - 1) / 2);
        match light {
            0 => None,
            light => Some((moment * 1000 / (light * readings)) as i32),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the four sides see of a hand with its middle at this place, in centimetres from the sensor's:
    /// each looks a centimetre past it. They are as unequal as those of a real one.
    fn light(x: f32, y: f32) -> Light {
        let of = |side_x: f32, side_y: f32, most: f32, always: f32| {
            let (right, up) = (x - side_x, y - side_y);
            (most * (-(right * right + up * up) / 8.0).exp() + always) as u8
        };
        [of(0.0, 1.0, 250.0, 28.0), of(0.0, -1.0, 150.0, 0.0), of(-1.0, 0.0, 250.0, 0.0), of(1.0, 0.0, 280.0, 24.0)]
    }

    /// A hand that goes from one place to another in so many readings.
    fn passes(swipe: &mut Swipe, from: (f32, f32), to: (f32, f32), readings: i32) {
        for reading in 0..=readings {
            let part = reading as f32 / readings as f32;
            swipe.add(light(from.0 + (to.0 - from.0) * part, from.1 + (to.1 - from.1) * part));
        }
    }

    #[test]
    fn the_four_ways() {
        let mut swipe = Swipe::default();
        for (way, x, y) in [(Way::Right, 1.0, 0.0), (Way::Left, -1.0, 0.0), (Way::Up, 0.0, 1.0), (Way::Down, 0.0, -1.0)] {
            // Quick and slow, straight, aslant by up to some 35 degrees, and past the middle.
            for readings in [10, 30, 200] {
                for slant in [-0.7, -0.3, 0.0, 0.3, 0.7] {
                    for aside in [-1.0, 0.0, 1.0] {
                        let (to_x, to_y) = (x * 5.0 + y * (slant * 5.0 + aside), y * 5.0 + x * (slant * 5.0 + aside));
                        let (from_x, from_y) = (-x * 5.0 - y * (slant * 5.0 - aside), -y * 5.0 - x * (slant * 5.0 - aside));
                        passes(&mut swipe, (from_x, from_y), (to_x, to_y), readings);
                        assert_eq!(swipe.end(), Some(way), "{readings} readings, slant {slant}, {aside} aside");
                    }
                }
            }
        }
    }

    #[test]
    fn a_sensor_that_is_turned() {
        // Turned by a quarter, its upper side is on the right.
        assert_eq!([0, 1, 2, 3, 4].map(|quarters| Way::Up.turned(quarters)), [Way::Up, Way::Right, Way::Down, Way::Left, Way::Up]);
        assert_eq!([Way::Right, Way::Down, Way::Left].map(|way| way.turned(1)), [Way::Down, Way::Left, Way::Up]);
    }

    #[test]
    fn no_way() {
        let mut swipe = Swipe::default();
        assert_eq!(swipe.end(), None, "nobody was there");
        for _ in 0..50 {
            swipe.add([80, 82, 79, 81]);
        }
        assert_eq!(swipe.end(), None, "it only stood there");
        passes(&mut swipe, (-5.0, 0.0), (0.0, 0.0), 30);
        passes(&mut swipe, (0.0, 0.0), (-5.0, 0.0), 30);
        assert_eq!(swipe.end(), None, "it went back");
        passes(&mut swipe, (-5.0, 0.0), (5.0, 0.0), 5);
        assert_eq!(swipe.end(), None, "too short for a hand");
    }

    #[test]
    fn what_stays_is_no_swipe() {
        let mut swipe = Swipe::default();
        passes(&mut swipe, (-5.0, 0.0), (0.0, 0.0), 30);
        for _ in 0..2 * LONGEST {
            swipe.add([255; 4]);
        }
        assert!(swipe.is_too_long());
        passes(&mut swipe, (0.0, 0.0), (5.0, 0.0), 30);
        assert_eq!(swipe.end(), None);
        assert_eq!(swipe.readings(), 0);
    }

    #[test]
    fn one_hand_after_the_other() {
        let mut swipe = Swipe::default();
        passes(&mut swipe, (-5.0, 0.0), (5.0, 0.0), 30);
        assert_eq!(swipe.end(), Some(Way::Right));
        // Nothing of the first one is left.
        assert_eq!(swipe.end(), None);
        passes(&mut swipe, (0.0, 5.0), (0.0, -5.0), 30);
        assert_eq!(swipe.end(), Some(Way::Down));
    }
}
