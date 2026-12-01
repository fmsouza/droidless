pub struct Limits {
    pub max_tokens: u32,
    pub has_password: bool,
    pub keystore: PathBuf,
    pub tokens: HashMap<String, Secret>,
    pub parts: [Secret; 2],
}
