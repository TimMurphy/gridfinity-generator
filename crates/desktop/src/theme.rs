use eframe::egui::{Color32, Context, Stroke, Theme, Visuals, style::WidgetVisuals};

pub const BACKGROUND: Color32 = Color32::BLACK;
const TEXT: Color32 = Color32::WHITE;
/// Text and outline of whatever is hovered, focused or pressed. It is not a fill,
/// as checkboxes and radio buttons have none behind their text.
const HIGHLIGHT: Color32 = Color32::from_rgb(255, 221, 0);
const ERROR: Color32 = Color32::from_rgb(255, 150, 150);
/// Solid parts of controls that have no text on them.
const CONTROL: Color32 = Color32::from_gray(120);
/// Behind selected text.
const SELECTION: Color32 = Color32::from_rgb(0, 60, 140);

/// Uses high contrast colours, whatever the system theme is.
pub fn apply(ctx: &Context) {
    ctx.set_theme(Theme::Dark);
    ctx.set_visuals_of(Theme::Dark, high_contrast());
}

fn high_contrast() -> Visuals {
    let mut visuals = Visuals::dark();
    visuals.panel_fill = BACKGROUND;
    visuals.window_fill = BACKGROUND;
    visuals.extreme_bg_color = BACKGROUND;
    visuals.window_stroke = Stroke::new(1.5, TEXT);
    visuals.error_fg_color = ERROR;
    visuals.selection.bg_fill = SELECTION;
    // Colours selected text, and the outline of the box being typed in.
    visuals.selection.stroke = Stroke::new(1.5, HIGHLIGHT);

    let widgets = &mut visuals.widgets;
    set_colours(&mut widgets.noninteractive, TEXT);
    set_colours(&mut widgets.inactive, TEXT);
    set_colours(&mut widgets.open, TEXT);
    set_colours(&mut widgets.hovered, HIGHLIGHT);
    set_colours(&mut widgets.active, HIGHLIGHT);
    widgets.inactive.bg_fill = CONTROL;
    visuals
}

fn set_colours(widget: &mut WidgetVisuals, colour: Color32) {
    widget.bg_fill = BACKGROUND;
    widget.weak_bg_fill = BACKGROUND;
    widget.bg_stroke = Stroke::new(1.5, colour);
    widget.fg_stroke = Stroke::new(1.5, colour);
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
        let visuals = high_contrast();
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
            // Checkboxes and radio buttons have no fill behind their text.
            assert!(contrast(widget.text_color(), visuals.panel_fill) >= 7.0);
        }
        assert!(contrast(visuals.error_fg_color, visuals.panel_fill) >= 7.0);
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
        assert!(contrast(widgets.inactive.bg_fill, visuals.panel_fill) >= 3.0);
        assert!(contrast(widgets.active.bg_stroke.color, visuals.panel_fill) >= 3.0);
    }
}
