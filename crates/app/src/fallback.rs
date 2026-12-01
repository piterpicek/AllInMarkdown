//! Font sistem untuk huruf yang tidak dimiliki font pilihan, disejajarkan garis dasarnya.
use eframe::egui::{FontFamily, FontProvider};
use egui_system_font_provider::SystemFontProvider;
use std::sync::{Arc, RwLock};

/// Ascent font utama: (bacaan/UI, editor).
pub type Main = Arc<RwLock<(f32, f32)>>;

pub struct Aligned {
    inner: SystemFontProvider,
    main: Main,
}
impl Aligned {
    pub fn new(main: Main) -> Aligned {
        Aligned { inner: SystemFontProvider::new(), main }
    }
}
impl FontProvider for Aligned {
    fn fonts_for_family(&self, family: &FontFamily) -> Vec<eframe::epaint::text::FontInsert> {
        self.inner.fonts_for_family(family)
    }
    fn font_for(&self, r: &eframe::epaint::text::FallbackRequest<'_>) -> Option<eframe::epaint::text::FontInsert> {
        let mut f = self.inner.font_for(r)?;
        let mono = matches!(r.family, FontFamily::Monospace) || matches!(r.family, FontFamily::Name(n) if n.as_ref() == "mb");
        let m = self.main.read().map(|m| if mono { m.1 } else { m.0 }).unwrap_or(0.0);
        if let (Some(a), true) = (crate::fonts::ascent_at(f.data.font.as_ref().as_ref(), f.data.index), m > 0.0) {
            f.data.tweak.y_offset_factor = m - a;
            f.name = format!("{}:{}", f.name, if mono { "m" } else { "p" });
        }
        Some(f)
    }
}
