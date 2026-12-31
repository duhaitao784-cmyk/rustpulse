use super::*;
use egui::{Theme, ThemePreference};
use std::fs;

#[test]
fn restart_restores_the_preference_before_the_first_frame_in_both_layouts() {
    for size in [crate::INITIAL_SIZE, crate::MIN_SIZE] {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("data");
        let open = |system| Window::with_appearance(size, Some(system), &dir);
        let mut first = open(Theme::Dark);
        assert_eq!(first.ctx.theme(), Theme::Light);
        assert!(!dir.exists());
        first.click_theme("深色");
        assert!(first.app.appearance_warning.is_none());
        drop(first);

        let mut fixed = open(Theme::Light);
        assert_eq!(fixed.ctx.theme(), Theme::Dark);
        assert_eq!(
            fixed.ctx.global_style().visuals.panel_fill,
            egui::Color32::BLACK
        );
        fixed.system_theme = Some(Theme::Dark);
        fixed.draw(vec![]);
        // 从深色切到跟随系统时实际配色相同，仍要保存新的选择。
        fixed.click_theme("跟随系统");
        assert_eq!(fixed.ctx.theme(), Theme::Dark);
        drop(fixed);

        let mut system = open(Theme::Light);
        assert_eq!(
            system.ctx.options(|o| o.theme_preference),
            ThemePreference::System
        );
        assert_eq!(system.ctx.theme(), Theme::Light);
        system.system_theme = Some(Theme::Dark);
        system.draw(vec![]);
        assert_eq!(system.ctx.theme(), Theme::Dark);
        drop(system);

        let mut again = open(Theme::Dark);
        assert_eq!(
            again.ctx.options(|o| o.theme_preference),
            ThemePreference::System
        );
        assert_eq!(again.ctx.theme(), Theme::Dark);
        again.click_theme("浅色");
        drop(again);
        let light = open(Theme::Dark);
        assert_eq!(
            light.ctx.options(|o| o.theme_preference),
            ThemePreference::Light
        );
        assert_eq!(light.ctx.theme(), Theme::Light);
    }
}

#[test]
fn changing_system_colors_or_closing_an_older_window_does_not_overwrite_a_later_choice() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("data");
    let open = || Window::with_appearance(crate::INITIAL_SIZE, Some(Theme::Light), &dir);
    let mut older = open();
    older.click_theme("跟随系统");
    let mut newer = open();
    newer.click_theme("深色");
    drop(newer);
    older.system_theme = Some(Theme::Dark);
    older.draw(vec![]);
    older.system_theme = Some(Theme::Light);
    older.draw(vec![]);
    drop(older);
    assert_eq!(open().ctx.theme(), Theme::Dark);
}

#[test]
fn invalid_appearance_is_preserved_until_a_new_choice_and_write_errors_are_nonfatal() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    let file = dir.join("appearance.ini");
    fs::write(&file, "theme=invalid").unwrap();
    let mut w = Window::with_appearance(crate::MIN_SIZE, Some(Theme::Dark), dir);
    w.draw(vec![]);
    assert_eq!(w.ctx.theme(), Theme::Light);
    assert!(w.visible("无法读取外观设置，已使用浅色").is_some());
    assert_eq!(fs::read_to_string(&file).unwrap(), "theme=invalid");
    w.click_theme("深色");
    assert!(w.app.appearance_warning.is_none());
    let saved = fs::read(&file).unwrap();
    // 模拟无法创建临时文件，让测试在具有管理员权限时也能复现写入失败。
    let blocked = file.with_extension(format!("{}.tmp", std::process::id()));
    fs::write(&blocked, "reserved").unwrap();
    w.click_theme("浅色");
    w.draw(vec![]);
    assert_eq!(w.ctx.theme(), Theme::Light);
    assert!(
        w.visible("无法保存外观，请检查程序旁的 data 目录权限")
            .is_some()
    );
    assert_eq!(fs::read(&file).unwrap(), saved);
    fs::remove_file(&blocked).unwrap();
    w.click_theme("跟随系统");
    assert!(w.app.appearance_warning.is_none());
    assert_eq!(
        crate::settings::appearance::load(dir).unwrap(),
        ThemePreference::System
    );
}

#[test]
fn system_mode_tracks_changes_even_while_paused_and_preserves_manual_overrides() {
    for size in [crate::INITIAL_SIZE, crate::MIN_SIZE] {
        let mut w = Window::open(size);
        w.system_theme = Some(Theme::Dark);
        w.draw(vec![]);
        assert_eq!(w.ctx.theme(), Theme::Light);
        w.click("实时 · 1 秒");
        w.key(Key::F, Modifiers::CTRL);
        w.draw(vec![Event::Text("9512".into())]);
        w.click_theme("跟随系统");
        assert_eq!(w.ctx.theme(), Theme::Dark);
        for system in [
            Some(Theme::Light),
            Some(Theme::Dark),
            None,
            Some(Theme::Dark),
        ] {
            w.system_theme = system;
            w.draw(vec![]);
            let resolved = system.unwrap_or(Theme::Light);
            assert_eq!(
                w.ctx.options(|o| o.theme_preference),
                ThemePreference::System
            );
            assert_eq!(w.ctx.theme(), resolved);
            assert_eq!(
                w.ctx.global_style().visuals.dark_mode,
                resolved == Theme::Dark
            );
            assert!(w.app.live.paused);
            assert!(w.visible("Code.exe").is_some());
            assert!(w.visible("chrome.exe").is_none());
        }

        // 从系统深色改为固定深色时画面颜色不变，但不应再随系统切换。
        w.click_theme("深色");
        w.system_theme = Some(Theme::Light);
        w.draw(vec![]);
        assert_eq!(w.ctx.theme(), Theme::Dark);
        w.click_theme("跟随系统");
        assert_eq!(w.ctx.theme(), Theme::Light);
        w.click_theme("浅色");
        w.system_theme = Some(Theme::Dark);
        w.draw(vec![]);
        assert_eq!(w.ctx.theme(), Theme::Light);
    }
}

#[test]
fn manual_and_system_dark_modes_use_black_with_neutral_surfaces() {
    let mut w = Window::open(crate::INITIAL_SIZE);
    w.system_theme = Some(Theme::Dark);
    for mode in ["深色", "跟随系统"] {
        w.click_theme(mode);
        let style = w.ctx.global_style();
        let v = &style.visuals;
        assert_eq!(v.panel_fill, egui::Color32::BLACK);
        for fill in [v.window_fill, v.extreme_bg_color, v.faint_bg_color] {
            assert_eq!(fill, egui::Color32::from_gray(fill.r()));
            assert_ne!(fill, v.panel_fill);
        }
    }
    w.system_theme = Some(Theme::Light);
    w.draw(vec![]);
    assert_eq!(
        w.ctx.global_style().visuals.panel_fill,
        crate::ui::theme::Theme::new(false).bg
    );
}

#[test]
fn compact_appearance_menu_marks_the_preference_and_escape_keeps_search() {
    let mut w = Window::open(crate::INITIAL_SIZE);
    w.system_theme = Some(Theme::Dark);
    w.click_theme("跟随系统");
    w.key(Key::B, Modifiers::CTRL);
    w.key(Key::F, Modifiers::CTRL);
    w.draw(vec![Event::Text("9512".into())]);
    assert!(w.visible("1 / 4 个进程").is_some());
    w.click(icons::MONITOR);
    let selected = w.visible(icons::CHECK).unwrap();
    for label in ["浅色", "深色", "跟随系统"] {
        let row = w.visible(label).unwrap();
        assert_eq!(
            row.y_range().contains(selected.center().y),
            label == "跟随系统"
        );
    }
    w.key(Key::Escape, Modifiers::NONE);
    assert!(w.visible("跟随系统").is_none());
    assert!(w.visible("1 / 4 个进程").is_some());
    w.key(Key::Escape, Modifiers::NONE);
    assert!(w.visible("4 个进程").is_some());
    w.key(Key::B, Modifiers::CTRL);
    assert!(w.visible("跟随系统").is_some());
    assert_eq!(
        w.ctx.options(|o| o.theme_preference),
        ThemePreference::System
    );
    w.click("关于");
    w.system_theme = Some(Theme::Light);
    w.draw(vec![]);
    assert!(w.app.show_about);
    assert_eq!(w.ctx.theme(), Theme::Light);
}

#[test]
fn small_text_has_sufficient_contrast_in_both_themes() {
    // Rgba 提供线性 RGB，适用于计算文字与不透明底色的相对亮度。
    let luminance = |c: egui::Color32| {
        let [r, g, b, _] = egui::Rgba::from(c).to_array();
        r * 0.2126 + g * 0.7152 + b * 0.0722
    };
    for dark in [false, true] {
        let t = crate::ui::theme::Theme::new(dark);
        for paper in [t.bg, t.rail, t.panel, t.surface, t.selected, t.nav] {
            for ink in [
                t.fg,
                t.secondary,
                t.muted,
                t.accent,
                t.green,
                t.amber,
                t.blue,
                t.purple,
                t.danger,
                t.symbol,
            ] {
                let (a, b) = (luminance(paper), luminance(ink));
                let ratio = (a.max(b) + 0.05) / (a.min(b) + 0.05);
                assert!(ratio >= 4.5, "{ink:?} 在 {paper:?} 上的对比度为 {ratio:.2}");
            }
        }
    }
}

#[test]
fn navigation_discloses_shortcuts_on_hover_or_control() {
    let mut w = Window::open(crate::INITIAL_SIZE);
    assert!(w.visible("Ctrl+1").is_some());
    assert!(w.visible("Ctrl+3").is_none());
    let pos = w.visible("系统信息").unwrap().center();
    w.draw(vec![Event::PointerMoved(pos)]);
    assert!(w.visible("Ctrl+3").is_some());
    w.draw(vec![
        Event::PointerGone,
        Event::ModifiersChanged(Modifiers::CTRL),
    ]);
    for key in 1..=Page::ALL.len() {
        assert!(w.visible(&format!("Ctrl+{key}")).is_some());
    }
    w.draw(vec![Event::ModifiersChanged(Modifiers::NONE)]);
    assert!(w.visible("Ctrl+3").is_none());
}

#[test]
fn density_changes_preserve_selection_and_a_scrolled_viewport() {
    let mut w = Window::open(crate::INITIAL_SIZE);
    let mut data = sample();
    let base = data.processes[0].clone();
    data.processes = (1..=150)
        .map(|id| {
            let mut item = base.clone();
            item.key.pid = id;
            item.name = format!("app-{id}.exe");
            item
        })
        .collect();
    w.app.update_data(Ok(data));
    w.draw(vec![]);
    let y = |w: &Window, name: &str| w.visible(name).unwrap().center().y;
    let spacing = y(&w, "app-2.exe") - y(&w, "app-1.exe");
    w.scroll_down(w.visible("app-1.exe").unwrap().center());
    for _ in 0..30 {
        w.draw(vec![]);
    }
    let first = |w: &Window| {
        let top = w.visible("进程名称").unwrap().bottom() + 10.0;
        w.labels
            .iter()
            .find(|(name, rect)| name.starts_with("app-") && rect.center().y >= top)
            .unwrap()
            .0
            .clone()
    };
    let before = first(&w);
    assert_ne!(before, "app-1.exe");
    w.click(&before);
    w.click("紧凑");
    assert_eq!(first(&w), before);
    assert!(w.visible("历史曲线").is_some());
    w.key(Key::Num2, Modifiers::CTRL);
    w.key(Key::Num1, Modifiers::CTRL);
    w.click("PID");
    let dense = y(&w, "app-2.exe") - y(&w, "app-1.exe");
    assert!(dense < spacing * 0.85);
    w.click(icons::ROWS);
    assert!((y(&w, "app-2.exe") - y(&w, "app-1.exe") - spacing).abs() < 1.0);
}

#[test]
fn manual_collapse_survives_narrow_windows_and_keeps_the_current_view() {
    let mut w = Window::open(crate::INITIAL_SIZE);
    assert_eq!(
        w.ctx.options(|o| o.theme_preference),
        egui::ThemePreference::Light
    );
    assert_eq!(w.ctx.theme(), egui::Theme::Light);
    assert!(w.visible("RustPulse").is_some());
    w.click("进程树");
    w.key(Key::F, Modifiers::CTRL);
    w.draw(vec![Event::Text("9512".into())]);
    w.click("实时 · 1 秒");
    w.click(icons::SIDEBAR_SIMPLE);
    assert!(w.app.collapsed && w.app.live.paused);
    assert!(w.visible("RustPulse").is_none());
    assert!(w.visible("匹配 1 个进程").is_some());
    assert!(w.visible("Code.exe").is_some());
    w.click_theme("深色");
    assert_eq!(w.ctx.theme(), egui::Theme::Dark);
    w.screen.set_width(crate::MIN_SIZE.x);
    w.draw(vec![]);
    assert!(w.visible(icons::SIDEBAR_SIMPLE).is_none());
    w.key(Key::B, Modifiers::CTRL);
    assert!(w.app.collapsed);
    w.screen.set_width(crate::INITIAL_SIZE.x);
    w.draw(vec![]);
    assert!(w.visible("RustPulse").is_none());
    w.click("关于");
    assert!(w.app.show_about);
    w.key(Key::B, Modifiers::CTRL);
    assert!(w.app.collapsed);
    w.key(Key::Escape, Modifiers::NONE);
    w.key(Key::B, Modifiers::CTRL);
    assert!(!w.app.collapsed && w.app.live.paused);
    assert_eq!(w.ctx.theme(), egui::Theme::Dark);
    assert!(w.visible("RustPulse").is_some());
    assert!(w.visible("匹配 1 个进程").is_some());
    assert!(w.visible("Code.exe").is_some());
    w.screen.set_width(crate::MIN_SIZE.x);
    w.draw(vec![]);
    assert!(w.visible("RustPulse").is_none());
    w.screen.set_width(crate::INITIAL_SIZE.x);
    w.draw(vec![]);
    assert!(w.visible("RustPulse").is_some());
}

#[test]
fn hovering_the_collapsed_logo_reveals_the_expand_button() {
    let mut w = Window::open(crate::INITIAL_SIZE);
    w.key(Key::B, Modifiers::CTRL);
    assert!(w.app.collapsed);
    assert!(w.visible(icons::SIDEBAR_SIMPLE).is_none());
    w.draw(vec![Event::PointerMoved(egui::pos2(30.0, 43.0))]);
    w.click(icons::SIDEBAR_SIMPLE);
    assert!(!w.app.collapsed);
    assert!(w.visible("RustPulse").is_some());
}

#[test]
fn sidebar_clicks_update_the_page_and_navigation_in_the_same_frame() {
    let mut w = Window::open(crate::INITIAL_SIZE);
    // 不额外绘制第二帧，检查点击时是否仍然高亮上一个页面。
    let target = w.visible("性能监控").unwrap().center();
    w.click_frame(target, PointerButton::Primary);
    assert!(w.visible("CPU 使用率").is_some());
    assert!(w.visible("Ctrl+1").is_none());
    assert!(w.visible("Ctrl+2").is_some());
    let toggle = w.visible(icons::SIDEBAR_SIMPLE).unwrap().center();
    w.click_frame(toggle, PointerButton::Primary);
    assert!(w.app.collapsed);
    assert!(w.visible("RustPulse").is_none());
    assert!(w.visible("CPU 使用率").is_some());
}

#[test]
fn sidebar_and_content_share_header_and_status_row_alignment() {
    let mut w = Window::open(crate::INITIAL_SIZE);
    for (width, height, collapsed) in [
        (520., 360., false),
        (859., 500., false),
        (860., 360., false),
        (860., 499., false),
        (860., 500., false),
        (876., 590., false),
        (1200., 800., false),
        (1200., 800., true),
    ] {
        w.app.collapsed = collapsed;
        w.screen.max = egui::pos2(width, height);
        w.draw(vec![Event::PointerGone]);
        w.draw(vec![]);
        let nav = w
            .ctx
            .read_response(crate::ui::sidebar::page_id(Page::Processes))
            .unwrap()
            .rect;
        let center = |text| w.visible(text).unwrap().center().y;
        let title = w
            .labels
            .iter()
            .find_map(|(text, rect)| {
                (text == "进程管理" && rect.left() > nav.right()).then_some(*rect)
            })
            .unwrap();
        assert!(nav.top() > title.bottom());
        if w.visible("RustPulse").is_some() {
            assert!(
                (center("RustPulse") - title.center().y).abs() <= 3.0,
                "{width} × {height}"
            );
        }
        if collapsed || width < 860.0 || height < 500.0 {
            assert!(
                (center(icons::SUN) - center("关于")).abs() <= 3.0,
                "{width} × {height}"
            );
        }
    }
}

#[test]
fn every_sidebar_target_remains_reachable_at_height_breakpoints() {
    let mut w = Window::open(crate::INITIAL_SIZE);
    for (width, height) in [
        (520.0, 360.0),
        (859.0, 500.0),
        (860.0, 360.0),
        (860.0, 499.0),
        (860.0, 500.0),
        (860.0, 589.0),
        (860.0, 590.0),
        (1200.0, 800.0),
    ] {
        w.screen.max = egui::pos2(width, height);
        w.draw(vec![Event::PointerGone]);
        w.draw(vec![]);
        for page in Page::ALL {
            w.click_page(page);
            assert_eq!(w.app.page, page, "{width} × {height}");
        }
        w.click_theme("深色");
        assert_eq!(w.ctx.theme(), egui::Theme::Dark);
        w.click_theme("浅色");
        assert_eq!(w.ctx.theme(), egui::Theme::Light);
        w.click("关于");
        assert!(w.app.show_about);
        w.key(Key::Escape, Modifiers::NONE);
    }
}

#[test]
fn page_headings_do_not_overlap_controls_when_the_sidebar_or_title_changes_size() {
    let mut w = Window::open(crate::INITIAL_SIZE);
    for width in [
        520., 588., 637., 638., 678., 720., 840., 859., 860., 876., 1056., 1200.,
    ] {
        w.screen.set_width(width);
        for page in Page::ALL {
            w.app.page = page;
            w.draw(vec![Event::PointerGone]);
            let header: Vec<_> = w
                .labels
                .iter()
                .filter(|(_, rect)| rect.top() < 65.0 && rect.is_positive())
                .collect();
            for (index, (name, rect)) in header.iter().enumerate() {
                assert!(
                    w.screen.contains_rect(*rect),
                    "{page:?} {width}: {name} 越界"
                );
                for (other, bounds) in &header[index + 1..] {
                    assert!(
                        !rect.intersects(*bounds),
                        "{page:?} {width}: {name} 与 {other} 重叠"
                    );
                }
            }
        }
    }
}

#[test]
fn search_box_accepts_clicks_on_the_icon_and_shortcut_and_can_be_cleared() {
    for size in [crate::MIN_SIZE, crate::INITIAL_SIZE] {
        let mut w = Window::open(size);
        for target in [icons::MAGNIFYING_GLASS, "Ctrl+F"] {
            w.click(target);
            w.draw(vec![Event::Text("9512".into())]);
            assert!(w.visible("Code.exe").is_some());
            assert!(w.visible("chrome.exe").is_none());
            w.click(icons::X);
            assert!(w.visible("chrome.exe").is_some());
            w.click("进程列表");
        }
    }
}

#[test]
fn smallest_window_shows_the_full_cpu_time_axis_and_alert_footer_above_the_status_bar() {
    let mut w = Window::open(crate::MIN_SIZE);
    let footer = w.visible("运行中").unwrap().top();
    w.key(Key::Num2, Modifiers::CTRL);
    for label in ["60 秒前", "现在"] {
        assert!(w.visible(label).unwrap().bottom() < footer);
    }
    w.key(Key::Num5, Modifiers::CTRL);
    assert!(
        w.visible("保留本次运行中最近 100 条已结束的提醒")
            .unwrap()
            .bottom()
            < footer
    );
}
