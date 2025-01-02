pub mod animations;

use anyhow::Result;
use ethers::types::{Address, U256};
use std::str::FromStr;

pub fn parse_address(address: &str) -> Result<Address> {
    Ok(Address::from_str(address)?)
}

pub fn parse_amount(amount: &str) -> Result<U256> {
    // Handle both decimal and hex formats
    if amount.starts_with("0x") {
        Ok(U256::from_str(amount)?)
    } else {
        // Use ethers' parse_ether which correctly handles 18 decimals
        Ok(ethers::utils::parse_ether(amount)?)
    }
}

pub fn format_amount(amount: U256) -> String {
    let eth = amount.as_u128() as f64 / 1e18;
    format!("{:.6} ETH", eth)
}

pub fn format_address(address: Address) -> String {
    let hex = format!("{:?}", address);
    format!("{}...{}", &hex[..6], &hex[hex.len()-4..])
}

pub fn load_env() -> Result<()> {
    dotenv::dotenv().ok();
    Ok(())
} 