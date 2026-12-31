use egui::{Color32, Context, FontData, FontDefinitions, FontFamily, FontId, Stroke};
use fontique::{SourceCache, SourceId, SourceInfo, SourceKind};
use std::path::PathBuf;

#[derive(Clone, Copy)]
pub struct Theme {
    pub bg: Color32,
    pub rail: Color32,
    pub panel: Color32,
    pub surface: Color32,
    pub line: Color32,
    pub selected: Color32,
    pub nav: Color32,
    pub fg: Color32,
    pub secondary: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub symbol: Color32,
    pub brand: Color32,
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
            bg: color(0xf8f8f4, 0x000000),
            rail: color(0xf0efe9, 0x141414),
            panel: color(0xffffff, 0x0a0a0a),
            surface: color(0xf5f6f3, 0x181818),
            line: color(0xe0e3dc, 0x2a2a2a),
            selected: color(0xe3e6df, 0x222222),
            nav: color(0xdcebe7, 0x102522),
            fg: color(0x202b2b, 0xeeeeee),
            secondary: color(0x435050, 0xcccccc),
            muted: color(0x5e6765, 0xa3a3a3),
            accent: color(0xa74326, 0xff9e77),
            symbol: color(0x104547, 0xb5e2d8),
            brand: color(0xdf6038, 0xff9164),
            blue: color(0x306491, 0x8cc6f0),
            purple: color(0x695399, 0xc1affb),
            green: color(0x146b54, 0x7cd4b0),
            amber: color(0x935508, 0xf3bf71),
            danger: color(0xb02e30, 0xff958b),
        }
    }

    pub fn border(self) -> Stroke {
        Stroke::new(1.0, self.line)
    }

    pub fn divider(self) -> Stroke {
        Stroke::new(1.0, self.line.gamma_multiply(0.65))
    }

    /// 同时指定标题栏底色和文字颜色，避免启动时系统深色底配上浅色主题的黑字。
    #[cfg(windows)]
    pub fn apply_title_bar(self, window: &winit::window::Window) {
        use winit::platform::windows::{Color, WindowExtWindows};
        let rgb = |c: Color32| Color::from_rgb(c.r(), c.g(), c.b());
        window.set_title_background_color(Some(rgb(self.bg)));
        window.set_title_text_color(rgb(self.fg));
    }
}

pub fn install(ctx: &Context, preference: egui::ThemePreference) {
    ctx.options_mut(|options| {
        options.theme_preference = preference;
        options.fallback_theme = egui::Theme::Light;
    });
    install_fonts(ctx);
    // 原生控件、选择区和悬浮提示也使用页面的配色。
    for mode in [egui::Theme::Light, egui::Theme::Dark] {
        let t = Theme::new(mode == egui::Theme::Dark);
        ctx.style_mut_of(mode, |style| {
            let v = &mut style.visuals;
            v.panel_fill = t.bg;
            v.window_fill = t.panel;
            v.window_stroke = t.border();
            v.faint_bg_color = t.surface;
            v.extreme_bg_color = t.rail;
            v.weak_text_color = Some(t.muted);
            v.hyperlink_color = t.accent;
            v.selection.bg_fill = t.brand.gamma_multiply(0.28);
            v.selection.stroke = Stroke::new(1.0, t.accent);
            v.text_cursor.stroke.color = t.accent;
            v.warn_fg_color = t.amber;
            v.error_fg_color = t.danger;
            v.menu_corner_radius = 10.into();
            v.popup_shadow = egui::epaint::Shadow {
                offset: [0, 5],
                blur: 18,
                spread: 1,
                color: Color32::from_black_alpha(if v.dark_mode { 68 } else { 24 }),
            };
            let widgets = &mut v.widgets;
            for (widget, fill, ink) in [
                (&mut widgets.noninteractive, t.panel, t.fg),
                (&mut widgets.inactive, t.surface, t.secondary),
                (&mut widgets.hovered, t.selected, t.fg),
                (&mut widgets.active, t.selected, t.accent),
                (&mut widgets.open, t.surface, t.fg),
            ] {
                widget.bg_fill = fill;
                widget.weak_bg_fill = fill;
                widget.bg_stroke = t.border();
                widget.fg_stroke.color = ink;
                widget.corner_radius = 8.into();
            }
        });
    }
}

fn install_fonts(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    let mut strong = Vec::new();
    let mut serif = Vec::new();
    if let Some(windows) = std::env::var_os("WINDIR") {
        let dir = PathBuf::from(windows).join("Fonts");
        // 借用系统字体映射，避免为几个标题把整套汉字字形复制到堆上。
        let mut cache = SourceCache::default();
        let mut load = |file: &str| {
            let path = SourceKind::Path(dir.join(file).into());
            let data = cache.get(&SourceInfo::new(SourceId::new(), path))?;
            let mut font = FontData::from_blob(data.into_raw_parts().0, 0);
            if file == "NotoSerifSC-VF.ttf" {
                font.tweak.coords.push(b"wght", 620.0);
            }
            fonts.font_data.insert(file.into(), font.into());
            Some(file.to_owned())
        };
        strong.extend(
            ["seguisb.ttf", "msyhbd.ttc"]
                .into_iter()
                .filter_map(&mut load),
        );
        serif.extend(load("georgiab.ttf"));
        serif.extend(load("NotoSerifSC-VF.ttf").or_else(|| load("simsun.ttc")));
        for (family, file) in [
            (FontFamily::Proportional, "msyh.ttc"),
            (FontFamily::Proportional, "segoeui.ttf"),
            (FontFamily::Monospace, "CascadiaMono.ttf"),
        ] {
            if let Some(name) = load(file) {
                fonts.families.entry(family).or_default().insert(0, name);
            }
        }
    }
    strong.extend(fonts.families[&FontFamily::Proportional].iter().cloned());
    serif.extend(strong.iter().cloned());
    fonts
        .families
        .insert(FontFamily::Name("serif".into()), serif);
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

pub fn serif(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("serif".into()))
}
