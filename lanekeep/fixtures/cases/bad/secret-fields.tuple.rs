pub struct RefreshToken(String);

pub enum Auth {
    Password(String),
    Anonymous,
}
