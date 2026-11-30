pub struct Account {
    pub private_key_pem: String,
    pub signing_key: Vec<u8>,
}

pub struct APIKey(String);
