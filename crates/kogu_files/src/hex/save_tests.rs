use std::{
    fs, io,
    os::unix::fs::{MetadataExt as _, PermissionsExt as _, symlink},
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
};

use kogu_tool::Control;
use rustix::io::Errno;
use tempfile::{NamedTempFile, PersistError, TempDir};

use super::{
    save::{Template, Volume, Written, give_free_name, rename_to_free_name},
    *,
};

fn document(content: &[u8]) -> (TempDir, PathBuf, Document) {
    let folder = tempfile::tempdir().unwrap();
    let path = fs::canonicalize(folder.path()).unwrap().join("data.bin");
    fs::write(&path, content).unwrap();
    let document = Document::open(&path).unwrap();
    (folder, path, document)
}

fn save(document: &mut Document) -> Result<Saved, Problem> {
    document.save(&Control::default())
}

fn run(program: &str, arguments: &[&str], path: &Path) -> String {
    let output = Command::new(program).args(arguments).arg(path).output();
    let output = output.unwrap();
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).unwrap()
}

/// Returns the names in the folder of a file. A temporary file must not stay there.
fn names(path: &Path) -> Vec<String> {
    let entries = fs::read_dir(path.parent().unwrap()).unwrap();
    let mut names: Vec<_> = entries
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn a_saved_document_continues_with_the_new_file() {
    let (_folder, path, mut document) = document(b"0123456789");
    document.overwrite(0, b"ab").unwrap();
    document.insert(5, b"XY").unwrap();
    let saved = save(&mut document).unwrap();
    assert_eq!((saved.size, saved.other_names), (12, 0));
    assert_eq!(fs::read(&path).unwrap(), b"ab234XY56789");
    assert!(!document.is_changed());
    assert_eq!(document.changes(), []);
    assert_eq!(names(&path), ["data.bin"]);
    // The earlier steps stay after the save.
    document.undo();
    document.undo();
    assert!(document.is_changed());
    save(&mut document).unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"0123456789");
    document.redo();
    document.remove(0..9).unwrap();
    save(&mut document).unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"9");
}

#[test]
fn a_save_keeps_the_information_about_the_file() {
    let (_folder, path, mut document) = document(b"0123456789");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o754)).unwrap();
    xattr::set(&path, "com.example.note", b"value").unwrap();
    run(
        "/bin/chmod",
        &["+a", "group:staff allow read,execute"],
        &path,
    );
    let created = fs::metadata(&path).unwrap().created().unwrap();
    let access = |path| {
        let list = run("/bin/ls", &["-le"], path);
        list.lines().skip(1).map(str::to_owned).collect::<Vec<_>>()
    };
    let expected = access(&path);
    assert!(expected[0].contains("allow read,execute"), "{expected:?}");
    document.overwrite(3, b"abc").unwrap();
    document.insert(0, b"long").unwrap();
    save(&mut document).unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"long012abc6789");
    let metadata = fs::metadata(&path).unwrap();
    assert_eq!(metadata.mode() & 0o7777, 0o754);
    assert_eq!(metadata.created().unwrap(), created);
    let value = xattr::get(&path, "com.example.note").unwrap();
    assert_eq!(value.as_deref(), Some(&b"value"[..]));
    assert_eq!(access(&path), expected);
    run("/bin/chmod", &["-N"], &path);
}

/// Fails like a volume without clones.
fn no_clone(_: &fs::File, _: &Path) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}

/// Writes a document beside its file, as on a volume without clones.
fn write_without_a_clone(document: &Document, control: &Control) -> Result<Written, Problem> {
    let volume = Volume {
        clone: no_clone,
        write_back: |_| Ok(()),
    };
    write_on(volume, document, control)
}

fn write_on(volume: Volume, document: &Document, control: &Control) -> Result<Written, Problem> {
    let template = Template {
        file: &document.file,
        metadata: document.file.metadata().unwrap(),
        is_base: true,
    };
    let target = document.path().with_file_name("copy.bin");
    document.write_with(volume, &target, Some(&template), control)
}

#[test]
fn a_file_without_a_clone_has_the_same_information() {
    let (_folder, path, _) = document(b"0123456789");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o751)).unwrap();
    xattr::set(&path, "com.example.note", b"value").unwrap();
    run("/bin/chmod", &["+a", "group:staff allow execute"], &path);
    run("/usr/bin/chflags", &["hidden"], &path);
    let mut document = Document::open(&path).unwrap();
    document.overwrite(3, b"abc").unwrap();
    let written = write_without_a_clone(&document, &Control::default()).unwrap();
    let copy = written.file.path();
    assert_eq!(fs::read(copy).unwrap(), b"012abc6789");
    assert_eq!(fs::metadata(copy).unwrap().mode() & 0o7777, 0o751);
    let value = xattr::get(copy, "com.example.note").unwrap();
    assert_eq!(value.as_deref(), Some(&b"value"[..]));
    let list = run("/bin/ls", &["-leO"], copy);
    assert!(list.contains("group:staff allow execute"), "{list}");
    assert!(list.contains("hidden"), "{list}");
    drop(written);
    assert_eq!(names(&path), ["data.bin"]);
}

#[test]
fn a_save_without_a_clone_reports_its_progress() {
    let (_folder, _, document) = document(&[7; 3 << 20]);
    let control = Control::default();
    write_without_a_clone(&document, &control).unwrap();
    let progress = control.progress().unwrap();
    assert_eq!((progress.done, progress.total), (3 << 20, Some(3 << 20)));
}

#[test]
fn a_save_without_a_clone_stops_between_two_blocks() {
    let (_folder, path, document) = document(&vec![7; 64 << 20]);
    let control = Control::default();
    let save = {
        let control = control.clone();
        thread::spawn(move || write_without_a_clone(&document, &control))
    };
    while control.progress().is_none() && !save.is_finished() {
        thread::yield_now();
    }
    control.cancel();
    let result = save.join().unwrap();
    assert!(result.is_err_and(|problem| problem.is_canceled()));
    let progress = control.progress().unwrap();
    assert!(Some(progress.done) < progress.total, "{progress:?}");
    assert_eq!(names(&path), ["data.bin"]);
}

#[test]
fn a_long_save_gives_its_bytes_to_the_disk_in_steps() {
    static STEPS: AtomicUsize = AtomicUsize::new(0);
    let count = |_: &fs::File| {
        STEPS.fetch_add(1, Ordering::Relaxed);
        Ok(())
    };
    let (_folder, path, document) = document(&vec![7; 20 << 20]);
    let volume = Volume {
        clone: no_clone,
        write_back: count,
    };
    write_on(volume, &document, &Control::default()).unwrap();
    assert_eq!(STEPS.load(Ordering::Relaxed), 2, "after 8 MB and 16 MB");

    let full = Volume {
        write_back: |_| Err(io::ErrorKind::StorageFull.into()),
        ..volume
    };
    let problem = write_on(full, &document, &Control::default()).err();
    let message = problem.unwrap().message;
    assert_eq!(message, "The disk has not enough space for copy.bin.");
    assert_eq!(names(&path), ["data.bin"]);
}

/// Fails like a volume that cannot refuse the name of another file.
fn no_free_name(file: NamedTempFile, _: &Path) -> Result<fs::File, PersistError> {
    let error = Errno::NOTSUP.into();
    Err(PersistError { error, file })
}

#[test]
fn a_new_name_never_replaces_a_file() {
    let (_folder, path, _) = document(b"earlier");
    let new = || {
        let file = NamedTempFile::with_prefix_in(".kogu-", path.parent().unwrap()).unwrap();
        fs::write(file.path(), "new").unwrap();
        file
    };
    for rename in [rename_to_free_name, no_free_name] {
        let error = give_free_name(new(), &path, rename).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read(&path).unwrap(), b"earlier");
        let target = path.with_file_name("free.bin");
        give_free_name(new(), &target, rename).unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"new");
        fs::remove_file(&target).unwrap();
        assert_eq!(names(&path), ["data.bin"]);
    }
    let other = |file, _: &Path| {
        Err(PersistError {
            error: Errno::IO.into(),
            file,
        })
    };
    let target = path.with_file_name("free.bin");
    let error = give_free_name(new(), &target, other).unwrap_err();
    assert_eq!(error.raw_os_error(), Some(5));
    assert_eq!(names(&path), ["data.bin"]);
}

#[test]
fn a_compressed_file_without_a_clone_has_the_new_content() {
    let (_folder, path, _) = document(&[b'a'; 200_000]);
    let compressed = path.with_file_name("compressed.bin");
    let output = Command::new("/usr/bin/ditto")
        .arg("--hfsCompression")
        .args([&path, &compressed])
        .output();
    assert!(output.unwrap().status.success());
    let mut document = Document::open(&compressed).unwrap();
    document.remove(100_000..200_000).unwrap();
    document.overwrite(0, b"b").unwrap();
    let written = write_without_a_clone(&document, &Control::default()).unwrap();
    let copy = written.file.path();
    let mut expected = vec![b'a'; 100_000];
    expected[0] = b'b';
    assert_eq!(fs::read(copy).unwrap(), expected);
    // The compressed bytes are in hidden attributes, and the new content needs none.
    let list = run("/bin/ls", &["-lO"], copy);
    assert!(!list.contains("compressed"), "{list}");
    for name in ["com.apple.decmpfs", "com.apple.ResourceFork"] {
        assert_eq!(xattr::get(copy, name).unwrap(), None, "{name}");
    }
}

#[test]
fn a_file_with_a_compression_of_the_file_system_can_change() {
    let (_folder, path, _) = document(&[b'a'; 200_000]);
    let compressed = path.with_file_name("compressed.bin");
    let output = Command::new("/usr/bin/ditto")
        .arg("--hfsCompression")
        .args([&path, &compressed])
        .output();
    assert!(output.unwrap().status.success());
    let mut document = Document::open(&compressed).unwrap();
    document.overwrite(100_000, b"bc").unwrap();
    save(&mut document).unwrap();
    let mut expected = vec![b'a'; 200_000];
    expected[100_000..100_002].copy_from_slice(b"bc");
    assert_eq!(fs::read(&compressed).unwrap(), expected);
}

#[test]
fn a_save_changes_the_target_of_a_link() {
    let (_folder, path, _) = document(b"0123");
    let link = path.with_file_name("link");
    symlink(&path, &link).unwrap();
    let mut document = Document::open(&link).unwrap();
    assert_eq!(document.path(), path);
    document.overwrite(0, b"a").unwrap();
    save(&mut document).unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"a123");
    assert_eq!(fs::read_link(&link).unwrap(), path);
}

#[test]
fn a_file_that_another_program_changed_stays() {
    let (_folder, path, mut document) = document(b"0123");
    document.overwrite(0, b"a").unwrap();
    fs::write(&path, b"other").unwrap();
    let problem = save(&mut document).unwrap_err();
    assert_eq!(problem.message, "Another program changed data.bin.");
    assert_eq!(fs::read(&path).unwrap(), b"other");
    // An editor often replaces the file, and the new file can have the same size.
    let new = path.with_file_name("new");
    fs::write(&new, b"9999").unwrap();
    fs::rename(&new, &path).unwrap();
    assert!(save(&mut document).is_err());
    assert_eq!(fs::read(&path).unwrap(), b"9999");
    assert_eq!(names(&path), ["data.bin"]);
    fs::remove_file(&path).unwrap();
    assert!(save(&mut document).is_err());
    assert!(!path.exists() && document.is_changed());
}

#[test]
fn a_protected_file_stays() {
    let (_folder, path, mut document) = document(b"0123");
    document.overwrite(0, b"a").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o444)).unwrap();
    let problem = save(&mut document).unwrap_err();
    assert_eq!(
        problem.message,
        "The permissions of data.bin do not allow a change."
    );
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    run("/usr/bin/chflags", &["uchg"], &path);
    let problem = save(&mut document).unwrap_err();
    run("/usr/bin/chflags", &["nouchg"], &path);
    assert_eq!(problem.message, "data.bin is locked.");
    assert_eq!(fs::read(&path).unwrap(), b"0123");
    assert_eq!(names(&path), ["data.bin"]);
    save(&mut document).unwrap();
}

#[test]
fn a_locked_file_can_change_after_its_unlock() {
    // The Finder sets the first flag. A log can have the second one.
    for flag in ["uchg", "uappnd"] {
        let (_folder, path, _) = document(b"0123");
        run("/usr/bin/chflags", &[flag], &path);
        let document = Document::open(&path);
        let problem = document.and_then(|mut document| {
            document.overwrite(0, b"a")?;
            let problem = save(&mut document).unwrap_err();
            Ok((document, problem))
        });
        run("/usr/bin/chflags", &[&format!("no{flag}")], &path);
        let (mut document, problem) = problem.unwrap();
        assert_eq!(problem.message, "data.bin is locked.");
        assert!(!document.is_outdated());
        save(&mut document).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"a123");
        assert_eq!(names(&path), ["data.bin"]);
    }
}

#[test]
fn a_document_without_a_copy_can_have_another_name_after_an_unlock() {
    let (_folder, path, _) = document(b"0123");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    run("/usr/bin/chflags", &["uchg"], &path);
    let document = Document::open_with(&path, &path.with_file_name("missing"));
    run("/usr/bin/chflags", &["nouchg"], &path);
    let mut document = document.unwrap();
    document.overwrite(0, b"a").unwrap();
    assert!(document.is_outdated());
    let present = document.save_as(&path, &Control::default());
    for problem in [save(&mut document), present].map(Result::unwrap_err) {
        assert_eq!(
            problem.message,
            "Kogu cannot check whether another program changed data.bin."
        );
        assert_eq!(problem.hint, "Save the document with another name.");
    }
    assert_eq!(fs::read(&path).unwrap(), b"0123");
    let copy = path.with_file_name("copy.bin");
    document.save_as(&copy, &Control::default()).unwrap();
    assert_eq!(fs::read(&copy).unwrap(), b"a123");
    // The copy of a private file is also private.
    assert_eq!(fs::metadata(&copy).unwrap().mode() & 0o777, 0o600);
    assert_eq!(names(&path), ["copy.bin", "data.bin"]);
}

#[test]
fn a_file_that_nobody_can_delete_stays() {
    let (_folder, path, mut document) = document(b"0123");
    document.overwrite(0, b"a").unwrap();
    run("/bin/chmod", &["+a", "everyone deny delete"], &path);
    let result = save(&mut document);
    let copy = path.with_file_name("copy.bin");
    let copied = document.save_as(&copy, &Control::default());
    run("/bin/chmod", &["-N"], &path);
    assert!(result.is_err());
    assert_eq!(copied.unwrap().size, 4);
    assert_eq!(fs::read(&path).unwrap(), b"0123");
    assert_eq!(fs::read(&copy).unwrap(), b"a123");
    assert_eq!(names(&path), ["copy.bin", "data.bin"]);
}

#[test]
fn a_canceled_save_changes_nothing() {
    let (_folder, path, mut document) = document(b"0123");
    document.overwrite(0, b"a").unwrap();
    let control = Control::default();
    control.cancel();
    assert!(document.save(&control).unwrap_err().is_canceled());
    assert_eq!(fs::read(&path).unwrap(), b"0123");
    assert_eq!(names(&path), ["data.bin"]);
    assert!(document.is_changed());
}

#[test]
fn a_document_can_have_another_name() {
    let (_folder, path, mut document) = document(b"0123");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
    document.overwrite(0, b"a").unwrap();
    let copy = path.with_file_name("copy.bin");
    document.save_as(&copy, &Control::default()).unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"0123");
    assert_eq!(fs::read(&copy).unwrap(), b"a123");
    assert_eq!(fs::metadata(&copy).unwrap().mode() & 0o777, 0o700);
    assert_eq!(document.path(), copy);
    // The next save changes the copy.
    document.overwrite(1, b"b").unwrap();
    save(&mut document).unwrap();
    assert_eq!(fs::read(&copy).unwrap(), b"ab23");
    // An existing file keeps its permissions.
    let other = path.with_file_name("other.bin");
    fs::write(&other, b"longer than the document").unwrap();
    fs::set_permissions(&other, fs::Permissions::from_mode(0o600)).unwrap();
    document.save_as(&other, &Control::default()).unwrap();
    assert_eq!(fs::read(&other).unwrap(), b"ab23");
    assert_eq!(fs::metadata(&other).unwrap().mode() & 0o777, 0o600);
    assert_eq!(names(&path), ["copy.bin", "data.bin", "other.bin"]);
    let missing = path.with_file_name("missing").join("file");
    assert!(document.save_as(&missing, &Control::default()).is_err());
}

#[test]
fn a_deleted_file_can_have_another_name() {
    let (_folder, path, mut document) = document(b"0123");
    document.overwrite(0, b"a").unwrap();
    fs::remove_file(&path).unwrap();
    let copy = path.with_file_name("copy.bin");
    document.save_as(&copy, &Control::default()).unwrap();
    assert_eq!(fs::read(&copy).unwrap(), b"a123");
}

#[test]
fn a_save_reports_other_names_of_the_file() {
    let (_folder, path, mut document) = document(b"0123");
    let other = path.with_file_name("hard link");
    fs::hard_link(&path, &other).unwrap();
    document.overwrite(0, b"a").unwrap();
    assert_eq!(save(&mut document).unwrap().other_names, 1);
    assert_eq!(fs::read(&path).unwrap(), b"a123");
    assert_eq!(fs::read(&other).unwrap(), b"0123");
}

/// Opens a document that reads the file itself, as on a volume without clones.
fn document_without_a_copy(content: &[u8]) -> (TempDir, PathBuf, Document) {
    let (folder, path, _) = document(content);
    let document = Document::open_with(&path, &path.with_file_name("missing")).unwrap();
    (folder, path, document)
}

fn all(document: &Document) -> Vec<u8> {
    document.content().read(0..u64::MAX).unwrap()
}

/// Changes the bytes of a file at their place, and restores the time of the last change.
fn change_secretly(path: &Path, content: &[u8]) {
    let time = fs::metadata(path).unwrap().modified().unwrap();
    fs::write(path, content).unwrap();
    let file = fs::File::options().write(true).open(path).unwrap();
    file.set_modified(time).unwrap();
}

#[test]
fn a_document_keeps_the_content_from_its_start() {
    let (_folder, path, mut document) = document(b"AAAAAAAAAA");
    document.overwrite(0, b"xy").unwrap();
    // The program writes into the same file, and does not replace it.
    fs::write(&path, b"BBBBBBBBBBBB").unwrap();
    assert_eq!(all(&document), b"xyAAAAAAAA");
    assert!(save(&mut document).is_err());
    assert_eq!(fs::read(&path).unwrap(), b"BBBBBBBBBBBB");
    let copy = path.with_file_name("copy.bin");
    document.save_as(&copy, &Control::default()).unwrap();
    assert_eq!(fs::read(&copy).unwrap(), b"xyAAAAAAAA");
    document.undo();
    assert_eq!(all(&document), b"AAAAAAAAAA");
    assert_eq!(names(&path), ["copy.bin", "data.bin"]);
}

#[test]
fn a_step_back_after_a_save_restores_the_old_bytes() {
    let (_folder, path, mut document) = document(b"\xee234");
    document.overwrite(0, b"1").unwrap();
    let copy = path.with_file_name("copy.bin");
    document.save_as(&copy, &Control::default()).unwrap();
    fs::write(&path, b"\xff\xff\xff\xff").unwrap();
    // The new file can also change.
    fs::write(&copy, b"\xdd\xdd\xdd\xdd").unwrap();
    assert_eq!(all(&document), b"1234");
    document.undo();
    assert_eq!(all(&document), b"\xee234");
    assert!(document.is_outdated());
}

#[test]
fn a_change_with_the_old_time_is_a_change() {
    let (_folder, path, mut document) = document(b"0123");
    document.overwrite(0, b"a").unwrap();
    change_secretly(&path, b"4567");
    assert!(document.is_outdated());
    assert!(save(&mut document).is_err());
    assert_eq!(fs::read(&path).unwrap(), b"4567");
}

#[test]
fn new_information_about_the_file_is_no_change() {
    let (_folder, path, mut document) = document(b"0123");
    xattr::set(&path, "com.example.note", b"new").unwrap();
    assert!(!document.is_outdated());
    document.overwrite(0, b"a").unwrap();
    save(&mut document).unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"a123");
    let value = xattr::get(&path, "com.example.note").unwrap();
    assert_eq!(value.as_deref(), Some(&b"new"[..]));
}

#[test]
fn a_document_without_a_copy_writes_no_mixed_content() {
    let (_folder, path, mut document) = document_without_a_copy(b"AAAAAAAAAA");
    document.overwrite(0, b"xy").unwrap();
    fs::write(&path, b"BBBBBBBBBB").unwrap();
    let copy = path.with_file_name("copy.bin");
    let problem = document.save_as(&copy, &Control::default()).unwrap_err();
    assert_eq!(
        problem.message,
        "Another program changed data.bin while it was open, so Kogu no longer has the old \
         content."
    );
    fs::write(&copy, b"other").unwrap();
    assert!(document.save_as(&copy, &Control::default()).is_err());
    assert!(document.save_as(&path, &Control::default()).is_err());
    assert_eq!(fs::read(&copy).unwrap(), b"other");
    assert_eq!(fs::read(&path).unwrap(), b"BBBBBBBBBB");
    assert_eq!(names(&path), ["copy.bin", "data.bin"]);
}

#[test]
fn a_document_without_a_copy_does_not_replace_a_secret_change() {
    let (_folder, path, mut document) = document_without_a_copy(b"AAAAAAAAAA");
    document.overwrite(0, b"xy").unwrap();
    change_secretly(&path, b"BBBBBBBBBB");
    assert!(save(&mut document).is_err());
    assert!(document.save_as(&path, &Control::default()).is_err());
    assert_eq!(fs::read(&path).unwrap(), b"BBBBBBBBBB");
}

#[test]
fn a_document_without_a_copy_survives_the_removal_of_its_file() {
    for is_moved in [false, true] {
        let (_folder, path, mut document) = document_without_a_copy(b"0123");
        document.overwrite(0, b"a").unwrap();
        if is_moved {
            fs::rename(&path, path.with_file_name("moved.bin")).unwrap();
        } else {
            fs::remove_file(&path).unwrap();
        }
        let copy = path.with_file_name("copy.bin");
        document.save_as(&copy, &Control::default()).unwrap();
        assert_eq!(fs::read(&copy).unwrap(), b"a123");
        document.overwrite(1, b"b").unwrap();
        save(&mut document).unwrap();
        assert_eq!(fs::read(&copy).unwrap(), b"ab23");
    }
}

#[test]
fn no_copy_of_the_file_stays_in_the_temporary_folder() {
    let (_folder, path, _) = document(b"0123");
    let temporary = tempfile::tempdir().unwrap();
    let is_empty = || fs::read_dir(temporary.path()).unwrap().next().is_none();
    let mut document = Document::open_with(&path, temporary.path()).unwrap();
    assert!(is_empty());
    document.overwrite(0, b"a").unwrap();
    save(&mut document).unwrap();
    assert!(is_empty());
    // A clone of a locked file is also locked, and the app must unlock it first.
    run("/usr/bin/chflags", &["uchg,uappnd"], &path);
    let document = Document::open_with(&path, temporary.path());
    run("/usr/bin/chflags", &["nouchg,nouappnd"], &path);
    let document = document.unwrap();
    assert!(document.base.is_clone);
    assert_eq!(all(&document), b"a123");
    assert!(is_empty());
}

#[test]
fn an_unreadable_copy_of_a_locked_file_does_not_stay() {
    let (_folder, path, _) = document(b"0123");
    let temporary = tempfile::tempdir().unwrap();
    let file = Arc::new(fs::File::open(&path).unwrap());
    // The copy has the same permissions, so the app cannot open it.
    fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
    run("/usr/bin/chflags", &["uchg"], &path);
    let base = base::Base::new(&file, &file.metadata().unwrap(), temporary.path());
    run("/usr/bin/chflags", &["nouchg"], &path);
    assert!(!base.is_clone);
    assert!(fs::read_dir(temporary.path()).unwrap().next().is_none());
}

#[test]
fn a_locked_file_with_a_compression_has_a_copy() {
    let (_folder, path, _) = document(&[b'a'; 200_000]);
    let compressed = path.with_file_name("compressed.bin");
    let output = Command::new("/usr/bin/ditto")
        .arg("--hfsCompression")
        .args([&path, &compressed])
        .output();
    assert!(output.unwrap().status.success());
    run("/usr/bin/chflags", &["uchg"], &compressed);
    let document = Document::open(&compressed);
    run("/usr/bin/chflags", &["nouchg"], &compressed);
    let document = document.unwrap();
    assert!(document.base.is_clone);
    assert_eq!(all(&document), [b'a'; 200_000]);
    assert!(!document.is_outdated());
}
