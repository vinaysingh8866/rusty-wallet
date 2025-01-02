use colored::Colorize;
use console::Term;
use dialoguer::{theme::ColorfulTheme, Input, Password};
use spinners::{Spinner, Spinners};
use std::{
    cell::RefCell,
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
    sync::Arc,
    thread::{self, JoinHandle},
    time::Duration,
};

const TRANSACTION_FRAMES: [&str; 4] = [
    r#"[ETH] -----> [PENDING]"#,
    r#"[ETH] ===≈≈≈> [PENDING]"#,
    r#"[ETH] ≈≈≈===> [CONFIRMED]"#,
    r#"[ETH] ======> [✓]"#,
];

pub struct BackgroundAnimation {
    paused: Arc<AtomicBool>,
}

impl BackgroundAnimation {
    pub fn start() -> Self {
        let paused = Arc::new(AtomicBool::new(false));
        println!("\n    ╭────────────────────────────────────────────────────────────────────────╮");
        println!("    │                              RUSTY WALLET                              │");
        println!("    ╰────────────────────────────────────────────────────────────────────────╯\n");
        Self { paused }
    }

    pub fn pause(&self) {
        self.paused.store(true, Ordering::Relaxed);
    }

    pub fn resume(&self) {
        self.paused.store(false, Ordering::Relaxed);
    }
}

pub fn display_welcome_message() {
    println!("\n    Welcome to Rusty Wallet - Your Ethereum Command Center\n");
}

pub fn prompt_password(message: &str) -> anyhow::Result<String> {
    let password = Password::with_theme(&ColorfulTheme::default())
        .with_prompt(message)
        .interact()?;
    Ok(password)
}

pub fn prompt_input(message: &str) -> anyhow::Result<String> {
    let input = Input::with_theme(&ColorfulTheme::default())
        .with_prompt(message)
        .interact()?;
    Ok(input)
}

pub struct LoadingSpinner {
    spinner: RefCell<Spinner>,
    background: Arc<BackgroundAnimation>,
}

impl LoadingSpinner {
    pub fn new(message: &str, background: Arc<BackgroundAnimation>) -> Self {
        background.pause();
        let sp = Spinner::new(Spinners::Dots12, message.to_string());
        Self {
            spinner: RefCell::new(sp),
            background,
        }
    }

    pub fn success(self, message: &str) {
        self.spinner.borrow_mut().stop_with_symbol("✓");
        println!(" {}", message);
        self.background.resume();
    }

    pub fn error(self, message: &str) {
        self.spinner.borrow_mut().stop_with_symbol("✗");
        println!(" {}", message);
        self.background.resume();
    }
}

pub struct TransactionAnimation {
    handle: Option<JoinHandle<()>>,
    completed: Arc<AtomicBool>,
    background: Arc<BackgroundAnimation>,
}

impl TransactionAnimation {
    pub fn start(amount: &str, to: &str, background: Arc<BackgroundAnimation>) -> Self {
        background.pause();
        let completed = Arc::new(AtomicBool::new(false));
        let completed_clone = completed.clone();
        
        let amount = amount.to_string();
        let to = to.to_string();

        let handle = thread::spawn(move || {
            let mut frame = 0;
            while !completed_clone.load(Ordering::Relaxed) {
                print!("\r    {} {} -> {}", 
                    TRANSACTION_FRAMES[frame % TRANSACTION_FRAMES.len()],
                    amount.bright_yellow(),
                    to.bright_blue());
                let _ = std::io::Write::flush(&mut std::io::stdout());
                thread::sleep(Duration::from_millis(500));
                frame += 1;
            }
            println!();  // New line after animation completes
        });

        Self {
            handle: Some(handle),
            completed,
            background,
        }
    }

    pub fn complete(mut self) {
        self.completed.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

pub struct NetworkStatus {
    pub gas_price: Arc<AtomicU64>,
    pub block_number: Arc<AtomicU64>,
}

impl NetworkStatus {
    pub fn start(_background: Arc<BackgroundAnimation>) -> Self {
        Self {
            gas_price: Arc::new(AtomicU64::new(0)),
            block_number: Arc::new(AtomicU64::new(0)),
        }
    }

    pub fn update_gas_price(&self, price: u64) {
        self.gas_price.store(price, Ordering::Relaxed);
    }

    pub fn update_block_number(&self, number: u64) {
        self.block_number.store(number, Ordering::Relaxed);
    }
}

impl Clone for NetworkStatus {
    fn clone(&self) -> Self {
        Self {
            gas_price: self.gas_price.clone(),
            block_number: self.block_number.clone(),
        }
    }
} 