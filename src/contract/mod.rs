use anyhow::{Result, anyhow};
use ethers::{
    prelude::*,
    providers::{Provider, Http},
    types::{Address, Bytes, H256, U256},
    contract::ContractFactory,
};
use ethers_solc::{
    Project,
    ProjectPathsConfig,
};
use futures::Stream;
use std::{path::Path, sync::Arc, fs, time::Duration};
use ethers::abi::Abi;

abigen!(
    ERC20Contract,
    r#"[
        function name() external view returns (string)
        function symbol() external view returns (string)
        function decimals() external view returns (uint8)
        function totalSupply() external view returns (uint256)
        function balanceOf(address account) external view returns (uint256)
        function transfer(address to, uint256 amount) external returns (bool)
        function allowance(address owner, address spender) external view returns (uint256)
        function approve(address spender, uint256 amount) external returns (bool)
        function transferFrom(address from, address to, uint256 amount) external returns (bool)
        event Transfer(address indexed from, address indexed to, uint256 value)
        event Approval(address indexed owner, address indexed spender, uint256 value)
    ]"#,
);

pub struct ContractManager {
    provider: Arc<Provider<Http>>,
    provider_ws: Arc<Provider<Ws>>,
}

impl ContractManager {
    pub async fn new(http_url: &str, ws_url: &str) -> Result<Self> {
        let provider = Provider::<Http>::connect(http_url).await;
        let provider_ws = Provider::<Ws>::connect(ws_url).await?;
        
        // Set request timeout
        let provider = provider.interval(Duration::from_millis(10u64));
        
        Ok(Self {
            provider: Arc::new(provider),
            provider_ws: Arc::new(provider_ws),
        })
    }

    async fn compile_contract(&self, source_path: &Path) -> Result<(Abi, Bytes)> {
        // Create a temporary project
        let paths = ProjectPathsConfig::builder()
            .sources(source_path.parent().unwrap())
            .build()?;
            
        let project = Project::builder()
            .paths(paths)
            .no_artifacts()
            .build()?;
            
        // Compile the contract
        let mut output = project.compile()?.into_artifacts();
        
        let contract = match output.find(|(id, _)| id.name == "ERC20") {
            Some((_, contract)) => contract,
            None => return Err(anyhow!("Could not find ERC20 contract")),
        };

        let abi: Abi = match contract.abi.clone() {
            Some(abi) => abi.into(),
            None => return Err(anyhow!("No ABI found")),
        };
        
        let bytecode = match contract.bytecode.clone() {
            Some(bytecode) => match bytecode.object.into_bytes() {
                Some(bytes) => bytes,
                None => return Err(anyhow!("Invalid bytecode")),
            },
            None => return Err(anyhow!("No bytecode found")),
        };
            
        Ok((abi, bytecode))
    }

    pub async fn deploy_erc20(
        &self,
        mut wallet: LocalWallet,
        name: String,
        symbol: String,
        total_supply: U256,
    ) -> Result<Address> {
        // Get chain ID from provider and set it on the wallet
        let chain_id = self.provider.get_chainid().await?;
        wallet = wallet.with_chain_id(chain_id.as_u64());

        // Compile the ERC20 template
        let contract_path = Path::new("./src/contracts/templates/erc20.sol");
        // check if the file exists
        if !contract_path.exists() {
            return Err(anyhow!("Contract file not found"));
        }
        println!("Contract file found {:?}", contract_path);
        let (abi, bytecode) = self.compile_contract(contract_path).await?;

        // Create contract factory with middleware
        let client = SignerMiddleware::new(self.provider.clone(), wallet);
        let client = Arc::new(client);
        let factory = ContractFactory::new(abi, bytecode, client);

        // Deploy the contract with constructor arguments
        let contract = factory
            .deploy((name, symbol, total_supply))?
            .legacy()  // Add legacy transaction type for better compatibility
            .send()
            .await?;

        let address = contract.address();
        println!("ERC20 token deployed at: {:?}", address);
        Ok(address)
    }

    pub async fn deploy_contract(
        &self,
        _wallet: Address,
        _contract_path: &Path,
    ) -> Result<Address> {
        // TODO: Implement actual contract compilation and deployment
        // For now, we'll just return a dummy address
        Ok(Address::zero())
    }

    pub async fn call_contract(
        &self,
        _contract_address: Address,
        _method: &str,
        _args: Vec<String>,
        _wallet: Address,
    ) -> Result<Bytes> {
        // TODO: Implement actual contract call with ABI parsing
        // For now, we'll just return empty bytes
        Ok(Bytes::default())
    }

    pub async fn subscribe_events(
        &self,
        contract_address: Address,
    ) -> Result<impl Stream<Item = H256> + '_> {
        let filter = Filter::new()
            .from_block(BlockNumber::Latest)
            .address(contract_address);
            
        let stream = self.provider_ws.subscribe_logs(&filter).await?;
        Ok(stream.map(|log| log.transaction_hash.unwrap_or_default()))
    }

    pub async fn get_erc20_contract(&self, address: Address, wallet: LocalWallet) -> Result<ERC20Contract<SignerMiddleware<Arc<Provider<Http>>, LocalWallet>>> {
        let client = SignerMiddleware::new(self.provider.clone(), wallet);
        let client = Arc::new(client);
        Ok(ERC20Contract::new(address, client))
    }

    pub async fn get_token_info(&self, token_address: Address) -> Result<(String, String, u8, U256)> {
        let provider = self.provider.clone();
        let contract = ERC20Contract::new(token_address, provider);
        let name = contract.name().call().await?;
        let symbol = contract.symbol().call().await?;
        let decimals = contract.decimals().call().await?;
        let total_supply = contract.total_supply().call().await?;
        Ok((name, symbol, decimals, total_supply))
    }

    pub async fn get_balance(&self, token_address: Address, account: Address) -> Result<U256> {
        let provider = self.provider.clone();
        let contract = ERC20Contract::new(token_address, provider);
        let balance = contract.balance_of(account).call().await?;
        Ok(balance)
    }

    pub async fn transfer_tokens(
        &self,
        token_address: Address,
        wallet: LocalWallet,
        to: Address,
        amount: U256,
    ) -> Result<H256> {
        let provider = self.provider.clone();
        let client = SignerMiddleware::new(provider, wallet);
        let client = Arc::new(client);
        let contract = ERC20Contract::new(token_address, client);
        let transfer = contract.transfer(to, amount);
        let legacy_tx = transfer.legacy();
        let pending_tx = legacy_tx.send().await?;
        Ok(pending_tx.tx_hash())
    }

    pub async fn approve_tokens(
        &self,
        token_address: Address,
        wallet: LocalWallet,
        spender: Address,
        amount: U256,
    ) -> Result<H256> {
        let provider = self.provider.clone();
        let client = SignerMiddleware::new(provider, wallet);
        let client = Arc::new(client);
        let contract = ERC20Contract::new(token_address, client);
        let approve = contract.approve(spender, amount);
        let legacy_tx = approve.legacy();
        let pending_tx = legacy_tx.send().await?;
        Ok(pending_tx.tx_hash())
    }

    pub async fn get_allowance(
        &self,
        token_address: Address,
        owner: Address,
        spender: Address,
    ) -> Result<U256> {
        let provider = self.provider.clone();
        let contract = ERC20Contract::new(token_address, provider);
        let allowance = contract.allowance(owner, spender).call().await?;
        Ok(allowance)
    }

    pub async fn transfer_from(
        &self,
        token_address: Address,
        wallet: LocalWallet,
        from: Address,
        to: Address,
        amount: U256,
    ) -> Result<H256> {
        let provider = self.provider.clone();
        let client = SignerMiddleware::new(provider, wallet);
        let client = Arc::new(client);
        let contract = ERC20Contract::new(token_address, client);
        let transfer = contract.transfer_from(from, to, amount);
        let legacy_tx = transfer.legacy();
        let pending_tx = legacy_tx.send().await?;
        Ok(pending_tx.tx_hash())
    }
} 