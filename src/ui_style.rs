use eframe::egui;

/// Body remains the readability baseline beneath the window-wide drop headline.
/// No text may be smaller, including explanations, paths, diagnostics and tooltips.
pub fn apply_text_size_floor(ctx: &egui::Context) {
    let themes = [egui::Theme::Dark, egui::Theme::Light];
    let default_body = egui::TextStyle::Body.resolve(&egui::Style::default()).size;
    let minimum = themes.iter().map(|theme| {
        egui::TextStyle::Body.resolve(&ctx.style_of(*theme)).size
    }).filter(|size| size.is_finite() && *size > 0.0)
        .fold(default_body, f32::max);
    let too_small = |font: &egui::FontId| !font.size.is_finite() || font.size < minimum;
    let needs_update = themes.iter().any(|theme| {
        let style = ctx.style_of(*theme);
        style.text_styles.values().any(too_small)
            || style.override_font_id.as_ref().is_some_and(too_small)
            || style.visuals.override_text_color
                != Some(style.visuals.widgets.inactive.fg_stroke.color)
    });
    if needs_update {
        ctx.all_styles_mut(|style| {
            // Match ordinary text to an enabled, unhovered checkbox.
            // Explicit warning, status, and vendor colors remain authoritative.
            style.visuals.override_text_color = Some(style.visuals.widgets.inactive.fg_stroke.color);
            for font in style.text_styles.values_mut() {
                if too_small(font) {
                    font.size = minimum;
                }
            }
            if let Some(font) = &mut style.override_font_id {
                if too_small(font) {
                    font.size = minimum;
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_style_in_both_themes_is_at_least_as_large_as_body() {
        let ctx = egui::Context::default();
        let original = ctx.style_of(egui::Theme::Dark);
        let baseline = egui::TextStyle::Body.resolve(&original).size;
        let heading = egui::TextStyle::Heading.resolve(&original);
        let monospace_family = egui::TextStyle::Monospace.resolve(&original).family;
        apply_text_size_floor(&ctx);
        for theme in [egui::Theme::Dark, egui::Theme::Light] {
            let style = ctx.style_of(theme);
            for font in style.text_styles.values() {
                assert!(font.size >= baseline);
            }
            assert_eq!(egui::TextStyle::Small.resolve(&style).size, baseline);
            assert_eq!(egui::TextStyle::Body.resolve(&style).size, baseline);
            assert_eq!(egui::TextStyle::Monospace.resolve(&style).family, monospace_family);
        }
        assert_eq!(egui::TextStyle::Heading.resolve(&ctx.style_of(egui::Theme::Dark)), heading);
    }

    #[test]
    fn custom_styles_and_overrides_respect_the_larger_body_size_without_losing_families() {
        let ctx = egui::Context::default();
        ctx.style_mut_of(egui::Theme::Light, |style| {
            style.text_styles.insert(egui::TextStyle::Body, egui::FontId::proportional(16.0));
        });
        let custom = egui::TextStyle::Name("diagnostics".into());
        ctx.all_styles_mut(|style| {
            style.text_styles.insert(custom.clone(), egui::FontId::monospace(7.0));
            style.override_font_id = Some(egui::FontId::proportional(8.0));
        });
        apply_text_size_floor(&ctx);
        for theme in [egui::Theme::Dark, egui::Theme::Light] {
            let style = ctx.style_of(theme);
            assert!(style.text_styles.values().all(|font| font.size >= 16.0));
            assert_eq!(custom.resolve(&style), egui::FontId::monospace(16.0));
            assert_eq!(style.override_font_id.as_ref().unwrap().size, 16.0);
        }
    }

    #[test]
    fn repeated_application_does_not_keep_growing_text() {
        let ctx = egui::Context::default();
        apply_text_size_floor(&ctx);
        let first = ctx.style_of(egui::Theme::Dark).text_styles.clone();
        for _ in 0..10 {
            apply_text_size_floor(&ctx);
        }
        assert_eq!(ctx.style_of(egui::Theme::Dark).text_styles, first);
    }

    #[test]
    fn rendered_explanations_and_diagnostics_respect_the_body_floor() {
        let ctx = egui::Context::default();
        apply_text_size_floor(&ctx);
        let minimum = egui::TextStyle::Body.resolve(&ctx.style()).size;
        let normal_text = ctx.style().visuals.widgets.inactive.fg_stroke.color;
        let output = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.heading("Drop files anywhere in the program window to convert");
                ui.small("Explanation and executable path");
                ui.monospace("Encoder diagnostics");
                ui.label("Status");
                ui.checkbox(&mut false, "No sound");
            });
        });
        let mut text_shapes = 0;
        for clipped in output.shapes {
            if let egui::epaint::Shape::Text(text) = clipped.shape {
                text_shapes += 1;
                for section in &text.galley.job.sections {
                    assert!(section.format.font_id.size >= minimum);
                    assert_eq!(section.format.color, normal_text);
                }
            }
        }
        assert!(text_shapes >= 4);
    }
}