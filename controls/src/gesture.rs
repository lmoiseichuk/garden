//! garden project, Copyright (c) 2027 Leonid Moiseichuk under MIT License
//!
//! **A hand over a gesture sensor**, as the APDS-9960 sees it: four light meters side by side, called up,
//! down, left and right, and a lamp whose light the hand throws back.
//!
//! **A swipe** passes one side first and the opposite one last. Each side's light has its middle in time:
//! the moment before and after which it gets half of it, or nearly. What counts is how far apart the middles
//! of two opposite sides are. That needs no clear view of the hand's edges: it is right as well when a side is
//! dazzled, when one sees less than the others, and when one is never in the dark because the sensor's own
//! glass throws light back. To compare the first and the last reading, as others do, was tried first: with a
//! real sensor, whose sides differ much, it found the right way for none of twelve swipes.
//!
//! **A push** comes near and goes back: all sides have their middles at the same time. **A hold** stays.

/// What a hand did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gesture {
    Swipe(Way),
    /// It came near and went back to where it came from.
    Push,
    /// It stays. Told once, while it is still there.
    Hold,
}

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
/// The middles of two sides have to be so far apart, in thousandths of the time that the hand was there. In
/// the recorded swipes of one hand they were 79 to 196 apart, and in its pushes up to 40.
const APART: i32 = 50;
/// A push ends so near that one side at least has as much light as this.
const NEAR: u8 = 200;

/// What is kept of the light of one side.
#[derive(Clone, Copy, Debug)]
struct Side {
    /// The least of all readings, so much it sees without a hand, and the most.
    least: u8,
    most: u8,
    sum: u32,
    /// The same with each reading times its number.
    moment: u32,
}

impl Default for Side {
    fn default() -> Side {
        Side { least: u8::MAX, most: 0, sum: 0, moment: 0 }
    }
}

/// A hand that is there, from its first reading to its last.
#[derive(Clone, Debug)]
pub struct Hand {
    /// With so many readings it is held.
    hold: u32,
    readings: u32,
    sides: [Side; 4],
}

impl Hand {
    /// `hold`: how many readings make a hold. A hand that pushes is there for about a second.
    pub fn new(hold: u32) -> Hand {
        // With more the sums would not fit into their 32 bits.
        Hand { hold: hold.clamp(LEAST, 4_000), readings: 0, sides: Default::default() }
    }

    /// A reading of the sensor.
    pub fn add(&mut self, light: Light) -> Option<Gesture> {
        // All that comes after a hold belongs to it.
        if self.readings == self.hold {
            return None;
        }
        for (side, light) in self.sides.iter_mut().zip(light) {
            side.least = side.least.min(light);
            side.most = side.most.max(light);
            side.sum += u32::from(light);
            side.moment += self.readings * u32::from(light);
        }
        self.readings += 1;
        match self.readings == self.hold {
            true => Some(Gesture::Hold),
            false => None,
        }
    }

    /// The hand has gone. `None` when it did nothing, or is told already.
    pub fn gone(&mut self) -> Option<Gesture> {
        // The next hand begins with nothing, whatever becomes of this one.
        let hand = std::mem::replace(self, Hand::new(self.hold));
        if hand.readings < LEAST || hand.readings == hand.hold {
            return None;
        }
        let [up, down, left, right] = hand.sides.map(|side| hand.middle(&side));
        let apart = |one: Option<i32>, other: Option<i32>| Some(one? - other?);
        let (right, up) = (apart(right, left).unwrap_or(0), apart(up, down).unwrap_or(0));
        match (right.abs() >= up.abs(), right, up) {
            (true, right, _) if right >= APART => Some(Gesture::Swipe(Way::Right)),
            (true, right, _) if right <= -APART => Some(Gesture::Swipe(Way::Left)),
            (false, _, up) if up >= APART => Some(Gesture::Swipe(Way::Up)),
            (false, _, up) if up <= -APART => Some(Gesture::Swipe(Way::Down)),
            _ if hand.sides.iter().any(|side| side.most >= NEAR) => Some(Gesture::Push),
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

    const HOLD: u32 = 240;

    // Recorded with an APDS-9960 under a real hand, every second reading of each; of the push every fourth.
    const RIGHTWARDS: [Light; 26] = [
        [84, 0, 36, 40], [92, 0, 45, 45], [108, 0, 58, 50], [134, 4, 76, 62], [157, 12, 101, 78], [191, 20, 125, 99],
        [232, 32, 155, 130], [255, 50, 190, 163], [255, 74, 232, 205], [255, 98, 255, 255], [255, 128, 255, 255],
        [255, 158, 255, 255], [255, 188, 255, 255], [255, 219, 255, 255], [255, 248, 255, 255], [255, 255, 255, 255],
        [255, 255, 255, 255], [255, 255, 255, 255], [255, 255, 255, 255], [255, 255, 255, 255], [255, 255, 255, 255],
        [255, 255, 255, 255], [255, 255, 255, 255], [165, 180, 185, 246], [74, 84, 83, 125], [34, 12, 13, 48],
    ];
    const LEFTWARDS: [Light; 20] = [
        [47, 37, 55, 86], [101, 108, 137, 184], [211, 205, 244, 255], [255, 255, 255, 255], [255, 255, 255, 255],
        [255, 255, 255, 255], [255, 255, 255, 255], [255, 255, 255, 255], [255, 255, 255, 255], [255, 255, 255, 255],
        [255, 216, 255, 255], [255, 171, 255, 255], [255, 119, 255, 255], [255, 80, 239, 175], [255, 46, 177, 110],
        [188, 19, 126, 67], [132, 0, 78, 43], [91, 0, 46, 34], [65, 0, 16, 24], [45, 0, 2, 20],
    ];
    const UPWARDS: [Light; 19] = [
        [81, 15, 67, 36], [125, 48, 119, 66], [180, 81, 178, 111], [241, 117, 241, 170], [255, 158, 255, 230],
        [255, 179, 255, 255], [255, 199, 255, 255], [255, 208, 255, 255], [255, 213, 255, 255], [255, 205, 255, 255],
        [255, 184, 220, 255], [255, 158, 176, 255], [227, 127, 136, 255], [179, 91, 89, 223], [134, 60, 46, 174],
        [101, 36, 12, 130], [74, 12, 0, 96], [53, 4, 0, 71], [42, 0, 0, 46],
    ];
    const DOWNWARDS: [Light; 25] = [
        [59, 7, 0, 74], [62, 10, 0, 83], [68, 14, 5, 90], [73, 18, 9, 98], [82, 24, 11, 106], [93, 31, 19, 122],
        [108, 35, 30, 138], [124, 43, 41, 157], [143, 57, 57, 181], [167, 67, 76, 211], [201, 83, 97, 239],
        [237, 106, 125, 255], [255, 125, 157, 255], [255, 150, 191, 255], [255, 171, 226, 255], [255, 188, 255, 255],
        [255, 205, 255, 255], [255, 209, 255, 255], [255, 206, 255, 255], [255, 191, 255, 255], [255, 162, 255, 232],
        [251, 121, 227, 144], [169, 79, 146, 73], [90, 30, 67, 30], [39, 0, 4, 23],
    ];
    const PUSHED: [Light; 30] = [
        [63, 13, 36, 47], [94, 32, 70, 74], [139, 58, 116, 102], [195, 89, 176, 147], [255, 144, 255, 232],
        [255, 237, 255, 255], [255, 255, 255, 255], [255, 255, 255, 255], [255, 255, 255, 255], [255, 255, 255, 255],
        [255, 255, 255, 255], [255, 255, 255, 255], [255, 255, 255, 255], [255, 255, 255, 255], [255, 255, 255, 255],
        [255, 255, 255, 255], [255, 255, 255, 255], [255, 255, 255, 255], [255, 255, 255, 255], [255, 255, 255, 255],
        [255, 255, 255, 255], [255, 255, 255, 255], [255, 255, 255, 255], [255, 255, 255, 255], [255, 255, 255, 255],
        [255, 255, 255, 255], [255, 255, 255, 255], [255, 255, 255, 255], [255, 159, 252, 255], [192, 93, 157, 166],
    ];

    fn of(readings: &[Light]) -> Option<Gesture> {
        let mut hand = Hand::new(HOLD);
        assert!(readings.iter().all(|light| hand.add(*light).is_none()));
        hand.gone()
    }

    #[test]
    fn a_real_hand() {
        // The sensor lay turned by 270 degrees before the one whose hand this was.
        for (recorded, way) in [(&RIGHTWARDS[..], Way::Right), (&LEFTWARDS, Way::Left), (&UPWARDS, Way::Up), (&DOWNWARDS, Way::Down)] {
            let Some(Gesture::Swipe(seen)) = of(recorded) else {
                panic!("{way:?} is no swipe");
            };
            assert_eq!(seen.turned(3), way);
        }
        assert_eq!(of(&PUSHED), Some(Gesture::Push));
    }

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
    fn passes(hand: &mut Hand, from: (f32, f32), to: (f32, f32), readings: i32) {
        for reading in 0..=readings {
            let part = reading as f32 / readings as f32;
            hand.add(light(from.0 + (to.0 - from.0) * part, from.1 + (to.1 - from.1) * part));
        }
    }

    #[test]
    fn the_four_ways() {
        let mut hand = Hand::new(HOLD);
        for (way, x, y) in [(Way::Right, 1.0, 0.0), (Way::Left, -1.0, 0.0), (Way::Up, 0.0, 1.0), (Way::Down, 0.0, -1.0)] {
            // Quick and slow, straight, aslant by up to some 35 degrees, and past the middle.
            for readings in [10, 30, 200] {
                for slant in [-0.7, -0.3, 0.0, 0.3, 0.7] {
                    for aside in [-1.0, 0.0, 1.0] {
                        let (to_x, to_y) = (x * 5.0 + y * (slant * 5.0 + aside), y * 5.0 + x * (slant * 5.0 + aside));
                        let (from_x, from_y) = (-x * 5.0 - y * (slant * 5.0 - aside), -y * 5.0 - x * (slant * 5.0 - aside));
                        passes(&mut hand, (from_x, from_y), (to_x, to_y), readings);
                        assert_eq!(hand.gone(), Some(Gesture::Swipe(way)), "{readings} readings, slant {slant}, {aside} aside");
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
    fn a_push_comes_near() {
        let mut hand = Hand::new(HOLD);
        for (nearest, gesture) in [(255, Some(Gesture::Push)), (NEAR, Some(Gesture::Push)), (NEAR - 1, None)] {
            let up_and_down = (0..=40).chain((0..40).rev());
            for step in up_and_down {
                hand.add([(i32::from(nearest) * step / 40) as u8; 4]);
            }
            assert_eq!(hand.gone(), gesture, "{nearest}");
        }
    }

    #[test]
    fn a_hold_is_told_once_and_at_once() {
        let mut hand = Hand::new(HOLD);
        passes(&mut hand, (-5.0, 0.0), (0.0, 0.0), 30);
        let told: Vec<u32> = (32..1_000).filter(|_| hand.add([255; 4]) == Some(Gesture::Hold)).collect();
        assert_eq!(told, [HOLD], "with this reading, and with no other one");
        passes(&mut hand, (0.0, 0.0), (5.0, 0.0), 30);
        assert_eq!(hand.gone(), None, "it is no swipe as well");
        passes(&mut hand, (-5.0, 0.0), (5.0, 0.0), 30);
        assert_eq!(hand.gone(), Some(Gesture::Swipe(Way::Right)), "and the next one is another hand");
    }

    #[test]
    fn no_gesture() {
        let mut hand = Hand::new(HOLD);
        assert_eq!(hand.gone(), None, "nobody was there");
        passes(&mut hand, (-5.0, 0.0), (5.0, 0.0), 5);
        assert_eq!(hand.gone(), None, "too short for a hand");
        for _ in 0..50 {
            hand.add([80, 82, 79, 81]);
        }
        assert_eq!(hand.gone(), None, "too far away for a push");
    }
}
