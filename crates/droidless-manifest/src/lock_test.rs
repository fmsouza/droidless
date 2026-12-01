use super::*;

const A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const C: &str = "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc";

#[test]
fn media_lock_reads_back_the_same_entries_when_rendered_then_parsed() {
    // Arrange
    let mut lock = MediaLock::default();
    lock.insert(B.to_string(), C.to_string());
    lock.insert(A.to_string(), C.to_string());
    // Act
    let text = lock.render();
    let again = MediaLock::parse(&text, "play/media.lock").unwrap();
    // Assert
    assert_eq!(again, lock);
    assert!(text.starts_with(
        "# droidless: Play's SHA-256 for images it stores differently from the file. Commit this file.\n"
    ));
    assert_eq!(text.lines().nth(1), Some(format!("{A} {C}").as_str()));
    assert_eq!(text.lines().nth(2), Some(format!("{B} {C}").as_str()));
}

#[test]
fn media_lock_maps_a_local_hash_when_it_has_an_entry() {
    // Arrange
    let mut lock = MediaLock::default();
    lock.insert(A.to_string(), B.to_string());
    // Act / Assert
    assert_eq!(lock.play_hash(A), B);
    assert_eq!(lock.play_hash(C), C);
    assert!(!lock.is_empty());
    assert!(MediaLock::default().is_empty());
}

#[test]
fn media_lock_keeps_only_the_wanted_entries_when_retained() {
    // Arrange
    let mut lock = MediaLock::default();
    lock.insert(A.to_string(), C.to_string());
    lock.insert(B.to_string(), C.to_string());
    // Act
    lock.retain(&BTreeSet::from([A.to_string()]));
    // Assert
    assert_eq!(lock.play_hash(A), C);
    assert_eq!(lock.play_hash(B), B);
}

#[test]
fn media_lock_skips_blank_and_comment_lines_when_parsed() {
    // Arrange
    let text = format!("# note\n\n{A} {B}\n  \n");
    // Act
    let lock = MediaLock::parse(&text, "play/media.lock").unwrap();
    // Assert
    assert_eq!(lock.play_hash(A), B);
}

#[test]
fn media_lock_is_a_config_error_naming_the_line_when_it_is_not_two_hashes() {
    // Arrange
    let text = format!("# note\n{A} not-a-hash\n");
    // Act
    let error = MediaLock::parse(&text, "play/media.lock").unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 10);
    assert_eq!(
        error.to_string(),
        "[config] play/media.lock line 2 is not two SHA-256 hashes — fix the line or delete the file, then run droidless store pull"
    );
    assert!(MediaLock::parse(&format!("{A}\n"), "play/media.lock").is_err());
    assert!(MediaLock::parse(&format!("{A} {B} {C}\n"), "play/media.lock").is_err());
}

#[test]
fn data_safety_lock_reads_back_the_hash_when_rendered_then_parsed() {
    // Arrange / Act
    let text = render_data_safety_lock(A);
    // Assert
    assert_eq!(text, format!("{A}\n"));
    assert_eq!(
        parse_data_safety_lock(&text, "play/data-safety.lock").unwrap(),
        A
    );
}

#[test]
fn data_safety_lock_is_a_config_error_when_it_is_not_one_hash() {
    // Arrange / Act
    let error = parse_data_safety_lock("nope\n", "play/data-safety.lock").unwrap_err();
    // Assert
    assert_eq!(error.exit_code(), 10);
    assert!(
        error
            .to_string()
            .starts_with("[config] play/data-safety.lock is not a SHA-256 hash — ")
    );
}
