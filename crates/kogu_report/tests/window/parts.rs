//! Notes, meters, and downloads.

use std::{sync::Arc, time::Duration};

use gpui_kit::{
    TestAppContext,
    test::{TestQueryExt as _, TestWindowExt as _},
};
use kogu_tool::{Download, Meter, Report, Tone};

use crate::Desk;

/// Longer than the time of a message about a success.
const MESSAGE_TIME: Duration = Duration::from_secs(60);

fn download() -> Report {
    Report::new().with(Download {
        file_name: "icons.zip".to_owned(),
        content: Arc::from(b"PK".as_slice()),
        detail: "ZIP, 4 files".to_owned(),
    })
}

#[gpui_kit::test]
fn a_note_is_a_sentence(cx: &mut TestAppContext) {
    let mut desk = Desk::with(Report::new().note(Tone::Bad, "The token expired."), cx);
    let notes = desk.act(|window, _| window.find_all("note"));
    assert_eq!(notes.len(), 1);
    assert!(desk.has_text("The token expired."));
}

#[gpui_kit::test]
fn a_meter_has_a_value(cx: &mut TestAppContext) {
    let meter = |share| {
        Report::new().with(Meter {
            title: "Strength".to_owned(),
            share,
            value: "92 bits".to_owned(),
            tone: Tone::Good,
        })
    };
    let mut desk = Desk::with(meter(0.75), cx);
    let value = |desk: &mut Desk<'_>| {
        let element = desk.act(|window, _| window.find_by_label("Strength: 92 bits"));
        (
            element.value().map(ToOwned::to_owned),
            element.numeric_value(),
        )
    };
    assert_eq!(value(&mut desk), (Some("92 bits".to_owned()), Some(0.75)));
    desk.show(meter(f32::NAN));
    assert_eq!(value(&mut desk).1, Some(0.));
    desk.show(meter(7.));
    assert_eq!(value(&mut desk).1, Some(1.));
}

#[gpui_kit::test]
fn a_download_writes_its_file(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("icons.zip");
    let mut desk = Desk::with(download(), cx);
    assert!(desk.has_text("ZIP, 4 files, 2 bytes"));
    desk.click(("section", 0), "save");
    desk.cx.simulate_new_path_selection(|_| Some(path.clone()));
    desk.act(|_, _| {});
    assert_eq!(std::fs::read(&path).unwrap(), b"PK");
    assert_eq!(desk.messages(), 1);
}

#[gpui_kit::test]
fn a_failure_to_save_is_visible(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("missing/icons.zip");
    let mut desk = Desk::with(download(), cx);
    desk.click(("section", 0), "save");
    desk.cx.simulate_new_path_selection(|_| Some(path));
    desk.act(|_, _| {});
    // The message about a failure stays until the user closes it.
    desk.cx.executor().advance_clock(MESSAGE_TIME);
    assert_eq!(desk.messages(), 1);
}

#[gpui_kit::test]
fn a_canceled_panel_writes_no_file(cx: &mut TestAppContext) {
    let mut desk = Desk::with(download(), cx);
    desk.click(("section", 0), "save");
    desk.cx.simulate_new_path_selection(|_| None);
    desk.act(|_, _| {});
    assert_eq!(desk.messages(), 0);
}
