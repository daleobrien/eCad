//! Telling the user a routing job has finished when they aren't looking: a
//! system notification (GPUI 0.3's `show_system_notification`) when a job
//! that ran a while ends with its window in the background. Clicking the
//! notification brings that window back to the front.

use std::time::Duration;

use super::*;

/// A job shorter than this ends without a notification: the user hasn't
/// gone anywhere.
const WORTH_TELLING: Duration = Duration::from_secs(5);

/// Notifications from a window's jobs are tagged with this and the view's
/// id, so a newer one replaces the last and a click finds the window.
const TAG_PREFIX: &str = "routing-job-";

/// The open window showing the sheet view with this id.
fn window_of(view: u64, cx: &App) -> Option<WindowHandle<SheetView>> {
    cx.windows()
        .into_iter()
        .filter_map(|window| window.downcast::<SheetView>())
        .find(|window| {
            window
                .entity(cx)
                .is_ok_and(|entity| entity.entity_id().as_u64() == view)
        })
}

/// The window a notification's tag names, if it is one of ours.
fn tagged_view(tag: &str) -> Option<u64> {
    tag.strip_prefix(TAG_PREFIX)?.parse().ok()
}

/// What the notification says: the job's own note when it left a new one
/// (how many routes it laid, what failed), else just that it's done.
fn notice_body(note_before: Option<&str>, note_after: Option<&str>) -> String {
    match note_after {
        Some(note) if note_after != note_before => note.to_string(),
        _ => "Done.".to_string(),
    }
}

/// Clicking one of our notifications brings its window to the front.
pub(crate) fn on_job_notice_clicked(cx: &mut App) {
    cx.on_system_notification_response(|response, cx| {
        let Some(view) = tagged_view(&response.tag) else {
            return;
        };
        cx.activate(true);
        if let Some(window) = window_of(view, cx) {
            let _ = window.update(cx, |_, window, _| window.activate_window());
        }
    });
}

impl SheetView {
    /// Post a notification that the job `label` has finished, if it took
    /// a while and its window isn't the one in front. `note_before` is the
    /// toolbar note from before the job's result was used.
    pub(super) fn tell_job_done(
        &self,
        label: &str,
        took: Duration,
        note_before: Option<&str>,
        cx: &mut Context<Self>,
    ) {
        if took < WORTH_TELLING {
            return;
        }
        let view = cx.entity_id().as_u64();
        let Some(window) = window_of(view, cx) else {
            return;
        };
        if window.is_active(cx) != Some(false) {
            return;
        }
        cx.show_system_notification(SystemNotification {
            tag: format!("{TAG_PREFIX}{view}").into(),
            title: format!("{label} finished — {}", self.display_name).into(),
            body: notice_body(note_before, self.lay_note.as_deref()).into(),
            actions: Vec::new(),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{notice_body, tagged_view, TAG_PREFIX};

    #[test]
    fn a_tag_names_its_view() {
        assert_eq!(tagged_view(&format!("{TAG_PREFIX}42")), Some(42));
        assert_eq!(tagged_view("something-else-42"), None);
    }

    #[test]
    fn the_body_is_the_jobs_new_note() {
        assert_eq!(notice_body(None, Some("Laid 3 routes.")), "Laid 3 routes.");
        assert_eq!(notice_body(Some("Old."), Some("Old.")), "Done.");
        assert_eq!(notice_body(Some("Old."), None), "Done.");
    }
}
