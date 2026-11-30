pub struct Vault {
    pub data_key: Mutex<Option<Secret>>,
    pub api_key: Arc<RwLock<Secret>>,
    pub passphrase: Box<Option<droidless_core::Secret>>,
    pub token: OnceLock<crate::Secret>,
}
