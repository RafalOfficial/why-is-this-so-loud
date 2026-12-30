//! Reading one advert: the short message AirPods and Beats send about five times a second, readable by everybody.
//!
//! | Byte | Content |
//! |---|---|
//! | 0, 1 | `07`, length `19` |
//! | 2 | `01` in everyday use. Anything else: the pairing light flashes, and the rest means something different |
//! | 3, 4 | model, low byte first. It is the Bluetooth product number that Windows knows, too |
//! | 5 | where the buds are, see [`read_status`] |
//! | 6 | battery of the buds in tens, `F` = unknown. The low half belongs to the bud that is talking |
//! | 7 | low half: battery of the case. Bit 4, 5, 6: charging (the talking bud, the other one, the case) |
//! | 8 | lid: bit 3 = closed, bits 0 to 2 count openings and start again after a while |
//! | 9 | colour, with a different list for every model |
//! | 10 | what they are doing for the devices they are connected to |
//! | 11 to 26 | encrypted, see [`crate::keys`] |
//!
//! There is no "left" and "right" in it, only "the bud that is talking" and "the other one", and "the leading bud" and "the second one".
//! Mixing these up is the classic mistake. Checked against furiousMAC/continuity, CAPod, LibrePods, FleetPods, PodPC, Earlo,
//! AirPods Native and EarSwap, and against messages that both buds of one pair sent at the same time (see the tests).
use base::pods::{Doing, Shape};

/// Percent (steps of ten, rounded down) and whether it is charging.
pub type Level = (u8, bool);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bud {
    pub level: Option<Level>,
    /// `None`: this model has no sensor, or the talking bud has lost the other one.
    pub in_ear: Option<bool>,
    pub in_case: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lid {
    pub open: bool,
    pub count: u8,
}

/// The everyday message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Advert {
    pub model: u16,
    /// Which bud is talking.
    pub from_left: bool,
    /// The talking bud isn't the leading one. Every pair has exactly one leading bud, so two senders of one model that both lead
    /// are two pairs.
    pub second: bool,
    pub left: Bud,
    pub right: Bud,
    pub case: Option<Level>,
    /// Over-ear headphones and neckbands have only this one.
    pub whole: Option<Level>,
    /// Only from a bud inside the case. The others repeat an old value.
    pub lid: Option<Lid>,
    /// The lower half of the lid byte whoever says it. Good for telling pairs apart, not for the lid.
    pub lid_count: u8,
    pub colour: u8,
    pub state: u8,
    pub sealed: Option<[u8; 16]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    Status(Advert),
    /// The light flashes: somebody wants to pair them. Some of these messages carry the real address.
    Pairing { model: u16, address: Option<u64> },
    /// The case of newer models talks by itself, also when it's shut. Everything in it is encrypted.
    Case([u8; 16]),
}

/// Reads what Windows gives as manufacturer data of company 0x004C. It can hold several messages one after the other.
pub fn read(data: &[u8]) -> Option<Message> {
    let mut rest = data;
    while let [kind, len, tail @ ..] = rest {
        let body = tail.get(..*len as usize)?;
        if *kind == 0x07 {
            return match body {
                [0x01, b @ ..] if b.len() >= 8 => Some(Message::Status(read_status(b))),
                [0x06, b @ ..] => b.try_into().ok().map(Message::Case),
                [mark, b @ ..] if body.len() == 25 => Some(Message::Pairing {
                    model: u16::from_le_bytes([b[0], b[1]]),
                    address: (*mark == 0).then(|| b[2..8].iter().fold(0, |a, x| a << 8 | *x as u64)),
                }),
                _ => None,
            };
        }
        rest = &tail[*len as usize..];
    }
    None
}

/// `b` starts at the model. Bits of the place byte:
/// - 5: the left bud is talking
/// - 6: the talking bud is the second one, not the leading one
/// - 1 and 2: the leading bud is in the ear, in the case
/// - 3 and 4: the second bud is in the ear, in the case
fn read_status(b: &[u8]) -> Advert {
    let (model, place, buds, more, lid) = (u16::from_le_bytes([b[0], b[1]]), b[2], b[3], b[4], b[5]);
    let bit = |n: u8| place >> n & 1 == 1;
    let (from_left, second) = (bit(5), bit(6));
    let known = |half: u8, charging: bool| (half < 15).then_some((half.min(10) * 10, charging));
    let (talking, other) = (known(buds & 15, more & 0x10 != 0), known(buds >> 4, more & 0x20 != 0));
    let info = about(model);

    let mut a = Advert {
        model,
        from_left,
        second,
        left: Bud::default(),
        right: Bud::default(),
        case: None,
        whole: None,
        lid: None,
        lid_count: lid & 7,
        colour: b[6],
        state: b[7],
        sealed: b.get(8..24).and_then(|s| s.try_into().ok()),
    };
    // Battery: talking bud and other bud. Place: leading bud and second bud.
    let (battery_left, battery_right) = if from_left { (talking, other) } else { (other, talking) };
    let leads_left = from_left != second;
    let (left, right) = if leads_left { (1, 3) } else { (3, 1) };
    let place = |at: u8, level: Option<Level>| {
        // A bud that charges sits in the case, whatever the other bits say.
        let charging = level.is_some_and(|l| l.1);
        let in_case = bit(at + 1) || charging;
        let in_ear = match info.ears {
            EarSense::None => None,
            _ if in_case => Some(false),
            // Not heard from that bud: "not in the ear" would be a guess.
            _ if level.is_none() && !bit(at) => None,
            _ => Some(bit(at)),
        };
        Bud { level, in_ear, in_case }
    };
    if info.one_battery {
        // Usually the lower half. Some first AirPods Max put it in the upper half and 0 in the lower one.
        let (low, high) = (buds & 15, buds >> 4);
        a.whole = if low == 15 || (low == 0 && (1..15).contains(&high)) { other.filter(|_| high != 0) } else { talking };
        let worn = |l: bool, r: bool| (Bud { in_ear: Some(l), ..Bud::default() }, Bud { in_ear: Some(r), ..Bud::default() });
        (a.left, a.right) = match info.ears {
            EarSense::Buds => worn(bit(left), bit(right)),
            // Two projects read the older Max differently, so only what both agree on counts.
            EarSense::OldMax => match (bit(5), bit(1) || bit(3)) {
                (true, true) => worn(true, true),
                (false, false) => worn(false, false),
                _ => Default::default(),
            },
            EarSense::None => Default::default(),
        };
    } else {
        (a.left, a.right) = (place(left, battery_left), place(right, battery_right));
        a.case = known(more & 15, more & 0x40 != 0);
        if second || bit(2) {
            a.lid = Some(Lid { open: lid & 8 == 0, count: lid & 7 });
        }
    }
    a
}

impl Advert {
    pub fn leads_left(&self) -> bool {
        self.from_left != self.second
    }
    /// No bud is outside, as far as this message knows.
    pub fn all_in_case(&self) -> bool {
        let inside = |b: &Bud| b.in_case || (b.level.is_none() && b.in_ear != Some(true));
        (self.left.in_case || self.right.in_case) && inside(&self.left) && inside(&self.right)
    }
    /// In the case they can go on saying "playing" (EarSwap, EarLink), so that only counts with a bud in an ear.
    pub fn doing(&self) -> Doing {
        if self.state & 15 == 0 {
            return Doing::Free;
        }
        if links(self.state) == 0 {
            return Doing::Unknown;
        }
        let worn = [self.left.in_ear, self.right.in_ear];
        match self.state & 3 {
            1 if worn.contains(&Some(true)) || worn == [None, None] => Doing::Playing,
            2 | 3 if !self.all_in_case() => Doing::Call,
            _ => Doing::Idle,
        }
    }
}

/// The lower half of the state byte: 0 = no device, 4 to 7 = one, 8 to B = two, C to F = one more is joining. In each group: quiet,
/// playing, call, ringing. Measured on a Pro 3 (PodPC, issue 3) and here; calls are confirmed by nobody yet.
/// This gives 0, 1, or 2 for two or more. One that is just joining counts.
pub fn links(state: u8) -> u8 {
    match state & 15 {
        0..=3 => 0,
        4..=7 => 1,
        _ => 2,
    }
}
/// Something plays, wherever the buds are.
pub fn sounding(state: u8) -> bool {
    links(state) > 0 && state & 3 == 1
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EarSense {
    None,
    Buds,
    OldMax,
}

/// What is known about a model.
#[derive(Clone, Copy, Debug)]
pub struct About {
    pub name: Option<&'static str>,
    pub shape: Shape,
    pub one_battery: bool,
    ears: EarSense,
    /// With these only the talking bud notices reliably that it was taken out (help.magicpods.app, page "H2 chip").
    pub one_bud_reports: bool,
    /// The state byte is known to tell connections. Some Beats always say 0.
    pub tells: bool,
}

/// An unknown number is a model newer than this list: it gets a battery and a neutral picture.
pub fn about(model: u16) -> About {
    use {EarSense as E, Shape as S};
    let (name, shape, one_battery, ears, one_bud_reports) = match model {
        0x2002 => ("AirPods 1", S::Buds, false, E::Buds, false),
        0x200F => ("AirPods 2", S::Buds, false, E::Buds, false),
        0x2013 => ("AirPods 3", S::Buds, false, E::Buds, false),
        0x2019 => ("AirPods 4", S::Buds, false, E::Buds, true),
        0x201B => ("AirPods 4 (ANC)", S::Buds, false, E::Buds, true),
        0x2036 => ("AirPods 5", S::Buds, false, E::Buds, true),
        0x2030 => ("AirPods 5 (wireless case)", S::Buds, false, E::Buds, true),
        0x200E => ("AirPods Pro", S::Buds, false, E::Buds, false),
        0x2014 => ("AirPods Pro 2", S::Buds, false, E::Buds, true),
        0x2024 => ("AirPods Pro 2 (USB-C)", S::Buds, false, E::Buds, true),
        0x2027 => ("AirPods Pro 3", S::Buds, false, E::Buds, true),
        0x200A => ("AirPods Max", S::OverEar, true, E::OldMax, false),
        0x201F => ("AirPods Max (USB-C)", S::OverEar, true, E::OldMax, false),
        0x202D => ("AirPods Max 2", S::OverEar, true, E::Buds, false),
        0x2003 => ("Powerbeats3", S::Other, true, E::None, false),
        0x2005 => ("BeatsX", S::Other, true, E::None, false),
        0x2006 => ("Beats Solo3", S::OverEar, true, E::None, false),
        0x2009 => ("Beats Studio3", S::OverEar, true, E::None, false),
        0x200B => ("Powerbeats Pro", S::Other, false, E::Buds, false),
        0x200C => ("Beats Solo Pro", S::OverEar, true, E::None, false),
        0x200D => ("Powerbeats", S::Other, true, E::None, false),
        0x2010 => ("Beats Flex", S::Other, true, E::None, false),
        0x2011 => ("Beats Studio Buds", S::Other, false, E::None, false),
        0x2012 => ("Beats Fit Pro", S::Other, false, E::Buds, false),
        0x2016 => ("Beats Studio Buds +", S::Other, false, E::None, false),
        0x2017 => ("Beats Studio Pro", S::OverEar, true, E::None, false),
        0x201D => ("Powerbeats Pro 2", S::Other, false, E::Buds, false),
        0x2025 => ("Beats Solo 4", S::OverEar, true, E::None, false),
        0x2026 => ("Beats Solo Buds", S::Other, false, E::None, false),
        0x202F => ("Powerbeats Fit", S::Other, false, E::Buds, false),
        0x2038 => ("Beats 360", S::OverEar, true, E::None, false),
        _ => return About { name: None, shape: S::Other, one_battery: false, ears: E::Buds, one_bud_reports: true, tells: false },
    };
    About { name: Some(name), shape, one_battery, ears, one_bud_reports, tells: name.starts_with("AirPods") && model != 0x2002 }
}

/// "AirPods Pro 3", or a neutral name for a number nobody knew when this was written.
pub fn model_name(model: u16) -> String {
    about(model).name.map(String::from).unwrap_or(format!("Headphones (model {model:04X})"))
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn bytes(s: &str) -> Vec<u8> {
        s.split_whitespace().map(|b| u8::from_str_radix(b, 16).unwrap()).collect()
    }
    /// Many published messages come without their encrypted end.
    pub fn status(s: &str) -> Advert {
        let mut b = bytes(s);
        b.resize(27, 0xEE);
        match read(&b) {
            Some(Message::Status(a)) => a,
            other => panic!("{s}: {other:?}"),
        }
    }
    fn ears(a: &Advert) -> (Option<bool>, Option<bool>) {
        (a.left.in_ear, a.right.in_ear)
    }
    fn levels(a: &Advert) -> (Option<Level>, Option<Level>, Option<Level>) {
        (a.left.level, a.right.level, a.case)
    }
    const IN: Option<bool> = Some(true);
    const OUT: Option<bool> = Some(false);

    /// The owner's AirPods Pro 3, recorded on 29 December 2026. The encrypted end is made up.
    #[test]
    fn recorded_here() {
        let a = status("07 19 01 27 20 2B 11 8F 10 00 09");
        assert_eq!((a.model, a.from_left, a.second), (0x2027, true, false));
        assert_eq!(levels(&a), (Some((10, false)), Some((10, false)), None));
        assert_eq!((ears(&a), a.lid, a.doing(), links(a.state)), ((IN, IN), None, Doing::Playing, 2));
        // Eight minutes later the left one had less than 10 %.
        let a = status("07 19 01 27 20 2B 10 8F 10 00 09");
        assert_eq!(levels(&a), (Some((0, false)), Some((10, false)), None));
    }

    /// AirPods Pro 3, from EarSwap (MIT).
    #[test]
    fn pro_3_in_the_ears_and_out() {
        let all = [("2B A6", IN, IN), ("29 A6", OUT, IN), ("23 A6", IN, OUT)];
        for (s, l, r) in all {
            let a = status(&format!("07 19 01 27 20 {s} 8F 11 00 05"));
            assert_eq!((ears(&a), levels(&a)), ((l, r), (Some((60, false)), Some((100, false)), None)), "{s}");
        }
        // Only the left one is in use. Nothing is known about the right one.
        let a = status("07 19 01 27 20 22 F7 8F 11 00 05");
        assert_eq!((ears(&a), levels(&a)), ((IN, None), (Some((70, false)), None, None)));
    }

    /// Messages that both buds of one pair sent at the same time have to say the same. This is the test for the swapped bits.
    #[test]
    fn both_buds_of_a_pair_agree() {
        let pairs = [
            // Pro 3, both in the case, lid open (EarSwap)
            ("07 19 01 27 20 35 A6 B7 52 00 05", "07 19 01 27 20 55 6A B7 51 00 05", (60, 100, 70), (OUT, OUT)),
            // AirPods 5, right in the ear, left charging in the open case (AirPods Native)
            ("07 19 01 30 20 13 97 A2 11 00 05", "07 19 01 30 20 73 79 92 31 00 05", (90, 70, 20), (OUT, IN)),
            // AirPods 5, both in the open case (public captures of two other projects)
            ("07 19 01 36 20 15 99 F9 51 00 04", "07 19 01 36 20 75 99 F9 51 00 04", (90, 90, 90), (OUT, OUT)),
            ("07 19 01 30 20 35 AA BA 32 00 05", "07 19 01 30 20 55 AA BA 32 00 05", (100, 100, 100), (OUT, OUT)),
        ];
        for (x, y, (l, r, c), e) in pairs {
            let (a, b) = (status(x), status(y));
            for m in [&a, &b] {
                assert_eq!((m.left.level.unwrap().0, m.right.level.unwrap().0, m.case.unwrap().0), (l, r, c), "{x}");
                assert_eq!(ears(m), e, "{x}");
                assert_eq!((m.left.in_case, m.right.in_case), (true, e.1 == OUT), "{x}");
            }
            assert_eq!((a.from_left, a.second, a.leads_left()), (!b.from_left, !b.second, b.leads_left()), "one leads, and both know which: {x}");
        }
    }

    #[test]
    fn the_lid_is_only_believed_from_inside() {
        let lid = |s: &str| status(s).lid;
        let open = |count| Some(Lid { open: true, count });
        // Open, just closed, closed for a while.
        assert_eq!(lid("07 19 01 0E 20 55 AA B4 31 00 00"), open(1));
        assert_eq!(lid("07 19 01 0E 20 55 AA B4 39 00 00"), Some(Lid { open: false, count: 1 }));
        assert_eq!(lid("07 19 01 0E 20 55 AA B4 38 00 00"), Some(Lid { open: false, count: 0 }));
        // Both inside, and the talking one leads: bit 6 isn't set, bit 2 is.
        assert_eq!(lid("07 19 01 27 20 35 A6 B7 52 00 05"), open(2));
        // The case is shut with one bud in it. The bud outside would say "open".
        assert_eq!(lid("07 19 01 27 20 73 A9 98 39 00 04").map(|l| l.open), Some(false));
        assert_eq!(lid("07 19 01 27 20 13 9A A8 11 00 04"), None);
        assert_eq!(lid("07 19 01 0E 20 33 66 A6 02 00 05"), None);
    }

    /// AirPods Pro in many states, from OpenPods' issue 34, one of the oldest public lists.
    #[test]
    fn first_airpods_pro() {
        for (s, l, r) in [("2B", IN, IN), ("0B", IN, IN), ("03", OUT, IN), ("01", OUT, OUT), ("09", IN, OUT)] {
            assert_eq!(ears(&status(&format!("07 19 01 0E 20 {s} 66 8F 01 00 05"))), (l, r), "{s}");
        }
        // Left in the ear, right charging, each telling it.
        for s in ["53 66 96 53", "33 66 A6 02"] {
            let a = status(&format!("07 19 01 0E 20 {s} 00 05"));
            assert_eq!((ears(&a), levels(&a)), ((IN, OUT), (Some((60, false)), Some((60, true)), Some((60, false)))), "{s}");
        }
    }

    #[test]
    fn one_battery() {
        let whole = |s: &str| status(s).whole.map(|l| l.0);
        assert_eq!(whole("07 19 01 0A 20 62 04 80 01 0F 40"), Some(40));
        assert_eq!(whole("07 19 01 0A 20 02 05 80 04 0F 44"), Some(50));
        assert_eq!(whole("07 19 01 1F 20 2B 05 80 03 12 C5"), Some(50));
        assert_eq!(whole("07 19 01 10 20 0A F4 8F 00 01 00"), Some(40));
        assert_eq!(whole("07 19 01 0D 20 00 02 80 01 00 05"), Some(20));
        // The value in the upper half, and a zero that means nothing (AirPods Native, issue 4).
        assert_eq!(whole("07 19 01 0A 20 02 A0 00 08 00 00"), Some(100));
        assert_eq!(whole("07 19 01 0A 20 02 0F 00 08 00 00"), None);
        assert_eq!(whole("07 19 01 2D 20 21 F0 80 03 14 04"), Some(0));
        // No second bud, no case, no lid.
        let a = status("07 19 01 2D 20 2B F6 8F 03 14 05");
        assert_eq!((a.left.level, a.right.level, a.case, a.lid, a.whole), (None, None, None, None, Some((60, false))));
        // Max 2: both cups on, right off, left off, both off.
        for (s, l, r) in [("2B", IN, IN), ("23", IN, OUT), ("29", OUT, IN), ("21", OUT, OUT)] {
            assert_eq!(ears(&status(&format!("07 19 01 2D 20 {s} F6 8F 03 14 04"))), (l, r), "{s}");
        }
        assert_eq!(status("07 19 01 0A 20 02 05 80 04 0F 44").left.in_ear, None);
        assert_eq!(status("07 19 01 10 20 0A F4 8F 00 01 05").doing(), Doing::Playing);
    }

    #[test]
    fn what_they_are_doing() {
        let worn = |s: &str| status(&format!("07 19 01 27 20 2B A6 8F 11 00 {s}")).doing();
        use Doing::*;
        let all = [("00", Free), ("04", Idle), ("05", Playing), ("06", Call), ("07", Call), ("08", Idle), ("09", Playing), ("0C", Idle), ("0D", Playing), ("02", Unknown)];
        for (s, d) in all {
            assert_eq!(worn(s), d, "{s}");
        }
        // In the case "playing" is an old story. Only "nobody has them" counts there.
        assert_eq!(status("07 19 01 27 20 35 A6 B7 52 00 05").doing(), Idle);
        assert_eq!(status("07 19 01 36 20 14 99 F9 58 00 00").doing(), Free);
        // Lying on the desk.
        assert_eq!(status("07 19 01 27 20 21 A6 8F 11 00 05").doing(), Idle);
        // First Max: the upper half means something else.
        assert_eq!(status("07 19 01 0A 20 23 07 80 03 03 65").doing(), Playing);
    }

    #[test]
    fn a_missing_bud_isnt_a_flat_one() {
        // Beats Fit Pro: the right one in the case, nothing from the left one.
        let a = status("07 19 01 12 20 04 FA 92 54 11 24");
        assert_eq!((levels(&a), a.all_in_case(), a.left.in_case), ((None, Some((100, true)), Some((20, false))), true, false));
        // The buds have lost each other, but both are charging, so both are inside.
        let a = status("07 19 01 30 20 25 9A B9 53 00 00");
        assert!(a.left.in_case && a.right.in_case && a.all_in_case());
        // Worn, with a battery that isn't known.
        let a = status("07 19 01 0E 20 0B F9 8F 03 00 05");
        assert_eq!((ears(&a), a.left.level), ((IN, IN), None));
        assert!(!status("07 19 01 27 20 2B 11 8F 10 00 09").all_in_case());
    }

    #[test]
    fn other_messages() {
        // The light flashes (PodPC): model and real address in the open. Another way to say it (CAPod, issue 603).
        assert_eq!(read(&bytes("07 19 00 27 20 70 11 22 33 44 55 20 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00")), Some(Message::Pairing { model: 0x2027, address: Some(0x7011_2233_4455) }));
        assert_eq!(read(&bytes("07 19 07 19 20 35 DF DE 46 76 CE 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00")), Some(Message::Pairing { model: 0x2019, address: None }));
        // The case talks by itself.
        let mut b = bytes("07 11 06");
        b.extend([7; 16]);
        assert_eq!(read(&b), Some(Message::Case([7; 16])));
        // Something else in front.
        let mut b = bytes("10 05 01 02 03 04 05");
        b.extend(bytes("07 19 01 30 20 02 F8 8F 11 00 05"));
        b.resize(7 + 27, 0);
        assert!(matches!(read(&b), Some(Message::Status(a)) if a.model == 0x2030));
        // Cut off, empty, of another kind, or nonsense: no message, and no crash.
        for s in ["", "07", "07 19 01 27 20", "10 05 01 02 03 04 05", "07 00", "07 01 01", "07 03 01 27 20", "FF FF"] {
            assert_eq!(read(&bytes(s)), None, "{s}");
        }
        for len in 0..40 {
            for fill in [0x00, 0x07, 0x19, 0xFF] {
                let _ = read(&vec![fill; len]);
            }
        }
    }

    #[test]
    fn a_new_model_works_on_its_first_day() {
        let a = status("07 19 01 77 20 2B 98 8F 11 00 05");
        assert_eq!((levels(&a), ears(&a)), ((Some((80, false)), Some((90, false)), None), (IN, IN)));
        assert_eq!((model_name(a.model).as_str(), about(a.model).shape), ("Headphones (model 2077)", Shape::Other));
    }
}
