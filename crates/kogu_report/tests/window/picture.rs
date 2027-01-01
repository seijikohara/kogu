//! Pictures of different sizes, and files that are not pictures.

use std::{io::Cursor, sync::Arc};

use gpui_kit::{ClipboardEntry, ImageFormat, TestAppContext, px, test::TestWindowExt as _};
use image::{Rgba, RgbaImage};
use kogu_report::ReportEvent;
use kogu_tool::{Clipping, Picture, Report};

use crate::Desk;

const PICTURE: (&str, usize) = ("section", 0);

fn png(width: u32, height: u32) -> Arc<[u8]> {
    let mut file = Cursor::new(Vec::new());
    let pixels = RgbaImage::from_pixel(width, height, Rgba([200, 0, 0, 100]));
    pixels.write_to(&mut file, image::ImageFormat::Png).unwrap();
    file.into_inner().into()
}

fn report(content: Arc<[u8]>) -> Report {
    Report::new().with(Picture {
        title: "Code".to_owned(),
        content,
        file_name: "code.png".to_owned(),
    })
}

#[gpui_kit::test]
fn a_picture_fits_the_width(cx: &mut TestAppContext) {
    let mut desk = Desk::with(report(png(4_000, 1_000)), cx);
    let size = |desk: &mut Desk<'_>| {
        let picture = desk.act(|window, _| window.find("picture"));
        assert_eq!(picture.label(), Some("Code"));
        picture.bounds().size
    };
    let window = desk.act(|window, _| window.viewport_size());
    let large = size(&mut desk);
    // The section has 16 points on each side.
    assert_eq!(large.width, window.width - px(32.));
    assert!((large.height - large.width / 4.).abs() < px(1.));
    assert!(desk.has_text("PNG, 4,000 × 1,000, "));
    // A picture between both sizes keeps its size, and a small one becomes larger.
    desk.show(report(png(300, 200)));
    assert_eq!(size(&mut desk), gpui_kit::size(px(300.), px(200.)));
    desk.show(report(png(50, 50)));
    assert_eq!(size(&mut desk), gpui_kit::size(px(250.), px(250.)));
    assert!(desk.has_text("PNG, 50 × 50, "));
}

#[gpui_kit::test]
fn a_picture_has_a_copy_a_file_and_a_use(cx: &mut TestAppContext) {
    let content = png(50, 50);
    let mut desk = Desk::with(report(content.clone()), cx);
    desk.click(PICTURE, "copy");
    let item = desk.cx.read_from_clipboard().unwrap();
    let [ClipboardEntry::Image(image)] = item.entries() else {
        panic!("the clipboard has no image");
    };
    assert_eq!(image.format(), ImageFormat::Png);
    assert_eq!(image.bytes(), &*content);
    assert!(desk.has_text("Copied Code"));
    desk.click(PICTURE, "use");
    let clipping = Clipping::Picture(content.clone());
    assert_eq!(desk.events(), [ReportEvent::Use(clipping)]);

    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("code.png");
    desk.click(PICTURE, "save");
    desk.cx.simulate_new_path_selection(|_| Some(path.clone()));
    desk.act(|_, _| {});
    assert_eq!(std::fs::read(&path).unwrap(), &*content);
}

#[gpui_kit::test]
fn a_file_without_a_picture_has_an_explanation(cx: &mut TestAppContext) {
    let mut desk = Desk::with(report(Arc::from(*b"no picture")), cx);
    assert!(desk.has_text("Kogu cannot show the file as a picture."));
    assert!(!desk.has_label("Copy Code"));
    assert!(desk.has_label("Save…, Code"));
    let content = png(300, 300);
    desk.show(report(content[..content.len() / 2].into()));
    assert!(desk.has_text("Kogu cannot show the file as a picture."));
    desk.show(report(content));
    assert!(!desk.has_text("Kogu cannot show"));
}
