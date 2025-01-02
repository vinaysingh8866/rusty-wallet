use aes_gcm::{
    aead::{Aead, KeyInit},
    Aes256Gcm, Nonce,
};
use anyhow::Result;
use ethers::{
    signers::{LocalWallet, Signer},
    types::Address,
};
use pbkdf2::{
    password_hash::{PasswordHasher, SaltString},
    Pbkdf2,
};
use rand::{rngs::OsRng, RngCore};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, path::PathBuf};
use thiserror::Error;

const SALT_LENGTH: usize = 32;
const NONCE_LENGTH: usize = 12;

#[derive(Error, Debug)]
pub enum WalletError {
    #[error("Wallet with alias {0} already exists")]
    WalletExists(String),
    #[error("Wallet with alias {0} not found")]
    WalletNotFound(String),
    #[error("Invalid private key")]
    InvalidPrivateKey,
    #[error("Encryption error: {0}")]
    EncryptionError(String),
    #[error("Decryption error: {0}")]
    DecryptionError(String),
}

#[derive(Debug, Serialize, Deserialize)]
pub struct EncryptedData {
    pub ciphertext: String,
    pub salt: String,
    pub nonce: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct WalletInfo {
    pub address: Address,
    pub encrypted_key: EncryptedData,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct WalletStore {
    wallets: HashMap<String, WalletInfo>,
}

impl WalletStore {
    pub fn new() -> Self {
        Self {
            wallets: HashMap::new(),
        }
    }

    pub fn load() -> Result<Self> {
        let path = Self::get_wallet_path()?;
        if !path.exists() {
            return Ok(Self::new());
        }
        let content = std::fs::read_to_string(path)?;
        Ok(serde_json::from_str(&content)?)
    }

    pub fn save(&self) -> Result<()> {
        let path = Self::get_wallet_path()?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let content = serde_json::to_string_pretty(self)?;
        std::fs::write(path, content)?;
        Ok(())
    }

    fn get_wallet_path() -> Result<PathBuf> {
        let mut path = dirs::home_dir().ok_or_else(|| anyhow::anyhow!("Could not find home directory"))?;
        path.push(".rusty-wallet");
        path.push("wallets.json");
        Ok(path)
    }

    fn encrypt_private_key(private_key: &[u8], password: &str) -> Result<EncryptedData> {
        let mut salt = [0u8; SALT_LENGTH];
        OsRng.fill_bytes(&mut salt);
        
        let salt_string = SaltString::encode_b64(&salt).map_err(|e| WalletError::EncryptionError(e.to_string()))?;
        
        let key = Pbkdf2
            .hash_password(password.as_bytes(), &salt_string)
            .map_err(|e| WalletError::EncryptionError(e.to_string()))?
            .hash
            .ok_or_else(|| WalletError::EncryptionError("No hash generated".to_string()))?
            .as_bytes()
            .to_vec();

        let cipher = Aes256Gcm::new_from_slice(&key[..32])
            .map_err(|e| WalletError::EncryptionError(e.to_string()))?;

        let mut nonce_bytes = [0u8; NONCE_LENGTH];
        OsRng.fill_bytes(&mut nonce_bytes);
        let nonce = Nonce::from_slice(&nonce_bytes);

        let ciphertext = cipher
            .encrypt(nonce, private_key)
            .map_err(|e| WalletError::EncryptionError(e.to_string()))?;

        Ok(EncryptedData {
            ciphertext: hex::encode(ciphertext),
            salt: hex::encode(salt),
            nonce: hex::encode(nonce_bytes),
        })
    }

    fn decrypt_private_key(encrypted_data: &EncryptedData, password: &str) -> Result<Vec<u8>> {
        let salt = hex::decode(&encrypted_data.salt)
            .map_err(|e| WalletError::DecryptionError(e.to_string()))?;
        let salt_string = SaltString::encode_b64(&salt)
            .map_err(|e| WalletError::DecryptionError(e.to_string()))?;

        let key = Pbkdf2
            .hash_password(password.as_bytes(), &salt_string)
            .map_err(|e| WalletError::DecryptionError(e.to_string()))?
            .hash
            .ok_or_else(|| WalletError::DecryptionError("No hash generated".to_string()))?
            .as_bytes()
            .to_vec();

        let cipher = Aes256Gcm::new_from_slice(&key[..32])
            .map_err(|e| WalletError::DecryptionError(e.to_string()))?;

        let nonce_bytes = hex::decode(&encrypted_data.nonce)
            .map_err(|e| WalletError::DecryptionError(e.to_string()))?;
        let nonce = Nonce::from_slice(&nonce_bytes);

        let ciphertext = hex::decode(&encrypted_data.ciphertext)
            .map_err(|e| WalletError::DecryptionError(e.to_string()))?;

        cipher
            .decrypt(nonce, ciphertext.as_ref())
            .map_err(|e| WalletError::DecryptionError(e.to_string()).into())
    }

    pub fn create_wallet(&mut self, alias: String, password: &str) -> Result<Address> {
        if self.wallets.contains_key(&alias) {
            return Err(WalletError::WalletExists(alias).into());
        }

        let wallet = LocalWallet::new(&mut rand::thread_rng());
        let address = wallet.address();
        
        // Get the private key bytes
        let private_key = wallet.signer().to_bytes().to_vec();
        let encrypted_key = Self::encrypt_private_key(&private_key, password)?;
        
        self.wallets.insert(alias, WalletInfo {
            address,
            encrypted_key,
        });
        
        self.save()?;
        Ok(address)
    }

    pub fn import_wallet(&mut self, alias: String, private_key: String, password: &str) -> Result<Address> {
        if self.wallets.contains_key(&alias) {
            return Err(WalletError::WalletExists(alias).into());
        }

        let private_key_bytes = hex::decode(&private_key)
            .map_err(|_| WalletError::InvalidPrivateKey)?;
        
        let wallet = LocalWallet::from_bytes(&private_key_bytes)
            .map_err(|_| WalletError::InvalidPrivateKey)?;
        let address = wallet.address();
        
        let encrypted_key = Self::encrypt_private_key(&private_key_bytes, password)?;
        
        self.wallets.insert(alias, WalletInfo {
            address,
            encrypted_key,
        });
        
        self.save()?;
        Ok(address)
    }

    pub fn get_wallet_with_key(&self, alias: &str, password: &str) -> Result<LocalWallet> {
        let info = self.wallets
            .get(alias)
            .ok_or_else(|| WalletError::WalletNotFound(alias.to_string()))?;
            
        let private_key = Self::decrypt_private_key(&info.encrypted_key, password)?;
        
        LocalWallet::from_bytes(&private_key)
            .map_err(|_| WalletError::InvalidPrivateKey.into())
    }

    pub fn delete_wallet(&mut self, alias: &str) -> Result<()> {
        if self.wallets.remove(alias).is_none() {
            return Err(WalletError::WalletNotFound(alias.to_string()).into());
        }
        self.save()?;
        Ok(())
    }

    pub fn list_wallets(&self) -> Vec<(String, Address)> {
        self.wallets
            .iter()
            .map(|(alias, info)| (alias.clone(), info.address))
            .collect()
    }

    pub fn get_wallet(&self, alias: &str) -> Result<Address> {
        self.wallets
            .get(alias)
            .map(|info| info.address)
            .ok_or_else(|| WalletError::WalletNotFound(alias.to_string()).into())
    }
} 