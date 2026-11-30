pub struct Keystore {
    pub path: String,
    pub store_password: Secret,
    pub key_password: Option<droidless_core::Secret>,
    pub next_page_token: Option<String>,
}

pub struct TokenRequest<'a> {
    pub private_key: &'a Secret,
    pub access_token: Option<&'a crate::Secret>,
}
