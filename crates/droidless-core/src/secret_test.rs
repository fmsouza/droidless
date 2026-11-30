use super::*;

#[test]
fn debug_is_redacted_when_a_struct_holds_a_secret() {
    // Arrange
    #[derive(Debug)]
    struct Login {
        user: &'static str,
        password: Secret,
    }
    let login = Login {
        user: "ana",
        password: Secret::from(String::from("hunter2")),
    };
    // Act
    let text = format!("{login:?} {}", login.password);
    // Assert
    assert!(!text.contains("hunter2"));
    assert_eq!(text.matches("<redacted>").count(), 2);
    assert!(text.contains(login.user));
}

#[test]
fn expose_returns_the_bytes_when_asked() {
    // Arrange
    let secret = Secret::new(vec![1, 2, 3]);
    // Act
    let bytes = secret.expose();
    // Assert
    assert_eq!(bytes, [1, 2, 3]);
}

#[test]
fn deserialize_fills_a_secret_field_when_given_json_with_escapes() {
    // Arrange
    #[derive(Debug, serde::Deserialize)]
    struct Key {
        client_email: String,
        private_key: Secret,
    }
    let json = br#"{"client_email":"a@b","private_key":"-----BEGIN\nabc\n"}"#;
    // Act
    let key: Key = serde_json::from_slice(json).expect("valid key file");
    // Assert
    assert_eq!(key.client_email, "a@b");
    assert_eq!(key.private_key.expose(), b"-----BEGIN\nabc\n");
    assert!(!format!("{key:?}").contains("abc"));
}
