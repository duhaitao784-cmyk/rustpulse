use super::*;

#[test]
fn small_text_has_sufficient_contrast_in_both_themes() {
    // Rgba 提供线性 RGB，适用于计算文字与不透明底色的相对亮度。
    let luminance = |c: egui::Color32| {
        let [r, g, b, _] = egui::Rgba::from(c).to_array();
        r * 0.2126 + g * 0.7152 + b * 0.0722
    };
    for dark in [false, true] {
        let t = crate::ui::theme::Theme::new(dark);
        for paper in [t.bg, t.rail, t.panel, t.surface, t.selected] {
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
            ] {
                let (a, b) = (luminance(paper), luminance(ink));
                let ratio = (a.max(b) + 0.05) / (a.min(b) + 0.05);
                assert!(ratio >= 4.5, "{ink:?} 在 {paper:?} 上的对比度为 {ratio:.2}");
            }
        }
    }
}

#[test]
fn manual_collapse_survives_narrow_windows_and_keeps_the_current_view() {
    let mut w = Window::open(crate::INITIAL_SIZE);
    assert!(!w.app.dark);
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
    w.click(icons::MOON);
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
    assert!(!w.app.collapsed && w.app.dark && w.app.live.paused);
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
        w.click(icons::MOON);
        assert!(w.app.dark);
        w.click(icons::SUN);
        assert!(!w.app.dark);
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
