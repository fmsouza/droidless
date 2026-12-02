use std::cell::Cell;
use std::collections::BTreeMap;
use std::fs;

use tempfile::TempDir;

use super::*;
use crate::{Adapter, Kind, MemoryStore, Metadata};

fn entry(name: &str) -> Entry {
    Entry {
        name: EntryName::parse(name).unwrap(),
        metadata: Metadata {
            kind: Kind::Generic,
            developer: None,
            created: 1,
            expires: None,
            fields: BTreeMap::new(),
        },
    }
}

fn store_with(entries: &[(&str, &str)]) -> Arc<MemoryStore> {
    let store = Arc::new(MemoryStore::new(Adapter::Vault));
    for (name, value) in entries {
        store
            .put(&entry(name), &Secret::new(value.as_bytes().to_vec()))
            .unwrap();
    }
    store
}

fn env(pairs: &[(&str, &str)]) -> Env {
    Env::from_pairs(pairs.iter().copied())
}

fn password(bytes: &[u8]) -> Resolved {
    Resolved {
        secret: Secret::new(bytes.to_vec()),
        source: Source::Env("PW".to_owned()),
        entry: None,
    }
}

#[test]
fn resolve_prefers_the_variable_then_the_file_then_the_store_when_all_three_exist() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("key");
    fs::write(&path, "from file\n").unwrap();
    let path_text = path.to_str().unwrap();
    let store = store_with(&[("K", "from store")]);
    let opened = Cell::new(0);
    let open = || {
        opened.set(opened.get() + 1);
        Ok(Arc::clone(&store) as Arc<dyn SecretStore>)
    };
    let all = env(&[("K", "from env"), ("K_FILE", path_text)]);
    let file_and_store = env(&[("K_FILE", path_text)]);
    let store_only = env(&[]);
    // Act
    let first = Resolver::new(&all, open)
        .resolve("K", None)
        .unwrap()
        .unwrap();
    let second = Resolver::new(&file_and_store, open)
        .resolve("K", None)
        .unwrap()
        .unwrap();
    let third = Resolver::new(&store_only, open)
        .resolve("K", None)
        .unwrap()
        .unwrap();
    // Assert
    assert_eq!(first.secret.expose(), b"from env");
    assert_eq!(first.source, Source::Env("K".to_owned()));
    assert_eq!(second.secret.expose(), b"from file\n");
    assert_eq!(second.source, Source::File(path));
    assert_eq!(third.secret.expose(), b"from store");
    assert_eq!(third.source, Source::Store(entry("K").name));
    assert_eq!(third.entry, Some(entry("K")));
    assert_eq!(opened.get(), 1);
}

#[test]
fn resolve_skips_an_empty_variable_when_a_file_is_named() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("key");
    fs::write(&path, [0xff, 0x00, 0x80]).unwrap();
    let env = env(&[("K", ""), ("K_FILE", path.to_str().unwrap())]);
    let resolver = Resolver::new(&env, || panic!("the store must stay closed"));
    // Act
    let resolved = resolver.resolve("K", None).unwrap().unwrap();
    // Assert
    assert_eq!(resolved.secret.expose(), [0xff, 0x00, 0x80]);
}

#[test]
fn resolve_is_none_and_opens_nothing_when_the_store_is_forbidden() {
    // Arrange
    let env = env(&[("DROIDLESS_NO_SECRET_STORE", "1")]);
    let resolver = Resolver::new(&env, || panic!("the store must stay closed"));
    // Act
    let resolved = resolver.resolve("K", Some("1")).unwrap();
    // Assert
    assert!(resolved.is_none());
}

#[test]
fn resolve_is_a_config_error_when_the_file_cannot_be_read() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let missing = dir.path().join("absent");
    let env = env(&[("K_FILE", missing.to_str().unwrap())]);
    let resolver = Resolver::new(&env, || panic!("the store must stay closed"));
    // Act
    let error = resolver.resolve("K", None).unwrap_err();
    // Assert
    let text = error.to_string();
    assert_eq!(error.exit_code(), 10);
    let start = format!(
        "[config] K_FILE names {}, which cannot be read: ",
        missing.display()
    );
    assert!(text.starts_with(&start), "{text}");
    assert!(
        text.ends_with(" — check the path and its permissions"),
        "{text}"
    );
}

#[test]
fn resolve_takes_the_only_entry_of_that_name_when_no_developer_is_given() {
    // Arrange
    let store = store_with(&[("K@7", "seven"), ("OTHER", "x")]);
    let env = env(&[]);
    let resolver = Resolver::new(&env, || Ok(Arc::clone(&store) as Arc<dyn SecretStore>));
    // Act
    let resolved = resolver.resolve("K", None).unwrap().unwrap();
    // Assert
    assert_eq!(resolved.secret.expose(), b"seven");
    assert_eq!(resolved.source, Source::Store(entry("K@7").name));
}

#[test]
fn resolve_is_a_usage_error_naming_the_entries_when_several_developers_have_one() {
    // Arrange
    let store = store_with(&[("K@1", "one"), ("K@2", "two")]);
    let env = env(&[]);
    let resolver = Resolver::new(&env, || Ok(Arc::clone(&store) as Arc<dyn SecretStore>));
    // Act
    let error = resolver.resolve("K", None).unwrap_err();
    // Assert
    assert_eq!(
        error.to_string(),
        "[usage] several entries are named K (K@1, K@2) — pass --developer"
    );
}

#[test]
fn resolve_never_uses_another_developers_entry_when_a_developer_is_given() {
    // Arrange
    let store = store_with(&[("K@2", "two")]);
    let env = env(&[]);
    let resolver = Resolver::new(&env, || Ok(Arc::clone(&store) as Arc<dyn SecretStore>));
    // Act
    let resolved = resolver.resolve("K", Some("1")).unwrap();
    // Assert
    assert!(resolved.is_none());
}

#[test]
fn resolve_falls_back_to_the_bare_entry_when_the_developer_has_none() {
    // Arrange
    let store = store_with(&[("K", "bare"), ("K@2", "two")]);
    let env = env(&[]);
    let resolver = Resolver::new(&env, || Ok(Arc::clone(&store) as Arc<dyn SecretStore>));
    // Act
    let for_one = resolver.resolve("K", Some("1")).unwrap().unwrap();
    let for_two = resolver.resolve("K", Some("2")).unwrap().unwrap();
    // Assert
    assert_eq!(for_one.secret.expose(), b"bare");
    assert_eq!(for_two.secret.expose(), b"two");
}

#[test]
fn resolve_is_none_when_the_store_has_no_entry_of_that_name() {
    // Arrange
    let store = store_with(&[("OTHER", "x")]);
    let env = env(&[]);
    let resolver = Resolver::new(&env, || Ok(Arc::clone(&store) as Arc<dyn SecretStore>));
    // Act
    let resolved = resolver.resolve("K", None).unwrap();
    // Assert
    assert!(resolved.is_none());
}

#[test]
fn as_password_drops_one_line_ending_when_the_file_ends_with_it() {
    // Arrange
    let unix = password(b"pw\n");
    let windows = password(b"pw\r\n");
    let two = password(b"pw\n\n");
    let none = password(b"pw");
    // Act
    let results = [&unix, &windows, &two, &none].map(|r| r.as_password());
    // Assert
    assert_eq!(results[0].expose(), b"pw");
    assert_eq!(results[1].expose(), b"pw");
    assert_eq!(results[2].expose(), b"pw\n");
    assert_eq!(results[3].expose(), b"pw");
}

#[test]
fn resolve_reads_the_store_when_the_file_variable_is_empty() {
    // Arrange
    let store = store_with(&[("K", "from store")]);
    let env = env(&[("K_FILE", "")]);
    let resolver = Resolver::new(&env, || Ok(Arc::clone(&store) as Arc<dyn SecretStore>));
    // Act
    let resolved = resolver.resolve("K", None).unwrap().unwrap();
    // Assert
    assert_eq!(resolved.secret.expose(), b"from store");
    assert_eq!(resolved.source, Source::Store(entry("K").name));
}

#[test]
fn resolve_is_a_config_error_when_the_file_is_over_the_stores_limit() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("big");
    fs::write(&path, vec![7_u8; crate::store::VALUE_MAX + 1]).unwrap();
    let env = env(&[("K_FILE", path.to_str().unwrap())]);
    let resolver = Resolver::new(&env, || panic!("the store must stay closed"));
    // Act
    let error = resolver.resolve("K", None).unwrap_err();
    // Assert
    let text = error.to_string();
    assert_eq!(error.exit_code(), 10);
    assert!(text.contains(&path.display().to_string()), "{text}");
    assert!(text.contains("is larger than 1048576 bytes"), "{text}");
}

#[test]
fn resolve_outside_store_reads_the_file_and_never_opens_the_store_when_no_variable_is_set() {
    // Arrange
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("key");
    fs::write(&path, "from file\n").unwrap();
    let with_file = env(&[("K_FILE", path.to_str().unwrap())]);
    let empty = env(&[]);
    let open = || -> Result<Arc<dyn SecretStore>> { panic!("the store must stay closed") };
    // Act
    let from_file = Resolver::new(&with_file, open)
        .resolve_outside_store("K")
        .unwrap()
        .unwrap();
    let absent = Resolver::new(&empty, open)
        .resolve_outside_store("K")
        .unwrap();
    // Assert
    assert_eq!(from_file.as_password().expose(), b"from file");
    assert_eq!(from_file.source, Source::File(path));
    assert!(absent.is_none());
}

#[test]
fn locate_finds_a_store_entry_without_reading_its_value_when_only_the_store_holds_it() {
    // Arrange
    let store = store_with(&[("K", "from store")]);
    let none = env(&[]);
    let open = || Ok(Arc::clone(&store) as Arc<dyn SecretStore>);
    // Act
    let located = Resolver::new(&none, open)
        .locate("K", None)
        .unwrap()
        .unwrap();
    // Assert
    assert_eq!(
        located.source,
        Source::Store(EntryName::parse("K").unwrap())
    );
    assert_eq!(located.entry, "K");
    assert_eq!(store.gets(), 0);
}

#[test]
fn locate_takes_the_environment_name_first_when_both_hold_it() {
    // Arrange
    let store = store_with(&[("K", "from store")]);
    let both = env(&[("K", "from env")]);
    let open = || Ok(Arc::clone(&store) as Arc<dyn SecretStore>);
    // Act
    let located = Resolver::new(&both, open)
        .locate("K", None)
        .unwrap()
        .unwrap();
    // Assert
    assert_eq!(located.source, Source::Env("K".to_owned()));
    assert_eq!(located.entry, "K");
}

#[test]
fn locate_names_the_file_without_reading_it_when_the_file_variable_is_set() {
    // Arrange
    let store = store_with(&[]);
    let named = env(&[("K_FILE", "/no/such/file")]);
    let open = || Ok(Arc::clone(&store) as Arc<dyn SecretStore>);
    // Act
    let located = Resolver::new(&named, open)
        .locate("K", None)
        .unwrap()
        .unwrap();
    // Assert
    assert_eq!(located.source, Source::File(PathBuf::from("/no/such/file")));
    assert_eq!(located.entry, "K_FILE");
}

#[test]
fn locate_is_none_when_nothing_holds_the_name() {
    // Arrange
    let store = store_with(&[("OTHER", "x")]);
    let none = env(&[]);
    let open = || Ok(Arc::clone(&store) as Arc<dyn SecretStore>);
    // Act
    let located = Resolver::new(&none, open).locate("K", None).unwrap();
    // Assert
    assert!(located.is_none());
}
