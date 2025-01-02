use anyhow::Result;
use ethers::{
    prelude::*,
    types::{transaction::eip2718::TypedTransaction, Address, TransactionRequest, U256},
};
use std::sync::Arc;

pub struct TransactionManager {
    provider: Arc<Provider<Http>>,
}

impl TransactionManager {
    pub fn new(rpc_url: &str) -> Result<Self> {
        let provider = Provider::<Http>::try_from(rpc_url)?;
        Ok(Self {
            provider: Arc::new(provider),
        })
    }

    pub async fn send_transaction(
        &self,
        from: Address,
        to: Address,
        amount: U256,
        token: Option<Address>,
    ) -> Result<TxHash> {
        if let Some(token_address) = token {
            // ERC20 transfer
            let abi: ethers::abi::Abi = serde_json::from_slice(include_bytes!("../abi/erc20.json"))?;
            let contract = Contract::new(
                token_address,
                abi,
                self.provider.clone(),
            );
            
            let tx = contract
                .method::<_, bool>("transfer", (to, amount))?
                .from(from);
            
            let pending_tx = tx.send().await?;
            Ok(pending_tx.tx_hash())
        } else {
            // Native token transfer
            let tx: TypedTransaction = TransactionRequest::new()
                .to(to)
                .from(from)
                .value(amount)
                .into();
            
            let pending_tx = self.provider.send_transaction(tx, None).await?;
            Ok(pending_tx.tx_hash())
        }
    }

    pub async fn get_transaction_history(&self, address: Address) -> Result<Vec<Transaction>> {
        let block_number = self.provider.get_block_number().await?;
        let from_block = block_number.saturating_sub(1000.into());
        
        let filter = Filter::new()
            .from_block(from_block)
            .to_block(block_number)
            .address(ValueOrArray::Array(vec![address]));
        
        let logs = self.provider.get_logs(&filter).await?;
        
        // TODO: Parse logs into meaningful transaction history
        // For now, we'll just return an empty vector
        Ok(Vec::new())
    }

    pub async fn estimate_gas(
        &self,
        from: Address,
        to: Address,
        amount: U256,
    ) -> Result<U256> {
        let tx: TypedTransaction = TransactionRequest::new()
            .to(to)
            .from(from)
            .value(amount)
            .into();
        
        let gas = self.provider.estimate_gas(&tx, None).await?;
        Ok(gas)
    }

    pub async fn get_balance(&self, address: Address) -> Result<U256> {
        let balance = self.provider.get_balance(address, None).await?;
        Ok(balance)
    }
} 