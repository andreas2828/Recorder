use std::path::PathBuf;

use eframe::egui;

use crate::capture::WINDOW_RESIZED_STOP_REASON;
use crate::recording::{RecordingPhase, RecordingView};

const MESSAGE: &str = "Recording stopped due to window resizing";

#[derive(Default)]
pub(super) struct RecordingResizeNotice {
    last_output: Option<PathBuf>,
    open: bool,
}

impl RecordingResizeNotice {
    pub(super) fn observe(&mut self, view: &RecordingView) {
        if view.phase.is_active() {
            // A new recording may legitimately reuse a previously removed filename.
            self.last_output = None;
            return;
        }
        if view.phase != RecordingPhase::Completed
            || view.stop_reason.as_deref() != Some(WINDOW_RESIZED_STOP_REASON)
        {
            return;
        }
        if let Some(output) = &view.output {
            if self.last_output.as_ref() != Some(output) {
                self.last_output = Some(output.clone());
                self.open = true;
            }
        }
    }

    fn acknowledge(&mut self) {
        self.open = false;
    }

    pub(super) fn show(&mut self, ctx: &egui::Context) {
        if !self.open {
            return;
        }
        let acknowledged = egui::Modal::new(egui::Id::new("recording_window_resized"))
            .show(ctx, |ui| {
                ui.set_width(420.0);
                ui.set_min_height(90.0);
                ui.add_space(8.0);
                ui.add(egui::Label::new(MESSAGE).wrap());
                ui.add_space(12.0);
                ui.with_layout(
                    egui::Layout::top_down(egui::Align::Center).with_cross_justify(false),
                    |ui| ui.button("OK").clicked(),
                ).inner
            })
            .inner;
        if acknowledged {
            self.acknowledge();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resized(output: &str) -> RecordingView {
        RecordingView {
            phase: RecordingPhase::Completed,
            output: Some(PathBuf::from(output)),
            stop_reason: Some(WINDOW_RESIZED_STOP_REASON.to_owned()),
            ..Default::default()
        }
    }

    #[test]
    fn only_a_completed_saved_resize_stop_opens_the_notice() {
        let mut notice = RecordingResizeNotice::default();
        for phase in [
            RecordingPhase::Idle,
            RecordingPhase::Preparing,
            RecordingPhase::Recording,
            RecordingPhase::Stopping,
            RecordingPhase::Cancelled,
            RecordingPhase::Failed,
        ] {
            let mut view = resized("one.mp4");
            view.phase = phase;
            notice.observe(&view);
            assert!(!notice.open);
        }
        for reason in [None, Some("Selected window was closed".to_owned()),
            Some("Selected window identity changed; recording must stop".to_owned())] {
            let mut view = resized("one.mp4");
            view.stop_reason = reason;
            notice.observe(&view);
            assert!(!notice.open);
        }
        let mut missing_output = resized("one.mp4");
        missing_output.output = None;
        notice.observe(&missing_output);
        assert!(!notice.open);
        notice.observe(&resized("one.mp4"));
        assert!(notice.open);
    }

    #[test]
    fn acknowledgement_does_not_reopen_the_same_completed_recording() {
        let mut notice = RecordingResizeNotice::default();
        let view = resized("one.mp4");
        notice.observe(&view);
        assert!(notice.open);
        notice.acknowledge();
        for _ in 0..5 {
            notice.observe(&view);
            assert!(!notice.open);
        }
    }

    #[test]
    fn a_later_resize_stop_opens_a_new_notice() {
        let mut notice = RecordingResizeNotice::default();
        notice.observe(&resized("one.mp4"));
        notice.acknowledge();
        notice.observe(&resized("two.mp4"));
        assert!(notice.open);
        notice.acknowledge();
        notice.observe(&RecordingView {
            phase: RecordingPhase::Recording,
            ..Default::default()
        });
        notice.observe(&resized("two.mp4"));
        assert!(notice.open);
    }

    fn draw(
        ctx: &egui::Context,
        notice: &mut RecordingResizeNotice,
        frame: u32,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        ctx.run(egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO, egui::vec2(600.0, 640.0))),
            time: Some(f64::from(frame) / 60.0),
            events,
            ..Default::default()
        }, |ctx| notice.show(ctx))
    }

    fn text_center(output: &egui::FullOutput, label: &str) -> Option<egui::Pos2> {
        output.shapes.iter().find_map(|clipped| {
            if let egui::epaint::Shape::Text(text) = &clipped.shape {
                if text.galley.job.text == label {
                    return Some(text.pos + text.galley.rect.center().to_vec2());
                }
            }
            None
        })
    }

    #[test]
    fn modal_shows_the_exact_message_and_ok_dismisses_it() {
        let ctx = egui::Context::default();
        crate::ui_style::apply_text_size_floor(&ctx);
        let mut notice = RecordingResizeNotice::default();
        let view = resized("one.mp4");
        notice.observe(&view);
        for frame in 0..3 {
            let _ = draw(&ctx, &mut notice, frame, Vec::new());
        }
        let output = draw(&ctx, &mut notice, 3, Vec::new());
        let message_center = text_center(&output, MESSAGE).expect("Exact resize-stop message");
        let pos = text_center(&output, "OK").expect("The notice must have an OK button");
        let frame = output.shapes.iter().filter_map(|shape| {
            if let egui::epaint::Shape::Rect(rect) = &shape.shape {
                if rect.rect.contains(message_center) && rect.rect.contains(pos)
                    && rect.rect.width() >= 420.0
                {
                    return Some(rect.rect);
                }
            }
            None
        }).min_by(|a, b| a.width().total_cmp(&b.width())).expect("Enlarged modal frame");
        assert!(frame.height() >= 90.0);
        assert!((pos.x - frame.center().x).abs() <= 2.0, "OK must be horizontally centered");
        let _ = draw(&ctx, &mut notice, 4, vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos, button: egui::PointerButton::Primary,
                pressed: true, modifiers: egui::Modifiers::NONE,
            },
        ]);
        let _ = draw(&ctx, &mut notice, 5, vec![
            egui::Event::PointerButton {
                pos, button: egui::PointerButton::Primary,
                pressed: false, modifiers: egui::Modifiers::NONE,
            },
        ]);
        assert!(!notice.open, "Clicking OK must acknowledge the notice");
        notice.observe(&view);
        let output = draw(&ctx, &mut notice, 6, Vec::new());
        assert!(text_center(&output, MESSAGE).is_none());
        assert!(!notice.open, "The same completed recording must not reopen the notice");
    }
}