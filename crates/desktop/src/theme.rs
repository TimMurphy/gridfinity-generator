use eframe::egui::{
    Color32, Context, CornerRadius, Frame, Margin, Stroke, Theme, Ui, Visuals,
    style::{ScrollStyle, WidgetVisuals},
};

/// Behind everything, and behind the part in the preview.
pub const BACKGROUND: Color32 = Color32::from_rgb(11, 14, 20);
/// Behind groups of controls.
const CARD: Color32 = Color32::from_rgb(22, 27, 36);
/// Behind the text of buttons and boxes.
const CONTROL: Color32 = Color32::from_rgb(33, 40, 53);
pub const TEXT: Color32 = Color32::from_rgb(242, 245, 250);
/// Titles, which matter less than the controls.
pub const QUIET: Color32 = Color32::from_rgb(176, 188, 206);
/// Outlines of controls.
pub const OUTLINE: Color32 = Color32::from_rgb(122, 135, 156);
/// Outlines that only separate things.
const FAINT: Color32 = Color32::from_rgb(46, 55, 71);
/// What is turned on or chosen, and the text and outline of whatever is hovered,
/// focused or pressed.
pub const ACCENT: Color32 = Color32::from_rgb(255, 205, 64);
/// Text on [`ACCENT`].
pub const ON_ACCENT: Color32 = Color32::from_rgb(20, 16, 4);
const ERROR: Color32 = Color32::from_rgb(255, 150, 150);
const LINK: Color32 = Color32::from_rgb(130, 190, 255);
/// Behind selected text.
const SELECTION: Color32 = Color32::from_rgb(0, 50, 120);
/// Corner radius of controls.
pub const ROUNDING: u8 = 6;

/// Uses these colours whatever the system theme is.
pub fn apply(ctx: &Context) {
    ctx.set_theme(Theme::Dark);
    ctx.set_visuals_of(Theme::Dark, visuals());
    ctx.all_styles_mut(|style| style.spacing.scroll = scroll_bars());
}

/// A rounded box for a group of controls.
pub fn card() -> Frame {
    Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0, FAINT))
        .corner_radius(10)
        .inner_margin(Margin::symmetric(12, 8))
}

/// A rounded box for a picture.
pub fn picture_frame() -> Frame {
    card().fill(BACKGROUND).inner_margin(6)
}

/// Gives controls more space, for a large window.
pub fn make_roomy(ui: &mut Ui) {
    let spacing = ui.spacing_mut();
    spacing.item_spacing = [8.0, 5.0].into();
    spacing.button_padding = [8.0, 3.0].into();
    spacing.interact_size = [64.0, 24.0].into();
}

/// Scroll bars that show whenever there is something to scroll, and are wide enough to
/// drag.
fn scroll_bars() -> ScrollStyle {
    ScrollStyle {
        bar_width: 10.0,
        handle_min_length: 24.0,
        // The colours of text, as the others hardly show.
        foreground_color: true,
        ..ScrollStyle::solid()
    }
}

fn visuals() -> Visuals {
    let mut visuals = Visuals::dark();
    visuals.panel_fill = BACKGROUND;
    visuals.window_fill = CARD;
    visuals.extreme_bg_color = CONTROL;
    visuals.window_stroke = Stroke::new(1.0, OUTLINE);
    visuals.error_fg_color = ERROR;
    visuals.hyperlink_color = LINK;
    visuals.selection.bg_fill = SELECTION;
    // Colours selected text, and the outline of the box being typed in.
    visuals.selection.stroke = Stroke::new(1.5, ACCENT);

    let widgets = &mut visuals.widgets;
    set_colours(&mut widgets.noninteractive, TEXT, FAINT);
    set_colours(&mut widgets.inactive, TEXT, OUTLINE);
    set_colours(&mut widgets.open, TEXT, ACCENT);
    set_colours(&mut widgets.hovered, ACCENT, ACCENT);
    set_colours(&mut widgets.active, ACCENT, ACCENT);
    visuals
}

fn set_colours(widget: &mut WidgetVisuals, text: Color32, outline: Color32) {
    widget.bg_fill = CONTROL;
    widget.weak_bg_fill = CONTROL;
    widget.bg_stroke = Stroke::new(1.0, outline);
    widget.fg_stroke = Stroke::new(1.5, text);
    widget.corner_radius = CornerRadius::same(ROUNDING);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Contrast ratio as defined by WCAG 2, from 1 to 21.
    fn contrast(a: Color32, b: Color32) -> f64 {
        let luminance = |colour: Color32| {
            let [r, g, b] = [colour.r(), colour.g(), colour.b()].map(|channel| {
                let c = f64::from(channel) / 255.0;
                if c <= 0.04045 {
                    c / 12.92
                } else {
                    ((c + 0.055) / 1.055).powf(2.4)
                }
            });
            0.2126 * r + 0.7152 * g + 0.0722 * b
        };
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn colours_meet_wcag_aaa() {
        let visuals = visuals();
        let widgets = &visuals.widgets;

        // Text needs 7:1.
        for widget in [
            &widgets.noninteractive,
            &widgets.inactive,
            &widgets.open,
            &widgets.hovered,
            &widgets.active,
        ] {
            assert!(contrast(widget.text_color(), widget.weak_bg_fill) >= 7.0);
            // Switches have no fill behind their text.
            for behind in [BACKGROUND, CARD] {
                assert!(contrast(widget.text_color(), behind) >= 7.0);
            }
        }
        for text in [ERROR, LINK, QUIET] {
            for behind in [BACKGROUND, CARD] {
                assert!(contrast(text, behind) >= 7.0);
            }
        }
        assert!(contrast(ON_ACCENT, ACCENT) >= 7.0);
        assert!(contrast(visuals.selection.stroke.color, visuals.selection.bg_fill) >= 7.0);

        // The box being typed in must look different from the others.
        assert_ne!(
            visuals.selection.stroke.color,
            widgets.inactive.bg_stroke.color
        );

        // The darkest face in the preview needs 3:1, like other graphics.
        let darkest = Color32::from_gray((crate::renderer::DARKEST * 255.0) as u8);
        assert!(contrast(darkest, visuals.panel_fill) >= 3.0);

        // So does black text, at its brightest, on the top of a white bin.
        let shine = Color32::from_gray((crate::renderer::SHINE * 255.0) as u8);
        assert!(contrast(shine, Color32::from_gray(230)) >= 3.0);

        // Other parts of controls need 3:1.
        for part in [OUTLINE, ACCENT] {
            for behind in [BACKGROUND, CARD, CONTROL] {
                assert!(contrast(part, behind) >= 3.0);
            }
        }
    }
}
