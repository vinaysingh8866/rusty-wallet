mod wallet;
mod transaction;
mod contract;
mod utils;

use anyhow::Result;
use clap::{Parser, Subcommand};
use colored::*;
use ethers::{
    providers::{Provider, Http, Middleware},
    signers::Signer,
};
use futures::StreamExt;
use std::{path::PathBuf, time::Duration};
use ethers::types::Address;
use crate::{
    contract::ContractManager,
    transaction::TransactionManager,
    utils::{format_address, format_amount, parse_address, parse_amount},
    wallet::WalletStore,
    utils::animations::{BackgroundAnimation, TransactionAnimation, NetworkStatus, display_welcome_message, LoadingSpinner, prompt_password},
};
use std::sync::Arc;

#[derive(Parser)]
#[command(name = "rusty-wallet")]
#[command(author = "Your Name")]
#[command(version = "1.0")]
#[command(about = "A CLI Ethereum wallet", long_about = None)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Create a new wallet
    CreateWallet {
        alias: String,
    },
    
    /// Import a wallet using private key
    ImportWallet {
        #[arg(long)]
        key: String,
        alias: String,
    },
    
    /// List all wallets
    ListWallets,
    
    /// Delete a wallet by alias
    DeleteWallet {
        alias: String,
    },
    
    /// Send tokens
    Send {
        #[arg(long)]
        to: String,
        #[arg(long)]
        amount: String,
        #[arg(long)]
        token: Option<String>,
        #[arg(long)]
        wallet: String,
    },
    
    /// View transaction history
    History {
        alias: String,
    },
    
    /// Deploy a smart contract
    DeployContract {
        #[arg(long)]
        file: PathBuf,
        #[arg(long)]
        wallet: String,
    },

    /// Deploy an ERC20 token
    DeployERC20 {
        #[arg(long)]
        name: String,
        #[arg(long)]
        symbol: String,
        #[arg(long)]
        total_supply: String,
        #[arg(long)]
        wallet: String,
    },
    
    /// Call a smart contract method
    Call {
        #[arg(long)]
        contract: String,
        #[arg(long)]
        method: String,
        #[arg(long)]
        args: Vec<String>,
        #[arg(long)]
        wallet: String,
    },
    
    /// Subscribe to contract events
    SubscribeEvents {
        #[arg(long)]
        contract: String,
    },
    
    /// Check wallet balance
    Balance {
        #[arg(long)]
        wallet: String,
    },
    
    /// Estimate gas for a transaction
    GasEstimate {
        #[arg(long)]
        to: String,
        #[arg(long)]
        amount: String,
    },

    /// Get ERC20 token info
    TokenInfo {
        #[arg(long)]
        token: String,
    },

    /// Get ERC20 token balance
    TokenBalance {
        #[arg(long)]
        token: String,
        #[arg(long)]
        wallet: String,
    },

    /// Transfer ERC20 tokens
    TokenTransfer {
        #[arg(long)]
        token: String,
        #[arg(long)]
        to: String,
        #[arg(long)]
        amount: String,
        #[arg(long)]
        wallet: String,
    },

    /// Approve ERC20 token spending
    TokenApprove {
        #[arg(long)]
        token: String,
        #[arg(long)]
        spender: String,
        #[arg(long)]
        amount: String,
        #[arg(long)]
        wallet: String,
    },

    /// Check ERC20 token allowance
    TokenAllowance {
        #[arg(long)]
        token: String,
        #[arg(long)]
        owner: String,
        #[arg(long)]
        spender: String,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    // Initialize background state (no animation)
    let background = Arc::new(utils::animations::BackgroundAnimation::start());
    let network_status = utils::animations::NetworkStatus::start(background.clone());
    display_welcome_message();
    
    utils::load_env()?;
    let rpc_url = std::env::var("ETH_RPC_URL").unwrap_or_else(|_| "http://localhost:8545".to_string());
    let ws_url = std::env::var("ETH_WS_URL").unwrap_or_else(|_| "ws://localhost:8546".to_string());
    
    let mut wallet_store = WalletStore::load()?;
    let tx_manager = TransactionManager::new(&rpc_url)?;
    let contract_manager = ContractManager::new(&rpc_url, &ws_url).await?;
    
    // Start network monitoring
    let network_status_clone = network_status.clone();
    tokio::spawn(async move {
        let provider = Provider::<Http>::try_from(&rpc_url).unwrap();
        loop {
            if let Ok(gas_price) = provider.get_gas_price().await {
                network_status_clone.update_gas_price(gas_price.as_u64() / 1_000_000_000);
            }
            if let Ok(block) = provider.get_block_number().await {
                network_status_clone.update_block_number(block.as_u64());
            }
            tokio::time::sleep(Duration::from_secs(5)).await;
        }
    });

    let cli = Cli::parse();
    
    // Only pause background state when we need to handle a command
    background.pause();
    
    let result = match cli.command {
        Commands::CreateWallet { alias } => {
            let password = prompt_password("Enter password to encrypt the wallet:")?;
            let spinner = LoadingSpinner::new("Creating new wallet...", background.clone());
            match wallet_store.create_wallet(alias.clone(), &password) {
                Ok(address) => {
                    wallet_store.save()?;
                    spinner.success(&format!("Created new wallet '{}' with address: {}", 
                        alias, format_address(address)));
                    Ok(())
                }
                Err(e) => {
                    spinner.error(&format!("Failed to create wallet: {}", e));
                    Err(e)
                }
            }
        }
        
        Commands::ImportWallet { key, alias } => {
            let password = prompt_password("Enter password to encrypt the wallet:")?;
            let spinner = LoadingSpinner::new("Importing wallet...", background.clone());
            let result = match wallet_store.import_wallet(alias.clone(), key, &password) {
                Ok(address) => {
                    wallet_store.save()?;
                    spinner.success(&format!("Imported wallet '{}' with address: {}", 
                        alias, format_address(address)));
                    Ok(())
                }
                Err(e) => {
                    spinner.error(&format!("Failed to import wallet: {}", e));
                    Err(e)
                }
            };
            result
        }
        
        Commands::ListWallets => {
            let spinner = LoadingSpinner::new("Loading wallets...", background.clone());
            let wallets = wallet_store.list_wallets();
            if wallets.is_empty() {
                spinner.success("No wallets found");
            } else {
                spinner.success("Your wallets:");
                for (alias, address) in wallets {
                    println!("  • {} ({})", alias.bright_green(), format_address(address));
                }
            }
            Ok(())
        }
        
        Commands::DeleteWallet { alias } => {
            wallet_store.delete_wallet(&alias)?;
            wallet_store.save()?;
            println!("Deleted wallet '{}'", alias);
            Ok(())
        }
        
        Commands::Send { to, amount, token, wallet } => {
            let password = prompt_password("Enter wallet password:")?;
            let spinner = LoadingSpinner::new("Preparing transaction...", background.clone());
            
            let signer = match wallet_store.get_wallet_with_key(&wallet, &password) {
                Ok(signer) => signer,
                Err(e) => {
                    spinner.error(&format!("Failed to unlock wallet: {}", e));
                    return Err(e);
                }
            };
            
            let to_addr = parse_address(&to)?;
            let amount_wei = parse_amount(&amount)?;
            let token_addr = token.map(|t| parse_address(&t)).transpose()?;
            
            spinner.success("Transaction prepared");
            
            // Start transaction animation
            let tx_animation = TransactionAnimation::start(&amount, &to, background.clone());
            
            match tx_manager.send_transaction(signer.address(), to_addr, amount_wei, token_addr).await {
                Ok(tx_hash) => {
                    tx_animation.complete();
                    println!("\n    Transaction sent! Hash: {:?}", tx_hash);
                }
                Err(e) => {
                    tx_animation.complete();
                    println!("\n    Failed to send transaction: {}", e);
                    return Err(e);
                }
            }
            Ok(())
        }
        
        Commands::History { alias } => {
            let address = wallet_store.get_wallet(&alias)?;
            let history = tx_manager.get_transaction_history(address).await?;
            
            if history.is_empty() {
                println!("No transactions found");
            } else {
                println!("Transaction history for '{}':", alias);
                for tx in history {
                    println!("- Hash: {:?}", tx.hash);
                }
            }
            Ok(())
        }
        
        Commands::DeployContract { file, wallet } => {
            let wallet_addr = wallet_store.get_wallet(&wallet)?;
            let contract_addr = contract_manager.deploy_contract(wallet_addr, &file).await?;
            println!("Contract deployed at: {}", format_address(contract_addr));
            Ok(())
        }

        Commands::DeployERC20 { name, symbol, total_supply, wallet } => {
            let password = prompt_password("Enter wallet password:")?;
            let spinner = LoadingSpinner::new("Preparing ERC20 deployment...", background.clone());
            
            let signer = match wallet_store.get_wallet_with_key(&wallet, &password) {
                Ok(signer) => signer,
                Err(e) => {
                    spinner.error(&format!("Failed to unlock wallet: {}", e));
                    return Err(e);
                }
            };
            
            // Convert total supply to include 18 decimals
            let total_supply_wei = parse_amount(&total_supply)?;
            spinner.success("Deployment prepared");
            
            let tx_animation = TransactionAnimation::start("ERC20 Token", "Blockchain", background.clone());
            
            match contract_manager.deploy_erc20(signer, name, symbol, total_supply_wei).await {
                Ok(contract_addr) => {
                    tx_animation.complete();
                    println!("\n    ERC20 token deployed at: {:#x}", contract_addr);
                    Ok(())
                }
                Err(e) => {
                    tx_animation.complete();
                    println!("\n    Failed to deploy ERC20 token: {}", e);
                    Err(e)
                }
            }
        }
        
        Commands::Call { contract, method, args, wallet } => {
            let wallet_addr = wallet_store.get_wallet(&wallet)?;
            let contract_addr = parse_address(&contract)?;
            let result = contract_manager.call_contract(contract_addr, &method, args, wallet_addr).await?;
            println!("Call result: {:?}", result);
            Ok(())
        }
        
        Commands::SubscribeEvents { contract } => {
            let contract_addr = parse_address(&contract)?;
            let mut events = contract_manager.subscribe_events(contract_addr).await?;
            
            println!("Listening for events...");
            while let Some(event) = events.next().await {
                println!("New event: {:?}", event);
            }
            Ok(())
        }
        
        Commands::Balance { wallet } => {
            let address = wallet_store.get_wallet(&wallet)?;
            let balance = tx_manager.get_balance(address).await?;
            println!("Balance of '{}': {}", wallet, format_amount(balance));
            Ok(())
        }
        
        Commands::GasEstimate { to, amount } => {
            let to_addr = parse_address(&to)?;
            let amount_wei = parse_amount(&amount)?;
            let gas = tx_manager.estimate_gas(Address::zero(), to_addr, amount_wei).await?;
            println!("Estimated gas: {}", gas);
            Ok(())
        }

        Commands::TokenInfo { token } => {
            let token_addr = parse_address(&token)?;
            let spinner = LoadingSpinner::new("Fetching token info...", background.clone());
            
            match contract_manager.get_token_info(token_addr).await {
                Ok((name, symbol, decimals, supply)) => {
                    spinner.success("Token info:");
                    println!("  Name: {}", name);
                    println!("  Symbol: {}", symbol);
                    println!("  Decimals: {}", decimals);
                    println!("  Total Supply: {:?}", format_amount(supply));
                    Ok(())
                }
                Err(e) => {
                    spinner.error(&format!("Failed to get token info: {}", e));
                    Err(e)
                }
            }
        }

        Commands::TokenBalance { token, wallet } => {
            let token_addr = parse_address(&token)?;
            let wallet_addr = wallet_store.get_wallet(&wallet)?;
            let spinner = LoadingSpinner::new("Fetching token balance...", background.clone());
            
            match contract_manager.get_balance(token_addr, wallet_addr).await {
                Ok(balance) => {
                    spinner.success(&format!("Token balance for '{}': {}", wallet, format_amount(balance)));
                    Ok(())
                }
                Err(e) => {
                    spinner.error(&format!("Failed to get token balance: {}", e));
                    Err(e)
                }
            }
        }

        Commands::TokenTransfer { token, to, amount, wallet } => {
            let password = prompt_password("Enter wallet password:")?;
            let spinner = LoadingSpinner::new("Preparing token transfer...", background.clone());
            
            let signer = match wallet_store.get_wallet_with_key(&wallet, &password) {
                Ok(signer) => signer,
                Err(e) => {
                    spinner.error(&format!("Failed to unlock wallet: {}", e));
                    return Err(e);
                }
            };
            
            let token_addr = parse_address(&token)?;
            let to_addr = parse_address(&to)?;
            let amount_wei = parse_amount(&amount)?;
            
            spinner.success("Transfer prepared");
            let tx_animation = TransactionAnimation::start(&amount, &to, background.clone());
            
            match contract_manager.transfer_tokens(token_addr, signer, to_addr, amount_wei).await {
                Ok(tx_hash) => {
                    tx_animation.complete();
                    println!("\n    Token transfer sent! Hash: {:#x}", tx_hash);
                    Ok(())
                }
                Err(e) => {
                    tx_animation.complete();
                    println!("\n    Failed to transfer tokens: {}", e);
                    Err(e)
                }
            }
        }

        Commands::TokenApprove { token, spender, amount, wallet } => {
            let password = prompt_password("Enter wallet password:")?;
            let spinner = LoadingSpinner::new("Preparing approval...", background.clone());
            
            let signer = match wallet_store.get_wallet_with_key(&wallet, &password) {
                Ok(signer) => signer,
                Err(e) => {
                    spinner.error(&format!("Failed to unlock wallet: {}", e));
                    return Err(e);
                }
            };
            
            let token_addr = parse_address(&token)?;
            let spender_addr = parse_address(&spender)?;
            let amount_wei = parse_amount(&amount)?;
            
            spinner.success("Approval prepared");
            let tx_animation = TransactionAnimation::start(&amount, &spender, background.clone());
            
            match contract_manager.approve_tokens(token_addr, signer, spender_addr, amount_wei).await {
                Ok(tx_hash) => {
                    tx_animation.complete();
                    println!("\n    Approval sent! Hash: {:#x}", tx_hash);
                    Ok(())
                }
                Err(e) => {
                    tx_animation.complete();
                    println!("\n    Failed to approve tokens: {}", e);
                    Err(e)
                }
            }
        }

        Commands::TokenAllowance { token, owner, spender } => {
            let token_addr = parse_address(&token)?;
            let owner_addr = parse_address(&owner)?;
            let spender_addr = parse_address(&spender)?;
            let spinner = LoadingSpinner::new("Fetching allowance...", background.clone());
            
            match contract_manager.get_allowance(token_addr, owner_addr, spender_addr).await {
                Ok(allowance) => {
                    spinner.success(&format!("Token allowance: {}", format_amount(allowance)));
                    Ok(())
                }
                Err(e) => {
                    spinner.error(&format!("Failed to get allowance: {}", e));
                    Err(e)
                }
            }
        }
    };
    
    // Resume background state after command completes
    background.resume();
    result
}


