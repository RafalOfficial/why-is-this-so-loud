//! Text through DirectWrite, drawn once into a mask and kept as long as it's used. Geologica comes with the app; letters it
//! doesn't have (Chinese, Arabic and so on, in the names of programs) come from Windows' own fonts.
use crate::canvas::Mask;
use std::{
    cell::RefCell,
    collections::HashMap,
    rc::Rc,
};
use windows::{
    Win32::{Foundation::*, Graphics::DirectWrite::*},
    core::*,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Weight {
    Normal,
    Medium,
    Bold,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Align {
    Left,
    Center,
    Right,
}
/// How a text looks. Sizes are in units of 1/96 inch and grow with the scale of the screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    pub size: f32,
    pub weight: Weight,
    pub align: Align,
    /// 0 = as many as needed. The last one ends in "…".
    pub lines: u32,
    /// Digits of the same width, for numbers that change.
    pub digits: bool,
    /// Distance of lines, as a multiple of the size. 0 = as the font says.
    pub leading: f32,
}
impl Style {
    pub const fn new(size: f32) -> Style {
        Style { size, weight: Weight::Normal, align: Align::Left, lines: 0, digits: false, leading: 1.4 }
    }
    pub const fn medium(mut self) -> Style {
        self.weight = Weight::Medium;
        self
    }
    pub const fn bold(mut self) -> Style {
        self.weight = Weight::Bold;
        self
    }
    pub const fn center(mut self) -> Style {
        self.align = Align::Center;
        self
    }
    pub const fn right(mut self) -> Style {
        self.align = Align::Right;
        self
    }
    pub const fn one_line(mut self) -> Style {
        self.lines = 1;
        self
    }
    pub const fn lines(mut self, n: u32) -> Style {
        self.lines = n;
        self
    }
    pub const fn digits(mut self) -> Style {
        self.digits = true;
        self
    }
}

/// A text that is ready to be drawn.
#[derive(Debug, Default)]
pub struct Ready {
    pub mask: Mask,
    /// Where the mask begins, seen from the upper left corner of the box.
    pub dx: i32,
    pub dy: i32,
    /// Size of the text in real pixels.
    pub w: i32,
    pub h: i32,
    pub lines: u32,
    /// The text didn't fit and ends in "…".
    pub cut: bool,
}

#[derive(PartialEq, Eq, Hash)]
struct Key {
    text: Rc<str>,
    size: u32,
    weight: Weight,
    align: Align,
    lines: u32,
    digits: bool,
    leading: u32,
    width: i32,
}

struct Fonts {
    f: IDWriteFactory5,
    set: IDWriteFontCollection1,
    kept: HashMap<Key, (Rc<Ready>, u32)>,
    round: u32,
    /// Kept so that the fonts in memory stay registered.
    _loader: IDWriteInMemoryFontFileLoader,
}

thread_local!(static FONTS: RefCell<Option<Fonts>> = const { RefCell::new(None) });

static FILES: [&[u8]; 3] = [
    include_bytes!("../../../assets/fonts/Geologica-Regular.ttf"),
    include_bytes!("../../../assets/fonts/Geologica-Medium.ttf"),
    include_bytes!("../../../assets/fonts/Geologica-SemiBold.ttf"),
];

impl Fonts {
    fn new() -> Result<Fonts> {
        unsafe {
            let f: IDWriteFactory5 = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let loader = f.CreateInMemoryFontFileLoader()?;
            f.RegisterFontFileLoader(&loader)?;
            let b: IDWriteFontSetBuilder1 = f.CreateFontSetBuilder()?.cast()?;
            for d in FILES {
                b.AddFontFile(&loader.CreateInMemoryFontFileReference(&f, d.as_ptr() as *const _, d.len() as u32, None)?)?;
            }
            let set = f.CreateFontCollectionFromFontSet(&b.CreateFontSet()?)?;
            Ok(Fonts { f, set, kept: HashMap::new(), round: 0, _loader: loader })
        }
    }

    fn make(&self, text: &str, st: &Style, scale: f32, width: i32) -> Result<Ready> {
        unsafe {
            let em = st.size * scale;
            let w = match st.weight {
                Weight::Normal => DWRITE_FONT_WEIGHT_NORMAL,
                Weight::Medium => DWRITE_FONT_WEIGHT_MEDIUM,
                Weight::Bold => DWRITE_FONT_WEIGHT_SEMI_BOLD,
            };
            let fmt = self.f.CreateTextFormat(w!("Geologica"), &self.set, w, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, em, w!("en-us"))?;
            fmt.SetTextAlignment(match st.align {
                Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            })?;
            let line = (em * st.leading).round();
            if st.leading > 0.0 {
                fmt.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, line, (line * 0.5 + em * 0.355).round())?;
            }
            let free = width <= 0;
            fmt.SetWordWrapping(if free || st.lines == 1 { DWRITE_WORD_WRAPPING_NO_WRAP } else { DWRITE_WORD_WRAPPING_WRAP })?;
            let t: Vec<u16> = text.encode_utf16().collect();
            let l = self.f.CreateTextLayout(&t, &fmt, if free { 100_000.0 } else { width as f32 }, 100_000.0)?;
            if st.digits {
                let y = self.f.CreateTypography()?;
                for (tag, on) in [(DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES, 1), (DWRITE_FONT_FEATURE_TAG_KERNING, 1)] {
                    y.AddFontFeature(DWRITE_FONT_FEATURE { nameTag: tag, parameter: on })?;
                }
                l.SetTypography(&y, DWRITE_TEXT_RANGE { startPosition: 0, length: t.len() as u32 })?;
            }
            let mut n = 0u32;
            let _ = l.GetLineMetrics(None, &mut n);
            let mut cut = false;
            if st.lines > 0 && !free {
                let mut m = DWRITE_TEXT_METRICS::default();
                l.GetMetrics(&mut m)?;
                cut = n > st.lines || m.width > width as f32 + 0.5;
                let sign = self.f.CreateEllipsisTrimmingSign(&fmt)?;
                l.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 }, &sign)?;
                if n > st.lines {
                    l.SetMaxHeight(line * st.lines as f32 + 0.5)?;
                    n = st.lines;
                }
            }
            let mut m = DWRITE_TEXT_METRICS::default();
            l.GetMetrics(&mut m)?;
            let run = Rc::new(RefCell::new(Vec::<(RECT, Vec<u8>)>::new()));
            let r: IDWriteTextRenderer = Pen { f: self.f.clone(), out: run.clone() }.into();
            if free {
                // Aligned text needs a real width.
                l.SetMaxWidth(m.width.ceil().max(1.0))?;
            }
            l.Draw(None, &r, 0.0, 0.0)?;
            drop(r);
            let runs = run.take();
            let mut b = RECT { left: i32::MAX, top: i32::MAX, right: i32::MIN, bottom: i32::MIN };
            for (r, _) in &runs {
                b = RECT { left: b.left.min(r.left), top: b.top.min(r.top), right: b.right.max(r.right), bottom: b.bottom.max(r.bottom) };
            }
            let height = if st.leading > 0.0 { line as i32 * n.max(1) as i32 } else { m.height.ceil() as i32 };
            let mut out = Ready { w: m.width.ceil() as i32, h: height, lines: n.max(1), cut, ..Default::default() };
            if b.left < b.right && b.top < b.bottom {
                let (bw, bh) = (b.right - b.left, b.bottom - b.top);
                let mut a = vec![0u8; (bw * bh) as usize];
                for (r, v) in &runs {
                    let rw = (r.right - r.left) as usize;
                    for (j, row) in v.chunks_exact(rw.max(1)).enumerate() {
                        let i = ((r.top - b.top) as usize + j) * bw as usize + (r.left - b.left) as usize;
                        for (d, s) in a[i..i + rw].iter_mut().zip(row) {
                            *d = (*d).max(*s);
                        }
                    }
                }
                (out.dx, out.dy, out.mask) = (b.left, b.top, Mask { w: bw, h: bh, a });
            }
            Ok(out)
        }
    }
}

/// Makes a text ready, or finds it from before. `width` in real pixels, 0 = as wide as it gets.
pub fn ready(text: &str, st: &Style, scale: f32, width: i32) -> Rc<Ready> {
    FONTS.with_borrow_mut(|o| {
        if o.is_none() {
            match Fonts::new() {
                Ok(f) => *o = Some(f),
                Err(e) => {
                    base::say!("text", "no fonts: {e}");
                    return Rc::default();
                }
            }
        }
        let f = o.as_mut().unwrap();
        let key = Key {
            text: text.into(),
            size: (st.size * scale * 64.0) as u32,
            weight: st.weight,
            align: st.align,
            lines: st.lines,
            digits: st.digits,
            leading: (st.leading * 100.0) as u32,
            width,
        };
        let round = f.round;
        if let Some((r, used)) = f.kept.get_mut(&key) {
            *used = round;
            return r.clone();
        }
        let r = Rc::new(f.make(text, st, scale, width).unwrap_or_else(|e| {
            base::say!("text", "a text could not be drawn: {e}");
            Ready::default()
        }));
        f.kept.insert(key, (r.clone(), round));
        r
    })
}

/// After every picture: forgets texts that weren't used for a while.
pub fn tidy() {
    FONTS.with_borrow_mut(|o| {
        if let Some(f) = o {
            f.round = f.round.wrapping_add(1);
            if f.round % 64 == 0 {
                let r = f.round;
                f.kept.retain(|_, (_, used)| r.wrapping_sub(*used) < 128);
            }
        }
    });
}

/// When no window is open any more: the pictures of texts go, the fonts stay, because loading them takes longer than
/// opening a window may take.
pub fn forget() {
    FONTS.with_borrow_mut(|o| {
        if let Some(f) = o {
            f.kept = HashMap::new();
        }
    });
}
/// Loads the fonts ahead of time, so that the first window opens as quickly as every other one.
pub fn warm() {
    for (size, weight) in [(15.0, Weight::Normal), (14.0, Weight::Medium), (17.0, Weight::Bold)] {
        ready("Aą1", &Style { weight, ..Style::new(size).lines(1) }, 1.0, 500);
    }
}

#[implement(IDWriteTextRenderer)]
struct Pen {
    f: IDWriteFactory5,
    out: Rc<RefCell<Vec<(RECT, Vec<u8>)>>>,
}
impl IDWritePixelSnapping_Impl for Pen_Impl {
    fn IsPixelSnappingDisabled(&self, _: *const core::ffi::c_void) -> Result<BOOL> {
        Ok(false.into())
    }
    fn GetCurrentTransform(&self, _: *const core::ffi::c_void, t: *mut DWRITE_MATRIX) -> Result<()> {
        unsafe { *t = DWRITE_MATRIX { m11: 1.0, m22: 1.0, ..Default::default() } };
        Ok(())
    }
    fn GetPixelsPerDip(&self, _: *const core::ffi::c_void) -> Result<f32> {
        Ok(1.0)
    }
}
impl IDWriteTextRenderer_Impl for Pen_Impl {
    fn DrawGlyphRun(&self, _: *const core::ffi::c_void, x: f32, y: f32, _: DWRITE_MEASURING_MODE, run: *const DWRITE_GLYPH_RUN, _: *const DWRITE_GLYPH_RUN_DESCRIPTION, _: Ref<IUnknown>) -> Result<()> {
        unsafe {
            let a = self.f.cast::<IDWriteFactory3>()?.CreateGlyphRunAnalysis(run, None, DWRITE_RENDERING_MODE1_NATURAL_SYMMETRIC, DWRITE_MEASURING_MODE_NATURAL, DWRITE_GRID_FIT_MODE_DEFAULT, DWRITE_TEXT_ANTIALIAS_MODE_GRAYSCALE, x, y.round())?;
            let r = a.GetAlphaTextureBounds(DWRITE_TEXTURE_ALIASED_1x1)?;
            let n = ((r.right - r.left).max(0) * (r.bottom - r.top).max(0)) as usize;
            if n > 0 {
                let mut v = vec![0u8; n];
                a.CreateAlphaTexture(DWRITE_TEXTURE_ALIASED_1x1, &r, &mut v)?;
                self.out.borrow_mut().push((r, v));
            }
        }
        Ok(())
    }
    fn DrawUnderline(&self, _: *const core::ffi::c_void, _: f32, _: f32, _: *const DWRITE_UNDERLINE, _: Ref<IUnknown>) -> Result<()> {
        Ok(())
    }
    fn DrawStrikethrough(&self, _: *const core::ffi::c_void, _: f32, _: f32, _: *const DWRITE_STRIKETHROUGH, _: Ref<IUnknown>) -> Result<()> {
        Ok(())
    }
    fn DrawInlineObject(&self, c: *const core::ffi::c_void, x: f32, y: f32, o: Ref<IDWriteInlineObject>, side: BOOL, rtl: BOOL, e: Ref<IUnknown>) -> Result<()> {
        // The "…" at the end of a text that is too long.
        let me: InterfaceRef<IDWriteTextRenderer> = self.as_interface_ref();
        unsafe { o.ok()?.Draw((!c.is_null()).then_some(c), &*me, x, y, side.as_bool(), rtl.as_bool(), e.as_ref()) }
    }
}
