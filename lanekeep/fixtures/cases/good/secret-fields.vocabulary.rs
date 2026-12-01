pub struct S {
    pub cookies: Vec<Secret>,
    pub data_key: Option<Secret>,
    pub private_key_id: String,
    pub token_uri: String,
    pub keystore_path: String,
    pub next_page_token: String,
    pub page_token: Option<String>,
    pub previous_page_token: Option<String>,
    pub all: Option<Vec<Secret>>,
}

pub struct RefreshToken(Secret);

pub enum Auth {
    Password(Secret),
    Anonymous,
}
