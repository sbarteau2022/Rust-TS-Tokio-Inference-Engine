use anyhow::{bail, ensure, Result};

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("idle") => {
            ensure!(args.len() == 2, "idle takes no arguments");
            println!("ready");
            std::future::pending::<()>().await;
        }
        Some("--help") | Some("help") => {
            println!("rust-server (v2/v3 rt engine): idle | --help");
        }
        _ => bail!("use rust-server --help"),
    }
    Ok(())
}
