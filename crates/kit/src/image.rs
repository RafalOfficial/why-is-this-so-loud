//! Pictures in files, through Windows' own decoder: writing screenshots and the fox's week, reading the person's own picture.
use std::path::Path;
use windows::{
    Win32::{
        Foundation::GENERIC_READ,
        Graphics::Imaging::*,
        System::Com::*,
    },
    core::*,
};

/// Premultiplied BGRA.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Image {
    pub w: i32,
    pub h: i32,
    pub px: Vec<u32>,
}

fn factory() -> Result<IWICImagingFactory> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
    }
}

pub fn write_png(p: &Path, w: i32, h: i32, px: &[u32]) -> Result<()> {
    unsafe {
        let f = factory()?;
        let s = f.CreateStream()?;
        s.InitializeFromFilename(&HSTRING::from(p), 0x4000_0000)?; // GENERIC_WRITE
        let e = f.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        e.Initialize(&s, WICBitmapEncoderNoCache)?;
        let mut o = None;
        let mut fr = None;
        e.CreateNewFrame(&mut fr, &mut o)?;
        let fr = fr.ok_or(Error::empty())?;
        fr.Initialize(o.as_ref())?;
        fr.SetSize(w as u32, h as u32)?;
        let mut fmt = GUID_WICPixelFormat32bppBGRA;
        fr.SetPixelFormat(&mut fmt)?;
        // PNG wants colours that aren't premultiplied.
        let straight: Vec<u8> = px[..(w * h) as usize]
            .iter()
            .flat_map(|p| {
                let a = p >> 24;
                let f = |c: u32| if a == 0 { 0 } else { ((c & 255) * 255 / a).min(255) as u8 };
                [f(*p), f(p >> 8), f(p >> 16), a as u8]
            })
            .collect();
        fr.WritePixels(h as u32, w as u32 * 4, &straight)?;
        fr.Commit()?;
        e.Commit()
    }
}

/// Reads any picture Windows knows, at most `most` pixels wide and high.
pub fn read(p: &Path, most: u32) -> Result<Image> {
    unsafe {
        let f = factory()?;
        let d = f.CreateDecoderFromFilename(&HSTRING::from(p), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?;
        let fr = d.GetFrame(0)?;
        let (mut w, mut h) = (0, 0);
        fr.GetSize(&mut w, &mut h)?;
        if w == 0 || h == 0 {
            return Err(Error::empty());
        }
        let k = (most as f32 / w.max(h) as f32).min(1.0);
        let (nw, nh) = (((w as f32 * k) as u32).max(1), ((h as f32 * k) as u32).max(1));
        let c = f.CreateFormatConverter()?;
        c.Initialize(&fr, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        let s = f.CreateBitmapScaler()?;
        s.Initialize(&c, nw, nh, WICBitmapInterpolationModeFant)?;
        let mut b = vec![0u8; (nw * nh * 4) as usize];
        s.CopyPixels(std::ptr::null(), nw * 4, &mut b)?;
        Ok(Image { w: nw as i32, h: nh as i32, px: b.as_chunks::<4>().0.iter().map(|c| u32::from_le_bytes(*c)).collect() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_picture_comes_back_as_it_was_written() {
        let p = std::env::temp_dir().join(format!("wl-image-{}.png", std::process::id()));
        let px = vec![0xFFFF_8000, 0x8040_2010, 0, 0xFF00_00FF];
        write_png(&p, 2, 2, &px).unwrap();
        let i = read(&p, 100).unwrap();
        std::fs::remove_file(&p).unwrap();
        assert_eq!((i.w, i.h, i.px[0], i.px[2], i.px[3]), (2, 2, px[0], 0, px[3]));
        assert!(i.px[1] >> 24 == 0x80);
    }
}
