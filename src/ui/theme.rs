use egui::{Color32, Context, FontData, FontDefinitions, FontFamily, FontId, Stroke};
use std::path::PathBuf;

#[derive(Clone, Copy)]
pub struct Theme {
    pub bg: Color32,
    pub rail: Color32,
    pub panel: Color32,
    pub surface: Color32,
    pub line: Color32,
    pub fg: Color32,
    pub secondary: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub blue: Color32,
    pub purple: Color32,
    pub green: Color32,
    pub amber: Color32,
    pub danger: Color32,
}

impl Theme {
    pub fn new(dark: bool) -> Self {
        let color = |day: u32, night: u32| {
            let [_, r, g, b] = if dark { night } else { day }.to_be_bytes();
            Color32::from_rgb(r, g, b)
        };
        Self {
            bg: color(0xf4f6fa, 0x0e1117),
            rail: color(0xffffff, 0x12161e),
            panel: color(0xffffff, 0x171c25),
            surface: color(0xf5f7fa, 0x1e2430),
            line: color(0xdde2ea, 0x2a313d),
            fg: color(0x182130, 0xf1f4fa),
            secondary: color(0x465369, 0xc0c8d5),
            muted: color(0x607088, 0x95a1b5),
            accent: color(0xc74c13, 0xff884e),
            blue: color(0x266bd5, 0x69a8ff),
            purple: color(0x8651d6, 0xb699ff),
            green: color(0x008667, 0x52d6ac),
            amber: color(0xc17008, 0xffb65c),
            danger: color(0xbe303b, 0xff8185),
        }
    }

    pub fn border(self) -> Stroke {
        Stroke::new(1.0, self.line)
    }
}

pub fn install_fonts(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    let mut strong = Vec::new();
    if let Some(windows) = std::env::var_os("WINDIR") {
        let dir = PathBuf::from(windows).join("Fonts");
        for file in ["seguisb.ttf", "msyhbd.ttc"] {
            if let Ok(bytes) = std::fs::read(dir.join(file)) {
                fonts
                    .font_data
                    .insert(file.into(), FontData::from_owned(bytes).into());
                strong.push(file.into());
            }
        }
        if let Ok(bytes) = std::fs::read(dir.join("segoeui.ttf")) {
            fonts
                .font_data
                .insert("segoe".into(), FontData::from_owned(bytes).into());
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .insert(0, "segoe".into());
        }
    }
    strong.extend(fonts.families[&FontFamily::Proportional].iter().cloned());
    fonts
        .families
        .insert(FontFamily::Name("strong".into()), strong);
    // 图标使用单独的字体族，避免与系统字体的私用区字符冲突。
    fonts.font_data.insert(
        "icons".into(),
        FontData::from_static(egui_phosphor::bytes::regular::FONT).into(),
    );
    fonts
        .families
        .insert(FontFamily::Name("icons".into()), vec!["icons".into()]);
    ctx.set_fonts(fonts);
}

pub fn strong(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("strong".into()))
}
