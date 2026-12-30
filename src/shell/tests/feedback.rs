//! The feedback form: what it sends, and that nothing goes along the writer does not see.

use super::*;

fn written(text: &str) -> Studio {
    let mut studio = Studio::new(App::default());
    let _ = studio.update(Msg::Dialog(Some(Dialog::Feedback)));
    let _ = studio.update(Msg::Feedback(FeedbackMsg::Email("someone@example.org".into())));
    let paste = iced::widget::text_editor::Edit::Paste(std::sync::Arc::new(text.to_string()));
    let _ = studio.update(Msg::Feedback(FeedbackMsg::Message(iced::widget::text_editor::Action::Edit(paste))));
    let screen = Screen { scale: 1.5, size: iced::Size::new(1280.0, 720.0), maximized: true };
    let _ = studio.update(Msg::Feedback(FeedbackMsg::Screen(screen)));
    studio
}

#[test]
fn feedback_sends_the_line_on_the_computer_it_shows_unless_it_is_taken_off() {
    let mut studio = written("The click lands under the button.");
    let line = studio.feedback.system(1.25);
    assert!(line.starts_with(std::env::consts::OS), "{line}");
    assert!(line.ends_with("display 150% | window 1280 x 720, maximised | interface 125%"), "{line}");
    assert_eq!(studio.feedback.payload(1.25)["message"], format!("The click lands under the button.\n\n{line}"));
    let shown = studio.feedback.system(studio.prefs.scale());
    assert!(iced_test::simulator(studio.view()).find(shown.as_str()).is_ok(), "the form shows what it sends: {shown}");

    // it counts what is written, and what there is room for beside the line
    let room = FEEDBACK_LONGEST - shown.chars().count() - 2;
    assert!(iced_test::simulator(studio.view()).find(format!("33 / {room}").as_str()).is_ok());

    let _ = studio.update(Msg::Feedback(FeedbackMsg::System(false)));
    assert_eq!(studio.feedback.payload(1.25)["message"], "The click lands under the button.");
    // the next message keeps the choice
    let _ = studio.update(Msg::Feedback(FeedbackMsg::Again));
    assert!(studio.feedback.without_system && studio.feedback.screen.is_some());
}

#[test]
fn feedback_with_the_line_stays_within_what_the_service_takes() {
    let mut studio = written(&"a".repeat(FEEDBACK_LONGEST));
    assert!(!studio.feedback.ready(1.0), "the line does not fit under it");
    let _ = studio.update(Msg::Feedback(FeedbackMsg::System(false)));
    assert!(studio.feedback.ready(1.0));
    assert!(!written("short").feedback.ready(1.0), "the line does not make a short message long enough");
}
