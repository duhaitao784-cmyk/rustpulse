//! RustPulse 的品牌标志和页面图标。图形来自 assets/icons 下的 SVG。
use super::{pages::Page, theme::Theme};
use egui::emath::GuiRounding;
use egui::{
    Color32, Painter, Pos2, Rect, TextureFilter, TextureHandle, TextureId, TextureOptions, pos2,
    vec2,
};

const SYMBOLS: &[u8] = include_bytes!("../../assets/icons/symbols.png");
const COLUMNS: usize = 10;

pub(super) enum Symbol {
    Logo,
    Page(Page),
    History,
    Device,
}

impl Symbol {
    // 与 tools/render-icons.cjs 中的图稿顺序一致，不依赖页面排列。
    fn column(self) -> usize {
        match self {
            Self::Logo => 0,
            Self::Page(Page::Processes) => 1,
            Self::Page(Page::Performance) => 2,
            Self::Page(Page::System) => 3,
            Self::Page(Page::Network) => 4,
            Self::Page(Page::Alerts) => 5,
            Self::Page(Page::Lifecycle) => 6,
            Self::Page(Page::Daily) => 7,
            Self::History => 8,
            Self::Device => 9,
        }
    }

    pub fn draw(self, p: &Painter, center: Pos2, side: f32, t: Theme) {
        self.paint(p, center, side, t.symbol, t.brand);
    }

    pub fn paint(self, p: &Painter, center: Pos2, side: f32, ink: Color32, sample: Color32) {
        let atlas = texture(p, "rustpulse-symbols", SYMBOLS);
        let rect = sprite_rect(p, center, side);
        let x = self.column() as f32 / COLUMNS as f32;
        let width = 1.0 / COLUMNS as f32;
        for (y, color) in [(0.0, ink), (0.5, sample)] {
            let uv = Rect::from_min_size(pos2(x, y), vec2(width, 0.5));
            p.image(atlas, rect, uv, color);
        }
    }
}

/// 应用身份使用和窗口相同的带底图标，避免把真实进程和资源曲线混淆。
pub(super) fn application(p: &Painter, center: Pos2, side: f32) {
    let id = texture(p, "rustpulse-app", crate::ICON);
    let rect = sprite_rect(p, center, side);
    p.image(
        id,
        rect,
        Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
        Color32::WHITE,
    );
}

// 让小图标的边缘落在实际像素上，缩放后仍保持正方形。
fn sprite_rect(p: &Painter, center: Pos2, side: f32) -> Rect {
    let scale = p.pixels_per_point();
    let size = vec2(side, side).round_to_pixels(scale);
    Rect::from_min_size((center - 0.5 * size).round_to_pixels(scale), size)
}

fn texture(p: &Painter, name: &'static str, png: &[u8]) -> TextureId {
    let key = egui::Id::unique(name);
    let ctx = p.ctx();
    if let Some(texture) = ctx.data(|data| data.get_temp::<TextureHandle>(key)) {
        return texture.id();
    }
    let icon = eframe::icon_data::from_png_bytes(png).expect("内嵌图标应为有效 PNG");
    let image = egui::ColorImage::from_rgba_unmultiplied(
        [icon.width as usize, icon.height as usize],
        &icon.rgba,
    );
    let options = TextureOptions::LINEAR.with_mipmap_mode(Some(TextureFilter::Nearest));
    let texture = ctx.load_texture(name, image, options);
    let id = texture.id();
    ctx.data_mut(|data| data.insert_temp(key, texture));
    id
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::icon_data::from_png_bytes;

    #[test]
    fn each_symbol_has_its_own_ink_and_sample_layers() {
        let mut columns = [Symbol::Logo, Symbol::History, Symbol::Device]
            .into_iter()
            .chain(Page::ALL.map(Symbol::Page))
            .map(Symbol::column)
            .collect::<Vec<_>>();
        columns.sort_unstable();
        assert!(columns.into_iter().eq(0..COLUMNS));

        let atlas = from_png_bytes(SYMBOLS).unwrap();
        let side = atlas.height as usize / 2;
        assert_eq!(atlas.width as usize, COLUMNS * side);
        let mut layers = [[false; COLUMNS]; 2];
        for (i, pixel) in atlas.rgba.as_chunks::<4>().0.iter().enumerate() {
            if pixel[3] > 128 {
                let x = i % atlas.width as usize;
                let y = i / atlas.width as usize;
                layers[y / side][x / side] = true;
            }
        }
        assert_eq!(layers, [[true; COLUMNS]; 2]);
    }

    #[test]
    fn windows_icon_keeps_the_sample_point_at_every_size_and_matches_the_window() {
        let ico = include_bytes!("../../assets/icons/rustpulse.ico");
        let sizes = [16, 20, 24, 28, 32, 40, 48, 64, 96, 128, 256];
        assert_eq!(&ico[..4], &[0, 0, 1, 0]);
        assert_eq!(u16::from_le_bytes([ico[4], ico[5]]) as usize, sizes.len());
        for (size, entry) in sizes
            .into_iter()
            .zip(ico[6..6 + 16 * sizes.len()].as_chunks::<16>().0)
        {
            // ICO 用零表示 256 像素。
            assert_eq!(entry[..2], [size as u8; 2]);
            let len = u32::from_le_bytes(entry[8..12].try_into().unwrap()) as usize;
            let offset = u32::from_le_bytes(entry[12..16].try_into().unwrap()) as usize;
            let png = &ico[offset..offset + len];
            let icon = from_png_bytes(png).unwrap();
            assert_eq!((icon.width, icon.height), (size, size));
            assert_eq!(icon.rgba[3], 0);
            assert!(
                icon.rgba
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|p| p[0] > 220 && p[1] < 170 && p[3] > 200),
                "{size} 像素下未找到橙色采样点"
            );
            if size == 256 {
                assert!(png == crate::ICON);
            }
        }
    }
}
