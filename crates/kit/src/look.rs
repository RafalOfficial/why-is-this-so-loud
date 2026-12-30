//! The colours: day and night in the desert.
use crate::canvas::Rgb;

#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub night: bool,
    /// The panel itself, a softer box on it, and a box under the mouse.
    pub pan: Rgb,
    pub air: Rgb,
    pub lift: Rgb,
    /// Text, and text that may be overlooked.
    pub ink: Rgb,
    pub soft: Rgb,
    /// Fillings: batteries, the part of a slider that counts.
    pub acc: Rgb,
    /// Too loud, low battery.
    pub hot: Rgb,
    pub good: Rgb,
    /// The one important button.
    pub btn: Rgb,
    pub btn_ink: Rgb,
    /// The dark strip under the scene.
    pub strip: Rgb,
    pub strip_ink: Rgb,
    pub strip_soft: Rgb,
    /// Knobs, buds, paper.
    pub white: Rgb,
    pub white_shade: Rgb,
    /// Lines and outlines.
    pub line: Rgb,
}

pub static DAY: Look = Look {
    night: false,
    pan: Rgb(0xFFD9C2),
    air: Rgb(0xFCC6AD),
    lift: Rgb(0xF5AE99),
    ink: Rgb(0x43263F),
    soft: Rgb(0x744353),
    acc: Rgb(0x43263F),
    hot: Rgb(0xB92F22),
    good: Rgb(0x2F7A54),
    btn: Rgb(0x43263F),
    btn_ink: Rgb(0xFFF3EA),
    strip: Rgb(0x7C4353),
    strip_ink: Rgb(0xFFE9DA),
    strip_soft: Rgb(0xF5CFC3),
    white: Rgb(0xFFFFFF),
    white_shade: Rgb(0xECC9C4),
    line: Rgb(0xE79C89),
};

pub static NIGHT: Look = Look {
    night: true,
    pan: Rgb(0x241B38),
    air: Rgb(0x32274C),
    lift: Rgb(0x44365F),
    ink: Rgb(0xFFE9DA),
    soft: Rgb(0xC3AECD),
    acc: Rgb(0xF2A25C),
    hot: Rgb(0xFF8A72),
    good: Rgb(0x7BD0A2),
    btn: Rgb(0xF2A25C),
    btn_ink: Rgb(0x2A1526),
    strip: Rgb(0x1A1229),
    strip_ink: Rgb(0xFFE9DA),
    strip_soft: Rgb(0xC3AECD),
    white: Rgb(0xFFF3EA),
    white_shade: Rgb(0xC9B4CE),
    line: Rgb(0x54436F),
};

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_text_is_easy_to_read() {
        for l in [&DAY, &NIGHT] {
            for (name, a, b, least) in [
                ("ink on pan", l.ink, l.pan, 7.0),
                ("ink on air", l.ink, l.air, 7.0),
                ("soft on pan", l.soft, l.pan, 4.5),
                ("soft on air", l.soft, l.air, 4.5),
                ("hot on pan", l.hot, l.pan, 4.5),
                ("button", l.btn_ink, l.btn, 4.5),
                ("strip", l.strip_ink, l.strip, 4.5),
                ("strip soft", l.strip_soft, l.strip, 4.5),
                ("good on pan", l.good, l.pan, 3.0),
            ] {
                assert!(a.contrast(b) >= least, "night {}: {name} is {:.1}", l.night, a.contrast(b));
            }
        }
    }
}
