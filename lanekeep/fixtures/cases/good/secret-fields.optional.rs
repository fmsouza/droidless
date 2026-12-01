pub struct Limits {
    pub max_tokens: Option<u32>,
    pub keystore: Option<PathBuf>,
    pub token_timeout: Option<Duration>,
    pub has_password: Option<bool>,
}
